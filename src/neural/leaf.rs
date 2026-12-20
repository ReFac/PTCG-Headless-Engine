//! Optional rollout evaluators. The value is always in the simulated actor's
//! frame. Search alone converts this to a root- or seat-zero-relative score.
use super::{league::linear, tokens, DeckPlan, Master};
use crate::{game::Observation, Game};
use serde::Deserialize;
use std::{fs, path::Path};

pub const INPUTS: usize = tokens::TOKENS * tokens::DIM + 1;
const WIDTH: usize = 64;
const HIDDEN: usize = 32;

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeafMode {
    #[default]
    Legacy,
    Planning,
    Distilled,
}

#[derive(Default, Clone)]
pub(super) struct Evaluator {
    mode: LeafMode,
    student: Option<Box<Student>>,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Student {
    format: String,
    region: String,
    teacher_fnv1a64: String,
    training_fnv1a64: String,
    layers: [Vec<f32>; 3],
}

impl Student {
    fn predict(&self, x: &[f32; INPUTS]) -> f32 {
        let h = linear::<WIDTH>(x, &self.layers[0]).map(|x| x.max(0.));
        let z = linear::<HIDDEN>(&h, &self.layers[1]).map(|x| x.max(0.));
        linear::<1>(&z, &self.layers[2])[0].tanh()
    }
}

// Use the transfer prediction for channel zero, but the original state
// features for the tokens. The transfer head repurposes several channels.
fn inputs(model: &Master, g: &Game<'_>, o: &Observation<'_>, plan: &DeckPlan) -> [f32; INPUTS] {
    let cards = &g.catalog().cards;
    let base = model.student.deck_state(cards, o, plan.ids());
    let legacy = model.shared.as_ref().map_or(base.value, |head| {
        head.transfer_state(cards, o, plan, &base).value
    });
    let mut rows = tokens::encode_view(g, o, base.x.first_chunk().unwrap(), None);
    g.encode_recent(&mut rows[12..]);
    let mut out = [0.; INPUTS];
    out[0] = legacy;
    out[1..].copy_from_slice(rows.as_flattened());
    out
}

impl Master {
    /// Install weights without changing the active search mode.
    pub fn install_leaf(&mut self, path: &Path) -> Result<(), String> {
        let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let s: Student = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        let teacher = self
            .league
            .as_ref()
            .filter(|m| m.has_planning())
            .ok_or("leaf requires a registered planning teacher")?;
        let sizes = [(INPUTS + 1) * WIDTH, (WIDTH + 1) * HIDDEN, HIDDEN + 1];
        if s.format != "planning-leaf-v1"
            || teacher.region() != Some(&s.region)
            || s.teacher_fnv1a64 != teacher.fingerprint
            || teacher
                .registered
                .as_ref()
                .is_none_or(|m| s.training_fnv1a64 != m.training_fnv1a64)
            || s.layers
                .iter()
                .zip(sizes)
                .any(|(w, n)| w.len() != n || w.iter().any(|x| !x.is_finite() || x.abs() > 16.))
        {
            return Err("incompatible leaf weights or planning teacher".into());
        }
        self.evaluator.student = Some(Box::new(s));
        Ok(())
    }

    pub fn set_leaf_mode(&mut self, mode: LeafMode) -> Result<(), String> {
        if mode != LeafMode::Legacy && (!self.has_planning() || self.hand.is_none()) {
            return Err("leaf requires the planning and hand networks".into());
        }
        if mode == LeafMode::Distilled && self.evaluator.student.is_none() {
            return Err("no distilled leaf installed".into());
        }
        if mode != LeafMode::Distilled {
            self.response = None;
        }
        self.evaluator.mode = mode;
        Ok(())
    }

    /// Shared by the offline distillation runner and the CPU network.
    pub fn leaf_inputs(&self, g: &Game<'_>) -> [f32; INPUTS] {
        inputs(self, g, &g.observe(), &DeckPlan::for_actor(g))
    }

    /// Score before search mixes in its board heuristic.
    pub fn leaf_value(&self, g: &Game<'_>) -> f32 {
        if let Some(end) = g.outcome() {
            return f32::from(end.reward()[g.actor()]);
        }
        self.evaluate_leaf(g, &g.observe(), &DeckPlan::for_actor(g))
    }

    pub(super) fn evaluate_leaf(&self, g: &Game<'_>, o: &Observation<'_>, plan: &DeckPlan) -> f32 {
        if self.evaluator.mode == LeafMode::Planning {
            return self.value(g);
        }
        if self.evaluator.mode == LeafMode::Legacy {
            return self.leaf(&g.catalog().cards, o, plan);
        }
        self.evaluator
            .student
            .as_ref()
            .expect("checked when enabling distillation")
            .predict(&inputs(self, g, o, plan))
    }
}
