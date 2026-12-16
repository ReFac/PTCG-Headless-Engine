//! A name alone is insufficient to authorize a new revision of a complex
//! card. Metadata (printing IDs, artwork, flavor, locality) may change without
//! changing gameplay. Check canonical JSON of the gameplay fields only.
use crate::cards::{Effect, Kind};
use serde_json::Value;
use std::{collections::HashMap, sync::OnceLock};

fn requires_binding(kind: &Kind) -> bool {
    use Effect::*;
    match kind {
        Kind::Energy(_) => false,
        Kind::Pokemon(s) => {
            !matches!(
                s.power,
                None | Some(
                    crate::mechanics::Power::Armor(_)
                        | crate::mechanics::Power::FirstAid(_)
                        | crate::mechanics::Power::Reflect(_)
                )
            ) || s.attacks.iter().any(|m| {
                matches!(
                    m.effect,
                    HandFuel(_)
                        | BoardFuel(_)
                        | BenchScale(_)
                        | Mill(_)
                        | Refill(_)
                        | Redraw(_)
                        | RecoilBurn(_)
                        | SelfConfuse
                        | StatusDiscount
                        | Pierce
                        | BasicShield
                        | Strip
                        | Diverse(_)
                        | Recruit
                        | EnergySnipe(_)
                        | HandCharge
                        | FireRecycle
                        | Wave
                )
            })
        }
        _ => true,
    }
}

fn fingerprint(v: &Value) -> u64 {
    let hash = raw_fingerprint(v);
    // The original English export calls Adventure Lantern a Tool. Admit only
    // that exact revision and its reviewed Item correction (data/errata.json).
    if v["id"] == "me6-90" && hash == 0xa6284dea3106ccd8 {
        return 0x4cd4bf50dd46251d;
    }
    hash
}
fn raw_fingerprint(v: &Value) -> u64 {
    let fields = [
        "name",
        "category",
        "subtypes",
        "types",
        "stage",
        "evolves_from",
        "hp",
        "retreat",
        "weaknesses",
        "resistances",
        "abilities",
        "attacks",
        "rules",
        "text",
    ];
    let mut values = Vec::from(fields.map(|key| &v[key]));
    if let Some(half) = v.get("stadium_half") {
        values.push(half);
    }
    let bytes = serde_json::to_vec(&values).unwrap();
    // FNV-1a, a version check for unintentional drift in upstream card data.
    bytes.iter().fold(0xcbf29ce484222325u64, |hash, b| {
        (hash ^ u64::from(*b)).wrapping_mul(0x100000001b3)
    })
}

struct Binding {
    checksum: u64,
    english: bool,
    link: Option<crate::links::Link>,
}
fn registration(v: &Value) -> Option<&'static Binding> {
    static REVISIONS: OnceLock<HashMap<&str, Binding>> = OnceLock::new();
    REVISIONS
        .get_or_init(|| {
            let mut entries = HashMap::new();
            for (source, english, has_link) in [
                (include_str!("../data/effects/bindings.tsv"), false, false),
                (include_str!("../data/effects/english.tsv"), true, false),
                (include_str!("../data/effects/abilities.tsv"), false, true),
            ] {
                for line in source.lines() {
                    let mut fields = line.split('\t');
                    let id = fields.next().unwrap();
                    let checksum = u64::from_str_radix(fields.next().unwrap(), 16).unwrap();
                    let _name = fields.next().unwrap();
                    let link = has_link.then(|| {
                        serde_json::from_value(Value::from(fields.next().unwrap()))
                            .expect("invalid ability in abilities.tsv")
                    });
                    assert!(
                        entries
                            .insert(
                                id,
                                Binding {
                                    checksum,
                                    english,
                                    link
                                }
                            )
                            .is_none(),
                        "duplicate binding for {id}"
                    );
                }
            }
            entries
        })
        .get(v["id"].as_str()?)
}
/// The regional text is pinned independently of any proposed English link.
/// Keep upstream review flags for provenance, including on admitted rows.
pub(crate) fn regionally_checked(v: &Value) -> bool {
    static TABLE: OnceLock<Value> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        serde_json::from_str(include_str!("../data/effects/regional-review.json")).unwrap()
    });
    let Some(entry) = v["id"].as_str().and_then(|id| table.get(id)) else {
        return false;
    };
    entry["fields"] == v["review_fields"]
        && entry["printings"] == v["printings"]
        && entry["fingerprint"] == format!("{:016x}", fingerprint(v))
}
pub(crate) fn translated(v: &Value) -> bool {
    registration(v).is_some_and(|r| r.english && r.checksum == fingerprint(v))
}
pub(crate) fn ability(v: &Value) -> Option<crate::mechanics::Power> {
    registration(v)?.link.map(crate::mechanics::Power::Link)
}
pub(super) fn matches_revision(v: &Value, kind: &Kind) -> bool {
    match registration(v) {
        Some(r) => r.checksum == fingerprint(v),
        None => !requires_binding(kind),
    }
}

#[cfg(test)]
mod tests {
    use crate::Catalog;
    use serde_json::Value;
    #[test]
    fn stadium_revision_rejects_a_wrong_or_unmarked_half() {
        let mut card = crate::game::tests::catalog()
            .source("me6-94")
            .unwrap()
            .clone();
        card["stadium_half"] = "right".into();
        assert!(Catalog::parse(&card.to_string()).unwrap().cards.is_empty());
        card.as_object_mut().unwrap().remove("stadium_half");
        assert!(Catalog::parse(&card.to_string()).unwrap().cards.is_empty());
    }
    #[test]
    fn newly_worded_abilities_energy_tools_and_trainers_fail_closed() {
        let snapshot = crate::library::read_snapshot("data/zh-CN.jsonl").unwrap();
        let rows: Vec<Value> = snapshot
            .lines()
            .map(|s| serde_json::from_str(s).unwrap())
            .collect();
        for name in ["赛富豪ex", "薄雾能量", "气球", "重力山", "白蕾雅"] {
            let mut v = rows.iter().find(|v| v["name"] == name).unwrap().clone();
            v["flavor"] = "new non-game metadata".into();
            if name == "赛富豪ex" {
                let old = snapshot
                    .lines()
                    .find(|s| s.contains(v["id"].as_str().unwrap()))
                    .unwrap();
                v["abilities"][0]["text"] = "unimplemented".into();
                let full = snapshot.replace(old, &v.to_string());
                assert!(Catalog::parse(&full)
                    .unwrap()
                    .lookup(v["id"].as_str().unwrap())
                    .is_none());
            } else {
                assert_eq!(Catalog::parse(&v.to_string()).unwrap().cards.len(), 1);
                v["text"] = "unimplemented".into();
                assert!(Catalog::parse(&v.to_string()).unwrap().cards.is_empty());
                v["id"] = "unseen-version".into();
                assert!(Catalog::parse(&v.to_string()).unwrap().cards.is_empty());
            }
        }
    }
}
