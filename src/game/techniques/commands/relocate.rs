//! Reassignments are bounded by the original inventory. A newly received
//! card or counter cannot be moved indefinitely within the same attack.
use super::*;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Shift {
    Energy(bool, Option<Element>),
    Counters,
    EnergyPicks(bool, Option<Element>, [u8; 9]),
    CounterPicks([u16; 9]),
    Salvo([u8; 9]),
    Lightning(usize),
    Elements,
}
use Shift::*;
impl Game<'_> {
    fn supply_mask(&self, a: usize, slot: usize, index: usize, ty: Element) -> usize {
        let u = &self.seats[a].field[slot];
        special::typed_card_units(
            &self.catalog.cards,
            &u.energy,
            u.energy[index],
            self.holder(a, u),
            ty,
        )
    }
    // Build all physically distinct maximal Fire/Water/Lightning payments,
    // allowing one multi-unit wildcard to satisfy multiple requirements.
    pub(in crate::game) fn elemental_payments(&self) -> Vec<Vec<usize>> {
        let a = self.current();
        let u = &self.seats[a].field[0];
        let mut plans = BTreeSet::from([Vec::new()]);
        for ty in [Element::Fire, Element::Water, Element::Lightning] {
            let mut next = plans.clone();
            for plan in &plans {
                for i in 0..u.energy.len() {
                    let used = plan.iter().filter(|&&idx| idx == i).count();
                    if self.supply_mask(a, 0, i, ty) > used {
                        let mut payment = plan.clone();
                        payment.push(i);
                        payment.sort_unstable();
                        next.insert(payment);
                    }
                }
            }
            plans = next
        }
        let max = plans.iter().map(Vec::len).max().unwrap_or(0);
        plans
            .into_iter()
            .filter(|p| p.len() == max)
            .map(|mut p| {
                p.dedup();
                p
            })
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }
    pub(super) fn shift_start(&mut self, s: Shift) {
        let a = self.current();
        let b = 1 - a;
        let plan = match s {
            Energy(enemy, ty) => {
                let units = &self.seats[if enemy { b } else { a }].field;
                let counts =
                    std::array::from_fn(|i| units.get(i).map_or(0, |u| u.energy.len() as u8));
                EnergyPicks(enemy, ty, counts)
            }
            Counters => {
                if !self.stopped(b, 0) {
                    self.seats[b].field[0].status.apply(Condition::Confused)
                }
                let units = &self.seats[b].field;
                CounterPicks(std::array::from_fn(|i| {
                    units.get(i).map_or(0, |u| u.damage / 10)
                }))
            }
            _ => s,
        };
        self.choose_command(Relocate(plan))
    }
    pub(super) fn shift_choices(&self, s: Shift, add: &mut impl FnMut(usize, usize)) -> bool {
        let a = self.current();
        let b = 1 - a;
        match s {
            EnergyPicks(enemy, ty, counts) => {
                let owner = if enemy { b } else { a };
                let field = &self.seats[owner].field;
                for (i, u) in field.iter().enumerate() {
                    if enemy && self.stopped(owner, i) {
                        continue;
                    }
                    for (j, &id) in u.energy.iter().take(counts[i] as usize).enumerate() {
                        if ty.is_some_and(|t| self.supply_mask(owner, i, j, t) == 0) {
                            continue;
                        }
                        for (k, v) in field.iter().enumerate() {
                            if i != k
                                && (!enemy || !self.stopped(owner, k))
                                && self.holder(owner, v).allows(&self.catalog.cards[id])
                            {
                                // Encode (source, attachment) in the index, target in slot.
                                add(k, j * 9 + i)
                            }
                        }
                    }
                }
                return !enemy;
            }
            CounterPicks(counts) => {
                let field = &self.seats[b].field;
                for (i, &count) in counts.iter().take(field.len()).enumerate() {
                    if count == 0 || self.stopped(b, i) {
                        continue;
                    }
                    for k in 0..field.len() {
                        if k != i && !self.stopped(b, k) && !self.counter_protected(b, k) {
                            add(k, i)
                        }
                    }
                }
                return true;
            }
            Salvo(_) => {
                for i in 0..self.seats[b].field.len() {
                    add(i, 0)
                }
            }
            Lightning(_) => {
                for (i, u) in self.seats[a].field.iter().enumerate() {
                    for j in 0..u.energy.len() {
                        if self.supply_mask(a, i, j, Element::Lightning) > 0 {
                            add(i, j)
                        }
                    }
                }
            }
            Elements => {
                for i in 0..self.elemental_payments().len() {
                    add(0, i)
                }
            }
            _ => unreachable!(),
        }
        false
    }
    pub(super) fn shift_finish(&mut self, s: Shift, choice: Option<(usize, usize)>) {
        let Some((slot, index)) = choice else { return };
        let a = self.current();
        let b = 1 - a;
        match s {
            EnergyPicks(enemy, ty, mut counts) => {
                let field = &mut self.seats[if enemy { b } else { a }].field;
                let src = index % 9;
                let id = field[src].energy.remove(index / 9);
                field[slot].energy.push(id);
                counts[src] -= 1;
                if !enemy {
                    self.choose_command(Relocate(EnergyPicks(enemy, ty, counts)))
                }
            }
            CounterPicks(mut counts) => {
                self.seats[b].field[index].damage -= 10;
                self.seats[b].field[slot].damage += 10;
                counts[index] -= 1;
                self.choose_command(Relocate(CounterPicks(counts)))
            }
            Salvo(mut counts) => {
                counts[slot] += 1;
                if counts.iter().sum::<u8>() < 6 {
                    return self.choose_command(Relocate(Salvo(counts)));
                }
                for (i, n) in counts.into_iter().enumerate() {
                    if n > 0 {
                        self.strike_damage(i, 20 * u16::from(n), true)
                    }
                }
            }
            Lightning(n) => {
                let k = self.supply_mask(a, slot, index, Element::Lightning);
                self.discard_for_attack(slot, index);
                if k < n {
                    self.choose_command(Relocate(Lightning(n - k)))
                }
            }
            Elements => {
                let indices = self.elemental_payments().swap_remove(index);
                for i in indices.into_iter().rev() {
                    self.discard_for_attack(0, i)
                }
            }
            _ => unreachable!(),
        }
    }
}
