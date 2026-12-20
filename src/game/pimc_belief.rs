//! Search-only substitutions. Never mutate the live match or its chance stream.
use super::*;

impl Game<'_> {
    // An assumed list must be followed by a fresh determinization. Keeping
    // this local prevents policies inspecting the real registration by mistake.
    pub(crate) fn pimc_hypothesis(
        &self,
        opponent: Vec<Id>,
        hand: &crate::neural::hand::HandNet,
        rng: &mut impl Rng,
    ) -> Option<Self> {
        let mut base = self.clone();
        Arc::make_mut(&mut base.decklists)[1 - self.actor] = opponent;
        base.pimc_world(&hand.prepare(&base), rng)
    }

    /// Keep fixed randomness on the path through the tree. At its frontier,
    /// independently draw future flips and shuffles for each rollout.
    pub(crate) fn rollout_rng(&mut self, seed: u64) {
        self.rng = ChaCha8Rng::seed_from_u64(seed);
    }
}
