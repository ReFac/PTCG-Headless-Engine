//! Actor-relative leaf features shared by deterministic training replay and play.
//! Keep both boards separate until the per-side material cap has been applied.
use super::{public_plans, DeckPlan, Frontier, Game, Observation, Path};
use serde::{Deserialize, Serialize};

#[derive(Serialize)]
struct Material {
    hp: f32,
    energy: f32,
    priority: f32,
    prizes: f32,
    hand: f32,
    shortage: f32,
}

impl Material {
    fn from_board(o: &Observation<'_>, a: usize, plan: &DeckPlan) -> Self {
        let b = &o.boards[a];
        let mut m = Self {
            hp: 0.,
            energy: 0.,
            priority: 0.,
            prizes: b.prize_count as f32,
            hand: b.hand_count.min(8) as f32,
            shortage: 4usize.saturating_sub(b.deck_count) as f32,
        };
        for (slot, unit) in b.field.iter().enumerate() {
            m.hp += o.max_hp[a][slot].saturating_sub(unit.damage) as f32;
            m.energy += unit.energy.len().min(3) as f32;
            m.priority += plan.priority(unit.top());
        }
        m
    }

    fn score(&self, weights: &[f32; 6]) -> f32 {
        let [h, e, p, prize, hand, deck] = *weights;
        (h * self.hp + e * self.energy + p * self.priority).min(1.) - prize * self.prizes
            + hand * self.hand
            - deck * self.shortage
    }
}

#[derive(Serialize)]
pub(super) struct Features {
    frontier: f32,
    distilled: f32,
    boards: [Material; 2],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Valuation {
    format: String,
    region: String,
    mix: [f32; 3],
    material: [f32; 6],
    #[serde(default)]
    continuation: Option<Box<super::continuation::Policy>>,
}

impl Valuation {
    fn valid(&self, region: &str) -> bool {
        self.format == "paired-leaf-v1"
            && self.region == region
            && self.mix.iter().all(|x| (0.0..=1.).contains(x))
            && (self.mix.iter().sum::<f32>() - 1.).abs() < 1e-5
            && self
                .material
                .iter()
                .zip([0.004, 0.35, 0.4, 1.5, 0.25, 1.])
                .all(|(x, cap)| (0.0..=cap).contains(x))
    }

    pub(super) fn evaluate(
        &self,
        model: &Frontier,
        g: &Game<'_>,
        o: &Observation<'_>,
        plans: &[DeckPlan; 2],
    ) -> f32 {
        self.score(model.leaf_features(g, o, plans))
    }

    fn score(&self, f: Features) -> f32 {
        let [ours, theirs] = f.boards.map(|b| b.score(&self.material));
        self.mix[0] * f.frontier + self.mix[1] * f.distilled + self.mix[2] * (ours - theirs).tanh()
    }
}

impl Frontier {
    pub(super) fn continuation(&self) -> Option<&super::continuation::Policy> {
        self.valuation.as_ref()?.continuation.as_deref()
    }
    pub fn continuation_logits(&self, g: &Game<'_>) -> Option<Vec<f32>> {
        let net = self.continuation()?;
        let o = g.observe();
        let cards = &g.catalog().cards;
        Some(net.logits(cards, &o, &public_plans(g)[o.actor]).collect())
    }
    pub fn with_valuation(mut self, path: &Path) -> Result<Self, String> {
        let region = self
            .master
            .hand_network()
            .and_then(|h| h.region())
            .ok_or("missing region")?;
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let weights: Valuation = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        if weights.continuation.as_ref().is_some_and(|net| {
            self.variant != 26
                || region != "zh-CN"
                || self.preview != Some(crate::environment::Preview::Subway20)
                || !net.valid()
        }) {
            return Err("invalid 20.0 continuation policy or variant".into());
        }
        if self.variant < 20 || self.action_value.is_some() || !weights.valid(region) {
            return Err("invalid paired leaf weights or unsupported search variant".into());
        }
        self.valuation = Some(weights);
        Ok(self)
    }

    pub(super) fn leaf_features(
        &self,
        g: &Game<'_>,
        o: &Observation<'_>,
        plans: &[DeckPlan; 2],
    ) -> Features {
        Features {
            frontier: self.value.value(&g.catalog().cards, o, plans),
            distilled: self.master.evaluate_leaf(g, o, &plans[o.actor]),
            boards: [o.actor, 1 - o.actor].map(|a| Material::from_board(o, a, &plans[a])),
        }
    }

    /// Pre-action training features only. There is no outcome or selected action.
    pub fn value_features(&self, g: &Game<'_>) -> serde_json::Value {
        let o = g.observe();
        let plans = public_plans(g);
        let mut x = serde_json::json!(self.leaf_features(g, &o, &plans));
        if matches!(self.variant, 24 | 26) && plans[o.actor].hand_fuel.is_some() {
            x["tempo"] = super::tempo::evaluate(&g.catalog().cards, &o, &plans, o.actor, 0.).into();
        }
        x
    }
}

impl Features {
    pub(super) fn inputs(&self, turn: u32) -> [f32; 16] {
        let mut x = [0.; 16];
        x[..4].copy_from_slice(&[
            self.frontier,
            self.distilled,
            (self.frontier - self.distilled).abs(),
            turn.min(20) as f32 / 20.,
        ]);
        for (slice, b) in x[4..].chunks_mut(6).zip(&self.boards) {
            slice.copy_from_slice(&[
                b.hp / 1000.,
                b.energy / 10.,
                b.priority / 5.,
                b.prizes / 6.,
                b.hand / 8.,
                b.shortage / 4.,
            ]);
        }
        x
    }
}

impl Valuation {
    pub(super) fn dynamic(
        &self,
        model: &Frontier,
        g: &Game<'_>,
        o: &Observation<'_>,
        plans: &[DeckPlan; 2],
        router: &super::router::Router,
    ) -> f32 {
        let f = model.leaf_features(g, o, plans);
        let mix = router.mix(&f.inputs(o.turn));
        let [a, b] = f.boards.map(|b| b.score(&self.material));
        mix[0] * f.frontier + mix[1] * f.distilled + mix[2] * (a - b).tanh()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preset() -> Valuation {
        Valuation {
            format: "paired-leaf-v1".into(),
            region: "zh-CN".into(),
            mix: [0.25, 0.4, 0.35],
            continuation: None,
            material: [0.0005, 0.042, 0.045, 0.25, 0.026, 0.13],
        }
    }

    #[test]
    fn reject_other_regions_and_invalid_coefficients() {
        let mut w = preset();
        assert!(w.valid("zh-CN"));
        assert!(!w.valid("en"));
        for mix in [[0.1, 0.3, 0.4], [0.4, -0.1, 0.7], [f32::NAN, 0., 1.]] {
            w.mix = mix;
            assert!(!w.valid("zh-CN"));
        }
        w = preset();
        w.material[5] = -0.1;
        assert!(!w.valid("zh-CN"));
        w.material[5] = f32::INFINITY;
        assert!(!w.valid("zh-CN"));
    }

    #[test]
    fn score_is_antisymmetric_with_per_board_caps_and_correct_deck_penalty() {
        let w = preset();
        let side = |shortage| Material {
            hp: 1800.,
            energy: 9.,
            priority: 2.,
            prizes: 2.,
            hand: 3.,
            shortage,
        };
        let x = w.score(Features {
            frontier: 0.5,
            distilled: -0.125,
            boards: [side(0.), side(3.)],
        });
        let y = w.score(Features {
            frontier: -0.5,
            distilled: 0.125,
            boards: [side(3.), side(0.)],
        });
        assert!((side(0.).score(&w.material) - 0.578).abs() < 1e-6);
        assert!((x - (0.075 + 0.35 * 0.39f32.tanh())).abs() < 1e-6);
        assert_eq!(x, -y);
    }
}
