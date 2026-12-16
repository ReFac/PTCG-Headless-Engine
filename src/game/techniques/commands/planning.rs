//! A deck inspection never lends out the deck order. For a reorder, each
//! selection fixes one position from the top. The uncommitted cards remain
//! in their physical zone throughout the decision.
use super::*;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum InspectDeck {
    Reorder(bool, usize, usize),
    ChooseDeck,
    Stack(usize),
    EnemyShuffle,
    Discard,
    Bottom,
    CollectOrDraw(usize),
    MillThree,
    RecoverMilled(usize),
    HandTools,
}
use InspectDeck::*;

impl Game<'_> {
    pub(in crate::game) fn inspected_cards(&self, plan: InspectDeck) -> Vec<Id> {
        let a = self.current();
        let (owner, n) = match plan {
            Reorder(enemy, n, _) => (a ^ usize::from(enemy), n),
            EnemyShuffle => (1 - a, 1),
            Discard | Bottom => (a, 1),
            CollectOrDraw(n) => (a, n),
            _ => return vec![],
        };
        self.seats[owner]
            .deck
            .iter()
            .rev()
            .copied()
            .take(n)
            .collect()
    }
    pub(super) fn plan_start(&mut self, plan: InspectDeck) {
        if plan == MillThree {
            let a = self.current();
            let n = 3.min(self.seats[a].deck.len());
            self.mill_top(a, n);
            self.choose_command(Plan(RecoverMilled(n)));
        } else {
            self.choose_command(Plan(plan))
        }
    }
    pub(super) fn plan_choices(
        &self,
        plan: InspectDeck,
        add: &mut impl FnMut(usize, usize),
    ) -> bool {
        let a = self.current();
        let p = &self.seats[a];
        match plan {
            ChooseDeck => {
                add(a, 0);
                add(1 - a, 0)
            }
            Reorder(enemy, n, fixed) => {
                let q = &self.seats[a ^ usize::from(enemy)];
                for i in fixed..q.deck.len().min(n) {
                    add(0, i)
                }
            }
            Stack(fixed) => {
                // Search arbitrary cards by identity, never by future position.
                for id in p.deck[..p.deck.len() - fixed]
                    .iter()
                    .copied()
                    .collect::<BTreeSet<_>>()
                {
                    add(0, id)
                }
            }
            EnemyShuffle | Discard | Bottom => {
                add(0, 0);
                return true;
            }
            CollectOrDraw(_) => {
                add(0, 0);
                add(0, 1)
            }
            RecoverMilled(n) => {
                if !self.recovery_locked(a) {
                    for i in p.discard.len() - n..p.discard.len() {
                        add(0, i)
                    }
                }
            }
            HandTools => add(0, 0),
            MillThree => unreachable!(),
        }
        false
    }
    pub(super) fn plan_finish(&mut self, plan: InspectDeck, choice: Option<(usize, usize)>) {
        let a = self.current();
        let b = 1 - a;
        let Some((slot, index)) = choice else { return };
        match plan {
            ChooseDeck => self.choose_command(Plan(Reorder(slot == b, 3, 0))),
            Reorder(enemy, n, fixed) => {
                let deck = &mut self.seats[a ^ usize::from(enemy)].deck;
                let top = deck.len() - 1;
                deck.swap(top - index, top - fixed);
                if fixed + 2 < n.min(deck.len()) {
                    self.choose_command(Plan(Reorder(enemy, n, fixed + 1)))
                }
            }
            Stack(fixed) => {
                let deck = &mut self.seats[a].deck;
                let end = deck.len() - fixed;
                let j = deck[..end].iter().position(|&x| x == index).unwrap();
                deck.swap(j, end - 1);
                if fixed == 0 && end > 1 {
                    self.choose_command(Plan(Stack(1)))
                } else {
                    deck[..end - 1].shuffle(&mut self.rng)
                }
            }
            EnemyShuffle => self.seats[b].deck.shuffle(&mut self.rng),
            Bottom | Discard => {
                let p = &mut self.seats[a];
                if let Some(id) = p.deck.pop() {
                    if plan == Discard {
                        p.discard.push(id)
                    } else {
                        p.deck.insert(0, id)
                    }
                }
            }
            CollectOrDraw(n) => {
                if index == 0 {
                    let p = &mut self.seats[a];
                    let first = p.deck.len().saturating_sub(n);
                    p.hand.extend(p.deck.drain(first..).rev());
                } else {
                    self.mill_top(a, n);
                    self.seats[a].draw(n);
                }
            }
            RecoverMilled(_) => {
                let p = &mut self.seats[a];
                let id = p.discard.remove(index);
                p.public_picks.push(id);
                p.hand.push(id);
            }
            HandTools => {
                let p = &mut self.seats[b];
                p.hand.retain(|&id| {
                    if Filter::ItemOrTool.accepts(&self.catalog.cards[id]) {
                        p.discard.push(id);
                        false
                    } else {
                        true
                    }
                });
            }
            MillThree => unreachable!(),
        }
    }
}
