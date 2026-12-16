//! A venue's activated effect is distinct from playing the Stadium.
use super::*;

impl Game<'_> {
    fn venue_cost(&self, v: Stadium, id: Id) -> bool {
        let c = &self.catalog.cards[id];
        match v {
            Stadium::Academy => true,
            Stadium::CyclingRoad => basic_energy(c),
            Stadium::MoonlitHill => matches!(c.kind, Kind::Energy(Element::Psychic)),
            _ => unreachable!(),
        }
    }
    fn tree_eligible(&self, u: &Unit) -> bool {
        self.turn > 2 && self.turn > u.entered && self.catalog.cards[u.top()].basic()
    }
    pub(in crate::game) fn available_venue_action(&self) -> bool {
        let a = self.actor;
        let p = &self.seats[a];
        let v = self.venue().unwrap();
        match v {
            Stadium::GrandTree => {
                self.venue_for(a) == Some(v)
                    && !p.deck.is_empty()
                    && p.field.iter().any(|u| self.tree_eligible(u))
            }
            Stadium::MoonlitHill if self.venue_for(a) != Some(v) || !self.healable(a) => false,
            Stadium::CyclingRoad if p.deck.is_empty() => false,
            _ => p.hand.iter().any(|&id| self.venue_cost(v, id)),
        }
    }
    pub(in crate::game) fn open_venue_action(&mut self, v: Stadium) {
        self.trainer_step(Stage::Venue(v, None));
    }
    pub(super) fn venue_options(
        &self,
        v: Stadium,
        first: Option<usize>,
        out: &mut Vec<Action>,
    ) -> bool {
        let p = &self.seats[self.actor];
        if v != Stadium::GrandTree {
            out.extend(
                unique(&p.hand)
                    .filter(|&(_, id)| self.venue_cost(v, id))
                    .map(|(i, _)| resolve(0, i)),
            );
            return false;
        }
        let cards = &self.catalog.cards;
        let mut ids = p.deck.clone();
        ids.sort_unstable();
        ids.dedup();
        for (j, u) in p.field.iter().enumerate() {
            let eligible = if let Some(slot) = first {
                j == slot
            } else {
                self.tree_eligible(u)
            };
            if !eligible {
                continue;
            }
            for &id in &ids {
                if let Kind::Pokemon(stats) = &cards[id].kind {
                    if self.venue_for(self.actor).is_some()
                        && self.can_enter_normally(&cards[id])
                        && stats.stage2 == first.is_some()
                        && stats.evolves_from.as_ref() == Some(&cards[u.top()].name)
                    {
                        out.push(resolve(j, id));
                    }
                }
            }
        }
        true
    }
    pub(super) fn resolve_venue(
        &mut self,
        v: Stadium,
        first: Option<usize>,
        choice: Option<(usize, usize)>,
    ) {
        let a = self.actor;
        let preserve = self.has_link(1 - a, Link::PoisonSac);
        let p = &mut self.seats[a];
        if v == Stadium::GrandTree {
            if let Some((j, id)) = choice {
                p.deck.remove(p.deck.iter().position(|&i| i == id).unwrap());
                // These evolutions come from the deck. Abilities requiring play
                // from the hand, including on-evolution triggers, do not apply.
                let u = &mut p.field[j];
                u.stack.push(id);
                u.entered = self.turn;
                u.used = false;
                u.status.on_evolution(preserve);
                if first.is_none() && !p.deck.is_empty() {
                    return self.trainer_step(Stage::Venue(v, Some(j)));
                }
            }
            p.deck.shuffle(&mut self.rng);
        } else {
            let id = p.hand.remove(choice.unwrap().1);
            if v == Stadium::Academy {
                p.deck.push(id)
            } else {
                p.discard.push(id);
                if v == Stadium::CyclingRoad {
                    p.draw(1)
                } else {
                    for j in 0..self.seats[a].field.len() {
                        if self.can_heal(a, j) {
                            self.seats[a].field[j].heal(30, self.turn)
                        }
                    }
                }
            }
        }
        self.trainer_done();
    }
}
