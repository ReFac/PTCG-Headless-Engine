//! Race actions on paired samples. Within one depth, all surviving candidates
//! have seen exactly the same worlds. Pruning thresholds are search heuristics.
use super::long_range::{Lead, Menu};
use crate::Action;
const MAX: usize = 16;

#[derive(Default)]
struct Evidence {
    n: usize,
    sum: [f32; MAX],
    products: [[f32; MAX]; MAX],
}

impl Evidence {
    fn update(&mut self, live: &[usize], row: &[f32; MAX]) {
        self.n += 1;
        for &i in live {
            self.sum[i] += row[i];
            for &j in live {
                self.products[i][j] += row[i] * row[j];
            }
        }
    }

    // SE of the difference, not of the two marginal means. This cancels the
    // common effect of particularly good or bad simulated hands.
    fn error(&self, i: usize, j: usize) -> f32 {
        if self.n < 2 {
            return f32::INFINITY;
        }
        let n = self.n as f32;
        let delta = self.sum[i] - self.sum[j];
        let squares = self.products[i][i] + self.products[j][j] - 2. * self.products[i][j];
        ((squares - delta * delta / n).max(0.) / (n * (n - 1.))).sqrt()
    }
}

pub(super) fn select<W>(
    scores: &[f32],
    actions: &[Action],
    budget: usize,
    turns: Option<usize>,
    (prior, allocate): (f32, bool),
    mut sample: impl FnMut() -> Option<W>,
    mut eval: impl FnMut(&W, usize, usize) -> Option<f32>,
) -> usize {
    let mut order: Vec<_> = (0..scores.len()).filter(|&k| scores[k] > -90.).collect();
    order.sort_by(|&i, &j| scores[j].total_cmp(&scores[i]));
    Menu::new(actions, true).finalists(&mut order, MAX.min(budget));
    if order.len() < 2 {
        return super::best(scores.iter().copied());
    }
    let mut live: Vec<_> = (0..order.len()).collect();
    let mut row = [0.; MAX];
    let mut evidence = Evidence::default();
    let reserve = match (turns, allocate) {
        (None, _) => 0,
        (Some(_), true) => budget / 3,
        (Some(_), false) => budget - budget * 3 / 4,
    };
    let limit = budget - reserve;
    let mut spent = 0;
    while spent + live.len() <= limit {
        let Some(world) = sample() else {
            return order[live[0]];
        };
        for &i in &live {
            let Some(x) = eval(&world, order[i], 0) else {
                return order[live[0]];
            };
            row[i] = x;
        }
        spent += live.len();
        evidence.update(&live, &row);
        let n = evidence.n as f32;
        let rank = |i: usize| evidence.sum[i] / n + prior * scores[order[i]].max(-15.);
        live.sort_by(|&i, &j| rank(j).total_cmp(&rank(i)));
        if evidence.n < 12 || evidence.n % 4 != 0 {
            continue;
        }
        let leader = live[0];
        live.retain(|&i| {
            i == leader || rank(leader) - rank(i) <= 2.25 * evidence.error(leader, i) + 1. / n
        });
        if live.len() == 1 {
            return order[leader];
        }
        // Bound the plausible regret of the short leader on the *paired*
        // differences. When it is tiny, spend the remaining time looking at
        // longer replies. A tie on a few sampled hands is insufficient.
        if allocate
            && evidence.n >= 48
            && live[1..].iter().all(|&i| {
                rank(i) - rank(leader) + 2.25 * evidence.error(leader, i) + 0.5 / n <= 0.014
            })
        {
            break;
        }
        // Avoid spending the whole clock separating near-equivalent payments.
        if evidence.n >= 80 && live.iter().all(|&i| evidence.error(leader, i) < 0.0035) {
            break;
        }
        // A late cut guarantees a useful sample count for the contenders.
        let width = if spent * 3 >= limit * 2 {
            3
        } else if spent * 3 >= limit {
            6
        } else {
            MAX
        };
        live.truncate(width);
    }
    let anchor = live[0];
    let Some(depth) = turns else {
        return order[anchor];
    };
    live.truncate(3);
    let mut winner = anchor;
    let mut leads: [Lead; MAX] = Default::default();
    let short = |i: usize| evidence.sum[i] / evidence.n as f32 + prior * scores[order[i]].max(-15.);
    // Long forecasts get their own independent samples. They can overrule
    // the short leader only when the paired gain exceeds its uncertainty.
    let cap = budget.min(spent + if allocate { reserve } else { budget / 4 });
    let mut rounds = 0;
    while spent + live.len() <= cap {
        let Some(world) = sample() else { break };
        for &i in &live {
            let Some(x) = eval(&world, order[i], depth) else {
                return order[winner];
            };
            row[i] = x;
        }
        spent += live.len();
        rounds += 1;
        winner = anchor;
        let mut best = short(anchor);
        for &i in &live[1..] {
            leads[i].update(row[i] - row[anchor]);
            let score = short(i) + 0.55 * leads[i].advantage();
            if score > best {
                winner = i;
                best = score;
            }
        }
        if rounds >= 20 && live[1..].iter().all(|&i| leads[i].decisive(winner == i)) {
            break;
        }
    }
    order[winner]
}

// A second decision by the same player can be shared across worlds only
// at an identical information set. A new draw, reveal or menu always
// returns control to the ordinary observation policy. The table is local
// to the current root and never commits a move in the live game.
#[derive(Default)]
pub(super) struct Follow {
    view: Vec<u8>,
    arms: Vec<Arm>,
    visits: u32,
    sum: f32,
    misses: u32,
}

struct Arm {
    action: usize,
    prior: f32,
    visits: u32,
    sum: f32,
}

impl Follow {
    fn observe(&mut self, o: &crate::game::Observation<'_>) -> bool {
        if self.misses >= 4 && self.visits == 0 {
            return false;
        }
        let Ok(view) = serde_json::to_vec(o) else {
            return false;
        };
        if self.view.is_empty() {
            self.view = view;
            return false;
        }
        if self.view != view {
            self.misses += 1;
            return false;
        }
        true
    }

    pub(super) fn choice(
        &mut self,
        g: &crate::Game<'_>,
        o: &crate::game::Observation<'_>,
        net: &super::continuation::Policy,
        plans: &[super::DeckPlan; 2],
    ) -> Option<(usize, usize)> {
        if !(2..=48).contains(&o.actions.len()) || !self.observe(o) {
            return None;
        }
        if self.arms.is_empty() {
            let cards = &g.catalog().cards;
            let prior: Vec<_> = net.logits(cards, o, &plans[o.actor]).collect();
            let mut order: Vec<_> = (0..prior.len()).collect();
            order.sort_by(|&i, &j| prior[j].total_cmp(&prior[i]));
            Menu::new(&o.actions, true).finalists(&mut order, 5);
            let best = prior[order[0]];
            let mut total = 0.;
            for action in order {
                let p = ((prior[action] - best).max(-6.) * 0.65).exp();
                self.arms.push(Arm {
                    action,
                    prior: p,
                    visits: 0,
                    sum: 0.,
                });
                total += p;
            }
            for arm in &mut self.arms {
                arm.prior /= total;
            }
        }
        let avg = self.sum / self.visits.max(1) as f32;
        let scale = 0.72 * ((self.visits + 1) as f32).sqrt();
        let index = super::best(self.arms.iter().map(|arm| {
            let n = arm.visits as f32;
            (arm.sum + 3. * avg) / (n + 3.) + scale * arm.prior / (n + 1.)
        }));
        Some((index, self.arms[index].action))
    }
    pub(super) fn back_up(&mut self, index: usize, reward: f32) {
        self.visits += 1;
        self.sum += reward;
        let arm = &mut self.arms[index];
        arm.visits += 1;
        arm.sum += reward;
    }
}

pub(super) type Edge = (usize, usize);
pub(super) type Path = [(Edge, usize); 6];

/// Center second and later actions on the other root choices in the *same*
/// sampled world. The outer race still scores unmodified terminal returns.
/// A world only gets a successor after all survivors have been evaluated.
/// Incomplete worlds therefore never change a future tree decision.
#[derive(Default)]
pub(super) struct PairedBackup {
    world: usize,
    sum: f32,
    n: usize,
    edges: Vec<(Edge, usize, f32)>,
}

impl PairedBackup {
    pub(super) fn begin(&mut self, n: usize, tree: &mut std::collections::HashMap<Edge, Follow>) {
        if self.world == n {
            return;
        }
        let denom = self.n.saturating_sub(1).max(1) as f32;
        for (edge, arm, v) in self.edges.drain(..) {
            let baseline = (self.sum - v) / denom;
            tree.get_mut(&edge)
                .unwrap()
                .back_up(arm, (v - baseline).clamp(-1., 1.));
        }
        self.world = n;
        self.sum = 0.;
        self.n = 0;
    }
    pub(super) fn record(&mut self, path: &[(Edge, usize)], value: f32) {
        self.n += 1;
        self.sum += value;
        self.edges
            .extend(path.iter().map(|&(key, arm)| (key, arm, value)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sampled_common_luck_cannot_reward_a_continuation() {
        let mut tree = std::collections::HashMap::new();
        let edge = (0, 4);
        let mut node = Follow::default();
        node.arms.push(Arm {
            action: 2,
            prior: 1.,
            visits: 0,
            sum: 0.,
        });
        tree.insert(edge, node);
        let mut pending = PairedBackup::default();
        for (world, base) in [(1, 0.75), (2, -0.75)] {
            pending.begin(world, &mut tree);
            pending.record(&[(edge, 0)], base + 0.125);
            pending.begin(world, &mut tree);
            assert_eq!(tree[&edge].visits as usize, world - 1);
            pending.record(&[], base);
        }
        pending.begin(3, &mut tree);
        assert_eq!(tree[&edge].visits, 2);
        assert_eq!(tree[&edge].sum, 0.25);
    }

    #[test]
    fn relative_backups_keep_branches_separate_and_ignore_incomplete_batches() {
        let mut tree = std::collections::HashMap::new();
        for edge in [(0, 0), (1, 0), (0, 1)] {
            let mut node = Follow::default();
            node.arms.push(Arm {
                action: 0,
                prior: 1.,
                visits: 0,
                sum: 0.,
            });
            tree.insert(edge, node);
        }
        let mut p = PairedBackup::default();
        p.begin(1, &mut tree);
        p.record(&[((0, 0), 0), ((1, 0), 0)], 0.5);
        p.record(&[((0, 1), 0)], -0.25);
        p.record(&[], 0.);
        p.begin(2, &mut tree);
        assert_eq!(tree[&(0, 0)].sum, 0.625);
        assert_eq!(tree[&(1, 0)].sum, 0.625);
        assert_eq!(tree[&(0, 1)].sum, -0.5);
        p.record(&[((0, 0), 0)], 1.);
        drop(p);
        assert_eq!(tree[&(0, 0)].visits, 1);
    }

    #[test]
    fn confident_pairs_release_budget_despite_large_common_noise() {
        let mut visits = 0;
        let chosen = select(
            &[0., -1., -100.],
            &[Action::End, Action::Skip, Action::Ready],
            2048,
            Some(6),
            (0.01, false),
            || {
                visits += 1;
                Some(if visits % 2 == 0 { 0.7 } else { -0.7 })
            },
            |w, i, _| {
                assert_ne!(i, 2);
                Some(*w + 0.15 * i as f32)
            },
        );
        assert_eq!(chosen, 1);
        assert!((12..30).contains(&visits));
    }

    #[test]
    fn equal_short_outcomes_release_budget_for_a_stronger_reply() {
        let mut counts = [0, 0];
        let k = select(
            &[0., 0.],
            &[Action::End, Action::Skip],
            384,
            Some(6),
            (0.01, true),
            || Some(()),
            |_, i, depth| {
                counts[usize::from(depth > 0)] += 1;
                Some(if depth > 0 && i == 1 { 0.4 } else { 0. })
            },
        );
        assert_eq!(k, 1);
        assert_eq!(counts[0], 96);
        assert!((16..=128).contains(&counts[1]));
        assert!(counts.iter().sum::<usize>() <= 384);
    }

    #[test]
    fn unfinished_world_cannot_change_the_leader() {
        let mut calls = 0;
        let k = select(
            &[0., -0.1],
            &[Action::End, Action::Skip],
            300,
            None,
            (0.01, false),
            || Some(()),
            |_, i, _| {
                calls += 1;
                match calls {
                    3 => Some(-1.),
                    4 => None,
                    _ => Some(i as f32 * 0.25),
                }
            },
        );
        assert_eq!(calls, 4);
        assert_eq!(k, 1);
    }
}
