//! Sample unseen cards from public information. Siblings share the same
//! hypothetical world, only root visit statistics cross world boundaries.
use super::{playout, Model, Prediction, Trajectory};
use crate::{game::Observation, Action, Game};
use rand::Rng;
#[path = "gumbel.rs"]
mod gumbel;
const WORLD_BUDGET: usize = 4;
const HORIZON: u32 = 2;
const LIMIT: usize = 64;

struct Edge {
    action: Action,
    prior: f32,
    total: f32,
    n: usize,
    child: Option<Box<Node>>,
}
struct Node {
    edges: Vec<Edge>,
    actor: usize,
    value: f32,
    visits: usize,
}
fn perspective(seat: usize) -> f32 {
    if seat == 0 {
        1.
    } else {
        -1.
    }
}
pub(super) fn best(xs: impl Iterator<Item = f32>) -> usize {
    xs.enumerate()
        .max_by(|(_, a), (_, b)| a.total_cmp(b))
        .expect("nonterminal position")
        .0
}
pub(super) fn softmax(mut scores: Vec<f32>) -> Vec<f32> {
    let peak = scores.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let mut mass = 0.;
    for x in &mut scores {
        *x = (*x - peak).exp();
        mass += *x;
    }
    for x in &mut scores {
        *x /= mass;
    }
    scores
}
fn prior(g: &Game<'_>, obs: &Observation<'_>, pred: &Prediction) -> Vec<f32> {
    // The playout policy supplies a rules-based prior. Learned card/context
    // preferences distinguish otherwise similar payments and targets.
    let mut scores = playout::scores(&g.catalog().cards, obs);
    let peak = pred.moves.iter().map(|m| m.p).fold(0., f32::max);
    for (score, a) in scores.iter_mut().zip(&pred.moves) {
        *score = 1.35 * *score + 0.32 * (a.p / peak).max(1e-6).ln();
    }
    softmax(scores)
}
impl Node {
    fn build(obs: &Observation<'_>, prior: &[f32], value: f32) -> Self {
        let edges = obs
            .actions
            .iter()
            .zip(prior)
            .map(|(a, &p)| Edge {
                action: a.clone(),
                prior: p,
                total: 0.,
                n: 0,
                child: None,
            })
            .collect();
        Self {
            edges,
            actor: obs.actor,
            value: value * perspective(obs.actor),
            visits: 0,
        }
    }
    fn visit(
        &mut self,
        m: &Model,
        g: &mut Game<'_>,
        depth: usize,
        out: &mut Search,
        context: Option<(&super::Master, &[super::DeckPlan; 2])>,
    ) -> f32 {
        self.visit_from(m, g, depth, out, context, None)
    }

    fn visit_from(
        &mut self,
        m: &Model,
        g: &mut Game<'_>,
        depth: usize,
        out: &mut Search,
        context: Option<(&super::Master, &[super::DeckPlan; 2])>,
        forced: Option<usize>,
    ) -> f32 {
        let horizon = out
            .boundary
            .unwrap_or_else(|| out.turn + if context.is_some() { 4 } else { HORIZON });
        let eval = |g: &Game<'_>, o: &Observation<'_>| {
            if let Some((teacher, plans)) = context {
                teacher.evaluate_leaf(g, o, &plans[o.actor])
            } else {
                m.state(&g.catalog().cards, o).value
            }
        };
        let rollout = |g: &Game<'_>, o: &Observation<'_>| match context {
            Some((_, ps)) => super::tactics::scores(&g.catalog().cards, o, &ps[o.actor]),
            None => playout::scores(&g.catalog().cards, o),
        };
        debug_assert_eq!(self.actor, g.actor());
        out.depth = out.depth.max(depth + 1);
        let side = perspective(self.actor);
        let boost = 1.25 * ((self.visits + 1) as f32).sqrt();
        let i = forced.unwrap_or_else(|| {
            best(self.edges.iter().map(|e| {
                let q = if e.n == 0 {
                    self.value
                } else {
                    e.total / e.n as f32
                };
                q * side + boost * e.prior / (1 + e.n) as f32
            }))
        });
        self.visits += 1;
        let edge = &mut self.edges[i];
        g.apply(edge.action.clone());
        let v = if let Some(result) = g.outcome() {
            f32::from(result.reward()[0])
        } else if out.boundary.is_some() && g.turn() >= horizon {
            // The next draw has already happened. Do not enter this turn,
            // even on a repeated visit to an existing child.
            eval(g, &g.observe()) * perspective(g.actor())
        } else if let Some(ref mut child) = edge.child {
            child.visit(m, g, depth + 1, out, context)
        } else {
            // Complete the rest of this turn and the response before
            // evaluating. The opponent sees only its own simulated view.
            let mut obs = g.observe();
            let mut scores = rollout(g, &obs);
            let first = best(scores.iter().copied());
            let immediate = eval(g, &obs);
            let node = Self::build(&obs, &softmax(std::mem::take(&mut scores)), immediate);
            let base = node.value;
            edge.child = Some(Box::new(node));
            if g.turn() >= horizon {
                base
            } else {
                g.apply(obs.actions.swap_remove(first));
                for _ in 1..LIMIT {
                    if g.outcome().is_some() || g.turn() >= horizon {
                        break;
                    }
                    let mut o = g.observe();
                    let i = if o.actions.len() == 1 {
                        0
                    } else {
                        best(rollout(g, &o).into_iter())
                    };
                    g.apply(o.actions.swap_remove(i));
                }
                if let Some(result) = g.outcome() {
                    f32::from(result.reward()[0])
                } else if out.boundary.is_some() && g.turn() < horizon {
                    0.
                } else {
                    let next = eval(g, &g.observe()) * perspective(g.actor());
                    if out.boundary.is_some() {
                        next
                    } else {
                        0.25 * base + 0.75 * next
                    }
                }
            }
        };
        edge.n += 1;
        edge.total += v;
        v
    }
}

#[derive(Default)]
struct Search {
    target: Vec<f32>,
    visits: usize,
    depth: usize,
    turn: u32,
    multi: u64,
    boundary: Option<u32>,
}
impl Model {
    fn search(
        &self,
        g: &Game<'_>,
        obs: &Observation<'_>,
        pred: &Prediction,
        rng: &mut impl Rng,
        budget: usize,
        explore: bool,
    ) -> Search {
        let mut out = Search {
            turn: g.turn(),
            target: prior(g, obs, pred),
            ..Default::default()
        };
        if budget == 0 || g.turn() == 0 {
            return out;
        }
        let mut root = Node::build(obs, &out.target, pred.state.value);
        if explore {
            // Symmetric Dirichlet(1) noise via independent exponentials.
            let noise: Vec<_> = root
                .edges
                .iter()
                .map(|_| -(1. - rng.gen::<f32>()).ln())
                .collect();
            let sum = noise.iter().sum::<f32>().max(f32::EPSILON);
            for (e, x) in root.edges.iter_mut().zip(noise) {
                e.prior = 0.88 * e.prior + 0.12 * x / sum;
            }
        }
        while root.visits < budget {
            let Some(world) = g.sample_world(rng) else {
                break;
            };
            if world.legal() != obs.actions {
                break;
            }
            for e in &mut root.edges {
                e.child = None;
            }
            for _ in 0..WORLD_BUDGET.min(budget - root.visits) {
                let mut branch = world.clone();
                root.visit(self, &mut branch, 0, &mut out, None);
                out.multi += u64::from(branch.turn() >= out.turn + HORIZON);
            }
        }
        out.visits = root.visits;
        if root.visits > 0 {
            for (p, e) in out.target.iter_mut().zip(root.edges) {
                *p = 0.8 * e.n as f32 / root.visits as f32 + 0.2 * *p;
            }
        }
        out
    }

    /// Diagnostic control: same state-action network and rollout prior, no tree.
    pub fn prior_choice(&self, g: &Game<'_>) -> usize {
        let o = g.observe();
        if o.actions.len() == 1 {
            return 0;
        }
        let p = self.predict(&g.catalog().cards, &o);
        best(prior(g, &o, &p).into_iter())
    }

    /// Bot matches with public decklists. Zero simulations selects the raw neural policy.
    pub fn choose(&self, g: &Game<'_>, rng: &mut impl Rng, sims: usize) -> usize {
        let obs = g.observe();
        if obs.actions.len() == 1 {
            return 0;
        }
        let p = self.predict(&g.catalog().cards, &obs);
        if sims == 0 {
            return best(p.moves.iter().map(|a| a.p));
        }
        best(
            self.search(g, &obs, &p, rng, sims, false)
                .target
                .into_iter(),
        )
    }

    pub fn train_step(
        &self,
        g: &mut Game<'_>,
        rng: &mut impl Rng,
        sims: usize,
        trace: &mut Trajectory,
    ) {
        let mut obs = g.observe();
        let i = if obs.actions.len() == 1 {
            0
        } else {
            let p = self.predict(&g.catalog().cards, &obs);
            // Budgeted self-play: use full multi-turn replanning on a random
            // subset. Distil the prior on other positions. Evaluation always
            // searches eligible nodes at the requested budget.
            let budget = if rng.gen_ratio(1, 5) { sims } else { 0 };
            let s = self.search(g, &obs, &p, rng, budget, true);
            let mut u = rng.gen::<f32>();
            let i = p
                .moves
                .iter()
                .enumerate()
                .position(|(i, a)| {
                    u -= 0.2 * a.p + 0.8 * s.target[i];
                    u < 0.
                })
                .unwrap_or(p.moves.len() - 1);
            trace.searches += u64::from(s.visits > 0);
            trace.sims += s.visits as u64;
            trace.multi += s.multi;
            trace.deepest = trace.deepest.max(s.depth);
            trace.steps.push((p, i, s.target));
            i
        };
        g.apply(obs.actions.swap_remove(i));
    }
}

struct Root {
    budget: usize,
    gumbel: bool,
    next_turn: bool,
}

fn next_own_turn(o: &Observation<'_>) -> u32 {
    // A player may be resolving an effect during the other player's turn.
    let owner = o.first.expect("opening complete") ^ ((o.turn - 1) as usize & 1);
    o.turn + if owner == o.actor { 2 } else { 1 }
}

// Game::begin increments the turn only after prizes, replacements,
// checkup, and all pending choices. At this boundary it draws automatically.
fn play_to(
    branch: &mut Game<'_>,
    root: usize,
    horizon: u32,
    plans: &[super::DeckPlan; 2],
    response: Option<&super::rival::Rival>,
) {
    for _ in 0..LIMIT {
        let cards = &branch.catalog().cards;
        if branch.outcome().is_some() || branch.turn() >= horizon {
            break;
        }
        let mut view = branch.observe();
        let i = if view.actions.len() == 1 {
            0
        } else if let Some(mode) = response {
            if view.actor == root {
                best(super::strategy::scores(cards, &view, &plans[view.actor]).into_iter())
            } else {
                mode.choose(cards, &view, &plans[view.actor])
            }
        } else if view.actor == root {
            best(super::tactics::scores(cards, &view, &plans[view.actor]).into_iter())
        } else {
            best(playout::scores(cards, &view).into_iter())
        };
        branch.apply(view.actions.swap_remove(i))
    }
}

impl super::Master {
    /// Expected terminal reward in [-1,1] from the acting player's
    /// observation and their public list. Does not run a search.
    pub fn value(&self, g: &Game<'_>) -> f32 {
        if let Some(end) = g.outcome() {
            return f32::from(end.reward()[g.actor()]);
        }
        if let Some(net) = &self.league {
            let options = self.options(g);
            if !options.is_empty() {
                return net.evaluate_game(g, &options, self.hand_network()).1;
            }
        }
        self.leaf(
            &g.catalog().cards,
            &g.observe(),
            &super::DeckPlan::for_actor(g),
        )
    }

    pub(super) fn leaf(
        &self,
        cards: &[super::Card],
        o: &Observation<'_>,
        plan: &super::DeckPlan,
    ) -> f32 {
        let base = self.student.deck_state(cards, o, plan.ids());
        if let Some(head) = &self.shared {
            head.transfer_state(cards, o, plan, &base).value
        } else {
            base.value
        }
    }

    /// Independent controls for root search and lookahead. With both
    /// switches off this is the legacy PUCT controller, even for new models.
    pub fn choose_with_search(
        &self,
        g: &Game<'_>,
        rng: &mut impl Rng,
        sims: usize,
        gumbel: bool,
        next_turn: bool,
    ) -> usize {
        if sims == 0 {
            return self.policy(g);
        }
        let o = g.observe();
        if o.actions.len() == 1 {
            return 0;
        }
        if self.league.is_some() {
            if let Some(i) = g.proven_win(sims.clamp(12, 64)) {
                return i;
            }
        }
        let cards = &g.catalog().cards;
        let plans = g
            .public_decklists()
            .map(|list| super::DeckPlan::new(cards, list));
        let base = self.student.deck_predict(cards, &o, plans[o.actor].ids());
        let mut p = if let Some(head) = &self.shared {
            head.transfer(cards, &o, &plans[o.actor], base)
        } else {
            base
        };
        self.rerank(g, &o, &mut p);
        self.plan_with(
            g,
            &o,
            &p,
            rng,
            Root {
                budget: sims,
                gumbel,
                next_turn,
            },
            &plans,
        )
    }

    /// PUCT with one tree per sampled world. The new model keeps the
    /// root statistics across worlds, planning through two replies.
    fn plan_with(
        &self,
        g: &Game<'_>,
        o: &Observation<'_>,
        pred: &Prediction,
        rng: &mut impl Rng,
        config: Root,
        plans: &[super::DeckPlan; 2],
    ) -> usize {
        let Root {
            budget,
            gumbel,
            next_turn,
        } = config;
        let league = self.league.is_some();
        let mut scores = if league {
            vec![0.; o.actions.len()]
        } else {
            super::tactics::scores(&g.catalog().cards, o, &plans[o.actor])
        };
        let transfer = self.has_transfer();
        let peak = pred.moves.iter().map(|m| m.p).fold(0., f32::max);
        for (s, a) in scores.iter_mut().zip(&pred.moves) {
            let log_prior = (a.p / peak).max(1e-6).ln();
            // The PPO residual already incorporates the tactical prior.
            *s = if league {
                if a.p == 0. {
                    -100.
                } else {
                    log_prior
                }
            } else {
                0.85 * *s + 0.34 * log_prior
            };
        }
        if g.turn() == 0 || budget < 2 {
            return best(scores.into_iter());
        }
        let root = o.actor;
        // In the transfer policy reserve several sampled worlds per
        // candidate even when the simulation budget is small.
        let width = if league {
            budget.div_ceil(8).clamp(4, 12).min(budget)
        } else if transfer {
            budget.div_ceil(8).clamp(4, 12)
        } else {
            12
        };
        let boundary = next_turn.then(|| next_own_turn(o));
        let response = self.response.as_deref().filter(|_| gumbel && !next_turn);
        let horizon = boundary.unwrap_or(g.turn() + 4);
        let evaluate = |world: &Game<'_>, idx: usize| {
            let mut b = world.clone();
            b.apply(o.actions[idx].clone());
            play_to(&mut b, root, horizon, plans, response);
            if let Some(r) = b.outcome() {
                r.reward()[root] as f32
            } else if b.turn() == g.turn() {
                -0.97
            } else if boundary.is_some() && b.turn() < horizon {
                // Safety limit. Don't score a different point in the turn.
                0.
            } else {
                let v = b.observe();
                let value = self.evaluate_leaf(&b, &v, &plans[v.actor]);
                let network = value * perspective(v.actor) * perspective(root);
                let board = |seat: usize| {
                    let p = &v.boards[seat];
                    let field = p
                        .field
                        .iter()
                        .enumerate()
                        .map(|(i, u)| {
                            let alive = v.max_hp[seat][i].saturating_sub(u.damage) as f32;
                            0.00050 * alive
                                + 0.042 * u.energy.len().min(3) as f32
                                + 0.045 * plans[seat].priority(u.top())
                        })
                        .sum::<f32>();
                    field.min(1.0)
                        + 0.24 * (6.0 - p.prize_count as f32)
                        + 0.026 * p.hand_count.min(8) as f32
                        - 0.10 * (4usize.saturating_sub(p.deck_count)) as f32
                };
                let weight = if response.is_some() { 0.35 } else { 0.25 };
                weight * network + (1. - weight) * (board(root) - board(1 - root)).tanh()
            }
        };
        let prior_hand = self.hand.as_ref().map(|net| net.prepare(g));
        if response.is_some() {
            super::strategy::adjust(&g.catalog().cards, o, &plans[root], &mut scores);
            return super::response::select(
                &scores,
                budget,
                || {
                    let world = prior_hand.as_ref()?.sample(g, rng)?;
                    (world.legal() == o.actions).then_some(world)
                },
                evaluate,
            );
        }
        if gumbel {
            return gumbel::select(
                &scores,
                width,
                budget,
                rng,
                |rng| {
                    let world = match &prior_hand {
                        Some(prior) => prior.sample(g, rng),
                        None => g.sample_inferred(rng),
                    }?;
                    (world.legal() == o.actions).then_some(world)
                },
                evaluate,
            );
        }
        let mut order = (0..scores.len()).collect::<Vec<_>>();
        order.sort_by(|&a, &b| scores[b].total_cmp(&scores[a]));
        let max = scores[order[0]];
        // Keep whole move types from being crowded out by many possible
        // targets or discard costs of a single action.
        let mut selected = Vec::new();
        if league {
            // At small budgets avoid displacing high-probability plans
            // by a distinct move with practically zero policy mass.
            let cutoff = scores[order[width.min(order.len()) - 1]] - 2.;
            let mut chosen = super::league::diverse(&scores, &o.actions, width);
            chosen.retain(|&i| scores[i] >= cutoff);
            for &i in &order {
                if chosen.len() == width {
                    break;
                }
                if !chosen.contains(&i) {
                    chosen.push(i);
                }
            }
            order = chosen;
        }
        for i in order {
            if scores[i] < max - 16. || selected.len() >= budget.min(width) {
                break;
            }
            if league
                || selected.len() < 8
                || !selected.iter().any(|&j| {
                    std::mem::discriminant(&o.actions[i]) == std::mem::discriminant(&o.actions[j])
                })
            {
                selected.push(i);
            }
        }
        let mut order = selected;
        if order.len() < 2 {
            return order[0];
        }
        let mut values = vec![0.; order.len()];
        let mut samples = 0;
        // Leave twice as many adaptive tree visits as the previous search.
        let reserve = if league { budget / 8 } else { budget / 16 };
        let rollout_budget = (budget - reserve).max(order.len());
        let mut sample = || match &prior_hand {
            Some(prior) => prior.sample(g, rng),
            None => g.sample_inferred(rng),
        };
        let mut spent = 0;
        // At small budgets, avoid spending nearly the entire budget on
        // moves which repeatedly lose against the same sampled hands.
        let mut checkpoint = if transfer { (budget / 2).min(180) } else { 180 };
        // Keep early samples paired. At larger budgets reassign the next
        // batch of worlds to the top half; every survivor has seen exactly
        // the same deals. The final fraction of the budget is for PUCT.
        while spent + order.len() <= rollout_budget {
            if samples > 0 && spent + order.len() > checkpoint {
                if order.len() > 2 {
                    let mut rank = (0..order.len()).collect::<Vec<_>>();
                    let score =
                        |i: usize| values[i] / samples as f32 + 0.009 * (scores[order[i]] - max);
                    rank.sort_by(|&a, &b| score(b).total_cmp(&score(a)));
                    rank.truncate(order.len().div_ceil(2));
                    order = rank.iter().map(|&i| order[i]).collect();
                    values = rank.iter().map(|&i| values[i]).collect();
                }
                checkpoint += 40;
            }

            let Some(world) = sample() else {
                break;
            };
            if world.legal() != o.actions {
                break;
            }
            spent += order.len();
            samples += 1;
            for (sum, &idx) in values.iter_mut().zip(&order) {
                *sum += evaluate(&world, idx);
            }
        }
        if samples == 0 {
            return order[0];
        }
        let prior = softmax(order.iter().map(|&i| 0.18 * (scores[i] - max)).collect());
        let mut tree = Node {
            actor: o.actor,
            value: perspective(root) * pred.state.value,
            visits: spent,
            edges: order
                .iter()
                .enumerate()
                .map(|(j, &idx)| Edge {
                    action: o.actions[idx].clone(),
                    prior: prior[j],
                    total: values[j] * perspective(root),
                    n: samples,
                    child: None,
                })
                .collect(),
        };
        let mut stats = Search {
            boundary,
            turn: g.turn(),
            ..Default::default()
        };
        while tree.visits < budget {
            let Some(world) = sample() else {
                break;
            };
            if world.legal() != o.actions {
                break;
            }
            for edge in &mut tree.edges {
                edge.child = None;
            }
            // Pair the two finalists on the same fresh deal. Otherwise a
            // fortunate draw allocated to only one edge can decide a tie.
            if league && tree.edges.len() == 2 && budget - tree.visits >= 2 {
                let n = 2.min((budget - tree.visits) / 2);
                for i in 0..2 {
                    for _ in 0..n {
                        tree.visit_from(
                            &self.student,
                            &mut world.clone(),
                            0,
                            &mut stats,
                            Some((self, plans)),
                            Some(i),
                        );
                    }
                }
                continue;
            }
            for _ in 0..WORLD_BUDGET.min(budget - tree.visits) {
                tree.visit(
                    &self.student,
                    &mut world.clone(),
                    0,
                    &mut stats,
                    Some((self, plans)),
                );
            }
        }
        order[best(tree.edges.iter().enumerate().map(|(a, e)| {
            e.total * perspective(root) / e.n as f32 + 0.009 * (scores[order[a]] - max)
        }))]
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{policy::Policy, Catalog, Deck};
    use rand::SeedableRng;
    use rand_chacha::ChaCha8Rng;
    #[test]
    fn all_modes_keep_hidden_zones_private_and_stop_on_an_own_turn() {
        use crate::{library::project_root, neural::Master, Phase};
        let c = Catalog::standard("zh-CN", Default::default()).unwrap();
        let dir = project_root().join("models/registered");
        let net = Master::load_league(
            &c,
            &dir.join("transfer.bin"),
            &dir.join("event-zh-CN.json"),
            &dir.join("hand-zh-CN.json"),
        )
        .unwrap();
        let decks: [Deck; 2] = [
            include_str!("../../decks/fuzhou/05.json"),
            include_str!("../../decks/fuzhou/08.json"),
        ]
        .map(|s| serde_json::from_str(s).unwrap());
        let mut g = Game::new(&c, decks.each_ref(), 82, 1024).unwrap();
        let mut rng = ChaCha8Rng::seed_from_u64(72);
        while g.turn() == 0 {
            let mut trace = rng.clone();
            let index = net.choose_with_search(&g, &mut trace, 12, true, true);
            assert!(index < g.legal().len());
            assert_eq!(trace, rng);
            g.step(Policy::Greedy.choose(&c, &g.observe(), &mut rng))
                .unwrap();
        }
        let o = g.observe();
        let before = serde_json::to_vec(&o).unwrap();
        assert!(o.actions.len() > 1);
        let plans = g
            .public_decklists()
            .map(|ids| crate::neural::DeckPlan::new(&c.cards, ids));
        let other = g.sample_world(&mut rng).unwrap();
        assert_eq!(serde_json::to_vec(&other.observe()).unwrap(), before);
        let mut endpoint = other.clone();
        let boundary = next_own_turn(&o);
        assert_eq!(boundary, 3);
        play_to(&mut endpoint, o.actor, boundary, &plans, None);
        assert_eq!(endpoint.turn(), boundary);
        assert_eq!(endpoint.actor(), o.actor);
        assert_eq!(endpoint.observe().phase, Phase::Main);
        // A prize or replacement decision can pass control early.
        let mut interrupted = g.observe();
        interrupted.actor = 1 - o.actor;
        assert_eq!(next_own_turn(&interrupted), 2);
        let mut early_end = Game::new(&c, decks.each_ref(), 82, 1).unwrap();
        play_to(&mut early_end, o.actor, 3, &plans, None);
        assert!(early_end.outcome().is_some());

        for (noise, short) in [(false, false), (false, true), (true, false), (true, true)] {
            let mut seed = rng.clone();
            let index = net.choose_with_search(&g, &mut seed, 10, noise, short);
            assert!(index < o.actions.len());
            assert_eq!(
                index,
                net.choose_with_search(&other, &mut rng.clone(), 10, noise, short)
            );
            assert_eq!(
                net.choose_with_search(&g, &mut rng.clone(), 0, noise, short),
                net.policy(&g)
            );
            if !noise && !short {
                let mut control = rng.clone();
                assert_eq!(net.choose(&g, &mut control, 10), index);
                assert_eq!(control, seed);
            }
            assert_eq!(serde_json::to_vec(&g.observe()).unwrap(), before);
        }
    }

    #[test]
    fn simulated_future_does_not_advance_real_match_or_expose_concealed_setup() {
        let c = Catalog::standard("zh-CN", Default::default()).unwrap();
        let d: [Deck; 2] = [
            include_str!("../../decks/fuzhou/05.json"),
            include_str!("../../decks/fuzhou/08.json"),
        ]
        .map(|s| serde_json::from_str(s).unwrap());
        let m = Model::for_training(20261216, &c, &d, String::new());
        let mut rng = ChaCha8Rng::seed_from_u64(412);
        let mut g = Game::new(&c, [&d[0], &d[1]], 82, 1024).unwrap();
        let mut searched = 0;
        let mut multi = 0;
        let mut deep = 0;
        while g.outcome().is_none() {
            let o = g.observe();
            if o.actions.len() > 1 {
                let p = m.predict(&c.cards, &o);
                let before = serde_json::to_vec(&o).unwrap();
                let trial = m.search(&g, &o, &p, &mut rng, 8, false);
                assert_eq!(serde_json::to_vec(&g.observe()).unwrap(), before);
                if g.turn() == 0 {
                    assert_eq!(trial.visits, 0);
                }
                assert!((trial.target.iter().sum::<f32>() - 1.).abs() < 1e-4);
                searched += trial.visits;
                multi += trial.multi;
                deep = deep.max(trial.depth);
            }
            let i = Policy::Greedy.choose(&c, &o, &mut rng);
            g.step(i).unwrap();
        }
        assert!(searched > 0 && multi > 0 && deep >= 2);
    }
}
