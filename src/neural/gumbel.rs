//! Gumbel top-k root proposals followed by sequential halving. No node,
//! action index or rollout state from a sampled world survives resampling.
use rand::{distributions::Open01, Rng};

struct Arm {
    index: usize,
    proposal: f32,
    total: f32,
}

impl Arm {
    fn score(&self, visits: usize) -> f32 {
        if visits == 0 {
            self.proposal
        } else {
            // Values are already bounded in [-1,1]. Use a fixed scale to
            // avoid amplifying a tiny min/max spread between tied lines.
            self.proposal + (50. + visits as f32) * (self.total / visits as f32)
        }
    }
}

fn minimum_cost(mut width: usize) -> usize {
    let mut cost = 0;
    while width > 1 {
        cost += width;
        width = width.div_ceil(2);
    }
    cost
}

pub(super) fn select<R: Rng, W>(
    scores: &[f32],
    width: usize,
    mut budget: usize,
    rng: &mut R,
    mut sample: impl FnMut(&mut R) -> Option<W>,
    mut evaluate: impl FnMut(&W, usize) -> f32,
) -> usize {
    let fallback = super::best(scores.iter().copied());
    let mut arms: Vec<_> = scores
        .iter()
        .enumerate()
        .filter(|&(_, s)| *s >= scores[fallback] - 16.)
        .map(|(index, s)| {
            let u: f32 = rng.sample(Open01);
            Arm {
                index,
                proposal: s - (-u.ln()).ln(),
                total: 0.,
            }
        })
        .collect();
    let sort = |arms: &mut [Arm], n| arms.sort_by(|a, b| b.score(n).total_cmp(&a.score(n)));
    sort(&mut arms, 0);
    arms.truncate(width.min(budget));
    while minimum_cost(arms.len()) > budget {
        arms.pop();
    }
    if arms.len() < 2 {
        return fallback;
    }

    // Spend only complete rounds. Even the last two arms get exactly
    // the same number of visits in exactly the same hidden worlds.
    let mut visits = 0;
    while arms.len() > 1 {
        let k = arms.len();
        let next = k.div_ceil(2);
        let phases = k.next_power_of_two().ilog2() as usize;
        let allocation = (budget / phases).max(k).min(budget - minimum_cost(next));
        for _ in 0..allocation / k {
            let Some(world) = sample(rng) else {
                if visits == 0 {
                    return fallback;
                }
                sort(&mut arms, visits);
                return arms[0].index;
            };
            for a in &mut arms {
                a.total += evaluate(&world, a.index);
            }
            budget -= k;
            visits += 1;
        }
        sort(&mut arms, visits);
        arms.truncate(next);
    }
    arms[0].index
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;
    use rand_chacha::ChaCha8Rng;
    use std::collections::BTreeSet;

    #[test]
    fn halving_never_exceeds_budget_or_gives_a_finalist_an_extra_world() {
        let mut rng = ChaCha8Rng::seed_from_u64(29);
        for width in 2..=12 {
            for budget in 0..=256 {
                let mut worlds = 0usize;
                let mut trials = vec![];
                let winner = select(
                    &[0.; 17],
                    width,
                    budget,
                    &mut rng,
                    |_| {
                        worlds += 1;
                        Some(worlds)
                    },
                    |&world, arm| {
                        trials.push((world, arm));
                        arm as f32 / 16.
                    },
                );
                assert!(trials.len() <= budget);
                assert!(budget - trials.len() <= 1);
                let mut previous: BTreeSet<_> = (0..17).collect();
                for batch in trials.chunk_by(|x, y| x.0 == y.0) {
                    let active: BTreeSet<_> = batch.iter().map(|x| x.1).collect();
                    assert!(active.is_subset(&previous));
                    assert!(active.contains(&winner));
                    assert_eq!(active.len(), batch.len());
                    assert!((2..=width).contains(&active.len()));
                    previous = active;
                }
                if budget >= 2 {
                    assert_eq!(previous.len(), 2);
                }
            }
        }
    }

    #[test]
    fn unavailable_beliefs_fall_back_without_simulating_a_real_deal() {
        let mut rng = ChaCha8Rng::seed_from_u64(3);
        let choice = select(
            &[1., 0., -3.],
            3,
            16,
            &mut rng,
            |_| None::<()>,
            |_, _| unreachable!(),
        );
        assert_eq!(choice, 0);
    }

    #[test]
    fn masked_moves_are_never_proposed_and_noise_is_seeded() {
        let run = |seed| {
            let mut rng = ChaCha8Rng::seed_from_u64(seed);
            select(
                &[0., -100., 0., 0., 0.],
                2,
                16,
                &mut rng,
                |_| Some(()),
                |_, idx| {
                    assert_ne!(idx, 1);
                    0.
                },
            )
        };
        let draws: Vec<_> = (0..64).map(run).collect();
        assert_eq!(draws, (0..64).map(run).collect::<Vec<_>>());
        assert_eq!(draws.iter().collect::<BTreeSet<_>>().len(), 4);
    }
}
