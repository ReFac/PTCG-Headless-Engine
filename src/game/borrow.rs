//! Attacks with a distinct source. The card supplying the move is never
//! transferred, and an opponent's hidden cards are inspected only on commit.
use super::*;
use calculation::Rule;
use serde::Deserialize;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Invocation {
    FlipActive,
    Show,
    Daydream,
    BenchAttack,
    Tera,
    TopTen,
    TeamN,
    TheirChoice,
    TopOne,
    Tails,
    FlipTeam,
    Shake,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
pub enum Selection {
    Source(Invocation),
    Payment(Id, usize),
}
use Invocation::*;

/// Both immediate and deferred source choices exclude recursive attack copies.
pub(super) fn copies_attack(effect: Effect) -> bool {
    matches!(
        effect,
        Effect::Copy
            | Effect::Process(Technique::Execute(
                techniques::commands::Command::International(
                    techniques::commands::Intl::SkillThief
                )
            ))
            | Effect::Calculated(Rule::Invoke(
                FlipTeam | TopTen | TopOne | TheirChoice | TeamN | Tera | FlipActive
            ))
    )
}

impl Game<'_> {
    pub(super) fn source_for(&self, copy: bool) -> Id {
        if copy {
            self.copied_source
                .unwrap_or_else(|| self.seats[1 - self.actor].field[0].top())
        } else {
            self.seats[self.actor].field[0].top()
        }
    }
    pub(super) fn payments_for(
        &self,
        owner: usize,
        slot: usize,
        effect: Effect,
    ) -> Vec<Vec<usize>> {
        let cards = &self.catalog.cards;
        let u = &self.seats[owner].field[slot];
        let h = self.holder(owner, u);
        let total = special::total_units(cards, &u.energy, h);
        let n = match effect {
            Effect::Discard(n) => total.min(n as usize),
            Effect::DiscardAll => total,
            Effect::Process(Technique::Return(n)) => total.min(n),
            _ => 0,
        };
        special::payments(cards, &u.energy, n, h)
    }
    pub(super) fn borrowed_attacks(&self, out: &mut Vec<Action>) {
        let a = self.actor;
        let p = &self.seats[a];
        let cards = &self.catalog.cards;
        if self.turn == 1 || p.trainer.geeta {
            return;
        }
        let mut emit = |slot: usize, id: Id, bench_only: bool| {
            if !matches!(cards[id].kind, Kind::Pokemon(_)) {
                return;
            }
            let user = &p.field[slot];
            for (index, m) in cards[id].stats().attacks.iter().enumerate() {
                if bench_only && m.effect != Effect::Calculated(Rule::Invoke(BenchAttack)) {
                    continue;
                }
                if !self.announced(a, m.effect)
                    || user.status.no_attack_until >= self.turn
                    || self.attack_frozen(a, slot)
                {
                    continue;
                }
                let missing = if slot == 0 {
                    self.quote(index, m).missing
                } else {
                    special::missing_for(cards, &user.energy, &m.cost, self.holder(a, user))
                };
                if missing > 0 {
                    continue;
                }
                for discard in self.payments_for(a, slot, m.effect) {
                    out.push(Action::Borrow {
                        slot,
                        source: id,
                        attack: index,
                        discard,
                    })
                }
            }
        };
        let active = &p.field[0];
        if !active.status.locked() && !self.attack_blocked_by_hp(a) {
            if self.has_link(a, Link::DeepMemory) {
                for &id in &active.stack[..active.stack.len() - 1] {
                    emit(0, id, false)
                }
            }
            if self.link(a, 0) == Some(Link::Genome) {
                for ally in &p.field[1..] {
                    emit(0, ally.top(), false)
                }
            }
        }
        for (slot, u) in p.field.iter().enumerate().skip(1) {
            emit(slot, u.top(), true)
        }
    }
    pub(super) fn invoke(&mut self, index: usize, copy: bool, k: Invocation) {
        let a = self.actor;
        let b = 1 - a;
        match k {
            Show => return self.mimic_show(),
            Shake | Tails | Daydream | BenchAttack => {
                self.strike(index, &[], copy, Default::default());
                match k {
                    Shake => self.seats[b].locks.trainer_toss = self.turn + 1,
                    Tails => self.seats[b].locks.tails = self.turn + 1,
                    Daydream
                        if !self.protected(b, 0)
                            && self.seats[b].field[0].status.shield_until < self.turn =>
                    {
                        self.seats[b].field[0].status.daydream = self.turn + 1
                    }
                    _ => {}
                }
                return;
            }
            FlipActive | FlipTeam => {
                if !flip_coin(&mut self.rng, &mut self.coins, false) {
                    return;
                }
            }
            TeamN => {}
            TheirChoice => self.actor = b,
            TopOne => {
                let p = &mut self.seats[a];
                let Some(id) = p.deck.pop() else { return };
                p.discard.push(id);
                if !matches!(&self.catalog.cards[id].kind,Kind::Pokemon(s) if !s.has_rule_box) {
                    return;
                }
            }
            TopTen => {
                let p = &mut self.seats[b];
                p.revealed_returns.extend(p.deck.iter().rev().take(10));
            }
            Tera => {
                if !self.catalog.cards[self.seats[b].field[0].top()]
                    .stats()
                    .tera
                {
                    return;
                }
            }
        }
        self.defer(Pending::Borrow(Selection::Source(k)))
    }
    pub(super) fn source_options(&self, selection: Selection) -> Vec<Action> {
        let a = self.current();
        let p = &self.seats[a];
        let q = &self.seats[1 - a];
        let cards = &self.catalog.cards;
        if let Selection::Payment(id, i) = selection {
            return (0..self
                .payments_for(a, 0, cards[id].stats().attacks[i].effect)
                .len())
                .map(|index| Action::Resolve { slot: 0, index })
                .collect();
        }
        let Selection::Source(k) = selection else {
            unreachable!()
        };
        let mut options = Vec::new();
        let mut add = |id: Id| {
            if !matches!(cards[id].kind, Kind::Pokemon(_)) {
                return;
            }
            for (index, m) in cards[id].stats().attacks.iter().enumerate() {
                if copies_attack(m.effect) || !self.announced(a, m.effect) {
                    continue;
                }
                let opt = Action::Resolve { slot: id, index };
                if !options.contains(&opt) {
                    options.push(opt)
                }
            }
        };
        match k {
            FlipActive | Tera => add(q.field[0].top()),
            FlipTeam | TheirChoice => {
                for u in &q.field {
                    add(u.top())
                }
            }
            TeamN => {
                for u in &p.field[1..] {
                    if cards[u.top()].affiliation("N的", "N") {
                        add(u.top())
                    }
                }
            }
            TopOne => add(*p.discard.last().unwrap()),
            TopTen => {
                for &id in q.deck.iter().rev().take(10) {
                    add(id)
                }
            }
            _ => unreachable!(),
        }
        if options.is_empty() || k == TopTen {
            options.push(Action::Skip)
        }
        options
    }
    pub(super) fn choose_source(&mut self, selection: Selection, pick: Option<(usize, usize)>) {
        let a = self.current();
        self.actor = a;
        if selection == Selection::Source(TopTen) {
            self.seats[1 - a].deck.shuffle(&mut self.rng)
        }
        let Some((slot, index)) = pick else {
            return self.finish_turn();
        };
        let (id, i, payment) = match selection {
            Selection::Source(_) => (slot, index, None),
            Selection::Payment(id, i) => (id, i, Some(index)),
        };
        let effect = self.catalog.cards[id].stats().attacks[i].effect;
        let payments = self.payments_for(a, 0, effect);
        if payments.len() > 1 && payment.is_none() {
            return self.defer(Pending::Borrow(Selection::Payment(id, i)));
        }
        self.copied_source = Some(id);
        let discard = &payments[payment.unwrap_or(0)];
        if !self.offer_retry(i, discard, true) {
            self.use_move(i, discard, true)
        }
        if self.pending.is_none() && !self.attack_search {
            self.finish_turn()
        }
    }
}
