//! From the registered list, independent of shuffled card locations.
use crate::cards::{Card, Effect, Element, Kind};

pub struct DeckPlan {
    ids: Vec<usize>,
    priorities: Vec<f32>,
    pub(super) hand_fuel: Option<(usize, Element, u16)>,
}

impl DeckPlan {
    pub fn for_actor(g: &crate::Game<'_>) -> Self {
        Self::new(&g.catalog().cards, g.public_decklists()[g.actor()])
    }
    pub fn new(cards: &[Card], ids: &[usize]) -> Self {
        let mut ids = ids.to_vec();
        ids.sort_unstable();
        let mut priorities = vec![0f32; cards.len()];
        let mut pokemon = Vec::new();
        let mut fuel = [false; 10];
        fuel[Element::Colorless as usize] = true;
        for &id in &ids {
            match &cards[id].kind {
                Kind::Pokemon(_) if pokemon.last() != Some(&id) => pokemon.push(id),
                Kind::Energy(e) => fuel[*e as usize] = true,
                _ => (),
            }
        }
        for &id in &pokemon {
            let s = cards[id].stats();
            let n = ids.iter().filter(|&&c| c == id).count() as f32;
            let attack = s
                .attacks
                .iter()
                .map(|a| {
                    let fit = if a.cost.iter().all(|&e| fuel[e as usize]) {
                        1.
                    } else {
                        0.38
                    };
                    let base = (a.damage as f32 / 190.).clamp(0.28, 1.35);
                    base * fit / (0.75 + 0.13 * a.cost.len() as f32)
                })
                .fold(0., f32::max);
            priorities[id] = (0.16 * n + 0.41 * attack + f32::from(s.hp) / 1050.).min(1.);
        }
        // The basic and middle stage enable the same line, even when their
        // own attacks are poor. Keep different printings separate in play.
        for _ in 0..2 {
            for &id in &pokemon {
                if let Some(from) = &cards[id].stats().evolves_from {
                    for &base in &pokemon {
                        if cards[base].name == *from {
                            priorities[base] = priorities[base].max(0.94 * priorities[id]);
                        }
                    }
                }
            }
        }
        // Identify an evolution line by the cost and damage rule, across printings.
        let hand_fuel = pokemon.iter().find_map(|&id| {
            let s = cards[id].stats();
            s.evolves_from.as_ref()?;
            s.attacks
                .iter()
                .find_map(|m| match (m.effect, m.cost.as_slice()) {
                    (Effect::HandFuel(n), &[e]) if n > 0 && e != Element::Colorless => {
                        Some((id, e, n))
                    }
                    _ => None,
                })
        });
        Self {
            ids,
            priorities,
            hand_fuel,
        }
    }
    pub fn ids(&self) -> &[usize] {
        &self.ids
    }
    pub fn priority(&self, id: usize) -> f32 {
        self.priorities.get(id).copied().unwrap_or(0.)
    }
}
