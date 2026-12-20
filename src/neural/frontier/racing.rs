//! Sequential elimination on paired *differences*. Draws which are good or bad
//! for every move contribute little variance to the comparison. Never choose
//! an action based on the identity of a sampled hidden hand.

#[derive(Default, Clone, Copy)]
struct Total {
    sum: f32,
    sum_sq: f32,
}

/// At most sixteen actions are live, all with the same number of samples.
/// Keep cross-products for a variance estimate even if the leader changes.
/// The pruning margin is a search heuristic, not a statistical guarantee.
const WIDTH: usize = 16;

pub(super) fn select<W>(
    scores: &[f32],
    mut budget: usize,
    mut sample: impl FnMut() -> Option<W>,
    mut eval: impl FnMut(&W, usize) -> f32,
) -> usize {
    let width = match budget {
        0..=31 => 4,
        32..=63 => 6,
        64..=159 => 9,
        160..=319 => 12,
        _ => WIDTH,
    };
    let mut actions: Vec<_> = (0..scores.len()).filter(|&i| scores[i] > -90.).collect();
    actions.sort_by(|&a, &b| scores[b].total_cmp(&scores[a]));
    actions.truncate(width.min(budget));
    if actions.len() < 2 {
        return super::best(scores.iter().copied());
    }
    let mut live: Vec<_> = (0..actions.len()).collect();
    let mut totals = [Total::default(); WIDTH];
    let mut cross = [[0.; WIDTH]; WIDTH];
    let mut visits = 0;
    while live.len() > 1 && budget >= live.len() {
        let k = live.len();
        let phases = k.next_power_of_two().ilog2() as usize;
        // Give the first round extra draws. It is the only chance to recover
        // an action with a weak prior before it leaves the shortlist.
        let rounds = if visits == 0 && phases >= 3 {
            (budget * 3 / 8 / k).max(1)
        } else {
            (budget / phases / k).max(1)
        };
        for _ in 0..rounds {
            let Some(w) = sample() else {
                return actions[live[0]];
            };
            let mut obs = [0.; WIDTH];
            for &i in &live {
                let v = eval(&w, actions[i]);
                obs[i] = v;
                totals[i].sum += v;
                totals[i].sum_sq += v * v;
            }
            for &i in &live {
                for &j in &live {
                    cross[i][j] += obs[i] * obs[j];
                }
            }
            visits += 1;
            budget -= live.len();
            let n = visits as f32;
            let prior = 0.040 / (n + 2.).sqrt();
            let rank = |i: usize| totals[i].sum / n + prior * scores[actions[i]].max(-12.);
            live.sort_by(|&a, &b| rank(b).total_cmp(&rank(a)));
            if visits >= 8 && visits % 4 == 0 {
                let leader = live[0];
                let top = totals[leader];
                live.retain(|&i| {
                    let item = totals[i];
                    let mean = (top.sum - item.sum) / n;
                    let sum_sq = top.sum_sq + item.sum_sq - 2. * cross[leader][i];
                    let variance = (sum_sq - n * mean * mean).max(0.) / (n - 1.);
                    let margin = 2.0 * (variance / n).sqrt() + 0.65 / n;
                    mean <= margin || i == leader || rank(leader) - rank(i) <= margin
                });
                if live.len() == 1 {
                    return actions[leader];
                }
            }
        }
        live.truncate(k.div_ceil(2));
    }
    actions[live[0]]
}

#[cfg(test)]
mod tests {
    use super::select;

    #[test]
    fn paired_budget_and_pruning() {
        let mut scores = [0.; 19];
        scores[0] = -100.;
        scores[1] = 0.2;
        scores[2] = 0.1;
        for cap in 0..=512 {
            let mut worlds = 0;
            let mut batches: Vec<Vec<usize>> = vec![];
            let chosen = select(
                &scores,
                cap,
                || {
                    worlds += 1;
                    Some(worlds)
                },
                |&world, action| {
                    if world > batches.len() {
                        batches.push(vec![]);
                    }
                    let batch = &mut batches[world - 1];
                    assert!(action != 0 && !batch.contains(&action));
                    batch.push(action);
                    let common = if world % 2 == 0 { 0.6 } else { -0.6 };
                    common + if action == 2 { 0.2 } else { 0. }
                },
            );
            assert_eq!(chosen, if cap < 2 { 1 } else { 2 });
            let used = batches.iter().map(Vec::len).sum::<usize>();
            assert!(used <= cap);
            if cap >= 320 {
                assert!(used < cap);
            }
            for pair in batches.windows(2) {
                assert!(pair[1].iter().all(|i| pair[0].contains(i)));
            }
        }
    }

    #[test]
    fn clock_stop_uses_all_completed_comparisons() {
        let mut remaining = Some(());
        assert_eq!(
            select(&[0.1, 0.], 128, || remaining.take(), |_, i| i as f32),
            1
        );
        assert_eq!(
            select(&[0.1, 0.], 128, || None::<()>, |_, _| unreachable!()),
            0
        );
    }
}
