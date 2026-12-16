//! Computed for the acting seat only. No look-ahead, random sampling or
//! mutation; the same cost calculation gates actual attack actions.
use super::*;
use crate::cards::Attack;
#[derive(Debug, Serialize, Clone)]
pub struct AttackInfo {
    pub attack: usize,
    pub element: Element,
    pub cost: Vec<Element>,
    pub any_discount: usize,
    pub attached_units: usize,
    pub missing: usize,
    pub factor: Option<u16>,
    pub scaled_damage: Option<u16>,
}
impl Game<'_> {
    pub(super) fn quote(&self, index: usize, m: &Attack) -> AttackInfo {
        let a = self.actor;
        let cards = &self.catalog.cards;
        let u = &self.seats[a].field[0];
        let s = cards[u.top()].stats();
        let mut cost = m.cost.clone();
        if s.evolves_from.is_none() && self.power(1 - a, 0) == Some(Power::RootFossil) {
            cost.push(Element::Colorless)
        }
        self.override_cost(a, m.effect, &mut cost);
        if s.tera && self.venue_for(a) == Some(Stadium::Mine) {
            cost.push(Element::Colorless)
        }
        let ability_discount = self.ability_cost(a, &m.name, &mut cost);
        let mut discount = ability_discount
            + usize::from(self.modifier(a, Operation::ColorlessDiscount))
            + self.adjust_cost(a, &mut cost);
        if self.power(a, 0) == Some(Power::Blood) {
            discount += 6 - self.seats[1 - a].prizes.len();
        }
        if discount > 0 {
            cost.retain(|x| {
                if *x == Element::Colorless && discount > 0 {
                    discount -= 1;
                    false
                } else {
                    true
                }
            });
        }
        if m.effect == Effect::StatusDiscount
            && (u.status.special.is_some() || u.status.burned || u.status.poisoned)
        {
            cost.clear()
        }
        if (self.link(a, 0) == Some(Link::EnthusiasticKing) && self.named(a, "尼多后", "Nidoqueen"))
            || (self.link(a, 0) == Some(Link::Echo)
                && matches!(m.name.as_str(), "恐慌嗥鸣" | "Frightening Howl")
                && self.seats[a].hand.len() == self.seats[1 - a].hand.len())
        {
            cost.clear();
        }
        let any_discount =
            usize::from(!cost.is_empty() && s.tera && self.tool(a, 0) == Some(Tool::Crystal));
        let holder = self.holder(a, u);
        let attached_units = special::total_units(cards, &u.energy, holder);
        let missing =
            special::missing_for(cards, &u.energy, &cost, holder).saturating_sub(any_discount);
        let scale = match m.effect {
            Effect::Calculated(calculation::Rule::Recycle(e, n)) => {
                Some((self.discarded_basic_count(e), n))
            }
            Effect::Calculated(calculation::Rule::Bonus(calculation::Metric::ExtraEnergy, n)) => {
                Some((
                    u16::from(attached_units + any_discount >= cost.len() + 2),
                    n,
                ))
            }
            Effect::Calculated(calculation::Rule::Bonus(k, n)) => Some((self.metric(k), n)),
            Effect::Calculated(calculation::Rule::MinusEnergy(n)) => {
                let v = &self.seats[1 - a].field[0];
                Some((
                    special::total_units(cards, &v.energy, self.holder(1 - a, v)) as u16,
                    n,
                ))
            }
            Effect::Calculated(calculation::Rule::Minus(n)) => {
                Some((self.retreat(1 - a) as u16, n))
            }
            Effect::Scale(f, n) => Some((self.factor(a, f), n)),
            Effect::Counters(n) | Effect::Process(Technique::Wounded(n)) => {
                Some((u.damage / 10, n))
            }
            Effect::Process(Technique::Switched(n)) => Some((u16::from(u.moved_active), n)),
            _ => None,
        };
        AttackInfo {
            attack: index,
            element: s.element,
            cost,
            any_discount,
            missing,
            attached_units,
            factor: scale.map(|(k, _)| k),
            scaled_damage: scale.map(|(k, n)| {
                if matches!(
                    m.effect,
                    Effect::Process(Technique::Wounded(_))
                        | Effect::Calculated(
                            calculation::Rule::Minus(_) | calculation::Rule::MinusEnergy(_)
                        )
                ) {
                    m.damage.saturating_sub(k.saturating_mul(n))
                } else {
                    m.damage.saturating_add(k.saturating_mul(n))
                }
            }),
        }
    }
    pub(super) fn quotes(&self) -> Vec<AttackInfo> {
        if self.phase != Phase::Main {
            return vec![];
        }
        let u = &self.seats[self.actor].field[0];
        self.catalog.cards[u.top()]
            .stats()
            .attacks
            .iter()
            .enumerate()
            .map(|(i, m)| self.quote(i, m))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::tests::{choose, zh, zh_fixture};
    #[test]
    fn existing_counters_are_measured_before_damage_and_defense_applied_once() {
        let mut g = zh_fixture();
        let mut attacker = Unit::new(zh("cn-0c021ace735cf0fd"), 0);
        attacker.energy = vec![zh("基本火能量"); 2];
        g.seats[0].field[0] = attacker;
        let mut defender = Unit::new(zh("cn-07a94f95d7efced1"), 0);
        defender.damage = 30;
        g.seats[1].field[0] = defender;
        let view = g.observe();
        let info = &view.attack_info[0];
        assert_eq!(info.element, Element::Psychic);
        assert_eq!(info.cost, [Element::Psychic, Element::Colorless]);
        assert_eq!(
            (
                info.attached_units,
                info.missing,
                info.factor,
                info.scaled_damage
            ),
            (2, 1, Some(3), Some(50))
        );
        assert!(!view
            .actions
            .iter()
            .any(|a| matches!(a, Action::Attack { .. })));
        g.seats[0].field[0].energy[0] = zh("基本超能量");
        assert_eq!(g.observe().attack_info[0].missing, 0);
        choose(&mut g, |a| matches!(a, Action::Attack { .. }));
        assert_eq!(g.seats[1].field[0].damage, 60);
        assert_eq!(g.observe().boards[1].counters[0], 6);
    }
    #[test]
    fn damage_response_precedes_knockout_and_can_be_suppressed() {
        let mut g = zh_fixture();
        g.seats[0].field[0].energy = vec![zh("基本火能量"); 2];
        g.seats[1].field[0] = Unit::new(zh("cn-61f3febb99146013"), 0);
        let mut locked = g.clone();
        choose(&mut g, |a| matches!(a, Action::Attack { attack: 1, .. }));
        assert_eq!(g.seats[0].field[0].damage, 30);
        assert_eq!(g.audit_counts()[1].1, 1);
        assert_eq!(g.phase, Phase::Promote);
        locked.seats[0].field[0] = Unit::new(zh("cn-39c15ba775273eeb"), 0);
        locked.seats[0].field[0].energy.push(zh("基本超能量"));
        assert_eq!(locked.observe().boards[1].active_powers[0], None);
        choose(&mut locked, |a| matches!(a, Action::Attack { .. }));
        assert_eq!(locked.seats[0].field[0].damage, 0);
    }
    #[test]
    fn heal_only_selects_damaged_units_and_spends_the_source_once() {
        let mut g = zh_fixture();
        g.seats[0].field[1] = Unit::new(zh("cn-18caa62baa695ebe"), 0);
        let is_heal = |a: &Action| {
            matches!(
                a,
                Action::Power {
                    slot: 1,
                    target: 0,
                    ..
                }
            )
        };
        assert!(!g.legal().iter().any(is_heal));
        g.seats[0].field[0].damage = 40;
        choose(&mut g, is_heal);
        assert_eq!(g.seats[0].field[0].damage, 10);
        assert!(!g.legal().iter().any(is_heal));
    }
    #[test]
    fn coin_log_matches_damage_and_survives_an_invalid_choice() {
        let mut g = zh_fixture();
        g.seats[0].field[0] = Unit::new(zh("cn-3479f1e910de1f7b"), 0);
        g.seats[0].field[0].energy.push(zh("基本水能量"));
        choose(&mut g, |a| matches!(a, Action::Attack { .. }));
        let coins = g.observe().coins.to_vec();
        assert_eq!(coins.len(), 3);
        assert_eq!(
            g.seats[1].field[0].damage,
            10 * coins.iter().filter(|&&x| x).count() as u16
        );
        assert!(g.step(usize::MAX).is_err());
        assert_eq!(&coins, g.audit_coins());
        choose(&mut g, |a| *a == Action::End);
        assert!(g.audit_coins().is_empty());
    }
    #[test]
    fn a_new_unparsed_clause_never_becomes_plain_damage() {
        let raw: serde_json::Value = zh_fixture()
            .catalog
            .source("cn-0c021ace735cf0fd")
            .unwrap()
            .clone();
        assert_eq!(Catalog::parse(&raw.to_string()).unwrap().cards.len(), 1);
        let mut edited = raw;
        edited["attacks"][0]["text"] = format!(
            "{}未知额外效果。",
            edited["attacks"][0]["text"].as_str().unwrap()
        )
        .into();
        assert!(Catalog::parse(&edited.to_string())
            .unwrap()
            .cards
            .is_empty());
    }
}
