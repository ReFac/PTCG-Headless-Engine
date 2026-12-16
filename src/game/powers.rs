//! Activated abilities. Targets here depend only on public state and the acting
//! player's hand. A deck inspection always starts with a committed action.
use super::*;

fn shared_limit(power: Power) -> bool {
    matches!(
        power,
        Power::Squawk
            | Power::DrawKo
            | Power::Fan
            | Power::Quick
            | Power::Link(Link::Cycle | Link::Chains | Link::RunErrand)
    )
}

impl Game<'_> {
    pub(super) fn power_actions(&self, out: &mut Vec<Action>) {
        use Power::*;
        let a = self.actor;
        let p = &self.seats[a];
        let q = &self.seats[1 - a];
        let cards = &self.catalog.cards;
        let has_deck = !p.deck.is_empty();
        for (slot, u) in p.field.iter().enumerate() {
            let Some(power) = self.power(a, slot) else {
                continue;
            };
            if self
                .catalog
                .environment()
                .ability_gates
                .get(&cards[u.top()].id)
                .is_some_and(|conditions| !self.requirements_met(a, conditions))
            {
                continue;
            }
            if (u.used && power != Embrace && !matches!(power,Link(l) if l.repeats()))
                || (shared_limit(power) && self.used_powers.contains(&power))
            {
                continue;
            }
            let mut add = |source, target, index, count| {
                out.push(Action::Power {
                    slot,
                    source,
                    target,
                    index,
                    count,
                })
            };
            match power {
                Link(l) if l.activated() => self.link_actions(l, slot, out),
                FirstAid(_) => {
                    for (j, unit) in p.field.iter().enumerate() {
                        if unit.damage > 0 && self.can_heal(a, j) {
                            add(0, j, 0, 0)
                        }
                    }
                }
                Recycle if has_deck => add(0, 0, 0, 0),
                Replace if self.turn <= 2 && slot == 0 && has_deck => add(0, 0, 0, 0),
                Transfer => {
                    for (src, holder) in p.field.iter().enumerate() {
                        for (i, &id) in holder.energy.iter().enumerate() {
                            if matches!(cards[id].kind, Kind::Energy(_))
                                && !holder.energy[..i].contains(&id)
                            {
                                for dst in 0..p.field.len() {
                                    if src != dst {
                                        add(src, dst, i, 0)
                                    }
                                }
                            }
                        }
                    }
                }
                Tandem if has_deck && p.field.len() < self.capacity(a) => add(0, 0, 0, 0),
                Restart if has_deck && p.hand.len() < 3 => add(0, 0, 0, 0),
                Squawk if self.turn <= 2 && (has_deck || !p.hand.is_empty()) => add(0, 0, 0, 0),
                DrawKo if has_deck && p.last_ko != 0 && p.last_ko + 1 == self.turn => {
                    add(0, 0, 0, 0)
                }
                Magnet
                    if p.discard
                        .iter()
                        .any(|&id| matches!(cards[id].kind, Kind::Energy(_))) =>
                {
                    add(0, 0, 0, 0)
                }
                Fan if self.turn <= 2 && has_deck => add(0, 0, 0, 0),
                Blower if slot != 0 && self.can_force_switch(1 - a) => add(0, 0, 0, 0),
                Attract if slot == 0 && has_deck => add(0, 0, 0, 0),
                Motor if has_deck && p.hand.len() <= 6 => {
                    for (i, &id) in p.hand.iter().enumerate() {
                        if matches!(cards[id].kind, Kind::Energy(_) | Kind::Special(_)) {
                            add(0, 0, i, 0)
                        }
                    }
                }
                Recon | Coin | Quick | Metal if has_deck => add(0, 0, 0, 0),
                Embrace => {
                    if let Some(index) = p
                        .discard
                        .iter()
                        .position(|&id| matches!(cards[id].kind, Kind::Energy(Element::Psychic)))
                    {
                        for (target, holder) in p.field.iter().enumerate() {
                            if self.of_type(a, target, Element::Psychic)
                                && holder.damage + 20 < self.hp(a, target)
                            {
                                add(0, target, index, 0);
                            }
                        }
                    }
                }
                MoveDamage
                    if special::missing_for(
                        cards,
                        &u.energy,
                        &[Element::Darkness],
                        self.holder(a, u),
                    ) == 0
                        && !(0..2).any(|i| self.has_link(i, crate::links::Link::NoCounterMove)) =>
                {
                    for (source, holder) in p.field.iter().enumerate() {
                        for count in 1..=usize::from((holder.damage / 10).min(3)) {
                            for target in 0..q.field.len() {
                                if self.ability_counter_target(1 - a, target) {
                                    add(source, target, 0, count);
                                }
                            }
                        }
                    }
                }
                Teal if u.status.no_attach_until != self.turn => {
                    if let Some(index) = p
                        .hand
                        .iter()
                        .position(|&id| matches!(cards[id].kind, Kind::Energy(Element::Grass)))
                    {
                        add(0, slot, index, 0);
                    }
                }
                // A Tool can still be attached while Jamming Tower suppresses its effects.
                Poison
                    if u.tool
                        .is_some_and(|id| matches!(cards[id].kind, Kind::Tool(Tool::Ancient))) =>
                {
                    add(0, 0, 0, 0)
                }
                Bomb => {
                    // Cursed Blast still knocks out its user when the
                    // chosen target is protected against counter placement.
                    for target in 0..q.field.len() {
                        add(0, target, 0, 0);
                    }
                }
                _ => {}
            }
        }
    }

    pub(super) fn activate_power(
        &mut self,
        slot: usize,
        source: usize,
        target: usize,
        index: usize,
        count: usize,
    ) {
        use Power::*;
        let a = self.actor;
        let power = self.power(a, slot).expect("legal power action");
        if shared_limit(power) {
            self.used_powers.push(power);
        }
        let triggers = if power == Teal {
            self.hand_attachment_effects(a, slot)
        } else {
            Default::default()
        };
        let p = &mut self.seats[a];
        if power != Embrace && !matches!(power,Link(l) if l.repeats()) {
            p.field[slot].used = true;
        }
        match power {
            Link(crate::links::Link::SolarTransfer) | Transfer => {
                let id = p.field[source].energy.remove(index);
                p.field[target].energy.push(id);
            }
            Link(l) => return self.use_link(l, slot, target, index),
            FirstAid(n) => p.field[target].heal(n, self.turn),
            Replace => {
                self.defer(Pending::Follow(extra::Follow::Replace));
                return;
            }
            Recycle => {
                p.draw(3);
                let mut u = p.field.remove(slot);
                p.deck.append(&mut u.stack);
                p.deck.append(&mut u.energy);
                p.deck.extend(u.take_tools());
                p.deck.shuffle(&mut self.rng);
                p.promote = slot == 0;
            }
            Motor => {
                p.discard.push(p.hand.remove(index));
                p.draw(6 - p.hand.len())
            }
            Attract => {
                self.defer(Pending::Attract);
                return;
            }
            Tandem | Fan | Quick | Metal => {
                let (filter, limit) = match power {
                    Metal => (Trainer::FindMetal, 2),
                    Tandem => (Trainer::FindLightning, 2),
                    Fan => (Trainer::FindSmall, 3),
                    _ => (Trainer::FindAny, 1),
                };
                self.search_for(filter, limit);
                return;
            }
            Restart => p.draw(3usize.saturating_sub(p.hand.len())),
            Squawk => {
                p.discard.append(&mut p.hand);
                p.draw(6);
            }
            DrawKo => p.draw(3),
            Coin => p.draw(if slot == 0 { 2 } else { 1 }),
            Magnet => {
                // Attachments resolve before Knock Out, including to Magneton itself.
                p.field[slot].damage = 999;
                self.defer(Pending::Magnet(3));
                return;
            }
            Blower => {
                self.discard_unit(a, slot);
                self.actor = 1 - a;
                self.defer(Pending::Blower);
                return;
            }
            Recon => {
                self.defer(Pending::Recon);
                return;
            }
            Embrace => {
                p.field[target].energy.push(p.discard.remove(index));
                p.field[target].damage += 20;
            }
            MoveDamage => {
                let damage = count as u16 * 10;
                p.field[source].damage -= damage;
                self.seats[1 - a].field[target].damage += damage;
            }
            Teal => {
                p.field[slot].energy.push(p.hand.remove(index));
                p.field[slot].hand_attached(triggers, self.turn);
                p.draw(1);
            }
            Poison => {
                // settle_main applies immunity from active Tools on both sides.
                self.seats[a].field[0].status.apply(Condition::Poisoned);
                if self.ability_target(1 - a, 0) {
                    self.seats[1 - a].field[0].status.apply(Condition::Poisoned);
                }
            }
            Bomb => {
                let s = self.catalog.cards[p.field[slot].top()].stats();
                let damage = if s.stage2 { 130 } else { 50 };
                p.field[slot].damage = 999;
                if self.ability_counter_target(1 - a, target) {
                    self.seats[1 - a].field[target].damage += damage;
                }
            }
            _ => unreachable!("passive or triggered ability"),
        }
        self.settle_main();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::tests::{choose, zh as id, zh_catalog as catalog, zh_fire};

    fn board(ours: &[&str]) -> Game<'static> {
        let d = zh_fire();
        let mut game = Game::new(catalog(), [&d, &d], 5, 256).unwrap();
        game.actor = 0;
        game.first = 0;
        game.turn = 3;
        game.phase = Phase::Main;
        for (p, field) in game.seats.iter_mut().zip([ours, &["梦幻ex"][..]]) {
            p.prizes = p.deck.split_off(54);
            p.field = field.iter().map(|key| Unit::new(id(key), 0)).collect();
        }
        game
    }

    fn use_first(g: &mut Game<'_>) {
        choose(g, |a| matches!(a, Action::Power { .. }));
    }

    fn powers(g: &Game<'_>) -> Vec<Action> {
        g.legal()
            .into_iter()
            .filter(|a| matches!(a, Action::Power { .. }))
            .collect()
    }

    #[test]
    fn shared_limit_for_last_turn_knockout() {
        let mut g = board(&["吉雉鸡ex", "吉雉鸡ex"]);
        assert!(powers(&g).is_empty());
        g.seats[0].last_ko = 2;
        assert_eq!(powers(&g).len(), 2);
        use_first(&mut g);
        assert_eq!(g.seats[0].hand.len(), 3);
        assert!(powers(&g).is_empty());
    }

    #[test]
    fn embrace_repeats_only_while_the_receiver_survives() {
        let mut g = board(&["沙奈朵ex"]);
        g.seats[0].field[0].damage = g.hp(0, 0) - 60;
        g.seats[0].discard = vec![id("基本超能量"); 3];
        use_first(&mut g);
        use_first(&mut g);
        assert_eq!(g.seats[0].field[0].energy.len(), 2);
        assert_eq!(g.seats[0].discard.len(), 1);
        assert!(!g.attached);
        assert!(powers(&g).is_empty());
    }

    #[test]
    fn damage_movement_requires_darkness_and_bypasses_mist() {
        let mut g = board(&["愿增猿"]);
        g.seats[0].field[0].damage = 40;
        g.seats[1].field[0].energy.push(id("薄雾能量"));
        assert!(powers(&g).is_empty());
        g.seats[0].field[0].energy.push(id("夜光能量"));
        assert_eq!(powers(&g).len(), 3);
        use_first(&mut g);
        assert_eq!(g.seats[0].field[0].damage, 30);
        assert_eq!(g.seats[1].field[0].damage, 10);
        assert!(powers(&g).is_empty());
    }

    #[test]
    fn poison_checks_attachment_separately_from_tool_effect() {
        let mut g = board(&["猛恶菇"]);
        assert!(powers(&g).is_empty());
        g.seats[0].field[0].tool = Some(id("驱劲能量 古代"));
        let mut blocked = g.clone();
        blocked.stadium = Some((1, id("阻碍之塔")));
        use_first(&mut g);
        assert!(!g.seats[0].field[0].status.poisoned);
        assert!(g.seats[1].field[0].status.poisoned);
        use_first(&mut blocked);
        assert!(blocked.seats.iter().all(|p| p.field[0].status.poisoned));
    }

    #[test]
    fn bomb_is_suppressed_by_damp_and_awards_the_opponent_a_prize() {
        let mut g = board(&["cn-984053263ac7bde3", "cn-42f96bbad8832f18"]);
        g.seats[1]
            .field
            .push(Unit::new(id("cn-f3a17bdfba1dc07b"), 0));
        assert!(powers(&g).is_empty());
        g.seats[1].field.pop();
        use_first(&mut g);
        assert_eq!(g.seats[0].field.len(), 1);
        assert_eq!(g.seats[1].field[0].damage, 130);
        assert_eq!(g.seats[1].prizes.len(), 5);
    }
    #[test]
    fn magnet_attaches_before_knockout_and_cannot_skip_first_energy() {
        let mut g = board(&["cn-984053263ac7bde3", "cn-f419cdf77394930a"]);
        g.seats[0].discard.push(id("夜光能量"));
        assert!(powers(&g).is_empty());
        g.seats[0].discard.push(id("基本火能量"));
        use_first(&mut g);
        assert_eq!(g.seats[1].prizes.len(), 6);
        assert_eq!(g.legal(), vec![Action::Resolve { slot: 1, index: 1 }]);
        g.step(0).unwrap();
        assert_eq!(g.seats[0].field[1].energy, [id("基本火能量")]);
        assert_eq!(g.legal(), vec![Action::Skip]);
        g.step(0).unwrap();
        assert_eq!(g.seats[0].field.len(), 1);
        assert_eq!(g.seats[1].prizes.len(), 5);
        assert!(g.seats[0].discard.contains(&id("基本火能量")));
    }

    #[test]
    fn recon_reveals_two_after_commitment_and_bottoms_the_other() {
        let mut g = board(&["多龙奇"]);
        let fire = id("基本火能量");
        let water = id("基本水能量");
        g.seats[0].deck.extend([fire, water]);
        assert!(g.observe().visible_top.is_empty());
        use_first(&mut g);
        assert_eq!(g.observe().visible_top, [water, fire]);
        assert_eq!(g.legal()[1], Action::Resolve { slot: 0, index: 1 });
        g.step(1).unwrap();
        assert_eq!(g.seats[0].hand, [fire]);
        assert_eq!(g.seats[0].deck[0], water);
        assert!(powers(&g).is_empty());
    }

    #[test]
    fn blower_hands_control_to_opponent_for_switch_only() {
        let mut g = board(&["cn-984053263ac7bde3", "cn-bd7d5bb361715363"]);
        assert!(powers(&g).is_empty());
        g.seats[1].field.push(Unit::new(id("猛恶菇"), 0));
        use_first(&mut g);
        assert_eq!(g.actor, 1);
        assert_eq!(g.legal(), vec![Action::Resolve { slot: 1, index: 0 }]);
        g.step(0).unwrap();
        assert_eq!((g.actor, g.phase, g.turn), (0, Phase::Main, 3));
        assert_eq!(g.seats[1].field[0].top(), id("猛恶菇"));
        assert_eq!(g.seats[0].discard, [id("cn-bd7d5bb361715363")]);
        assert_eq!(g.seats[1].prizes.len(), 6);
    }

    #[test]
    fn teal_can_attach_even_without_a_card_left_to_draw() {
        let mut g = board(&["厄诡椪 碧草面具ex"]);
        g.seats[0].deck.clear();
        g.seats[0].hand = vec![id("基本草能量"); 2];
        use_first(&mut g);
        assert!(!g.attached);
        assert!(g.outcome().is_none());
        assert_eq!(g.seats[0].field[0].energy, [id("基本草能量")]);
        assert!(powers(&g).is_empty());
    }
}
