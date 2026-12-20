//! Bounded certificates for the acting bot. This is deliberately incomplete:
//! an unproved line leaves the decision to the policy. The engine resolves
//! actual damage, replacements, simultaneous knockouts and prize modifiers.
use super::*;

// All inputs to these effects are public, in the acting hand, or zone
// *counts*. In particular Inspect, mill, copied attacks, draw and deck
// lookups are not safe on the redacted state. New effects default to unknown.
fn visible_attack(effect: Effect) -> bool {
    use calculation::Rule;
    use techniques::commands::{Command, Zone};
    use Effect::*;
    matches!(
        effect,
        Plain
            | Scale(..)
            | BenchScale(_)
            | RecoilBurn(_)
            | SelfConfuse
            | StatusDiscount
            | Pierce
            | BasicShield
            | Strip
            | Moon
            | ExWave
            | Overcharge
            | Chill
            | HandPower
            | Avenge
            | Ember
            | EnergyField
            | HealBench
            | Revenge
            | ExtraPrize
            | Storm
            | FreezeEvolved
            | EnergyBoth
            | EnergyFoe
            | Cleanse
            | ItemLock
            | NeedsStadium
            | Heal(_)
            | Recoil(_)
            | Inflict(_, false)
            | Discard(_)
            | DiscardAll
            | NoRetreat
            | NoAttack
            | Reduce(_)
            | Counters(_)
            | IgnoreResistance
            | Lunar
            | Splash(_)
            | Volley(_)
            | Aim(_)
            | EnergySnipe(_)
            | Snipe
            | Tail
            | Arc(_)
            | Shadow
            | Process(
                Technique::Wounded(_)
                    | Technique::Switched(_)
                    | Technique::Bypass
                    | Technique::Execute(Command::Exchange(Zone::Symbol))
            )
            | Calculated(
                Rule::Require(_) | Rule::Bonus(..) | Rule::Minus(_) | Rule::MinusEnergy(_)
            )
    )
}

fn fuel_attack(m: &crate::cards::Attack) -> bool {
    matches!(m.effect, Effect::HandFuel(_) | Effect::BoardFuel(_))
}

// Iterative deepening replays the same legal prefix at most five times.
// Each edge belongs to one redacted parent and one action. A cached edge
// costs exactly the same logical step as replaying the action.
enum Edge<'a> {
    New(Action),
    Dead,
    Live(Box<Node<'a>>),
}

struct Node<'a> {
    state: Game<'a>,
    children: Option<Vec<(u8, usize, Edge<'a>)>>,
}

impl<'a> Node<'a> {
    fn new(state: Game<'a>) -> Self {
        Self {
            state,
            children: None,
        }
    }

    fn find(&mut self, depth: usize, left: &mut usize, cache: &mut usize) -> Option<usize> {
        let state = &self.state;
        if depth == 1 && self.children.is_none() && !state.immediate_possible() {
            return None;
        }
        let options = self.children.get_or_insert_with(|| state.proof_options());
        let a = state.actor;
        for (priority, index, edge) in options {
            if *left == 0 || depth == 1 && *priority > 0 {
                break;
            }
            *left -= 1;
            if let Edge::New(action) = edge {
                let mut next = state.clone();
                if !next.advance_proof(action.clone()) {
                    *edge = Edge::Dead;
                    continue;
                }
                if next.proof_won(a) {
                    return Some(*index);
                }
                if next.outcome.is_some()
                    || next.actor != a
                    || !next.proof_phase()
                    || state
                        .seats
                        .iter()
                        .zip(&next.seats)
                        .any(|(x, y)| x.prizes.len() != y.prizes.len())
                {
                    *edge = Edge::Dead;
                    continue;
                }
                if *cache == 0 {
                    if depth > 1
                        && *left > 0
                        && Self::new(next).find(depth - 1, left, cache).is_some()
                    {
                        return Some(*index);
                    }
                    continue;
                }
                *cache -= 1;
                *edge = Edge::Live(Box::new(Self::new(next)));
            }
            if depth > 1 && *left > 0 {
                if let Edge::Live(child) = edge {
                    if child.find(depth - 1, left, cache).is_some() {
                        return Some(*index);
                    }
                }
            }
        }
        None
    }

    // Only consider already verified one-action prefixes. Live children
    // kept the turn, actor and prize counts and passed advance_proof on
    // the redacted root. Never carry an index into the next observation.
    fn fuel_setup(&self, budget: usize) -> Option<usize> {
        // Charge one step per inspected live prefix and every attempted
        // transition, including failed stops. Match the root payment cap.
        let mut remaining = budget.min(48);
        for (_, index, edge) in self.children.as_ref()? {
            if remaining < 4 {
                break; // setup, attack, at least one payment and Skip
            }
            let Edge::Live(child) = edge else { continue };
            let g = &child.state;
            if g.phase != Phase::Main {
                continue;
            }
            remaining -= 1;
            // Don't clone a fresh proof root for every unusable attachment.
            let Some(active) = g.seats[g.actor].field.first() else {
                continue;
            };
            let moves = &g.catalog.cards[active.top()].stats().attacks;
            if !moves
                .iter()
                .enumerate()
                .any(|(i, m)| fuel_attack(m) && g.quote(i, m).missing == 0)
            {
                continue;
            }
            let allowance = remaining.min(24);
            let mut left = allowance;
            if g.resource_proof(&mut left).is_some() {
                return Some(*index);
            }
            remaining -= allowance - left;
        }
        None
    }
}

impl<'a> Game<'a> {
    /// Index of a legal action starting a proved win before the next turn.
    /// No sampled hidden worlds, chance branches or opponent decisions.
    /// The budget counts engine transitions, including failed branches.
    pub fn proven_win(&self, budget: usize) -> Option<usize> {
        self.find_win(budget, false)
    }

    /// After checking immediate fuel wins, let the ordinary proof use its
    /// full budget first. Only then look for a setup into a fuel attack.
    pub(crate) fn proven_combo_win(&self, budget: usize) -> Option<usize> {
        self.find_win(budget, true)
    }

    fn find_win(&self, budget: usize, combo: bool) -> Option<usize> {
        if !self.proof_phase() {
            return None;
        }
        let mut root = Node::new(self.proof_root(budget)?);
        // Bound retained states even for an unbounded caller budget. Beyond
        // the cache limit a live child is replayed on each visit as before.
        let mut cache = 128;
        let mut left = budget;
        // Shortest certificates first. Never step an action that was
        // generated on a different state or retain a path across decisions.
        for depth in 1..=5 {
            if left == 0 {
                break;
            }
            if let Some(index) = root.find(depth, &mut left, &mut cache) {
                return Some(index);
            }
        }
        if combo && self.phase == Phase::Main {
            return root.fuel_setup(budget);
        }
        None
    }

    /// Fast negative test using the full legal menu from this position's
    /// observation. A positive result still needs the redacted simulation.
    pub(crate) fn proven_resource_win_for(
        &self,
        actions: &[Action],
        budget: usize,
    ) -> Option<usize> {
        if self.phase == Phase::Main {
            let active = self.seats[self.actor].field.first()?;
            let moves = &self.catalog.cards[active.top()].stats().attacks;
            if !actions.iter().any(|action| {
                matches!(action, Action::Attack { attack, .. }
                    if moves.get(*attack).is_some_and(fuel_attack))
            }) {
                return None;
            }
        }
        self.proven_resource_win(budget)
    }

    /// Separate from the ordinary proof tree. Only try a legal fuel attack
    /// already available now, or continue its outstanding payment. Trying
    /// Skip after each payment avoids both overpayment and a factorial tree
    /// of equivalent discard orders. An unproved line returns to the policy.
    pub(crate) fn proven_resource_win(&self, mut budget: usize) -> Option<usize> {
        self.resource_proof(&mut budget)
    }

    fn resource_proof(&self, left: &mut usize) -> Option<usize> {
        let a = self.actor;
        let mut first = None;
        let mut state = match self.phase {
            Phase::Main if self.pending.is_none() => {
                let active = self.seats[a].field.first()?;
                let moves = &self.catalog.cards[active.top()].stats().attacks;
                if !moves.iter().any(fuel_attack) {
                    return None;
                }
                let mut root = self.proof_root(*left)?;
                let (i, attack) = root.legal().into_iter().enumerate().find(|(_, action)| {
                    matches!(action, Action::Attack { attack, .. } if fuel_attack(&moves[*attack]))
                })?;
                first = Some(i);
                *left -= 1;
                root.advance_proof(attack).then_some(root)?
            }
            Phase::Resolve if self.fuel_damage().is_some() => self.proof_root(*left)?,
            _ => return None,
        };
        while *left > 0 && state.actor == a && state.outcome.is_none() {
            let damage = state.fuel_damage()?;
            let actions = state.legal();
            if damage > 0 {
                let stop = actions.iter().position(|x| *x == Action::Skip)?;
                *left -= 1;
                if *left == 0 || actions.len() == 1 {
                    return (state.advance_proof(Action::Skip) && state.proof_won(a))
                        .then_some(first.unwrap_or(stop));
                }
                let mut end = state.clone();
                if end.advance_proof(Action::Skip) && end.proof_won(a) {
                    return Some(first.unwrap_or(stop));
                }
            }
            // Use only the legal payments. Prefer the Bench to preserve
            // useful attachments on the attacker, in stable menu order.
            let (i, pay) = actions
                .into_iter()
                .enumerate()
                .filter(|(_, x)| matches!(x, Action::Resolve { .. }))
                .min_by_key(|(_, x)| matches!(x, Action::Resolve { slot: 0, .. }))?;
            first.get_or_insert(i);
            *left -= 1;
            if !state.advance_proof(pay) {
                return None;
            }
        }
        None
    }

    fn fuel_damage(&self) -> Option<u16> {
        use extra::Follow::{BoardFuel, HandFuel};
        match self.pending {
            Some(Pending::Follow(HandFuel(_, d) | BoardFuel(_, d))) => Some(d),
            _ => None,
        }
    }

    fn proof_root(&self, budget: usize) -> Option<Self> {
        let a = self.actor;
        let p = &self.seats[a];
        let q = &self.seats[1 - a];
        if budget == 0
            || self.player.is_some()
            || self.outcome.is_some()
            || self.turn == 0
            || self.current() != a
            || self.mimicking
            || self.retry.is_some()
            || p.field.is_empty()
            || q.field.is_empty()
        {
            return None;
        }

        // Avoid searching ordinary setup turns. Multi-KO routes that fall
        // outside this cheap gate are left to the normal planner.
        if q.field.len() > 1 && p.prizes.len() > 3 {
            return None;
        }
        // A concealed Lucky Prize can interrupt a KO even before victory.
        // Use only the registered *own* deck to rule this out.
        if self.decklists[a].iter().any(|&id| {
            matches!(&self.catalog.cards[id].kind, Kind::Pokemon(s)
                if s.power == Some(Power::Link(Link::LuckyPrize)))
        }) {
            return None;
        }
        let mut root = self.clone();
        // An arbitrary public token preserves counts. Do not use a shuffled
        // world here: a winning sample is never a proof.
        let token = p.field[0].top();
        root.rng = ChaCha8Rng::seed_from_u64(0);
        for (i, seat) in root.seats.iter_mut().enumerate() {
            seat.known_prizes.clear();
            seat.deck.fill(token);
            for (j, id) in seat.prizes.iter_mut().enumerate() {
                if seat.face_up & (1 << j) == 0 {
                    *id = token;
                }
            }
            if i != a {
                seat.hand.fill(token);
                seat.known_hand.clear();
                seat.drawn.clear();
                seat.played.clear();
            }
        }
        Some(root)
    }

    fn advance_proof(&mut self, action: Action) -> bool {
        let turn = self.turn;
        let sizes = |p: &Seat| (p.draw_count, p.deck.len());
        let before = self.seats.each_ref().map(sizes);
        self.apply(action);
        // Covers defensive flips, reactive abilities and other random
        // effects even when the selected attack itself has no flip.
        // Abort on side effects involving hidden cards, e.g. Tantrum
        // during evolution can mill unknown cards into the discard.
        self.rng.get_word_pos() == 0
            && self.coins.is_empty()
            && self.turn == turn
            && self.seats.each_ref().map(sizes) == before
    }

    fn proof_won(&self, actor: usize) -> bool {
        self.outcome.is_some_and(|result| {
            result.winner == Some(actor)
                && matches!(
                    result.reason,
                    Reason::EmptyField | Reason::Prizes | Reason::VictorySymbol
                )
        })
    }

    fn proof_phase(&self) -> bool {
        matches!(
            (self.phase, self.pending),
            (Phase::Main, None)
                | (
                    Phase::Resolve,
                    Some(
                        Pending::Snipe(_)
                            | Pending::Arc(_)
                            | Pending::Shadow
                            | Pending::PumpStart(_)
                            | Pending::Jewels
                    )
                )
        )
    }

    fn proof_priority(&self, action: &Action) -> Option<u8> {
        let a = self.actor;
        let p = &self.seats[a];
        let hand = |i: usize| &self.catalog.cards[p.hand[i]].kind;
        match *action {
            Action::Attack { attack, .. } => {
                let active = self.catalog.cards[p.field[0].top()].stats();
                visible_attack(active.attacks[attack].effect).then_some(0)
            }
            Action::Resolve { .. }
                if matches!(
                    self.pending,
                    Some(Pending::Snipe(_) | Pending::Arc(_) | Pending::Shadow)
                ) =>
            {
                Some(0)
            }
            Action::Skip
                if matches!(self.pending, Some(Pending::PumpStart(_) | Pending::Jewels)) =>
            {
                Some(1)
            }
            Action::Power { slot, .. } => match self.power(a, slot)? {
                Power::MoveDamage | Power::Bomb => Some(0),
                Power::Embrace => Some(2),
                _ => None,
            },
            Action::Play { hand: i, .. } => match hand(i) {
                Kind::Trainer(Trainer::Boss | Trainer::CounterCatcher | Trainer::Prime) => Some(1),
                Kind::Trainer(
                    Trainer::Switch
                    | Trainer::Candy
                    | Trainer::EnergySwitch
                    | Trainer::Extra(items::Item::Karate | items::Item::Briar),
                ) => Some(2),
                _ => None,
            },
            Action::Attach { hand: i, slot }
                if !matches!(
                    hand(i),
                    Kind::Special(Special::Enriching | Special::Telepathic)
                ) =>
            {
                Some(if slot == 0 { 1 } else { 3 })
            }
            Action::Retreat { .. } | Action::Evolve { .. } => Some(2),
            Action::Equip { .. } | Action::Place { .. } => Some(3),
            _ => None,
        }
    }

    // Only priority-zero actions can finish a depth-one probe. Avoid
    // constructing a full menu of payments when none is even possible.
    fn immediate_possible(&self) -> bool {
        let a = self.actor;
        let p = &self.seats[a];
        self.phase != Phase::Main
            || (0..p.field.len())
                .any(|i| matches!(self.power(a, i), Some(Power::Bomb | Power::MoveDamage)))
            || self.catalog.cards[p.field[0].top()]
                .stats()
                .attacks
                .iter()
                .enumerate()
                .any(|(i, m)| visible_attack(m.effect) && self.quote(i, m).missing == 0)
    }

    fn proof_options(&self) -> Vec<(u8, usize, Edge<'a>)> {
        let mut options: Vec<_> = self
            .legal()
            .into_iter()
            .enumerate()
            .filter_map(|(i, action)| Some((self.proof_priority(&action)?, i, Edge::New(action))))
            .collect();
        options.sort_by_key(|x| x.0);
        options
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::tests::{en, fixture, id, zh, zh_fixture};

    fn follow(g: &mut Game<'_>, budget: usize) -> Action {
        let before = serde_json::to_vec(&g.observe()).unwrap();
        let rng = g.rng.clone();
        let pick = g.proven_win(budget).expect("expected a winning line");
        assert_eq!(before, serde_json::to_vec(&g.observe()).unwrap());
        assert_eq!(rng, g.rng);
        let action = g.legal()[pick].clone();
        g.step(pick).unwrap();
        action
    }

    #[test]
    fn attachment_gust_and_exact_two_prize_win_ignore_hidden_order() {
        let mut original = fixture();
        original.seats[0].prizes.truncate(2);
        original.seats[0].field[0].energy = vec![id("sve-3"); 2];
        original.seats[0].hand = vec![id("me1-114"), id("sve-3")];
        original.seats[1].field.insert(0, en("sv5-3"));
        original.seats[1].hand.push(id("sve-2"));
        assert_eq!(original.proven_win(0), None);
        assert_eq!(original.proven_win(1), None);
        // Replayed prefixes must still consume their full transition budget.
        for budget in 1..=32 {
            let mut left = budget;
            let mut cache = 0;
            let mut root = Node::new(original.proof_root(budget).unwrap());
            let replay = (1..=5).find_map(|d| root.find(d, &mut left, &mut cache));
            assert_eq!(original.proven_win(budget), replay, "budget {budget}");
            assert_eq!(original.proven_combo_win(budget), replay, "budget {budget}");
        }
        let mut hidden = original.clone();
        let mut protected = original.clone();
        protected.seats[1].field[1].energy.push(id("sv6-167")); // Legacy Energy
        assert_eq!(protected.proven_win(64), None);
        // A sampled opponent who can attach, gust, and finish must be
        // scored as a loss even before its active attacker is ready.
        let estimate =
            |g: &Game<'_>, root| crate::neural::certified(g, &g.observe(), root, &mut None);
        assert_eq!(estimate(&original, 0), Some(1.));
        assert_eq!(estimate(&original, 1), Some(-1.));
        assert_eq!(estimate(&protected, 1), None);
        for seed in 1..=4 {
            let mut g = original.clone();
            g.rng = ChaCha8Rng::seed_from_u64(seed);
            for seat in &mut g.seats {
                seat.deck.shuffle(&mut g.rng);
                seat.prizes.shuffle(&mut g.rng);
            }
            g.seats[1].hand = vec![id(if seed % 2 == 0 { "sve-1" } else { "sv5-44" })];
            assert_eq!(g.proven_win(64), original.proven_win(64));
            let a = follow(&mut g, 64);
            let b = follow(&mut g, 64);
            assert!(matches!(
                (a, b),
                (Action::Attach { .. }, Action::Play { target: 1, .. })
                    | (Action::Play { target: 1, .. }, Action::Attach { .. })
            ));
            assert!(matches!(
                follow(&mut g, 64),
                Action::Attack { attack: 1, .. }
            ));
            assert_eq!(g.outcome.unwrap().winner, Some(0));
            assert_eq!(g.proven_win(64), None);
        }
        hidden.seats[0].hand[0] = id("me3-82"); // Catcher requires heads
        assert_eq!(hidden.proven_win(64), None);
    }

    #[test]
    fn fuel_prefilter_matches_proof_before_and_during_payment() {
        let mut g = zh_fixture();
        g.seats[0].prizes.truncate(1);
        g.seats[0].field[0] = Unit::new(zh("cn-69d944837089b91f"), 0);
        g.seats[0].field[1].energy = vec![zh("基本草能量"); 2];
        assert_eq!(g.proven_resource_win(16), None);
        assert_eq!(g.proven_resource_win_for(&g.observe().actions, 16), None);
        g.seats[0].field[0].energy = vec![zh("基本雷能量"), zh("基本斗能量")];
        for _ in 0..4 {
            let actions = g.observe().actions;
            for budget in 0..=8 {
                assert_eq!(
                    g.proven_resource_win_for(&actions, budget),
                    g.proven_resource_win(budget),
                    "budget {budget}"
                );
            }
            let i = g.proven_resource_win_for(&actions, 16).unwrap();
            g.step(i).unwrap();
        }
        assert_eq!(g.outcome.unwrap().winner, Some(0));
    }

    #[test]
    fn can_commit_to_a_snipe_then_finish_the_target_choice() {
        let mut g = fixture();
        g.seats[0].field[0] = en("sv6pt5-38");
        g.seats[0].field[0].energy = vec![id("sve-3"); 3];
        g.seats[0].prizes.truncate(1);
        g.seats[1].field.push(en("sv5-3"));
        assert!(matches!(follow(&mut g, 16), Action::Attack { .. }));
        assert!(matches!(
            follow(&mut g, 16),
            Action::Resolve { slot: 1, .. }
        ));
        assert_eq!(g.outcome.unwrap().winner, Some(0));
    }

    #[test]
    fn evolution_unlocks_a_guaranteed_attack_but_a_coin_line_does_not() {
        let mut g = fixture();
        g.seats[0].field[0] = en("sv5-3");
        g.seats[0].field[0].energy = vec![id("sve-1")];
        g.seats[0].hand = vec![id("sv5-4")];
        g.seats[1].field[0] = en("sv5-3");
        g.seats[1].field[0].damage = 40;
        assert!(matches!(follow(&mut g, 16), Action::Evolve { .. }));
        assert!(matches!(follow(&mut g, 16), Action::Attack { .. }));
        assert_eq!(g.outcome.unwrap().winner, Some(0));

        let mut random = zh_fixture();
        random.seats[0].field[0] = Unit::new(zh("cn-3479f1e910de1f7b"), 0);
        random.seats[0].field[0].energy.push(zh("基本水能量"));
        random.seats[1].field.truncate(1);
        random.seats[1].field[0].damage = random.hp(1, 0) - 10;
        assert!(random
            .legal()
            .iter()
            .any(|x| matches!(x, Action::Attack { .. })));
        assert_eq!(random.proven_win(64), None);
    }

    #[test]
    fn simultaneous_knockouts_need_more_winning_conditions_than_the_opponent() {
        let mut g = fixture();
        g.seats[0].field[0] = en("sv6pt5-19");
        g.seats[1].field[0] = en("sv5-3");
        g.seats[1].field[0].damage = 10;
        assert_eq!(g.proven_win(16), None);
        g.seats[0].prizes.truncate(1);
        assert!(matches!(follow(&mut g, 16), Action::Power { .. }));
        assert_eq!(g.outcome.unwrap().winner, Some(0));
    }

    #[test]
    fn cannot_use_the_live_coin_stream_or_ignore_a_survival_tool() {
        let mut g = fixture();
        g.seats[0].field[0].energy = vec![id("sve-3"); 3];
        assert!(g.proven_win(1).is_some());
        g.seats[1].field[0].tool = Some(id("sv6-164"));
        assert_eq!(g.proven_win(32), None);
        g.seats[1].field[0].tool = None;
        g.seats[0].field[0].status.special = Some(Condition::Confused);
        for seed in 0..8 {
            g.rng = ChaCha8Rng::seed_from_u64(seed);
            assert_eq!(g.proven_win(32), None);
        }
    }

    #[test]
    fn victory_symbol_requires_exactly_one_remaining_prize() {
        let mut g = fixture();
        g.seats[0].field[0] = en("sv9-64");
        g.seats[0].field[0].energy = vec![id("sve-5"); 3];
        assert_eq!(g.proven_win(8), None);
        g.seats[0].prizes.truncate(1);
        assert!(matches!(
            follow(&mut g, 8),
            Action::Attack { attack: 1, .. }
        ));
        assert_eq!(g.outcome.unwrap().reason, Reason::VictorySymbol);
    }

    #[test]
    fn retreat_after_paying_energy_unlocks_a_win_from_the_bench() {
        let mut g = fixture();
        g.seats[0].field[0].energy = vec![id("sve-3"); 3];
        g.seats[0].field.insert(0, en("sv5-3"));
        g.seats[0].field[0].energy = vec![id("sve-1"); 2];
        assert!(matches!(
            follow(&mut g, 16),
            Action::Retreat { slot: 1, .. }
        ));
        assert!(matches!(
            follow(&mut g, 16),
            Action::Attack { attack: 1, .. }
        ));
        assert_eq!(g.outcome.unwrap().winner, Some(0));
    }

    #[test]
    fn certificates_convert_with_a_real_shuffle_and_a_different_hidden_world() {
        use crate::{game::tests::catalog, policy::Policy};
        let c = catalog();
        let decks: [Deck; 2] = [
            include_str!("../../decks/en-fire.json"),
            include_str!("../../decks/en-water.json"),
        ]
        .map(|s| serde_json::from_str(s).unwrap());
        let deal = Game::prepare(c, decks.each_ref(), 1024).unwrap();
        let mut rng = ChaCha8Rng::seed_from_u64(7231);
        let mut proofs = 0;
        for seed in 0..16 {
            let mut g = deal(seed);
            while g.outcome().is_none() {
                if let Some(pick) = g.proven_win(32) {
                    let actor = g.actor();
                    let turn = g.turn();
                    let mut worlds = vec![g.clone()];
                    if let Some(other) = g.sample_world(&mut rng) {
                        assert_eq!(g.legal(), other.legal());
                        assert_eq!(Some(pick), other.proven_win(32));
                        worlds.push(other);
                    }
                    for mut trial in worlds {
                        trial.step(pick).unwrap();
                        for _ in 1..5 {
                            if trial.outcome().is_some() {
                                break;
                            }
                            assert_eq!(trial.actor(), actor);
                            let i = trial
                                .proven_win(32)
                                .expect("lost the certified continuation");
                            trial.step(i).unwrap();
                        }
                        assert_eq!(trial.turn(), turn);
                        assert_eq!(trial.outcome().unwrap().winner, Some(actor));
                        trial.audit(decks.each_ref()).unwrap();
                    }
                    proofs += 1;
                    break;
                }
                let i = Policy::Greedy.choose(c, &g.observe(), &mut rng);
                g.step(i).unwrap();
            }
        }
        assert!(proofs > 0);
    }
}
