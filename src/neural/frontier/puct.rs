//! One PUCT tree per fixed, sampled world (Alphamon §4.2, Eq. 2).
//! Action indices refer to the engine's legal order at each decision.

const C_PUCT: f32 = 5.;

/// Every simulation starts from a fresh copy of the same world. A path
/// must reproduce both the chance outcomes and the order of legal actions.
pub(super) trait Simulator {
    fn step(&mut self, action: usize) -> bool;
    /// Terminal rewards and leaf estimates are always in the root seat's frame.
    fn terminal(&self) -> Option<f32>;
    fn root_to_play(&self) -> bool;
    /// One raw probability per legal action, before temperature scaling.
    fn priors(&self) -> Vec<f32>;
    /// May consume the position in a rollout. None cancels this visit.
    fn leaf(&mut self) -> Option<f32>;
}

struct Edge {
    prior: f32,
    total: f32,
    visits: u32,
    child: Option<usize>,
}

struct Node {
    edges: Vec<Edge>,
    visits: u32,
}

impl Node {
    fn new(priors: &[f32]) -> Self {
        // Temperature 2. A degenerate policy has no preference.
        let mut edges: Vec<_> = priors
            .iter()
            .map(|&p| Edge {
                prior: p.max(0.).sqrt(),
                total: 0.,
                visits: 0,
                child: None,
            })
            .collect();
        let mass: f32 = edges.iter().map(|e| e.prior).sum();
        for e in &mut edges {
            e.prior = if mass > 0. && mass.is_finite() {
                e.prior / mass
            } else {
                1. / priors.len() as f32
            };
        }
        Self { edges, visits: 0 }
    }

    fn select(&self, root_to_play: bool) -> usize {
        if self.edges.len() == 1 {
            return 0;
        }
        let boost = C_PUCT * (self.visits as f32).sqrt();
        let mut best = 0;
        let mut high = f32::NEG_INFINITY;
        for (i, e) in self.edges.iter().enumerate() {
            let q = if e.visits == 0 {
                0.
            } else {
                e.total / e.visits as f32
            };
            let score =
                (if root_to_play { q } else { -q }) + boost * e.prior / (1. + e.visits as f32);
            // All scores are zero on the first visit. Break ties by prior,
            // then by legal action order, without consuming game randomness.
            if score > high || (score == high && e.prior > self.edges[best].prior) {
                high = score;
                best = i;
            }
        }
        best
    }
}

pub(super) struct Tree {
    nodes: Vec<Node>,
    path: Vec<(usize, usize)>,
}

impl Tree {
    pub(super) fn new(priors: &[f32]) -> Self {
        Self {
            nodes: vec![Node::new(priors)],
            path: Vec::new(),
        }
    }

    pub(super) fn visits(&self) -> impl Iterator<Item = u32> + '_ {
        self.nodes[0].edges.iter().map(|e| e.visits)
    }

    /// Expand at most one node. Do not publish an expansion or any visit
    /// counts until the *whole* simulation has returned a usable value.
    pub(super) fn simulate(&mut self, sim: &mut impl Simulator) -> bool {
        if self.nodes[0].edges.is_empty() || sim.terminal().is_some() {
            return false;
        }
        self.path.clear();
        let mut node = 0;
        let value = loop {
            // An effect can hand control to either player. Depth parity
            // does not tell us whether to maximize or minimize root value.
            let i = self.nodes[node].select(sim.root_to_play());
            if !sim.step(i) {
                return false;
            }
            self.path.push((node, i));
            if let Some(value) = sim.terminal() {
                if !(-1.0..=1.0).contains(&value) {
                    return false;
                }
                break value;
            }
            if let Some(next) = self.nodes[node].edges[i].child {
                node = next;
                continue;
            }
            let priors = sim.priors();
            if priors.is_empty() {
                return false;
            }
            let Some(value) = sim.leaf().filter(|v| (-1.0..=1.0).contains(v)) else {
                return false;
            };
            self.nodes[node].edges[i].child = Some(self.nodes.len());
            self.nodes.push(Node::new(&priors));
            break value;
        };
        for &(node, i) in &self.path {
            let parent = &mut self.nodes[node];
            parent.visits += 1;
            let edge = &mut parent.edges[i];
            edge.visits += 1;
            edge.total += value;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temperature_and_first_visit_preserve_engine_order() {
        let mut node = Node::new(&[0.1, 0.9, 0.]);
        assert!((node.edges[0].prior - 0.25).abs() < 1e-6);
        assert!((node.edges[1].prior - 0.75).abs() < 1e-6);
        assert_eq!(node.edges[2].prior, 0.);
        assert_eq!(node.select(true), 1);
        let blank = Node::new(&[0., 0.]);
        assert_eq!(blank.edges[1].prior, 0.5);
        assert_eq!(blank.select(false), 0);
        // At N=1 the prior boost difference is 5 * (.75 / 2 - .25).
        node.visits = 1;
        node.edges[1].visits = 1;
        node.edges[1].total = -0.62;
        assert_eq!(node.select(true), 1);
        node.edges[1].total = -0.63;
        assert_eq!(node.select(true), 0);
    }

    // Root can take an immediate draw or let the next actor choose
    // a loss or win for root. A static leaf cannot tell the two apart.
    #[derive(Default)]
    struct Choice {
        path: Vec<usize>,
        same_actor: bool,
        abort: bool,
    }

    impl Simulator for Choice {
        fn step(&mut self, i: usize) -> bool {
            if self.abort && !self.path.is_empty() {
                return false;
            }
            self.path.push(i);
            true
        }
        fn terminal(&self) -> Option<f32> {
            match *self.path.as_slice() {
                [] | [1] => None,
                [0] => Some(0.),
                [1, 0] => Some(-1.),
                [1, 1] => Some(1.),
                _ => panic!("illegal continuation"),
            }
        }
        fn root_to_play(&self) -> bool {
            self.path.is_empty() || self.same_actor
        }
        fn priors(&self) -> Vec<f32> {
            assert_eq!(self.path, [1]);
            vec![0.5, 0.5]
        }
        fn leaf(&mut self) -> Option<f32> {
            assert_eq!(self.path, [1]);
            (!self.abort).then_some(0.)
        }
    }

    #[test]
    fn choice_owner_decides_whether_to_take_the_second_action() {
        for same_actor in [true, false] {
            let mut tree = Tree::new(&[0.5, 0.5]);
            for n in 1..=128 {
                assert!(tree.simulate(&mut Choice {
                    same_actor,
                    ..Choice::default()
                }));
                assert_eq!(tree.visits().sum::<u32>(), n);
            }
            let root = &tree.nodes[0].edges;
            let reply = &tree.nodes[1].edges;
            assert_eq!(root[1].visits > root[0].visits, same_actor);
            assert_eq!(reply[1].visits > reply[0].visits, same_actor);
            assert_eq!(root[1].total, reply[0].total + reply[1].total);
            assert_eq!(tree.nodes[1].visits + 1, root[1].visits);
        }
    }

    #[test]
    fn cancelled_leaf_or_step_leaves_the_tree_unchanged() {
        let mut tree = Tree::new(&[0., 1.]);
        for n in 0..2 {
            assert!(!tree.simulate(&mut Choice {
                abort: true,
                ..Choice::default()
            }));
            assert_eq!(tree.nodes.len(), 1 + n);
            assert_eq!(tree.visits().collect::<Vec<_>>(), [0, n as u32]);
            assert!(tree.simulate(&mut Choice::default()));
        }
        assert_eq!(tree.nodes[1].visits, 1);
        assert_eq!(tree.nodes[0].edges[1].total, -1.);
    }

    #[test]
    fn terminal_value_reaches_every_ancestor_once_even_on_long_chains() {
        struct Chain(u32);
        impl Simulator for Chain {
            fn step(&mut self, i: usize) -> bool {
                assert_eq!(i, 0);
                self.0 -= 1;
                true
            }
            fn terminal(&self) -> Option<f32> {
                (self.0 == 0).then_some(-1.)
            }
            fn root_to_play(&self) -> bool {
                self.0.is_multiple_of(3)
            }
            fn priors(&self) -> Vec<f32> {
                vec![1.]
            }
            fn leaf(&mut self) -> Option<f32> {
                Some(0.)
            }
        }
        let mut tree = Tree::new(&[1.]);
        for _ in 0..129 {
            assert!(tree.simulate(&mut Chain(129)));
        }
        assert_eq!(tree.nodes.len(), 129);
        for (i, node) in tree.nodes.iter().enumerate() {
            assert_eq!(node.visits, 129 - i as u32);
            assert_eq!(node.edges[0].total, -1.);
        }
    }
}
