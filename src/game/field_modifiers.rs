//! Always evaluate continuous modifiers against the holder in the current slot.
//! An attached tool may be present but inactive, e.g. under Jamming Tower.
use super::*;

impl Game<'_> {
    fn field_card(&self, owner: usize, slot: usize) -> &Card {
        &self.catalog.cards[self.seats[owner].field[slot].top()]
    }
    fn behind(&self, a: usize) -> bool {
        self.seats[a].prizes.len() > self.seats[1 - a].prizes.len()
    }
    pub(super) fn field_hp(&self, a: usize, i: usize) -> u16 {
        let c = self.field_card(a, i);
        let venue = if self.venue_for(a) == Some(Stadium::Ange) && c.name == "Mega Floette ex" {
            150
        } else if self.venue_for(a) == Some(Stadium::Lively) && c.basic() {
            30
        } else {
            0
        };
        venue
            + self
                .active_tools(a, i)
                .map(|tool| match Some(tool) {
                    Some(Tool::Cape) => 100,
                    Some(Tool::LuxCape) if !c.stats().has_rule_box => 100,
                    Some(Tool::CynthiaWeight) if c.affiliation("竹兰的", "Cynthia") => 70,
                    _ => 0,
                })
                .sum::<u16>()
    }
    pub(super) fn field_retreat(&self, a: usize) -> usize {
        let u = &self.seats[a].field[0];
        let c = self.field_card(a, 0);
        let tool = |t| self.has_tool(a, 0, t);
        let venue = self.venue_for(a);
        if (tool(Tool::BigBalloon) && c.stats().stage2)
            || (tool(Tool::Board) && self.hp(a, 0).saturating_sub(u.damage) <= 30)
            || (tool(Tool::Future) && c.stats().future)
            || (venue == Some(Stadium::Castle) && c.affiliation("N的", "N"))
        {
            return 0;
        }
        let gems = (0..2)
            .filter(|&owner| !self.seats[owner].promote && !self.seats[owner].field.is_empty())
            .map(|owner| self.tool_count(owner, 0, Tool::GravityGem))
            .sum::<usize>();
        let taxed = venue == Some(Stadium::Wasteland)
            && c.basic()
            && c.stats().element != Element::Fighting;
        let discount = match venue {
            Some(Stadium::Beach) if c.basic() => 1,
            Some(Stadium::Paradise) if matches!(c.name.as_str(), "可达鸭" | "Psyduck") => 1,
            _ => 0,
        };
        let web = if self.ability_target(a, 0) {
            self.link_count(1 - a, Link::StickyWeb)
                + self.link_count(1 - a, Link::BindingFlame)
                + usize::from(!c.basic()) * self.link_count(1 - a, Link::BigWeb)
        } else {
            0
        };
        let tax = self.seats[a].field[0]
            .status
            .surcharge
            .filter(|&(_, _, until)| until >= self.turn)
            .map_or(0, |(_, n, _)| n);
        (c.stats().retreat + gems + web + usize::from(taxed) + tax)
            .saturating_sub(discount + self.tool_count(a, 0, Tool::Board))
    }
    pub(super) fn adjust_cost(&self, a: usize, cost: &mut Vec<Element>) -> usize {
        let c = self.field_card(a, 0);
        if let Some((n, _, until)) = self.seats[a].field[0].status.surcharge {
            if until >= self.turn {
                cost.extend(std::iter::repeat_n(Element::Colorless, n));
            }
        }
        if c.basic() && self.venue_for(a) == Some(Stadium::League) {
            cost.push(Element::Colorless)
        }
        self.active_tools(a, 0)
            .filter(|&tool| match Some(tool) {
                Some(Tool::HopBand) => c.affiliation("赫普的", "Hop"),
                Some(Tool::CounterGain) => self.behind(a),
                _ => false,
            })
            .count()
    }
    pub(super) fn field_attack(&self, a: usize) -> u16 {
        let c = self.field_card(a, self.attacker_slot());
        let hop = c.affiliation("赫普的", "Hop");
        let ex = self.field_card(1 - a, 0).stats().prizes > 1;
        let venue = match self.venue_for(a) {
            Some(Stadium::Postwick) if hop => 30,
            Some(Stadium::Practice) if !c.basic() && !c.stats().stage2 => 10,
            _ => 0,
        };
        venue
            + self
                .active_tools(a, self.attacker_slot())
                .map(|tool| match Some(tool) {
                    Some(Tool::HopBand) if hop => 30,
                    Some(Tool::Choice) if self.field_card(1 - a, 0).name.ends_with('V') => 30,
                    Some(Tool::Vitality) => 10,
                    Some(Tool::DefianceBand) if self.behind(a) => 30,
                    Some(Tool::Future) if c.stats().future => 20,
                    Some(Tool::Brave) if ex && !c.stats().has_rule_box => 30,
                    Some(Tool::LightBall)
                        if ex && matches!(c.name.as_str(), "Pikachu ex" | "皮卡丘ex") =>
                    {
                        50
                    }
                    _ => 0,
                })
                .sum::<u16>()
    }
    pub(super) fn neutralized(&self, owner: usize, slot: usize) -> bool {
        self.venue_for(owner) == Some(Stadium::Neutral)
            && !self.field_card(owner, slot).stats().has_rule_box
            && self
                .field_card(1 - owner, self.attacker_slot())
                .stats()
                .prizes
                > 1
    }
    pub(super) fn field_defense(&self, a: usize, i: usize) -> u16 {
        let c = self.field_card(a, i);
        let attacker = self.field_card(1 - a, self.attacker_slot()).stats();
        let s = c.stats();
        let venue = match self.venue_for(a) {
            Some(Stadium::Granite) if c.affiliation("大吾的", "Steven") => 30,
            Some(Stadium::Metal) if self.of_type(a, i, Element::Metal) => 30,
            _ => 0,
        };
        10 * u16::from(!self.seats[a].promote && self.power(a, 0) == Some(Power::ArmorFossil))
            + venue
            + self
                .active_tools(a, i)
                .map(|tool| match Some(tool) {
                    Some(Tool::RockPlate) if self.of_type(a, i, Element::Fighting) => 30,
                    Some(Tool::DefianceVest) if self.behind(a) => 40,
                    Some(Tool::Sacred) if self.power(1 - a, self.attacker_slot()).is_some() => 30,
                    Some(Tool::ThickScale)
                        if s.element == Element::Dragon
                            && matches!(
                                attacker.element,
                                Element::Grass
                                    | Element::Fire
                                    | Element::Water
                                    | Element::Lightning
                            ) =>
                    {
                        50
                    }
                    Some(Tool::CustomVest) if s.prizes != 3 && attacker.prizes == 3 => 60,
                    _ => 0,
                })
                .sum::<u16>()
    }
    pub(super) fn tool_counters(&mut self, owner: usize) -> u16 {
        let tools = self.active_tools(owner, 0).collect::<Vec<_>>();
        tools
            .into_iter()
            .enumerate()
            .rev()
            .map(|(index, tool)| match Some(tool) {
                Some(Tool::Adversity) if self.adverse_match(owner) => {
                    self.seats[owner].draw(3);
                    0
                }
                Some(Tool::Tremendous)
                    if self.field_card(owner, 0).stats().prizes != 3
                        && self
                            .field_card(1 - owner, self.attacker_slot())
                            .stats()
                            .prizes
                            == 3
                        && self.seats[owner].field[0].history.hit_damage >= 240 =>
                {
                    let p = &mut self.seats[owner];
                    p.discard.push(p.field[0].remove_tool(index));
                    12
                }
                Some(Tool::Bomb) => {
                    let p = &mut self.seats[owner];
                    p.discard.push(p.field[0].remove_tool(index));
                    12
                }
                Some(Tool::Hypnotizer)
                    if self.bench_attacker.is_none()
                        && self
                            .field_card(owner, 0)
                            .affiliation("火箭队的", "Team Rocket") =>
                {
                    self.seats[1 - owner].field[0]
                        .status
                        .apply(Condition::Asleep);
                    0
                }
                Some(Tool::Helmet) => 2,
                Some(Tool::DarkHelmet)
                    if self.field_card(owner, 0).stats().element == Element::Darkness =>
                {
                    4
                }
                Some(Tool::LuckyHelmet) => {
                    self.seats[owner].draw(2);
                    0
                }
                _ => 0,
            })
            .sum()
    }
    pub(super) fn rocket_supporter_played(&self) -> bool {
        self.seats[self.actor].played.iter().any(|&i| {
            let c = &self.catalog.cards[i];
            matches!(c.kind,Kind::Trainer(t) if t.supporter())
                && (c.name.contains("火箭队") || c.name.contains("Team Rocket"))
        })
    }
    pub(super) fn venue_heal(&mut self, end: bool) {
        let a = self.actor;
        for i in 0..self.seats[a].field.len() {
            if self.venue_for(a).is_some() && self.can_heal(a, i) {
                let u = &mut self.seats[a].field[i];
                u.heal(10, self.turn);
            }
        }
        if end {
            self.finish_turn()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::tests::{choose, fixture, id, zh, zh_fixture};
    fn pokemon(s: &str) -> Unit {
        Unit::new(id(s), 0)
    }

    #[test]
    fn tower_and_replacement_recompute_costs_hp_and_knockouts() {
        let mut g = zh_fixture();
        g.stadium = Some((1, zh("振奋竞技场")));
        g.seats[0].field[0].tool = Some(zh("英雄斗篷"));
        assert_eq!(g.hp(0, 0), 260);
        g.seats[0].field[0].damage = 160;
        g.seats[0].hand = vec![zh("阻碍之塔")];
        choose(&mut g, |a| matches!(a, Action::Stadium { hand: 0 }));
        assert_eq!(g.seats[1].prizes.len(), 5);
        assert!(g.seats[0].discard.contains(&zh("英雄斗篷")));
        assert!(g.seats[1].discard.contains(&zh("振奋竞技场")));
        let mut g = zh_fixture();
        g.seats[0].field[0].tool = Some(zh("紧急滑板"));
        g.seats[1].field[0].tool = Some(zh("重力之玉"));
        g.stadium = Some((1, zh("灾祸荒野")));
        assert_eq!(g.retreat(0), 3);
        g.seats[0].field[0].damage = 100;
        assert_eq!(g.retreat(0), 0);
        g.stadium = Some((0, zh("阻碍之塔")));
        assert_eq!(g.retreat(0), 2);
    }

    #[test]
    fn active_cost_and_damage_react_to_prizes_team_and_tower() {
        let mut g = fixture();
        g.seats[0].field[0] = pokemon("sv9-111");
        g.stadium = Some((0, id("sv9-154")));
        g.seats[0].field[0].tool = Some(id("sv9-148"));
        assert_eq!(g.bonus_damage(0), 60);
        assert_eq!(g.quotes()[0].missing, 0);
        g.stadium = Some((1, id("sv6-153"))); // Jamming Tower
        assert_eq!(g.bonus_damage(0), 0);
        assert_eq!(g.quotes()[0].missing, 1);
        g.stadium = None;
        g.seats[0].field[0].tool = Some(id("sv8-169"));
        assert_eq!(g.quotes()[0].missing, 1);
        g.seats[1].prizes.pop();
        assert_eq!(g.quotes()[0].missing, 0);
        g.seats[0].field[0] = pokemon("sv9-26");
        g.stadium = Some((0, id("sv9-152")));
        assert_eq!(g.retreat(0), 0);
    }

    #[test]
    fn rocket_supporter_enables_factory_after_resolution_only_once() {
        for (ally, expected) in [(false, 5), (true, 8)] {
            let mut g = fixture();
            g.stadium = Some((0, id("sv10-173")));
            g.seats[0].field[0] = pokemon("sv10-19");
            if !ally {
                g.seats[0].field.push(pokemon("sv9-30"))
            }
            g.seats[0].hand = vec![id("sv10-171")];
            assert!(!g.can_use_stadium());
            choose(&mut g, |a| matches!(a, Action::Play { hand: 0, .. }));
            assert_eq!(g.seats[0].hand.len(), expected);
            choose(&mut g, |a| matches!(a, Action::UseStadium));
            assert_eq!(g.seats[0].hand.len(), expected + 2);
            assert!(!g.can_use_stadium());
        }
        let mut g = fixture();
        g.stadium = Some((0, id("sv10-173")));
        g.seats[0].hand = vec![id("sv10-176")];
        g.seats[0].deck = vec![id("sv9-30"), id("sv5-152"), id("sve-2")];
        choose(&mut g, |a| matches!(a, Action::Play { hand: 0, .. }));
        assert_eq!(g.phase, Phase::Search);
        choose(&mut g, |a| !matches!(a, Action::Skip));
        assert_eq!(g.seats[0].hand, [id("sv5-152")]);
        assert!(g.can_use_stadium());
    }

    #[test]
    fn venue_and_armor_protect_the_bench_but_not_damage_counters() {
        let mut g = fixture();
        g.seats[0].field[0] = pokemon("sv9-111");
        g.stadium = Some((1, id("sv6pt5-60")));
        g.seats[1].field.push(pokemon("sv10-86"));
        assert!(!g.blocks_damage(0)); // the initial defender has a rule box
        g.seats[1].field[0] = pokemon("sv10-7");
        assert!(g.blocks_damage(0));
        g.hit_bench(1, 1, 80);
        assert_eq!(g.seats[1].field[1].damage, 0);
        g.stadium = Some((0, id("sv10-166")));
        g.hit_bench(1, 1, 80);
        // Stone Palace and Granite Cave each reduce damage by 30.
        assert_eq!(g.seats[1].field[1].damage, 20);
        g.seats[1].field[1].damage += 20;
        assert_eq!(g.seats[1].field[1].damage, 40);
        g.stadium = None;
        g.hit_bench(1, 1, 80);
        assert_eq!(g.seats[1].field[1].damage, 90);
    }

    #[test]
    fn checkup_heal_poison_immunity_and_on_hit_are_separate() {
        let mut g = zh_fixture();
        g.seats[0].field[0].damage = 30;
        g.seats[0].field[0].status.poisoned = true;
        g.seats[0].field[0].tool = Some(zh("吃剩的东西"));
        g.stadium = Some((0, zh("危险密林")));
        choose(&mut g, |a| matches!(a, Action::End));
        assert_eq!(g.seats[0].field[0].damage, 40);
        g.stadium = Some((0, zh("祭典会场")));
        g.cleanse();
        assert!(g.seats[0].field[0].status.poisoned);
        g.seats[0].field[0].energy.push(zh("基本火能量"));
        g.cleanse();
        assert!(!g.seats[0].field[0].status.poisoned);
        let mut g = zh_fixture();
        g.seats[0].field[0].energy.push(zh("基本火能量"));
        g.seats[1].field[0].tool = Some(zh("凸凸头盔"));
        choose(&mut g, |a| matches!(a, Action::Attack { attack: 0, .. }));
        assert_eq!(g.seats[0].field[0].damage, 20);
        assert_eq!(g.seats[1].field[0].damage, 30);
    }

    #[test]
    fn community_center_requires_supporter_fanfare_ends_turn_and_heals_only_own_side() {
        let mut g = fixture();
        g.seats[0].field[0].damage = 30;
        g.seats[1].field[0].damage = 30;
        g.stadium = Some((0, id("sv6-146")));
        assert!(!g.can_use_stadium());
        g.supported = true;
        choose(&mut g, |a| matches!(a, Action::UseStadium));
        assert_eq!(g.seats[0].field[0].damage, 20);
        assert_eq!(g.actor, 0);
        g.stadium = Some((0, id("mep-28")));
        g.stadium_used = false;
        choose(&mut g, |a| matches!(a, Action::UseStadium));
        assert_eq!(g.seats[0].field[0].damage, 10);
        assert_eq!(g.seats[1].field[0].damage, 30);
        assert_eq!(g.actor, 1);
    }
}
