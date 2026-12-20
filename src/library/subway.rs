//! Opt-in mainland preview. Keys from the snapshot identify gameplay cards,
//! never image variants. Do not add aliases or change eligibility in Standard.
use super::{Catalog, Deck, Environment, Library};
use crate::cards::{Attack, Condition, Effect, Element, Kind, Stats};
use crate::game::techniques::{
    commands::{Command, State, Trigger},
    Technique,
};
use serde_json::json;
use std::{collections::HashSet, path::Path};

const POOL: &str = include_str!("../../data/environments/zh-CN/20.0/pool.tsv");

pub(super) fn install(
    lib: &mut Library,
    root: &Path,
    order: &mut Vec<String>,
    env: &mut Environment,
) -> Result<(), String> {
    if lib.region != "zh-CN" || env.as_of.is_some() {
        return Err(
            "subway-20.0 is a fixed zh-CN preview. Historical dates are unavailable".into(),
        );
    }
    let en = Catalog::from_library(root, "en", Environment::default())?;
    let mut allowed = HashSet::new();
    let mut keys = HashSet::new();
    let mut extra = Vec::new();
    for line in POOL.lines() {
        let fields = line.split('\t').collect::<Vec<_>>();
        let (key, id) = match fields.as_slice() {
            &[key, id] if id.starts_with("cn-") => {
                let uid = lib
                    .uid(id)
                    .ok_or_else(|| format!("unknown mainland source {id}"))?
                    .to_owned();
                if lib.local(id) != Some(id) {
                    return Err(format!("non-canonical mainland source {id}"));
                }
                lib.alias(key.to_owned(), &uid)?;
                (key, id.to_owned())
            }
            &[key, reference, name, parent, mark, ref labels @ ..] => {
                let id = format!("cn-bs20-{key}");
                let base = (parent != "-").then(|| parent.to_owned());
                let (uid, rule) = if reference == "-" {
                    (format!("card:{id}"), extra_rule(key))
                } else {
                    let uid = en
                        .canonical_id(reference)
                        .ok_or("missing transfer identity")?
                        .to_owned();
                    if lib.local(reference).is_some() {
                        return Err(format!("existing translation for {key}"));
                    }
                    // Use the revision-checked effect of the same bilingual identity.
                    // The original English printing is still foreign in this pool.
                    let mut rule = en
                        .lookup(reference)
                        .ok_or_else(|| format!("not executable: {reference}"))?
                        .kind
                        .clone();
                    if let Kind::Pokemon(s) = &mut rule {
                        if base.is_some() != s.evolves_from.is_some() {
                            return Err(format!("stage mismatch for {key}"));
                        }
                        s.evolves_from = base.clone();
                        if labels.len() != s.attacks.len() {
                            return Err(format!("attack mismatch for {key}"));
                        }
                        for (attack, label) in s.attacks.iter_mut().zip(labels) {
                            attack.name = (*label).to_owned();
                        }
                    }
                    (uid, Some(rule))
                };
                let identity = lib
                    .cards
                    .entry(uid.clone())
                    .or_insert_with(|| json!({"id":uid,"versions":{},"names":{}}));
                identity["versions"]["zh-CN"] = json!([id]);
                identity["names"]["zh-CN"] = json!(name);
                for alias in [
                    uid.clone(),
                    key.to_owned(),
                    id.clone(),
                    format!("zh-CN:{id}"),
                ] {
                    lib.alias(alias, &uid)?;
                }
                let mut row = json!({"id":id,"name":name,"region":"zh-CN","logical_key":key,
                    "set":"BS20","preview":true,"regulation_mark":mark,"evolves_from":base,"printings":[id]});
                if let Some(rule) = rule {
                    row["category"] = json!(match rule {
                        Kind::Pokemon(_) => "pokemon",
                        Kind::Special(_) | Kind::Energy(_) => "energy",
                        _ => "trainer",
                    });
                    row["compiled_rules"] = json!(rule);
                    lib.preview_rules.insert(id.clone(), rule);
                } else {
                    row["review_fields"] = json!(["effect"]);
                }
                lib.originals.insert(id.clone(), row);
                lib.printings.entry(uid.clone()).or_default().push(json!({
                    "id":id,"region":"zh-CN","record":id,"canonical_id":uid,"set":"BS20","number":key,
                    "number_kind":"source","regulation_mark":mark,"eligible":true,"preview":true
                }));
                extra.push(id.clone());
                (key, id)
            }
            _ => return Err("malformed 20.0 mapping".into()),
        };
        if !keys.insert(key) || !allowed.insert(id) {
            return Err(format!("duplicate 20.0 identity {key}"));
        }
    }
    if allowed.len() != 2775 {
        return Err("incomplete 20.0 snapshot".into());
    }
    env.banned_ids.extend(
        order
            .iter()
            .filter(|id| lib.local(id).is_some_and(|local| !allowed.contains(local)))
            .cloned(),
    );
    order.extend(extra);
    Ok(())
}

// The season snapshot assigns Varoom a different resistance from SVP-046/049.
// Apply it only after the normal mainland revision check. Retain the printing
// record and its identity for source queries and the frozen embedding table.
pub(super) fn apply_stats(catalog: &mut Catalog) -> Result<(), String> {
    let id = catalog
        .local_id("pokemon-05006")
        .ok_or("missing Varoom identity")?;
    if id != "cn-c1a976cb977ff100" {
        return Err("Varoom mapping changed".into());
    }
    if let Some(i) = catalog.rule_index(id) {
        let Kind::Pokemon(s) = &mut std::sync::Arc::make_mut(&mut catalog.cards)[i].kind else {
            return Err("unexpected Varoom type".into());
        };
        if s.resistance != Some(Element::Grass) || !matches!(s.resistance_amount, 20 | 30) {
            return Err("unexpected Varoom resistance".into());
        }
        s.resistance_amount = 30;
    }
    Ok(())
}

fn extra_rule(key: &str) -> Option<Kind> {
    use crate::cards::Trainer;
    use crate::game::items::{program::Instruction, Item};
    use crate::links::Link;
    use crate::mechanics::Power;
    use Effect::*;
    use Element::*;
    if let Some(t) = match key {
        "supporter-00142" => Some(Instruction::BallGuy),
        "supporter-00202" => Some(Instruction::Arezu),
        _ => None,
    } {
        return Some(Kind::Trainer(Trainer::Extra(Item::Program(t))));
    }
    let hit = |name: &str, cost: &[Element], damage, effect| Attack {
        name: name.into(),
        cost: cost.to_vec(),
        damage,
        effect,
    };
    let cmd = |c| Process(Technique::Execute(c));
    let (element, hp, weakness, resistance, retreat, attacks) = match key {
        "pokemon-05051" => (
            Water,
            70,
            Lightning,
            None,
            1,
            vec![hit("水沫", &[Water, Colorless], 20, CoinBonus(20))],
        ),
        "pokemon-03581" => (
            Psychic,
            90,
            Metal,
            None,
            1,
            vec![hit("决胜抽取", &[Colorless], 20, Draw(2))],
        ),
        "pokemon-04381" => (
            Grass,
            40,
            Fire,
            None,
            1,
            vec![hit("乘风", &[Colorless], 10, cmd(Command::CoinPivot))],
        ),
        "pokemon-04227" => (
            Colorless,
            30,
            Fighting,
            None,
            1,
            vec![hit("咬", &[Colorless], 20, Plain)],
        ),
        "pokemon-04250" => (
            Water,
            60,
            Lightning,
            None,
            1,
            vec![
                hit("挖一下", &[Colorless], 0, cmd(Command::MillHeads(1, 1))),
                hit("冲撞", &[Colorless; 2], 20, Plain),
            ],
        ),
        "pokemon-04255" => (
            Lightning,
            60,
            Lightning,
            Some(Fighting),
            1,
            vec![hit("劈哩啪啦", &[Lightning], 20, Plain)],
        ),
        "pokemon-04307" => (
            Grass,
            40,
            Fire,
            None,
            1,
            vec![
                hit("跳一下", &[Colorless], 0, ShieldCoin),
                hit("虫咬", &[Grass], 10, Plain),
            ],
        ),
        "pokemon-04384" => (
            Grass,
            40,
            Fire,
            None,
            1,
            vec![hit("虫咬", &[Colorless], 10, Plain)],
        ),
        "pokemon-04391" => (
            Water,
            90,
            Metal,
            None,
            3,
            vec![hit("雪崩", &[Water, Colorless], 30, Splash(10))],
        ),
        "pokemon-04396" => (
            Water,
            70,
            Metal,
            None,
            2,
            vec![
                hit("寒意", &[Water], 10, Plain),
                hit("咬住", &[Water, Water, Colorless], 50, Plain),
            ],
        ),
        "pokemon-04490" => (
            Darkness,
            60,
            Fighting,
            None,
            1,
            vec![hit(
                "毒液",
                &[Darkness],
                0,
                Inflict(Condition::Poisoned, false),
            )],
        ),
        "pokemon-04680" => (
            Psychic,
            60,
            Metal,
            None,
            1,
            vec![hit("二连巴掌", &[Psychic; 2], 0, FlipDamage(2, 30))],
        ),
        "pokemon-04721" => (
            Grass,
            50,
            Fire,
            None,
            1,
            vec![hit("突击", &[Colorless], 30, Recoil(10))],
        ),
        "pokemon-04796" => (
            Metal,
            70,
            Fire,
            Some(Grass),
            2,
            vec![hit("瓦斯包围", &[Metal, Colorless], 30, Plain)],
        ),
        "pokemon-04886" => (
            Grass,
            60,
            Fire,
            None,
            1,
            vec![
                hit("踢", &[Colorless; 2], 20, Plain),
                hit("吸取", &[Grass, Colorless, Colorless], 40, Heal(20)),
            ],
        ),
        "pokemon-04910" => (
            Psychic,
            40,
            Darkness,
            Some(Fighting),
            1,
            vec![hit("电光一闪", &[Psychic], 10, CoinBonus(20))],
        ),
        "pokemon-04946" => (
            Grass,
            50,
            Fire,
            None,
            1,
            vec![hit("活蹦乱跳", &[Colorless; 2], 30, Plain)],
        ),
        "pokemon-04997" => (
            Colorless,
            120,
            Fighting,
            None,
            2,
            vec![
                hit("冲撞", &[Colorless; 2], 50, Plain),
                hit(
                    "足踩踏",
                    &[Colorless; 3],
                    130,
                    cmd(Command::InflictState(Trigger::Tails, State::BlockSelf)),
                ),
            ],
        ),
        _ => return None,
    };
    let evolves_from = (key == "pokemon-04997").then(|| "爱吃豚".to_owned());
    Some(Kind::Pokemon(Stats {
        printed_basic: evolves_from.is_none(),
        stage2: false,
        ancient: false,
        future: false,
        has_rule_box: false,
        tera: false,
        power: (key == "pokemon-03581").then_some(Power::Link(Link::PrincessCurtain)),
        hp,
        element,
        weakness: Some(weakness),
        resistance,
        resistance_amount: if resistance.is_some() { 30 } else { 0 },
        retreat,
        evolves_from,
        prizes: 1,
        attacks,
    }))
}

const ARCHIVE: &str = include_str!("../../data/environments/zh-CN/20.0/subway.jsonl");

impl Catalog {
    /// Load an opt-in community deck by stable digest or one-based archive index.
    pub fn subway_deck(&self, name: &str) -> Result<Deck, String> {
        if self.env.preview != Some(crate::environment::Preview::Subway20) || self.library.is_none()
        {
            return Err("subway20 decks require configs/subway-20.json".into());
        }
        #[derive(serde::Deserialize)]
        struct Entry {
            id: String,
            deck: Deck,
        }
        let number = (name.len() < 16)
            .then(|| name.parse::<usize>().ok())
            .flatten();
        for (i, line) in ARCHIVE.lines().enumerate() {
            if number.is_some_and(|n| n != i + 1) {
                continue;
            }
            let row: Entry = serde_json::from_str(line).map_err(|e| e.to_string())?;
            if number.is_some() || row.id == name {
                let cards = self.normalize_deck(&row.deck)?;
                self.validate(&cards)?;
                return Ok(cards);
            }
        }
        Err(format!("no 20.0 community list {name}"))
    }
}
