//! Closed-list posterior for PIMC (Alphamon §4.2, Eq. 4).
//! No game reference, opponent registration, hidden-zone IDs or live RNG.
use crate::{
    cards::{Card, Id, Kind},
    Catalog, Deck,
};
use rand::{seq::SliceRandom, Rng};
use std::{collections::BTreeMap, sync::Arc};

const PRIMARY: usize = 40;
type Registration = (Vec<Id>, usize);

/// One observation per training registration. Identical lists retain their
/// multiplicity. The pool and the reveal multiset must use the same catalog.
pub struct DeckBelief {
    cards: Arc<[Card]>,
    limits: BTreeMap<String, usize>,
    primary: Vec<Registration>,
    lists: Vec<Registration>,
}

impl DeckBelief {
    /// Supply regional training lists only. The caller owns train/test splits.
    pub fn new(c: &Catalog, decks: &[Deck]) -> Result<Self, String> {
        c.standard_region().ok_or("expected a regional catalog")?;
        if decks.is_empty() {
            return Err("empty deck belief".into());
        }
        let mut counts = BTreeMap::new();
        for deck in decks {
            let mut ids = c.expand(deck)?;
            ids.sort_unstable();
            *counts.entry(ids).or_default() += 1;
        }
        let mut lists: Vec<Registration> = counts.into_iter().collect();
        // Stable tie break by sorted card IDs, independent of import order.
        lists.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
        Ok(Self {
            primary: representatives(&lists),
            cards: Arc::clone(&c.cards),
            limits: c.environment().limits.clone(),
            lists,
        })
    }

    pub(super) fn compatible(&self, c: &Catalog) -> bool {
        Arc::ptr_eq(&self.cards, &c.cards) && self.limits == c.environment().limits
    }

    pub(super) fn draw(&self, revealed: &[Id], rng: &mut impl Rng) -> Option<Vec<Id>> {
        if revealed.len() > 60 {
            return None;
        }
        let mut known = revealed.to_vec();
        known.sort_unstable();
        // Consult all observed lists only if no representative is feasible.
        for block in [&self.primary, &self.lists] {
            let weight = |(ids, count): &Registration| *count * usize::from(contains(ids, &known));
            if let Ok((ids, _)) = block.choose_weighted(rng, weight) {
                return Some(ids.clone());
            }
        }
        self.complete(known, rng)
    }

    // The paper does not specify its co-occurrence estimator. Use a mixture
    // of observed lists, with a vote for each shared card and each shared
    // unordered pair. A unit pseudocount covers entirely unseen cards.
    fn complete(&self, known: Vec<Id>, rng: &mut impl Rng) -> Option<Vec<Id>> {
        let mut out = Vec::with_capacity(60);
        for id in known {
            if !self.can_add(&out, id) {
                return None;
            }
            out.push(id);
        }
        let mut distinct = out.clone();
        distinct.dedup();
        let (donor, _) = self
            .lists
            .choose_weighted(rng, |(ids, count)| {
                let k = distinct
                    .iter()
                    .filter(|id| ids.binary_search(id).is_ok())
                    .count();
                *count * (1 + k * (k + 1) / 2)
            })
            .ok()?;
        let mut pool = donor.clone();
        for id in &out {
            if let Some(i) = pool.iter().position(|x| x == id) {
                pool.swap_remove(i);
            }
        }
        pool.shuffle(rng);
        if !out.iter().any(|&id| self.cards[id].basic()) {
            if out.len() == 60 {
                return None;
            }
            let i = pool
                .iter()
                .position(|&id| self.cards[id].basic() && self.can_add(&out, id))?;
            out.push(pool.swap_remove(i));
        }
        for id in pool {
            if out.len() == 60 {
                break;
            }
            if self.can_add(&out, id) {
                out.push(id);
            }
        }
        out.sort_unstable();
        (out.len() == 60).then_some(out)
    }

    // Mirror Catalog::expand on partial lists. Copy limits are shared by
    // different printings, and the four-copy rule also spans different sets
    // of attacks with the same name.
    fn can_add(&self, out: &[Id], id: Id) -> bool {
        let Some(card) = self.cards.get(id) else {
            return false;
        };
        let existing = || out.iter().map(|&i| &self.cards[i]);
        (!card.ace() || !existing().any(Card::ace))
            && (matches!(card.kind, Kind::Energy(_))
                || existing().filter(|c| c.name == card.name).count() < 4)
            && self
                .limits
                .get(&card.id)
                .is_none_or(|&max| existing().filter(|c| c.id == card.id).count() < max)
    }
}

// The tournament split removes exact duplicates. Use actual registrations
// as archetype centers rather than taking the first 40 by catalog order.
// Greedy weighted farthest-first, then count all registrations by nearest
// center. Distance is the number of substitutions, including repeat copies.
fn representatives(lists: &[Registration]) -> Vec<Registration> {
    if lists.len() <= PRIMARY {
        return lists.to_vec();
    }
    let mut centers = Vec::with_capacity(PRIMARY);
    let mut nearest = vec![(61usize, 0); lists.len()];
    for k in 0..PRIMARY {
        let i = (0..lists.len())
            .rev()
            .max_by_key(|&i| nearest[i].0 * lists[i].1)
            .unwrap();
        let center = &lists[i].0;
        for ((ids, _), best) in lists.iter().zip(&mut nearest) {
            let mut rest = ids.as_slice();
            let mut changes = 0;
            for card in center {
                while rest.first().is_some_and(|x| x < card) {
                    rest = &rest[1..];
                }
                if rest.first() == Some(card) {
                    rest = &rest[1..];
                } else {
                    changes += 1;
                }
            }
            if changes < best.0 {
                *best = (changes, k);
            }
        }
        centers.push((center.clone(), 0));
    }
    for ((_, k), (_, count)) in nearest.into_iter().zip(lists) {
        centers[k].1 += count;
    }
    centers
}

fn contains(ids: &[Id], known: &[Id]) -> bool {
    let mut remaining = ids.iter();
    known.iter().all(|id| remaining.any(|card| card == id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;
    use rand_chacha::ChaCha8Rng;
    use std::sync::OnceLock;

    fn catalog() -> &'static Catalog {
        static C: OnceLock<Catalog> = OnceLock::new();
        C.get_or_init(|| Catalog::standard("en", Default::default()).unwrap())
    }

    fn deck(basic: &str, n: usize) -> Deck {
        Deck::from([(basic.into(), n), ("sve-2".into(), 60 - n)])
    }

    #[test]
    fn physical_copy_conditioning_and_duplicate_registration_weights() {
        let c = catalog();
        let id = c.deck_index("sv5-44").unwrap();
        let mut lists = vec![deck("sv5-44", 1); 3];
        lists.push(deck("sv5-44", 2));
        let belief = DeckBelief::new(c, &lists).unwrap();
        lists.reverse();
        let reversed = DeckBelief::new(c, &lists).unwrap();
        let mut rng = ChaCha8Rng::seed_from_u64(72);
        let mut replay = rng.clone();
        let mut two = 0;
        for _ in 0..1024 {
            let ids = belief.draw(&[id], &mut rng).unwrap();
            assert_eq!(ids, reversed.draw(&[id], &mut replay).unwrap());
            two += usize::from(contains(&ids, &[id, id]));
        }
        assert!((200..315).contains(&two));
        assert!(contains(
            &belief.draw(&[id, id], &mut rng).unwrap(),
            &[id, id]
        ));
    }

    #[test]
    fn falls_back_to_tail_before_constructing_an_unseen_list() {
        let c = catalog();
        let basics: Vec<_> = c
            .cards
            .iter()
            .filter(|card| card.basic() && !card.ace())
            .take(PRIMARY + 1)
            .map(|card| deck(&card.id, 1))
            .collect();
        let mut registrations = basics.clone();
        registrations.extend_from_slice(&basics[..PRIMARY]);
        let belief = DeckBelief::new(c, &registrations).unwrap();
        let mut rng = ChaCha8Rng::seed_from_u64(9);
        assert_eq!(belief.primary.len(), PRIMARY);
        assert_eq!(
            belief.primary.iter().map(|x| x.1).sum::<usize>(),
            registrations.len()
        );
        let tail = &belief.lists[PRIMARY].0;
        let id = *tail.iter().find(|&&id| c.cards[id].basic()).unwrap();
        for _ in 0..32 {
            assert!(!belief.draw(&[], &mut rng).unwrap().contains(&id));
            assert_eq!(belief.draw(&[id], &mut rng).as_ref(), Some(tail));
        }
    }

    #[test]
    fn unseen_combination_favors_cards_registered_together() {
        let c = catalog();
        let basic: Vec<_> = c
            .cards
            .iter()
            .filter(|card| card.basic() && !card.ace())
            .take(4)
            .map(|card| &card.id)
            .collect();
        let a = Deck::from([
            (basic[0].clone(), 1),
            (basic[1].clone(), 1),
            ("sve-2".into(), 58),
        ]);
        let b = Deck::from([(basic[2].clone(), 1), ("sve-3".into(), 59)]);
        let belief = DeckBelief::new(c, &[a, b]).unwrap();
        let known = [0, 1, 3].map(|n| c.deck_index(basic[n]).unwrap());
        let marker = c.deck_index("sve-2").unwrap();
        let mut rng = ChaCha8Rng::seed_from_u64(19);
        let mut hits = 0;
        for _ in 0..1024 {
            let ids = belief.draw(&known, &mut rng).unwrap();
            assert!(contains(&ids, &known));
            hits += usize::from(ids.contains(&marker));
        }
        // Two singles and their pair plus the same baseline as the other list.
        assert!((750..885).contains(&hits));
    }

    #[test]
    fn completion_is_legal_or_fails_closed() {
        let c = catalog();
        let belief = DeckBelief::new(c, &[deck("sv5-44", 1)]).unwrap();
        let mut rng = ChaCha8Rng::seed_from_u64(93);
        let unseen = c.deck_index("sv9-30").unwrap();
        let ace = c.cards.iter().position(Card::ace).unwrap();
        let observed = [unseen, ace, unseen];
        let result = belief.draw(&observed, &mut rng).unwrap();
        assert!(result.is_sorted());
        let mut converted = Deck::new();
        for &id in &result {
            *converted.entry(c.deck_key(id).to_owned()).or_default() += 1;
        }
        assert_eq!(converted[c.deck_key(unseen)], 2);
        assert_eq!(converted[c.deck_key(ace)], 1);
        c.validate(&converted).unwrap();
        let energy = c.deck_index("sve-2").unwrap();
        for impossible in [
            vec![unseen; 5],
            vec![ace; 2],
            vec![energy; 60],
            vec![energy; 61],
            vec![usize::MAX],
        ] {
            assert_eq!(belief.draw(&impossible, &mut rng), None);
        }
    }

    #[test]
    fn incompatible_catalogs_and_invalid_registrations_are_rejected() {
        let c = catalog();
        let mut env = crate::Environment::default();
        env.limits.insert("sv5-44".into(), 1);
        let limited = Catalog::standard("en", env).unwrap();
        let belief = DeckBelief::new(&limited, &[deck("sv5-44", 1)]).unwrap();
        assert!(belief.compatible(&limited));
        assert!(!belief.compatible(c));
        assert!(DeckBelief::new(c, &[]).is_err());
        assert!(DeckBelief::new(&limited, &[deck("sv5-44", 2)]).is_err());
        let foreign = serde_json::from_str(include_str!("../../../decks/zh-CN-fire.json")).unwrap();
        assert!(DeckBelief::new(c, &[foreign]).is_err());
        let mut rng = ChaCha8Rng::seed_from_u64(47);
        let id = limited.deck_index("sv5-44").unwrap();
        assert_eq!(belief.draw(&[id, id], &mut rng), None);
    }
}
