use super::*;

impl Game<'_> {
    /// True means this trainer is handled here, including when it has no legal targets.
    pub(super) fn extra_trainers(&self, t: Trainer, hand: usize, out: &mut Vec<Action>) -> bool {
        let p = &self.seats[self.actor];
        let q = &self.seats[1 - self.actor];
        let cards = &self.catalog.cards;
        let mut add = |target, source| {
            out.push(Action::Play {
                hand,
                target,
                source,
                energy: 0,
            })
        };
        match t {
            Trainer::Prime => {
                // The opponent must switch first. No Bench on our side skips only the second switch.
                if self.trainer_protected(1 - self.actor, 0, false) {
                    return true;
                }
                for target in 1..q.field.len() {
                    if self.trainer_protected(1 - self.actor, target, false) {
                        continue;
                    }
                    if p.field.len() == 1 {
                        add(target, 0);
                    } else {
                        for source in 1..p.field.len() {
                            add(target, source);
                        }
                    }
                }
            }
            Trainer::Generator => {
                if !p.deck.is_empty()
                    && p.field
                        .iter()
                        .skip(1)
                        .any(|u| cards[u.top()].stats().element == Element::Lightning)
                {
                    add(0, 0);
                }
            }
            Trainer::Rod => {
                if p.discard
                    .iter()
                    .any(|&id| matches!(cards[id].kind, Kind::Pokemon(_) | Kind::Energy(_)))
                {
                    add(0, 0);
                }
            }
            Trainer::Candy => {
                if self.turn <= 2 {
                    return true;
                }
                for (i, &id) in p.hand.iter().enumerate() {
                    let Kind::Pokemon(s) = &cards[id].kind else {
                        continue;
                    };
                    if !s.stage2
                        || p.hand[..i].contains(&id)
                        || !self.hand_mon_allowed(self.actor, &cards[id])
                    {
                        continue;
                    }
                    let Some(middle) = s.evolves_from.as_ref() else {
                        continue;
                    };
                    // The intermediate Stage 1 need only exist in the rules catalog.
                    for (target, unit) in p.field.iter().enumerate() {
                        let base = &cards[unit.top()];
                        if !base.basic() || unit.entered >= self.turn {
                            continue;
                        }
                        if cards.iter().any(|c| &c.name == middle &&
                            matches!(&c.kind, Kind::Pokemon(m) if !m.stage2 && m.evolves_from.as_ref() == Some(&base.name))) {
                            // play() removes Candy before resolving the Stage 2 in hand.
                            add(target, i - usize::from(i > hand));
                        }
                    }
                }
            }
            Trainer::Lillie => {
                if !p.deck.is_empty() || p.hand.len() > 1 {
                    add(0, 0);
                }
            }
            Trainer::Hilda | Trainer::Arven => {
                // Searching is allowed even when the hidden deck has no matching cards.
                if !p.deck.is_empty() {
                    add(0, 0);
                }
            }
            Trainer::Vessel | Trainer::BoxSearch => {
                if p.deck.is_empty() {
                    return true;
                }
                // Like Candy, encode indices in the hand *after* play() removes
                // the trainer. Duplicated cards give one action per multiset.
                let remaining: Vec<_> = p
                    .hand
                    .iter()
                    .enumerate()
                    .filter_map(|(i, &id)| (i != hand).then_some(id))
                    .collect();
                if t == Trainer::Vessel {
                    for (i, id) in remaining.iter().enumerate() {
                        if !remaining[..i].contains(id) {
                            add(i, 0);
                        }
                    }
                } else {
                    let mut seen = std::collections::HashSet::new();
                    for i in 0..remaining.len() {
                        for j in i + 1..remaining.len() {
                            for k in j + 1..remaining.len() {
                                let mut cost = [remaining[i], remaining[j], remaining[k]];
                                cost.sort_unstable();
                                if seen.insert(cost) {
                                    out.push(Action::Play {
                                        hand,
                                        target: i,
                                        source: j,
                                        energy: k,
                                    });
                                }
                            }
                        }
                    }
                }
            }
            Trainer::Turo => {
                for target in 0..p.field.len() {
                    add(target, 0);
                }
            }
            Trainer::Ash => {
                if p.discard
                    .iter()
                    .any(|&id| matches!(cards[id].kind, Kind::Pokemon(_)))
                {
                    add(0, 0);
                }
            }
            _ => return false,
        }
        true
    }

    pub(super) fn play_extra(
        &mut self,
        t: Trainer,
        target: usize,
        source: usize,
        energy: usize,
    ) -> bool {
        match t {
            Trainer::Prime => {
                self.seats[1 - self.actor].switch(target);
                if source != 0 {
                    // Prime Catcher switches the opponent before its user.
                    self.remember_suppression();
                    self.seats[self.actor].switch(source);
                }
            }
            Trainer::Generator => {
                self.pending = Some(Pending::Generator(2));
                self.phase = Phase::Resolve;
            }
            Trainer::Rod => {
                self.pending = Some(Pending::Rod(3));
                self.phase = Phase::Resolve;
            }
            Trainer::Candy => self.evolve(source, target),
            Trainer::Lillie => {
                let p = &mut self.seats[self.actor];
                p.deck.append(&mut p.hand);
                p.deck.shuffle(&mut self.rng);
                p.draw(if p.prizes.len() == 6 { 8 } else { 6 });
            }
            Trainer::Hilda => self.search_for(Trainer::FindEvolution, 1),
            Trainer::Arven => self.search_for(Trainer::FindItem, 1),
            Trainer::BoxSearch => {
                let p = &mut self.seats[self.actor];
                for i in [energy, source, target] {
                    p.discard.push(p.hand.remove(i));
                }
                self.box_search = true;
                self.search_for(Trainer::FindItem, 1);
            }
            Trainer::Vessel => {
                let p = &mut self.seats[self.actor];
                p.discard.push(p.hand.remove(target));
                self.search_for(Trainer::EnergySearch, 2);
            }
            // Mentally Calm prevents the return, not the Supporter play.
            Trainer::Turo if self.return_locked(self.actor) => self.settle_main(),
            Trainer::Turo => {
                let p = &mut self.seats[self.actor];
                let mut unit = p.field.remove(target);
                p.hand.append(&mut unit.stack);
                p.discard.append(&mut unit.energy);
                p.discard.extend(unit.take_tools());
                p.promote = target == 0;
                self.settle_main();
            }
            Trainer::Ash => self.defer(Pending::Ash(5)),
            _ => return false,
        }
        true
    }
}
