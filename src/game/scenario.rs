//! Experimental scalar modifiers. No internal card index from a hand or
//! draw history crosses over to the opposing observation.
use super::*;
use crate::environment::{Count, Measure, Operation, Side, Zone};

impl Game<'_> {
    fn count_metric(&self, owner: usize, query: &Count) -> usize {
        let a = if query.side == Side::Own {
            owner
        } else {
            1 - owner
        };
        let seat = &self.seats[a];
        let mut names = std::collections::BTreeSet::new();
        let mut elements = std::collections::BTreeSet::new();
        let mut total = 0;
        let mut visit = |id: usize, slot: Option<usize>| {
            let c = &self.catalog.cards[id];
            // Only in-play Pokémon gain an additional type. A card of the
            // same name in a deck, hand, or discard has its printed type.
            let secondary = slot.and_then(|j| self.secondary_type(a, j));
            if !query
                .filter
                .accepts(c, self.catalog.source(&c.id).unwrap(), secondary)
            {
                return;
            }
            if let Some(j) = slot {
                if query
                    .filter
                    .has_power
                    .is_some_and(|b| b != self.power(a, j).is_some())
                {
                    return;
                }
            }
            total += match query.measure {
                Measure::Cards => 1,
                Measure::DistinctNames => usize::from(names.insert(c.name.as_str())),
                Measure::DistinctTypes => {
                    let before = elements.len();
                    elements.insert(c.stats().element as u8);
                    if let Some(e) = secondary {
                        elements.insert(e as u8);
                    }
                    elements.len() - before
                }
                // check() prevents field-only measures on non-field cards.
                Measure::DamageCounters => usize::from(seat.field[slot.unwrap()].damage / 10),
                Measure::Damaged => usize::from(seat.field[slot.unwrap()].damage > 0),
                Measure::EnergyUnits => special::total_units(
                    &self.catalog.cards,
                    &seat.field[slot.unwrap()].energy,
                    self.holder(a, &seat.field[slot.unwrap()]),
                ),
            }
        };
        match query.zone {
            Zone::Field | Zone::Active | Zone::Bench => {
                for (j, u) in seat.field.iter().enumerate() {
                    let active = !seat.promote && j == 0;
                    if query.zone == Zone::Field || active == (query.zone == Zone::Active) {
                        visit(u.top(), Some(j))
                    }
                }
            }
            Zone::Stadium => {
                if let Some((_, id)) = self.stadium {
                    // One Stadium in play. Either physical ID can select it.
                    let selected = self
                        .stadium_partner
                        .filter(|&right| query.filter.ids.contains(&self.catalog.cards[right].id))
                        .unwrap_or(id);
                    visit(selected, None)
                }
            }
            Zone::ActiveTool | Zone::Tools | Zone::Attached | Zone::ActiveEnergy => {
                for (j, u) in seat.field.iter().enumerate() {
                    if matches!(query.zone, Zone::ActiveTool | Zone::ActiveEnergy)
                        && (j != 0 || seat.promote)
                    {
                        continue;
                    }
                    if matches!(query.zone, Zone::Tools | Zone::ActiveTool) {
                        if self.tool(a, j).is_some() {
                            for id in u.tools() {
                                visit(id, None)
                            }
                        }
                    } else {
                        for &id in &u.energy {
                            visit(id, None)
                        }
                    }
                }
            }
            zone => {
                let list = match zone {
                    Zone::Hand => &seat.hand,
                    Zone::Drawn => &seat.drawn,
                    Zone::Played => &seat.played,
                    Zone::Discard => &seat.discard,
                    _ => unreachable!(),
                };
                for &id in list {
                    visit(id, None)
                }
            }
        }
        total
    }

    pub(super) fn requirements_met(
        &self,
        a: usize,
        requirements: &[crate::environment::Requirement],
    ) -> bool {
        requirements.iter().all(|r| {
            let n = self.count_metric(a, &r.count);
            n >= r.min && r.max.is_none_or(|max| n <= max)
        })
    }

    pub(super) fn modifier(&self, a: usize, op: Operation) -> u16 {
        self.catalog
            .environment()
            .modifiers
            .iter()
            .filter(|m| m.op == op)
            .map(|m| {
                if !self.requirements_met(a, &m.when) {
                    return 0;
                }
                let units = m.per.as_ref().map_or(1, |q| self.count_metric(a, q));
                let limit = if matches!(
                    op,
                    Operation::AttackBonus | Operation::Defense | Operation::CheckupHeal
                ) {
                    500
                } else {
                    20
                };
                (units.saturating_mul(usize::from(m.amount)))
                    .min(usize::from(m.cap.unwrap_or(limit))) as u16
            })
            .sum()
    }

    pub(super) fn scenario_checkup(&mut self) {
        // Snapshot both sides before changing either. A condition triggered
        // by counters placed here can only fire on the next checkup.
        if self.catalog.environment().modifiers.is_empty() {
            return;
        }
        let next: [u16; 2] = std::array::from_fn(|a| {
            let d = self.seats[a].field[0].damage;
            let heal = if self.can_heal(a, 0) {
                self.modifier(a, Operation::CheckupHeal)
            } else {
                0
            };
            d.saturating_sub(heal)
                .saturating_add(10 * self.modifier(a, Operation::CheckupCounters))
        });
        for (p, d) in self.seats.iter_mut().zip(next) {
            p.field[0].damage = d
        }
    }
}

impl Game<'_> {
    pub(super) fn factor(&self, a: usize, factor: crate::formula::Factor) -> u16 {
        use crate::formula::Factor::*;
        let p = &self.seats[a];
        let q = &self.seats[1 - a];
        let ours = &p.field[0];
        let theirs = &q.field[0];
        let cards = &self.catalog.cards;
        let energy =
            |owner, u: &Unit| special::total_units(cards, &u.energy, self.holder(owner, u));
        let bench = &p.field[1..];
        let typed = |u: &Unit, ty| special::typed_units(cards, &u.energy, self.holder(a, u), ty);
        let field_typed = |field: &[Unit], ty| field.iter().map(|u| typed(u, ty)).sum::<usize>();
        let has_attack = |id: Id, name: &str| matches!(&cards[id].kind, Kind::Pokemon(s) if s.attacks.iter().any(|m| m.name == name));
        let special_count = |u: &Unit| {
            u.energy
                .iter()
                .filter(|&&id| matches!(cards[id].kind, Kind::Special(_)))
                .count()
        };
        let energy_count = |pile: &[Id]| {
            pile.iter()
                .filter(|&&id| matches!(cards[id].kind, Kind::Special(_) | Kind::Energy(_)))
                .count()
        };
        let partner = |name: &str| bench.iter().any(|u| cards[u.top()].name == name);
        let conditioned =
            |u: &Unit| u.status.poisoned || u.status.burned || u.status.special.is_some();
        let tagged = |id: Id, zh: &str, en: &str| {
            self.catalog.source(&cards[id].id).is_some_and(|raw| {
                raw["subtypes"]
                    .as_array()
                    .is_some_and(|list| list.iter().any(|t| t == zh || t == en))
            })
        };
        let defense = cards[theirs.top()].stats();
        let n = match factor {
            OurAffiliation(zh, en) => p
                .field
                .iter()
                .filter(|u| cards[u.top()].affiliation(zh, en))
                .count(),
            OurAffiliatedEnergy(zh, en, ty) => p
                .field
                .iter()
                .filter(|u| cards[u.top()].affiliation(zh, en))
                .map(|u| typed(u, ty))
                .sum(),
            OurAncientDiscard => p
                .discard
                .iter()
                .filter(|&&id| tagged(id, "古代", "Ancient"))
                .count(),
            OurBenchHp(n) => (1..p.field.len()).filter(|&i| self.hp(a, i) == n).count(),
            OurNamedDamage(name) => p
                .field
                .iter()
                .filter(|u| cards[u.top()].name == name)
                .map(|u| usize::from(u.damage / 10))
                .sum(),
            OurExactPair(x, y) => p
                .field
                .iter()
                .filter(|u| cards[u.top()].name == x || cards[u.top()].name == y)
                .count(),
            TheirFuture => usize::from(q.field.iter().any(|u| tagged(u.top(), "未来", "Future"))),
            PlayedFutureSupporter => usize::from(p.played.iter().any(|&id| {
                matches!(cards[id].kind,Kind::Trainer(t) if t.supporter())
                    && tagged(id, "未来", "Future")
            })),
            DiscardedBasicAtLeast(ty, n) => usize::from(
                p.discard
                    .iter()
                    .filter(|&&id| matches!(cards[id].kind,Kind::Energy(t) if t==ty))
                    .count()
                    >= usize::from(n),
            ),
            OurHand => p.hand.len(),
            OurEnergyCardsInDiscard => energy_count(&p.discard),
            TheirEnergyCardsInDiscard => energy_count(&q.discard),
            TheirBasicEnergyInDiscard => q
                .discard
                .iter()
                .filter(|&&id| matches!(cards[id].kind, Kind::Energy(_)))
                .count(),
            TheirItemsInDiscard => q
                .discard
                .iter()
                .filter(|&&id| matches!(cards[id].kind,Kind::Trainer(t) if !t.supporter()))
                .count(),
            OurDiscardType(ty) => p
                .discard
                .iter()
                .filter(|&&id| matches!(&cards[id].kind, Kind::Pokemon(s) if s.element == ty))
                .count(),
            OurDiscardWithAttack(name) => {
                p.discard.iter().filter(|&&id| has_attack(id, name)).count()
            }
            OurFieldWithAttack(name) => {
                p.field.iter().filter(|u| has_attack(u.top(), name)).count()
            }
            OurFieldType(ty) => (0..p.field.len())
                .filter(|&i| self.of_type(a, i, ty))
                .count(),
            OurBenchName(name) => bench.iter().filter(|u| cards[u.top()].name == name).count(),
            OurBenchCounters(ty) => (1..p.field.len())
                .filter(|&i| self.of_type(a, i, ty))
                .map(|i| usize::from(p.field[i].damage / 10))
                .sum(),
            OurBasicCount => p.field.iter().filter(|u| cards[u.top()].basic()).count(),
            OurEvolutionCount => p.field.iter().filter(|u| !cards[u.top()].basic()).count(),
            OurStageOneCount => p
                .field
                .iter()
                .filter(|u| {
                    let s = cards[u.top()].stats();
                    s.evolves_from.is_some() && !s.stage2
                })
                .count(),
            OurStageTwoBench => bench
                .iter()
                .filter(|u| cards[u.top()].stats().stage2)
                .count(),
            OurBenchDiversity => bench
                .iter()
                .fold(0u16, |bits, u| {
                    bits | (1 << cards[u.top()].stats().element as u8)
                })
                .count_ones() as usize,
            OurAncient => p
                .field
                .iter()
                .filter(|u| cards[u.top()].stats().ancient)
                .count(),
            TheirExCount => q
                .field
                .iter()
                .filter(|u| cards[u.top()].stats().prizes >= 2)
                .count(),
            TheirPowerCount => (0..q.field.len())
                .filter(|&slot| self.power(1 - a, slot).is_some())
                .count(),
            TheirAllCounters => q.field.iter().map(|u| usize::from(u.damage / 10)).sum(),
            TheirSpecialCards => q.field.iter().map(special_count).sum(),
            OurDamagedCount => p.field.iter().filter(|u| u.damage > 0).count(),
            OurDamagedBenchCount => bench.iter().filter(|u| u.damage > 0).count(),
            OurBasicCards => ours.energy.len() - special_count(ours),
            OurSpecialCards => special_count(ours),
            OurBasicEnergyTypes => p
                .field
                .iter()
                .flat_map(|u| &u.energy)
                .fold(0u16, |bits, &id| match cards[id].kind {
                    Kind::Energy(e) => bits | (1 << e as u8),
                    _ => bits,
                })
                .count_ones() as usize,
            OurColored(ty) => typed(ours, ty),
            OurAllColored(ty) => field_typed(&p.field, ty),
            TheirAllColored(ty) => q
                .field
                .iter()
                .map(|u| special::typed_units(cards, &u.energy, self.holder(1 - a, u), ty))
                .sum(),
            BothTotalEnergy => {
                p.field.iter().map(|u| energy(a, u)).sum::<usize>()
                    + q.field.iter().map(|u| energy(1 - a, u)).sum::<usize>()
            }
            TheirPrizesTaken => 6 - q.prizes.len(),
            OurBenchHas(ty) => usize::from((1..p.field.len()).any(|i| self.of_type(a, i, ty))),
            OurBenchHasTera => usize::from(bench.iter().any(|u| cards[u.top()].stats().tera)),
            TheirFieldHas(ty) => {
                usize::from((0..q.field.len()).any(|i| self.of_type(1 - a, i, ty)))
            }
            SharedType => usize::from(p.field.iter().enumerate().any(|(i, u)| {
                let printed = cards[u.top()].stats().element;
                let secondary = self.secondary_type(a, i);
                (0..q.field.len()).any(|j| {
                    self.of_type(1 - a, j, printed)
                        || secondary.is_some_and(|e| self.of_type(1 - a, j, e))
                })
            })),
            BenchPartner(name) => usize::from(partner(name)),
            BenchPair(x, y) => usize::from(partner(x) && partner(y)),
            BenchDamagedPartner(name) => usize::from(
                bench
                    .iter()
                    .any(|u| u.damage > 0 && cards[u.top()].name == name),
            ),
            OurUndamaged => usize::from(ours.damage == 0),
            OurBenchAllDamaged => {
                usize::from(!bench.is_empty() && bench.iter().all(|u| u.damage > 0))
            }
            OurConditioned => usize::from(conditioned(ours)),
            OurPoisoned => usize::from(ours.status.poisoned),
            OurColoredAtLeast(ty, n) => usize::from(typed(ours, ty) >= usize::from(n)),
            OurAllColoredAtLeast(ty, n) => usize::from(field_typed(&p.field, ty) >= usize::from(n)),
            TheirEx => usize::from(defense.prizes >= 2),
            TheirTera => usize::from(defense.tera),
            TheirEvolution => usize::from(defense.evolves_from.is_some()),
            TheirStage(n) => {
                usize::from(defense.evolves_from.is_some() && defense.stage2 == (n == 2))
            }
            TheirType(ty) => usize::from(self.of_type(1 - a, 0, ty)),
            TheirResist(ty) => usize::from(defense.resistance == Some(ty)),
            TheirTool => usize::from(theirs.tool.is_some()),
            TheirPoisoned => usize::from(theirs.status.poisoned),
            TheirBurned => usize::from(theirs.status.burned),
            TheirConfused => usize::from(theirs.status.special == Some(Condition::Confused)),
            TheirConditioned => usize::from(conditioned(theirs)),
            PriorDamageKnockout => {
                usize::from(p.last_damage_ko > 0 && p.last_damage_ko + 1 == self.turn)
            }
            BehindOnPrizes => usize::from(p.prizes.len() > q.prizes.len()),
            TheirPrizesAtMost(n) => usize::from(q.prizes.len() <= usize::from(n)),
            TheirPrizesEqual(n) => usize::from(q.prizes.len() == usize::from(n)),
            OurPrizesEqual(n) => usize::from(p.prizes.len() == usize::from(n)),
            TheirHandAtMost(n) => usize::from(q.hand.len() <= usize::from(n)),
            OurDeckAtMost(n) => usize::from(p.deck.len() <= usize::from(n)),
            TheirBenchAtLeast(n) => usize::from(q.field.len() > usize::from(n)),
            TheirRetreatAtLeast(n) => usize::from(self.retreat(1 - a) >= usize::from(n)),
            TheirFreeRetreat => usize::from(self.retreat(1 - a) == 0),
            OurHpAtMost(hp) => usize::from(self.hp(a, 0).saturating_sub(ours.damage) <= hp),
            SameHand => usize::from(p.hand.len() == q.hand.len()),
            EmptyHand => usize::from(p.hand.is_empty()),
            SameEnergy => usize::from(energy(a, ours) == energy(1 - a, theirs)),
            MoreEnergy => usize::from(energy(a, ours) > energy(1 - a, theirs)),
            PlayedSupporter => usize::from(
                p.played
                    .iter()
                    .any(|&id| matches!(cards[id].kind,Kind::Trainer(t) if t.supporter())),
            ),
            StadiumPresent => usize::from(self.stadium.is_some()),
            OurStadium => usize::from(self.stadium.is_some_and(|(owner, _)| owner == a)),
            TheirCounters => return theirs.damage / 10,
            TheirActiveEnergy => energy(1 - a, theirs),
            TheirTotalEnergy => q.field.iter().map(|u| energy(1 - a, u)).sum(),
            TheirBench => q.field.len() - 1,
            TheirHand => q.hand.len(),
            TheirRetreat => self.retreat(1 - a),
            TheirConditions => [
                theirs.status.special.is_some(),
                theirs.status.poisoned,
                theirs.status.burned,
            ]
            .into_iter()
            .filter(|b| *b)
            .count(),
            OurEnergy => energy(a, ours),
            OurField => p.field.len(),
            OurBench => p.field.len() - 1,
            BothBenches => p.field.len() + q.field.len() - 2,
            BothActivesEnergy => energy(1 - a, theirs) + energy(a, ours),
            OurTools => p.field.iter().map(|u| u.tools().count()).sum(),
            OurPrizesTaken => 6 - p.prizes.len(),
            OurActiveDamaged => usize::from(ours.damage > 0),
            TheirActiveDamaged => usize::from(theirs.damage > 0),
            OurBenchDamaged => usize::from(p.field.iter().skip(1).any(|u| u.damage > 0)),
            OurTool => usize::from(ours.tool.is_some()),
            OurSpecial => usize::from(
                ours.energy
                    .iter()
                    .any(|&id| matches!(cards[id].kind, Kind::Special(_))),
            ),
        };
        n as u16
    }
    pub(super) fn armor(&self, a: usize, slot: usize) -> u16 {
        self.link_defense(a, slot)
            + 30 * u16::from(self.seats[a].trainer.jasmine && self.current() != a)
            + 30 * self.seats[a].trainer.iron_defender
                * u16::from(self.current() != a && self.of_type(a, slot, Element::Metal))
            + if let Some(Power::Armor(n)) = self.power(a, slot) {
                n
            } else {
                0
            }
    }
}
