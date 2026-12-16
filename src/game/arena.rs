//! Stadium actions and Tool attacks with explicit choices. A search exposes
//! distinct IDs only once committed, never the unrevealed deck order.
use super::*;
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub enum Decision {
    Fire,
    Lightning,
    Garden,
    Surf,
    Prism(u8),
    Lumiose,
    Quarry(u8),
    Delta(usize),
    Retry,
    TargetRetry {
        slot: usize,
        flips: usize,
        damage: u16,
    },
}

#[derive(Clone)]
pub(super) struct Retry {
    attack: usize,
    copy: bool,
    discard: Vec<usize>,
    flips: usize,
}
impl Game<'_> {
    // A step cannot pause in the middle of a heal or evolution. Capture these
    // continuous effects before the step splits the two mutable seat borrows.
    pub(super) fn refresh_venue(&mut self) {
        for a in 0..2 {
            let v = self.venue_for(a);
            for u in &mut self.seats[a].field {
                u.entering = false;
                u.double_heal = v == Some(Stadium::Trench);
                u.status.valley = v == Some(Stadium::Valley);
            }
        }
    }
    // Only a new physical stack counts. Switching, evolving and a subsequent
    // stadium replacement must never trigger Ruins again on the same stack.
    pub(super) fn check_entries(&mut self) {
        let a = self.current();
        for i in 0..self.seats[a].field.len() {
            if !std::mem::take(&mut self.seats[a].field[i].entering) {
                continue;
            }
            if self.turn != 0
                && self.seats[a].field[i].entered == self.turn
                && (i != 0 || self.seats[a].promote)
                && self.venue_for(a) == Some(Stadium::Ruins)
                && self.catalog.cards[self.seats[a].field[i].top()].field_basic()
                && !self.of_type(a, i, Element::Darkness)
            {
                self.seats[a].field[i].damage += 20
            }
        }
    }
    fn psychic_count(&self) -> usize {
        (0..self.seats[self.actor].field.len())
            .filter(|&i| self.of_type(self.actor, i, Element::Psychic))
            .count()
    }
    pub(super) fn arena_available(&self, v: Stadium) -> bool {
        let a = self.actor;
        let p = &self.seats[a];
        if self.venue_for(a) != Some(v) {
            return false;
        }
        match v {
            Stadium::Garden => {
                !p.deck.is_empty()
                    && self.psychic_count() >= p.hand.len()
                    && p.hand.iter().any(|&id| {
                        matches!(
                            self.catalog.cards[id].kind,
                            Kind::Energy(_) | Kind::Special(_)
                        )
                    })
            }
            Stadium::Surfing => {
                self.of_type(a, 0, Element::Water)
                    && (1..p.field.len()).any(|i| self.of_type(a, i, Element::Water))
            }
            Stadium::Prism => p.hand.len() >= 2 && !p.deck.is_empty(),
            Stadium::Lumiose | Stadium::Quarry => {
                !p.deck.is_empty() && p.field.len() < self.capacity(a)
            }
            _ => false,
        }
    }
    pub(super) fn open_arena(&mut self, v: Stadium) {
        use Decision::*;
        self.defer(Pending::Arena(match v {
            Stadium::Garden => Garden,
            Stadium::Surfing => Surf,
            Stadium::Prism => Prism(2),
            Stadium::Lumiose => Lumiose,
            Stadium::Quarry => Quarry(2),
            _ => unreachable!(),
        }))
    }
    pub(super) fn delta_gift(&mut self, start: usize) {
        let a = self.actor;
        let p = &self.seats[a];
        if let Some(i) = (start..p.field.len()).find(|&i| self.has_tool(a, i, Tool::RayCap)) {
            return self.defer(Pending::Arena(Decision::Delta(i)));
        }
        self.seats[a].deck.shuffle(&mut self.rng);
        self.finish_turn()
    }
    pub(super) fn arena_options(&self, d: Decision) -> Vec<Action> {
        use Decision::*;
        let a = self.actor;
        let p = &self.seats[a];
        let cards = &self.catalog.cards;
        let mut out = vec![];
        match d {
            Surf => {
                for slot in 1..p.field.len() {
                    if self.of_type(a, slot, Element::Water) {
                        out.push(Action::Resolve { slot, index: 0 })
                    }
                }
            }
            Prism(_) | Garden => {
                for (index, &id) in p.hand.iter().enumerate() {
                    if d != Garden || matches!(cards[id].kind, Kind::Energy(_) | Kind::Special(_)) {
                        out.push(Action::Resolve { slot: 0, index })
                    }
                }
            }
            Retry | TargetRetry { .. } => {
                out.extend([Action::Skip, Action::Resolve { slot: 0, index: 0 }])
            }
            _ => {
                let ids: std::collections::BTreeSet<_> = p.deck.iter().copied().collect();
                for index in ids {
                    let c = &cards[index];
                    let ok = match d {
                        Fire => matches!(c.kind, Kind::Energy(Element::Fire)),
                        Lightning => matches!(c.kind, Kind::Energy(Element::Lightning)),
                        Delta(_) => matches!(c.kind, Kind::Energy(_)),
                        Lumiose => c.basic() && self.can_enter_normally(c),
                        Quarry(_) => c.relic().is_some() && c.name.contains("Antique"),
                        _ => unreachable!(),
                    };
                    if ok {
                        out.push(Action::Resolve {
                            slot: if let Delta(i) = d { i } else { 0 },
                            index,
                        })
                    }
                }
                out.push(Action::Skip);
            }
        }
        out
    }
    pub(super) fn resolve_arena(&mut self, d: Decision, choice: Option<(usize, usize)>) {
        use Decision::*;
        let a = self.actor;
        let cap = self.capacity(a);
        let p = &mut self.seats[a];
        match d {
            TargetRetry {
                slot,
                flips,
                damage,
            } => {
                let amount = if choice.is_some() {
                    50 * (0..flips)
                        .filter(|_| flip_coin(&mut self.rng, &mut self.coins, false))
                        .count() as u16
                } else {
                    damage
                };
                self.strike_damage(slot, amount, false);
                return self.finish_turn();
            }
            Retry => {
                let r = self.retry.take().unwrap();
                if choice.is_some() {
                    for _ in 0..r.flips {
                        self.rng.gen::<bool>();
                    }
                }
                self.use_move(r.attack, &r.discard, r.copy);
                if choice.is_none() {
                    // Keep only defense flips that were not shown with the attack.
                    self.coins.events = self
                        .coins
                        .defensive
                        .iter()
                        .map(|&i| self.coins.events[i])
                        .collect();
                    self.coins.defensive.clear()
                }
                if self.pending.is_none() && !self.attack_search {
                    self.finish_turn()
                }
                return;
            }
            Surf => p.switch(choice.unwrap().0),
            Garden | Prism(_) => {
                p.discard.push(p.hand.remove(choice.unwrap().1));
                if d == Prism(2) {
                    return self.defer(Pending::Arena(Prism(1)));
                }
                let n = if d == Garden {
                    self.psychic_count()
                        .saturating_sub(self.seats[a].hand.len())
                } else {
                    1
                };
                self.seats[a].draw(n);
            }
            _ => {
                if let Some((_, id)) = choice {
                    let pos = p.deck.iter().position(|&x| x == id).unwrap();
                    p.deck.remove(pos);
                    match d {
                        Fire | Lightning => {
                            p.public_picks.push(id);
                            p.hand.push(id)
                        }
                        Delta(i) => p.field[i].energy.push(id),
                        Lumiose | Quarry(_) => p.field.push(Unit::new(id, self.turn)),
                        _ => unreachable!(),
                    }
                }
                match d {
                    Fire => return self.defer(Pending::Arena(Lightning)),
                    Quarry(2) if choice.is_some() && p.field.len() < cap && !p.deck.is_empty() => {
                        return self.defer(Pending::Arena(Quarry(1)))
                    }
                    Delta(i) => return self.delta_gift(i + 1),
                    _ => {}
                }
                p.deck.shuffle(&mut self.rng);
                if d == Lumiose {
                    return self.finish_turn();
                }
            }
        }
        self.settle_main()
    }
    pub(super) fn adverse_match(&self, owner: usize) -> bool {
        let u = &self.seats[owner].field[0];
        let c = &self.catalog.cards[u.top()];
        let weakness =
            if c.stats().element == Element::Dragon && self.has_power(1 - owner, Power::Fairy) {
                Some(Element::Psychic)
            } else {
                c.stats().weakness
            };
        !self.has_link(owner, Link::Garden)
            && !(self.has_tool(owner, 0, Tool::Goggles) && c.field_basic())
            && u.status
                .attack_weakness(weakness, self.turn)
                .is_some_and(|e| self.of_type(1 - owner, self.attacker_slot(), e))
    }
    pub(in crate::game) fn badge_ready(&self) -> bool {
        let a = self.actor;
        self.has_tool(a, 0, Tool::Backtrack)
            && self.of_type(a, 0, Element::Colorless)
            && self.seats[a].badge_turn != self.turn
    }
    // Run the attack on a private clone, exposing only its own flips. Keep
    // replays the same RNG stream. Reroll consumes the discarded draws first.
    // Neither branch pays the cost twice or repeats confusion.
    pub(super) fn offer_retry(&mut self, attack: usize, discard: &[usize], copy: bool) -> bool {
        let a = self.actor;
        if !self.badge_ready() {
            return false;
        }
        let mut trial = self.clone();
        trial.coins.events.clear();
        trial.coins.defensive.clear();
        trial.use_move(attack, discard, copy);
        let flips = trial
            .coins
            .events
            .iter()
            .enumerate()
            .filter_map(|(i, &x)| (!trial.coins.defensive.contains(&i)).then_some(x))
            .collect::<Vec<_>>();
        if flips.is_empty() {
            return false;
        }
        self.retry = Some(Retry {
            attack,
            discard: discard.to_vec(),
            copy,
            flips: flips.len(),
        });
        self.seats[a].badge_turn = self.turn;
        self.coins.events.extend(flips);
        self.defer(Pending::Arena(Decision::Retry));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::tests::{choose, fixture, id};
    fn mon(k: &str) -> Unit {
        Unit::new(id(k), 0)
    }
    fn act(g: &mut Game<'_>, want: Action) {
        choose(g, |a| a == &want)
    }
    fn pick(g: &mut Game<'_>, slot: usize, index: usize) {
        act(g, Action::Resolve { slot, index })
    }
    fn play(g: &mut Game<'_>, card: &str) {
        g.seats[0].hand = vec![id(card)];
        choose(g, |a| matches!(a, Action::Play { .. }))
    }
    fn attack(g: &mut Game<'_>, index: usize) {
        choose(
            g,
            |a| matches!(a,Action::Attack{attack,..} if *attack==index),
        )
    }
    #[test]
    fn legendary_stadium_requires_matching_halves_and_consumes_one_play() {
        for (left, right, venue) in [
            ("me6-94", "me6-95", Stadium::Pyroduct),
            ("me6-96", "me6-97", Stadium::Summit),
            ("me6-98", "me6-99", Stadium::Trench),
        ] {
            let (left, right) = (id(left), id(right));
            let mut g = fixture();
            for hand in [
                vec![left],
                vec![right],
                vec![left, left],
                vec![right, right],
                vec![id("me6-94"), id("me6-97")],
            ] {
                g.seats[0].hand = hand;
                assert!(!g
                    .legal()
                    .iter()
                    .any(|a| matches!(a, Action::Stadium { .. } | Action::PairStadium { .. })));
            }
            let single = id("sv6-153");
            g.seats[0].hand = vec![right, single, left, left, right];
            let pair = Action::PairStadium { left: 2, right: 0 };
            assert_eq!(
                g.legal()
                    .iter()
                    .filter(|a| matches!(a, Action::PairStadium { .. }))
                    .count(),
                1
            );
            act(&mut g, pair);
            let view = g.observe();
            assert_eq!(view.hand, [single, left, right]);
            assert_eq!(view.played_this_turn, [left, right]);
            assert_eq!(view.stadium, Some((0, left)));
            assert_eq!(view.stadium_partner, Some(right));
            assert_eq!(g.venue(), Some(venue));
            assert!(view.stadium_played);
            assert!(!view
                .actions
                .iter()
                .any(|a| matches!(a, Action::Stadium { .. } | Action::PairStadium { .. })));
            act(&mut g, Action::End);
            g.seats[1].hand = vec![left, right, single];
            assert!(!g
                .legal()
                .iter()
                .any(|a| matches!(a, Action::PairStadium { .. })));
            act(&mut g, Action::Stadium { hand: 2 });
            assert_eq!(g.stadium, Some((1, single)));
            assert!(g.stadium_partner.is_none());
            assert_eq!(g.seats[0].discard, [left, right]);
            assert!(g.seats[1].discard.is_empty());
        }
    }
    #[test]
    fn legendary_stadium_halves_are_separate_search_targets() {
        let mut g = fixture();
        let (left, right) = (id("me6-94"), id("me6-95"));
        g.seats[0].deck = vec![left, right, right];
        g.search_for(Trainer::FindStadium, 1);
        assert!(g.legal().contains(&Action::Pick { card: left }));
        act(&mut g, Action::Pick { card: right });
        assert_eq!(g.seats[0].hand, [right]);
        assert!(!g
            .legal()
            .iter()
            .any(|a| matches!(a, Action::PairStadium { .. })));
        g.search_for(Trainer::FindStadium, 1);
        act(&mut g, Action::Pick { card: left });
        act(&mut g, Action::PairStadium { left: 1, right: 0 });
        assert_eq!(g.venue(), Some(Stadium::Pyroduct));
        assert_eq!(g.seats[0].deck, [right]);
    }
    #[test]
    fn legendary_stadium_on_failed_trainer_toss_discards_both_and_keeps_previous_pair() {
        let mut g = fixture();
        let (left, right) = (id("me6-96"), id("me6-97"));
        g.stadium = Some((1, id("me6-94")));
        g.stadium_partner = Some(id("me6-95"));
        g.seats[0].hand = vec![left, id("sve-1"), right];
        let mut success = g.clone();
        g.seats[0].locks.trainer_toss = g.turn;
        g.seats[0].locks.tails = g.turn;
        let action = Action::PairStadium { left: 0, right: 2 };
        act(&mut g, action.clone());
        assert_eq!(g.audit_coins(), [false]);
        assert_eq!(g.seats[0].hand, [id("sve-1")]);
        assert_eq!(g.seats[0].discard, [left, right]);
        assert!(g.seats[0].played.is_empty());
        assert!(!g.stadium_played);
        assert_eq!(g.venue(), Some(Stadium::Pyroduct));
        act(&mut success, action);
        assert_eq!(success.venue(), Some(Stadium::Summit));
        assert_eq!(success.seats[1].discard, [id("me6-94"), id("me6-95")]);
        success.remove_stadium();
        assert_eq!(success.seats[0].discard, [left, right]);
        assert!(!success.legendary_stadium());
        assert_eq!(success.venue(), None);
    }
    #[test]
    fn paired_stadium_replacing_area_zero_survives_both_players_bench_choices() {
        let mut g = fixture();
        g.stadium = Some((1, id("sv7-131")));
        for seat in &mut g.seats {
            seat.field.resize(9, mon("sv7-128"));
        }
        assert_eq!(g.capacity(0), 9);
        g.seats[0].hand = vec![id("me6-99"), id("me6-98")];
        act(&mut g, Action::PairStadium { left: 1, right: 0 });
        for owner in [1, 0] {
            for _ in 0..3 {
                assert_eq!(g.actor, owner);
                assert_eq!(g.pending, Some(Pending::Trim(owner)));
                assert_eq!(g.venue(), Some(Stadium::Trench));
                assert_eq!(g.observe().stadium_partner, Some(id("me6-99")));
                pick(&mut g, 1, 0);
            }
            assert_eq!(g.seats[owner].field.len(), 6);
            assert_eq!(g.seats[owner].prizes.len(), 6);
        }
        assert_eq!((g.actor, g.phase), (0, Phase::Main));
        assert_eq!(g.seats[1].discard[0], id("sv7-131"));
        g.remove_stadium();
        assert!(g.seats[0].discard.ends_with(&[id("me6-98"), id("me6-99")]));
    }
    #[test]
    fn summit_reduces_only_the_colorless_bench_knockout_in_a_mixed_attack() {
        let mut g = fixture();
        g.seats[0].hand = vec![id("me6-96"), id("me6-97")];
        act(&mut g, Action::PairStadium { left: 0, right: 1 });
        g.seats[1].field.extend([mon("sv5-128"), mon("sv5-44")]);
        g.hit_bench(1, 1, 200);
        g.hit_bench(1, 2, 200);
        g.finish_turn();
        assert_eq!(g.seats[1].field.len(), 1);
        assert_eq!(g.seats[0].prizes.len(), 5);
    }
    #[test]
    fn lantern_is_an_item_and_search_is_committed_before_any_deck_information() {
        let mut g = fixture();
        g.seats[0].deck = vec![id("sve-4"), id("sve-2"), id("sve-2"), id("sv5-161")];
        assert!(g.observe().searchable.is_empty());
        play(&mut g, "me6-90");
        assert_eq!(g.observe().searchable.len(), 4);
        assert_eq!(g.legal().len(), 2);
        pick(&mut g, 0, id("sve-2"));
        pick(&mut g, 0, id("sve-4"));
        assert_eq!(g.seats[0].hand, [id("sve-2"), id("sve-4")]);
        assert_eq!(g.seats[0].hand, g.seats[0].public_picks);
        assert!(g.seats[0].discard.contains(&id("me6-90")));
        assert!(g.observe().searchable.is_empty());
        let mut g = fixture();
        g.seats[0].deck = vec![id("sve-4")];
        play(&mut g, "me6-90");
        act(&mut g, Action::Skip);
        pick(&mut g, 0, id("sve-4"));
        assert_eq!(g.seats[0].hand, [id("sve-4")]);
    }
    #[test]
    fn prism_cost_is_two_separate_cards_and_ange_can_replace_it_same_turn() {
        let mut g = fixture();
        g.seats[0].field[0] = mon("me4-35");
        g.seats[1].field[0] = mon("me4-35");
        g.seats[0].hand = vec![id("me4-75"), id("me4-80"), id("sve-2"), id("sve-2")];
        assert!(!g.legal().contains(&Action::Stadium { hand: 0 }));
        act(&mut g, Action::Stadium { hand: 1 });
        act(&mut g, Action::UseStadium);
        pick(&mut g, 0, 1);
        pick(&mut g, 0, 1);
        assert_eq!(g.seats[0].hand.len(), 2);
        assert_eq!(g.seats[0].discard.len(), 2);
        assert!(!g.can_use_stadium());
        act(&mut g, Action::Stadium { hand: 0 });
        assert_eq!(g.seats[0].discard.last(), Some(&id("me4-80")));
        assert_eq!((g.hp(0, 0), g.hp(1, 0)), (400, 400));
        g.remove_stadium();
        assert_eq!(g.hp(0, 0), 250);
    }
    #[test]
    fn surf_garden_and_lumiose_apply_distinct_limits() {
        let mut g = fixture();
        g.stadium = Some((1, id("me1-129")));
        g.seats[0].field.extend([mon("me4-35"), mon("sv5-44")]);
        act(&mut g, Action::UseStadium);
        assert_eq!(g.legal(), [Action::Resolve { slot: 2, index: 0 }]);
        pick(&mut g, 2, 0);
        assert!(!g.retreated && !g.can_use_stadium());
        g.seats[0].hand = vec![id("me1-122"), id("sv5-161")];
        act(&mut g, Action::Stadium { hand: 0 });
        act(&mut g, Action::UseStadium);
        pick(&mut g, 0, 0);
        assert_eq!(g.seats[0].hand.len(), 1);
        assert_eq!(g.seats[0].discard.last(), Some(&id("sv5-161")));
        let mut g = fixture();
        g.stadium = Some((1, id("me3-77")));
        g.seats[0].deck = vec![id("sv5-3"), id("me3-68")];
        act(&mut g, Action::UseStadium);
        assert_eq!(g.legal().len(), 2);
        let mut fail = g.clone();
        act(&mut fail, Action::Skip);
        assert_eq!(fail.turn, 4);
        pick(&mut g, 0, id("sv5-3"));
        assert_eq!((g.turn, g.actor, g.seats[0].field.len()), (4, 1, 2));
    }
    #[test]
    fn quarry_benches_two_items_with_distinct_passive_effects() {
        let mut g = fixture();
        g.stadium = Some((0, id("me5-76")));
        g.seats[0].deck = vec![
            id("me3-68"),
            id("me3-69"),
            id("me5-73"),
            id("me5-72"),
            id("sv5-3"),
        ];
        act(&mut g, Action::UseStadium);
        assert_eq!(g.legal().len(), 5);
        pick(&mut g, 0, id("me3-68"));
        pick(&mut g, 0, id("me3-69"));
        assert_eq!(g.seats[0].field.len(), 3);
        assert!(g.trainer_protected(0, 2, true));
        assert!(!g.trainer_protected(0, 2, false));
        assert_eq!(g.link_penalty(1), 0);
        g.seats[0].switch(1);
        assert_eq!(g.link_penalty(1), 30);
        g.seats[0].field[0] = mon("me5-72");
        assert_eq!(g.field_defense(0, 2), 10);
        g.seats[0].field[0] = mon("me5-73");
        assert_eq!(g.power(0, 0), Some(Power::Reflect(3)));
    }
    #[test]
    fn ruins_once_on_bench_and_vital_forest_only_after_first_turn() {
        let mut g = fixture();
        g.stadium = Some((0, id("me1-127")));
        g.seats[0].hand = vec![id("sv5-3"), id("me5-59"), id("sv5-4"), id("me1-117")];
        act(&mut g, Action::Place { hand: 0 });
        act(&mut g, Action::Place { hand: 0 });
        assert_eq!(g.seats[0].field[1].damage, 20);
        assert_eq!(g.seats[0].field[2].damage, 0);
        let evolve = Action::Evolve { hand: 0, slot: 1 };
        assert!(!g.legal().contains(&evolve));
        act(&mut g, Action::Stadium { hand: 1 });
        g.turn = 1;
        assert!(!g.legal().contains(&evolve));
        g.turn = 3;
        act(&mut g, evolve);
        assert_eq!(g.seats[0].field[1].damage, 20);
    }
    #[test]
    fn valley_keeps_only_confusion_and_trench_doubles_a_heal() {
        let mut g = fixture();
        g.stadium = Some((0, id("me2-88")));
        let mut u = mon("sv5-3");
        u.status.special = Some(Condition::Confused);
        u.status.poisoned = true;
        u.damage = 50;
        g.seats[0].field[0] = u;
        g.seats[0].hand = vec![id("sv5-4")];
        act(&mut g, Action::Evolve { hand: 0, slot: 0 });
        let s = g.seats[0].field[0].status;
        assert_eq!(s.special, Some(Condition::Confused));
        assert!(!s.poisoned);
        g.stadium = Some((1, id("me6-98")));
        g.stadium_partner = Some(id("me6-99"));
        play(&mut g, "me3-83");
        assert_eq!(g.seats[0].field[0].damage, 0);
        assert_eq!(g.seats[0].field[0].history.healed, 3);
    }
    #[test]
    fn summit_changes_real_awards_and_history_only_on_attack_damage() {
        let mut g = fixture();
        g.stadium = Some((1, id("me6-96")));
        g.stadium_partner = Some(id("me6-97"));
        g.seats[1].field = vec![mon("sv5-128"), mon("sv5-44")];
        let mut counters = g.clone();
        g.strike_damage(0, 100, false);
        g.finish_turn();
        assert_eq!(g.seats[0].prizes.len(), 6);
        assert_eq!(g.seats[0].taken_in_turn, 0);
        counters.seats[1].field[0].damage = 100;
        counters.settle_main();
        assert_eq!(counters.seats[0].prizes.len(), 5);
        assert_eq!(
            (
                counters.seats[0].prize_turn,
                counters.seats[0].taken_in_turn
            ),
            (3, 1)
        );
    }
    #[test]
    fn caps_and_core_memory_remain_attached_after_their_attacks() {
        let mut g = fixture();
        g.seats[0].field.push(mon("sv5-128"));
        for u in &mut g.seats[0].field {
            u.tool = Some(id("me6-100"));
        }
        g.seats[0].field[0].energy.push(id("sve-1"));
        g.seats[0].deck = vec![id("sve-2"), id("sv5-161"), id("sve-4")];
        act(&mut g, Action::Machine);
        assert_eq!(g.legal().len(), 3);
        pick(&mut g, 0, id("sve-4"));
        pick(&mut g, 1, id("sve-2"));
        assert_eq!(g.seats[0].field[1].energy, [id("sve-2")]);
        assert!(g.has_tool(0, 0, Tool::RayCap));
        let mut g = fixture();
        g.seats[0].field[0].energy = vec![id("sve-6"); 4];
        g.seats[0].field[0].tool = Some(id("me3-70"));
        assert!(!g.machine_available());
        g.seats[0].field[0].stack[0] = id("me3-47");
        g.seats[1].field[0] = mon("me1-3");
        act(&mut g, Action::Machine);
        assert_eq!(g.seats[1].field[0].damage, 350);
        assert_eq!(g.seats[0].discard.len(), 4);
        assert!(g.has_tool(0, 0, Tool::CoreMemory));
    }
    #[test]
    fn tauros_locks_the_target_before_offering_badge() {
        let mut g = fixture();
        let mut u = mon("me4-69");
        u.tool = Some(id("me5-74"));
        u.energy = vec![id("sve-2"); 2];
        g.seats[0].field[0] = u;
        g.seats[0].field.push(mon("me4-69"));
        g.seats[1].field.push(mon("sv5-44"));
        attack(&mut g, 0);
        assert!(g.coins.is_empty());
        pick(&mut g, 1, 0);
        assert_eq!(g.coins.len(), 2);
        let first = 50 * g.coins.iter().filter(|&&x| x).count() as u16;
        assert_eq!(g.seats[1].field[1].damage, 0);
        let mut keep = g.clone();
        act(&mut keep, Action::Skip);
        assert_eq!(keep.seats[1].field[1].damage, first);
        pick(&mut g, 0, 0);
        assert_eq!(g.seats[1].field[0].damage, 0);
        assert_eq!(
            g.seats[1].field[1].damage,
            50 * g.coins.iter().filter(|&&x| x).count() as u16
        );
    }
    #[test]
    fn badge_decides_after_flips_and_effects_apply_once() {
        let mut g = fixture();
        g.seats[0].field[0] = mon("sv6pt5-48");
        let u = &mut g.seats[0].field[0];
        u.energy = vec![id("sve-8"); 2];
        u.tool = Some(id("me5-74"));
        attack(&mut g, 0);
        assert_eq!(g.coins.len(), 3);
        assert_eq!(g.seats[1].field[0].damage, 0);
        let first = g.coins.iter().filter(|&&x| x).count() as u16;
        let mut keep = g.clone();
        act(&mut keep, Action::Skip);
        assert_eq!(keep.seats[1].field[0].damage, 20 * first);
        pick(&mut g, 0, 0);
        assert_eq!(g.coins.len(), 3);
        assert_eq!(
            g.seats[1].field[0].damage,
            20 * g.coins.iter().filter(|&&x| x).count() as u16
        );
        assert_eq!(g.turn, 4)
    }
    #[test]
    fn damage_triggered_tools_check_weakness_mega_and_actual_amount() {
        let mut g = fixture();
        g.seats[1].field[0].tool = Some(id("me4-74"));
        let n = g.seats[1].draw_count;
        g.strike_damage(0, 20, false);
        g.finish_turn();
        assert_eq!(g.seats[1].draw_count - n, 4); // 3 plus the turn draw
        for (card, d, reflect) in [
            ("me3-47", 230, 0),
            ("me3-47", 240, 120),
            ("sv5-128", 240, 0),
        ] {
            let mut g = fixture();
            g.seats[0].field[0] = mon(card);
            g.seats[1].field[0].tool = Some(id("me5-82"));
            g.seats[1].field.push(mon("sv5-3"));
            g.strike_damage(0, d, false);
            g.finish_turn();
            assert_eq!(g.seats[0].field[0].damage, reflect);
            if reflect != 0 {
                assert!(g.seats[1].discard.contains(&id("me5-82")))
            }
        }
    }
    #[test]
    fn pyroduct_shuts_down_growth_and_mine_changes_tera_cost() {
        let mut g = fixture();
        g.seats[0].field[0] = mon("sv6-25");
        g.seats[0].field[0].energy.push(id("sve-1"));
        g.seats[0].field.push(mon("me1-10"));
        assert_eq!(g.quotes()[0].attached_units, 2);
        g.stadium = Some((1, id("me6-94")));
        g.stadium_partner = Some(id("me6-95"));
        assert_eq!(g.quotes()[0].attached_units, 1);
        assert!(g.power(0, 1).is_none());
        assert!(g.power(0, 0).is_some());
        let cost = g.quotes()[0].cost.len();
        g.stadium = Some((0, id("me2pt5-197")));
        g.stadium_partner = None;
        assert_eq!(g.quotes()[0].cost.len(), cost + 1);
        assert_eq!(g.quotes()[0].attached_units, 2);
    }
    #[test]
    fn reveal_is_per_physical_card_but_colorful_whip_counts_distinct_types() {
        for (key, hand, damage) in [
            ("me6-83", ["sv5-3", "sv5-4", "sv5-44"], 60),
            ("me3-57", ["me3-57", "me3-57", "sv5-3"], 120),
        ] {
            let mut g = fixture();
            g.seats[0].field[0] = mon(key);
            g.seats[0].field[0].energy = vec![id("sve-8"); 2];
            g.seats[0].hand = hand.map(id).to_vec();
            attack(&mut g, 0);
            pick(&mut g, 0, 0);
            assert!(!g.legal().contains(&Action::Resolve { slot: 0, index: 0 }));
            pick(&mut g, 0, 1);
            if key == "me6-83" {
                pick(&mut g, 0, 2)
            }
            assert_eq!(g.seats[1].field[0].damage, damage);
            assert_eq!(g.seats[0].hand, hand.map(id));
        }
    }
    #[test]
    fn bug_out_returns_all_revealed_pokemon_counts_only_matches_and_keeps_top_card() {
        let mut g = fixture();
        g.seats[0].field[0] = mon("me5-9");
        g.seats[0].field[0].energy = vec![id("sve-8"); 3];
        g.seats[0].deck = [
            "me6-6", "sv5-3", "sve-2", "sve-2", "sve-2", "sve-2", "me1-129", "sve-5",
        ]
        .map(id)
        .to_vec();
        attack(&mut g, 1);
        assert_eq!(g.seats[1].field[0].damage, 50);
        let p = &g.seats[0];
        assert_eq!((p.deck.len(), p.discard.len()), (3, 5));
        for key in ["me6-6", "sv5-3", "sve-5"] {
            assert!(p.deck.contains(&id(key)))
        }
    }
    #[test]
    fn energy_straw_opens_a_reveal_window_only_after_the_attack() {
        let mut g = fixture();
        g.seats[0].field[0] = mon("me2pt5-13");
        g.seats[0].field[0].energy.push(id("sve-1"));
        g.seats[1].hand = ["sv5-3", "sve-3", "sv5-161", "me3-83"].map(id).to_vec();
        assert!(g.observe().inspected_hand.is_empty());
        attack(&mut g, 1);
        assert_eq!(g.seats[1].field[0].damage, 160);
        assert_eq!(g.observe().inspected_hand.len(), 4);
        pick(&mut g, 0, 0);
        assert!(g.observe().inspected_hand.is_empty());
    }
    #[test]
    fn three_metal_payment_discards_only_selected_cards_or_none() {
        let mut g = fixture();
        g.seats[0].field[0] = mon("me4-61");
        g.seats[1].field[0] = mon("me1-3");
        g.seats[0].field[0].energy = ["sve-8", "sve-2", "sve-8", "sve-8"].map(id).to_vec();
        attack(&mut g, 1);
        assert_eq!(g.observe().energy_choices, vec![vec![0, 2, 3]]);
        let mut declined = g.clone();
        act(&mut declined, Action::Skip);
        assert_eq!(declined.seats[1].field[0].damage, 150);
        assert_eq!(declined.seats[0].field[0].energy.len(), 4);
        pick(&mut g, 0, 0);
        assert_eq!(g.seats[1].field[0].damage, 300);
        assert_eq!(g.seats[0].field[0].energy, [id("sve-2")]);
    }
    #[test]
    fn past_prizes_and_graveyard_abilities_drive_scaled_damage() {
        let mut g = fixture();
        g.seats[0].field[0] = mon("me2pt5-122");
        g.seats[1].award_record(2, 2);
        g.seats[1].award_record(2, 1);
        assert_eq!(g.quotes()[1].scaled_damage, Some(260));
        g.turn = 5;
        assert_eq!(g.quotes()[1].scaled_damage, Some(80));
        g.seats[0].field[0] = mon("me5-39");
        g.seats[0].discard = vec![id("me5-33"); 3];
        assert_eq!(g.quotes()[0].scaled_damage, Some(30));
        g.seats[0].discard.push(id("me5-6"));
        assert_eq!(g.quotes()[0].scaled_damage, Some(170));
    }
    #[test]
    fn storm_emerald_official_three_prism_example() {
        let mut g = fixture();
        g.seats[0].field[0] = mon("me6-84");
        g.seats[0].field[0].energy = vec![id("zsv10pt5-86"); 3];
        assert_eq!(g.seats[0].field.len(), 1);
        let m = &g.quotes()[0];
        assert_eq!(
            (m.missing, m.factor, m.scaled_damage),
            (0, Some(3), Some(150))
        );
        attack(&mut g, 0);
        assert_eq!(g.seats[1].field[0].damage, 150);
    }
    #[test]
    fn storm_emerald_counts_supplying_units_and_windup_swing_has_a_floor() {
        let mut g = fixture();
        g.seats[0].field[0] = mon("me6-84");
        g.seats[0].field[0].energy = ["sve-2", "sve-4", "sve-3"].map(id).to_vec();
        g.seats[0].field.push(mon("sv5-3"));
        g.seats[0].field[1].energy.push(id("zsv10pt5-86"));
        assert_eq!(g.quotes()[0].scaled_damage, Some(150));
        attack(&mut g, 0);
        assert_eq!(g.seats[1].field[0].damage, 150);
        let mut g = fixture();
        g.seats[0].field[0] = mon("me1-98");
        g.seats[0].field[0].energy.push(id("sve-8"));
        g.seats[1].field[0].energy = vec![id("sve-2"); 5];
        assert_eq!(g.quotes()[0].scaled_damage, Some(0));
        attack(&mut g, 0);
        assert_eq!(g.seats[1].field[0].damage, 0);
    }

    #[test]
    fn devolution_ray_under_valley_preserves_confusion_after_returning_the_top_stage() {
        for valley in [false, true] {
            let mut g = fixture();
            if valley {
                g.stadium = Some((0, id("me2-88")))
            }
            g.seats[0].field[0] = mon("me4-47");
            g.seats[0].field[0].energy.push(id("sve-6"));
            let mut v = mon("sv5-3");
            v.stack.push(id("sv5-4"));
            v.status.special = Some(Condition::Confused);
            g.seats[1].field[0] = v;
            attack(&mut g, 0);
            assert_eq!(g.seats[1].field[0].top(), id("sv5-3"));
            assert!(g.seats[1].hand.contains(&id("sv5-4")));
            assert_eq!(
                g.seats[1].field[0].status.special,
                valley.then_some(Condition::Confused)
            );
        }
    }

    #[test]
    fn riptide_counts_only_basic_water_then_returns_those_physical_cards() {
        let mut g = fixture();
        g.seats[0].field[0] = mon("me1-34");
        g.seats[0].field[0].energy.push(id("sve-3"));
        g.seats[0].discard = ["sve-3", "sve-3", "sve-1", "sv5-161"].map(id).to_vec();
        let n = g.seats[0].deck.len();
        assert_eq!(g.quotes()[0].scaled_damage, Some(40));
        attack(&mut g, 0);
        assert_eq!(g.seats[1].field[0].damage, 80);
        assert_eq!(g.seats[0].discard, [id("sve-1"), id("sv5-161")]);
        assert_eq!(g.seats[0].deck.len(), n + 2);
    }
    #[test]
    fn lure_out_does_not_trigger_opponents_ruins_on_turn_change() {
        let mut g = fixture();
        g.stadium = Some((0, id("me1-127")));
        g.seats[0].field[0] = mon("me6-60");
        g.seats[0].field[0].energy.push(id("sve-7"));
        g.seats[1].deck = vec![id("sv5-3")];
        attack(&mut g, 0);
        pick(&mut g, 0, id("sv5-3"));
        assert_eq!(g.seats[1].field[1].damage, 0);
    }
}
