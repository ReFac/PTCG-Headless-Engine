//! Strict, versioned input for local counterfactual experiments. A scenario
//! can narrow the approved pool and alter numeric effects, never authorize
//! an unimplemented card. All numeric adjustments are evaluated on snapshots.
use crate::cards::{Card, Element, Kind};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Named snapshots are separate from the official release calendar.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Preview {
    #[serde(rename = "subway-20.0")]
    Subway20,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Environment {
    pub version: u8,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<Preview>,
    #[serde(default)]
    pub region: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub as_of: Option<String>,
    #[serde(default)]
    pub marks: BTreeSet<String>,
    #[serde(default)]
    pub banned_ids: BTreeSet<String>,
    #[serde(default)]
    pub limits: BTreeMap<String, usize>,
    #[serde(default)]
    pub modifiers: Vec<Modifier>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub ability_gates: BTreeMap<String, Vec<Requirement>>,
}
impl Default for Environment {
    fn default() -> Self {
        Self {
            version: 1,
            label: "baseline".into(),
            preview: None,
            region: None,
            as_of: None,
            marks: BTreeSet::new(),
            banned_ids: BTreeSet::new(),
            limits: BTreeMap::new(),
            modifiers: vec![],
            ability_gates: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    AttackBonus,
    Defense,
    ColorlessDiscount,
    RetreatDiscount,
    CounterOnHit,
    CheckupCounters,
    CheckupHeal,
    EndDraw,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Modifier {
    pub key: String,
    pub op: Operation,
    pub amount: u16,
    #[serde(default)]
    pub when: Vec<Requirement>,
    #[serde(default)]
    pub per: Option<Count>,
    #[serde(default)]
    pub cap: Option<u16>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Requirement {
    pub count: Count,
    #[serde(default = "one")]
    pub min: usize,
    #[serde(default)]
    pub max: Option<usize>,
}
fn one() -> usize {
    1
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Zone {
    Active,
    Bench,
    Field,
    Hand,
    Drawn,
    Played,
    Discard,
    Stadium,
    Tools,
    ActiveTool,
    Attached,
    ActiveEnergy,
}
#[derive(Default, Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Measure {
    #[default]
    Cards,
    DistinctNames,
    DistinctTypes,
    DamageCounters,
    Damaged,
    EnergyUnits,
}
#[derive(Default, Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    #[default]
    Own,
    Opponent,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Count {
    pub zone: Zone,
    #[serde(default)]
    pub side: Side,
    #[serde(default)]
    pub measure: Measure,
    #[serde(default)]
    pub filter: Filter,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Pokemon,
    Basic,
    Evolution,
    BasicEnergy,
    SpecialEnergy,
    Item,
    Supporter,
    Tool,
    Stadium,
}
#[derive(Default, Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Filter {
    #[serde(default)]
    pub category: Option<Category>,
    #[serde(default)]
    pub element: Option<Element>,
    #[serde(default)]
    pub tag: Option<String>,
    #[serde(default)]
    pub names: BTreeSet<String>,
    #[serde(default)]
    pub ids: BTreeSet<String>,
    #[serde(default)]
    pub has_power: Option<bool>,
}
impl Filter {
    pub(crate) fn accepts(&self, card: &Card, raw: &Value, secondary: Option<Element>) -> bool {
        use Category::*;
        let category = match self.category {
            None => true,
            Some(Pokemon) => matches!(card.kind, Kind::Pokemon(_)),
            Some(Basic) => card.basic(),
            Some(Evolution) => matches!(card.kind, Kind::Pokemon(_)) && !card.basic(),
            Some(BasicEnergy) => matches!(card.kind, Kind::Energy(_)),
            Some(SpecialEnergy) => matches!(card.kind, Kind::Special(_)),
            Some(Item) => matches!(card.kind,Kind::Trainer(t) if !t.supporter()),
            Some(Supporter) => matches!(card.kind,Kind::Trainer(t) if t.supporter()),
            Some(Tool) => matches!(card.kind, Kind::Tool(_)),
            Some(Stadium) => matches!(card.kind, Kind::Stadium(_)),
        };
        let element = match &card.kind {
            Kind::Pokemon(s) => Some(s.element),
            Kind::Energy(e) => Some(*e),
            _ => None,
        };
        category
            && self
                .element
                .is_none_or(|e| Some(e) == element || Some(e) == secondary)
            && self.tag.as_ref().is_none_or(|tag| {
                raw["subtypes"]
                    .as_array()
                    .is_some_and(|list| list.iter().any(|x| x == tag))
            })
            && (self.names.is_empty() || self.names.contains(&card.name))
            && (self.ids.is_empty() || self.ids.contains(&card.id))
    }
}
impl Environment {
    pub(crate) fn allows(&self, id: &str, kind: &Kind, v: &Value) -> bool {
        if self.banned_ids.contains(id) {
            return false;
        }
        self.marks.is_empty()
            || matches!(kind, Kind::Energy(_))
            || v["regulation_mark"]
                .as_str()
                .is_some_and(|m| self.marks.contains(m))
    }
    pub(crate) fn check(
        &self,
        source: &HashMap<String, Value>,
        cards: &[Card],
    ) -> Result<(), String> {
        if self.version != 1 || self.label.trim().is_empty() {
            return Err("expected environment version 1 and nonempty label".into());
        }
        if self.modifiers.len() > 32 {
            return Err("at most 32 experimental modifiers".into());
        }
        for m in &self.marks {
            if m.is_empty() || !source.values().any(|v| v["regulation_mark"] == *m) {
                return Err(format!("unknown mark {m}"));
            }
        }
        for id in self.banned_ids.iter().chain(self.limits.keys()) {
            if !source.contains_key(id) {
                return Err(format!("unknown environment card {id}"));
            }
        }
        for (id, &count) in &self.limits {
            if !(1..=60).contains(&count) || self.banned_ids.contains(id) {
                return Err(format!("invalid limit for {id}"));
            }
        }
        let mut keys = BTreeSet::new();
        for m in &self.modifiers {
            let bad = |s: &str| format!("modifier {:?}: {s}", m.key);
            if m.key.trim().is_empty() || !keys.insert(&m.key) {
                return Err(bad("empty or duplicate key"));
            }
            let hp = matches!(
                m.op,
                Operation::AttackBonus | Operation::Defense | Operation::CheckupHeal
            );
            let limit = if hp { 500 } else { 20 };
            if m.amount == 0
                || m.amount > limit
                || m.cap.is_some_and(|n| n == 0 || n > limit)
                || (hp && (m.amount % 10 != 0 || m.cap.is_some_and(|n| n % 10 != 0)))
            {
                return Err(bad("invalid amount or cap for this operation"));
            }
        }
        for (id, when) in &self.ability_gates {
            let eligible = cards.iter().any(|c| {
                &c.id == id
                    && matches!(&c.kind,Kind::Pokemon(s) if s.power.is_some_and(|p|p.activated()))
            });
            if !eligible || when.is_empty() {
                return Err(format!(
                    "ability gate requires an activated power and conditions: {id}"
                ));
            }
        }
        let checks = self
            .modifiers
            .iter()
            .map(|m| {
                let private = matches!(
                    m.op,
                    Operation::AttackBonus | Operation::ColorlessDiscount | Operation::EndDraw
                );
                (&m.key, &m.when, private, m.per.as_ref())
            })
            .chain(
                self.ability_gates
                    .iter()
                    .map(|(id, when)| (id, when, true, None)),
            );
        for (key, when, private, per) in checks {
            let bad = |s: &str| format!("condition {:?}: {s}", key);
            if when.iter().any(|r| r.max.is_some_and(|max| max < r.min)) {
                return Err(bad("count range is inverted"));
            }
            for query in when.iter().map(|r| &r.count).chain(per) {
                let field = matches!(query.zone, Zone::Active | Zone::Bench | Zone::Field);
                if matches!(query.zone, Zone::Hand | Zone::Drawn)
                    && (query.side == Side::Opponent || !private)
                {
                    return Err(bad("private counts are only allowed for the acting bot's own attack, power, cost or end draw"));
                }
                if query.zone == Zone::Stadium && query.side != Side::Own {
                    return Err(bad("stadium is shared"));
                }
                if !field
                    && (query.filter.has_power.is_some()
                        || matches!(
                            query.measure,
                            Measure::DamageCounters
                                | Measure::Damaged
                                | Measure::EnergyUnits
                                | Measure::DistinctTypes
                        ))
                {
                    return Err(bad("field measure requires field, active or bench"));
                }
                for id in &query.filter.ids {
                    if !cards.iter().any(|c| &c.id == id) {
                        return Err(bad(&format!("unavailable card {id}")));
                    }
                }
                for name in &query.filter.names {
                    if !cards.iter().any(|c| &c.name == name) {
                        return Err(bad(&format!("unavailable name {name}")));
                    }
                }
                if let Some(tag) = &query.filter.tag {
                    if !cards.iter().any(|c| {
                        source[&c.id]["subtypes"]
                            .as_array()
                            .is_some_and(|v| v.iter().any(|x| x == tag))
                    }) {
                        return Err(bad(&format!("unavailable tag {tag}")));
                    }
                }
            }
        }
        Ok(())
    }
}
