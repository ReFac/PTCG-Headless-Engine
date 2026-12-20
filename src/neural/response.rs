//! Paired root search using a regional reply model. The policy prior is
//! deterministic; only the belief sampler consumes the independent search RNG.
use super::{rival::Rival, search::best, LeafMode, Master};
use std::path::Path;

impl Master {
    /// Enable the four-turn response controller. Load the planning teacher
    /// and its compatible distilled value head before calling this method.
    pub fn install_response(&mut self, file: &Path) -> Result<(), String> {
        let region = self
            .league
            .as_ref()
            .and_then(|m| m.region())
            .ok_or("missing regional policy")?;
        let model = Rival::load(file, region)?;
        self.set_leaf_mode(LeafMode::Distilled)?;
        self.response = Some(Box::new(model));
        Ok(())
    }
}

fn minimum(mut k: usize) -> usize {
    let mut cost = 0;
    while k > 1 {
        cost += k;
        k = k.div_ceil(2);
    }
    cost
}

/// Never compare candidates sampled on different hidden deals. Reserve one
/// complete visit for each future round, then spend only whole batches.
pub(super) fn select<W>(
    scores: &[f32],
    budget: usize,
    sample: impl FnMut() -> Option<W>,
    eval: impl FnMut(&W, usize) -> f32,
) -> usize {
    weighted(scores, budget, 0., Vec::truncate, sample, eval)
}

pub(super) fn weighted<W>(
    scores: &[f32],
    budget: usize,
    prior_floor: f32,
    screen: impl FnOnce(&mut Vec<usize>, usize),
    sample: impl FnMut() -> Option<W>,
    mut eval: impl FnMut(&W, usize) -> f32,
) -> usize {
    weighted_recorded(
        scores,
        (budget, 0),
        prior_floor,
        screen,
        sample,
        |w, i| Some(eval(w, i)),
        None,
    )
}

pub(super) fn weighted_recorded<W>(
    scores: &[f32],
    (mut budget, reserved): (usize, usize),
    prior_floor: f32,
    screen: impl FnOnce(&mut Vec<usize>, usize),
    mut sample: impl FnMut() -> Option<W>,
    mut eval: impl FnMut(&W, usize) -> Option<f32>,
    record: Option<&mut Vec<(usize, f32)>>,
) -> usize {
    let (width, prior) = match budget {
        0..=63 => (6, 0.015),
        64..=159 => (9, 0.011),
        160..=511 => (12, 0.009),
        _ => (16, 0.004),
    };
    budget = budget.saturating_sub(reserved);
    let prior = prior_floor.max(prior);
    let fallback = best(scores.iter().copied());
    let mut order: Vec<_> = (0..scores.len()).filter(|&i| scores[i] > -90.).collect();
    order.sort_by(|&a, &b| scores[b].total_cmp(&scores[a]));
    screen(&mut order, width);
    while minimum(order.len()) > budget {
        order.pop();
    }
    if order.len() < 2 {
        return fallback;
    }
    let mut values = vec![0.; scores.len()];
    let mut visits = 0;
    while order.len() > 1 {
        let k = order.len();
        let phases = k.next_power_of_two().ilog2() as usize;
        let survivors = k.div_ceil(2);
        let rounds = (budget / phases).max(k).min(budget - minimum(survivors)) / k;
        for _ in 0..rounds {
            let Some(w) = sample() else {
                return if visits == 0 { fallback } else { order[0] };
            };
            for &i in &order {
                let Some(v) = eval(&w, i) else {
                    return if visits == 0 { fallback } else { order[0] };
                };
                values[i] += v;
            }
            visits += 1;
            budget -= k;
        }
        let rank = |i: usize| values[i] / visits as f32 + prior * scores[i].max(-15.);
        order.sort_by(|&a, &b| rank(b).total_cmp(&rank(a)));
        // The two finalists have seen exactly the same completed worlds.
        if survivors == 1 {
            if let Some(out) = record {
                let high = rank(order[0]);
                out.extend(order.iter().map(|&i| (i, (4. * (rank(i) - high)).max(-4.))));
                return order[0];
            }
        }
        order.truncate(survivors);
    }
    order[0]
}

#[cfg(test)]
mod tests {
    use super::select;

    #[test]
    fn only_completed_searches_record_their_final_pair() {
        for budget in 1..=256 {
            let scores = [0., 0.1, -91., -0.2, 0.];
            let eval = |_: &(), i| if i == 4 { 0.25 } else { 0. };
            let mut record = vec![];
            let winner = super::weighted_recorded(
                &scores,
                (budget, 0),
                0.,
                Vec::truncate,
                || Some(()),
                |w, i| Some(eval(w, i)),
                Some(&mut record),
            );
            assert_eq!(winner, select(&scores, budget, || Some(()), eval));
            if !record.is_empty() {
                assert_eq!(record.len(), 2);
                assert_eq!(record[0], (winner, 0.));
                assert!(record[1].1 <= 0.);
                assert!(record.iter().all(|&(i, _)| i != 2));
            }
        }
        let mut record = vec![];
        let mut count = 0;
        super::weighted_recorded(
            &[0.; 3],
            (32, 0),
            0.,
            Vec::truncate,
            || {
                count += 1;
                (count < 6).then_some(())
            },
            |_, _| Some(0.),
            Some(&mut record),
        );
        assert!(record.is_empty());
    }

    #[test]
    fn reserve_preserves_the_budget_tier_and_partial_batches_do_not_rerank() {
        let mut visits = 0;
        let mut record = Vec::new();
        let winner = super::weighted_recorded(
            &[0.; 18],
            (512, 48),
            0.,
            |order, width| {
                assert_eq!(width, 16);
                order.truncate(width);
            },
            || Some(()),
            |_, i| {
                visits += 1;
                Some(i as f32)
            },
            Some(&mut record),
        );
        assert!(visits <= 464);
        assert_eq!(record[0], (winner, 0.));
        record.clear();
        let winner = super::weighted_recorded(
            &[0.1, 0., -0.1],
            (512, 48),
            0.,
            Vec::truncate,
            || Some(()),
            |_, i| (i != 2).then_some(i as f32),
            Some(&mut record),
        );
        assert_eq!(winner, 0);
        assert!(record.is_empty());
    }

    #[test]
    fn paired_elimination_obeys_budget_and_masks() {
        let mut scores = [0.; 18];
        scores[0] = -100.;
        scores[1] = 0.1;
        for budget in 0..=1024 {
            let mut batches: Vec<Vec<usize>> = Vec::new();
            let mut worlds = 0;
            let pick = select(
                &scores,
                budget,
                || {
                    worlds += 1;
                    Some(worlds)
                },
                |&world, action| {
                    if world > batches.len() {
                        batches.push(Vec::new());
                    }
                    let batch = &mut batches[world - 1];
                    assert!(action > 0 && !batch.contains(&action));
                    batch.push(action);
                    if action == 2 {
                        1.
                    } else {
                        0.
                    }
                },
            );
            assert_eq!(pick, if budget < 2 { 1 } else { 2 });
            assert!(batches.iter().map(Vec::len).sum::<usize>() <= budget);
            assert_eq!(worlds, batches.len());
            for pair in batches.windows(2) {
                let (prev, next) = (&pair[0], &pair[1]);
                assert!(next.len() == prev.len() || next.len() == prev.len().div_ceil(2));
                assert!(next.iter().all(|x| prev.contains(x)));
            }
        }
    }

    #[test]
    fn missing_world_never_forces_an_unpaired_evaluation() {
        let scores = [0., 1., 0., 0.];
        let mut calls = 0;
        let pick = select(&scores, 32, || None::<()>, |_, _| unreachable!());
        assert_eq!(pick, 1);
        let pick = select(
            &scores,
            6,
            || {
                calls += 1;
                (calls == 1).then_some(())
            },
            |_, i| i as f32,
        );
        assert_eq!(calls, 2);
        assert_eq!(pick, 3);
    }
}
