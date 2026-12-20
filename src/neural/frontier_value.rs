//! Deck-independent value head. The sampler and live search share this encoder.
//! The optional 20.0 extension maps public card roles to learned vectors.
//! Neither head uses deck labels, physical printing numbers or hidden zones.
use super::{features, league::linear, season_value as season, strategy, DeckPlan};
use crate::{
    cards::{Card, Kind, Trainer},
    game::Observation,
    special, Action,
};
use serde::Deserialize;
use std::{fs, path::Path};

pub const INPUTS: usize = 160;
const WIDTH: usize = 128;
const HIDDEN: usize = 64;

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrontierValue {
    format: String,
    regions: Vec<String>,
    layers: [Vec<f32>; 3],
    #[serde(default)]
    embeddings: Option<std::collections::HashMap<String, [f32; season::EMBED]>>,
}

impl FrontierValue {
    // A shared checkpoint has a canonical region order. A specialist is
    // valid only for its own catalog, even though feature sizes agree.
    fn supports(&self, region: &str) -> bool {
        matches!(region, "zh-CN" | "en")
            && (self.regions == ["zh-CN", "en"] || self.regions == [region])
    }

    pub fn load(path: &Path, region: &str) -> Result<Self, String> {
        let weights = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let net: Self = serde_json::from_slice(&weights).map_err(|e| e.to_string())?;
        let dim = match (net.format.as_str(), &net.embeddings) {
            ("frontier-value-v1", None) => INPUTS,
            ("frontier-season-v2" | "frontier-season-v3", Some(rows))
                if net.regions == ["zh-CN"]
                    && rows.len() == 2775
                    && rows.iter().all(|(key, w)| {
                        key.starts_with("cn-") && w.iter().all(|v| v.is_finite() && v.abs() <= 1.)
                    }) =>
            {
                if net.has_context() {
                    season::CONTEXT_WIDTH
                } else {
                    season::WIDTH
                }
            }
            _ => return Err("incompatible frontier value format".into()),
        };
        let sizes = [(dim + 1) * WIDTH, (WIDTH + 1) * HIDDEN, HIDDEN + 1];
        if !net.supports(region)
            || net
                .layers
                .iter()
                .zip(sizes)
                .any(|(w, n)| w.len() != n || w.iter().any(|v| !v.is_finite() || v.abs() > 32.))
        {
            return Err("incompatible frontier evaluator".into());
        }
        Ok(net)
    }

    pub(super) fn check_environment(
        &self,
        preview: Option<crate::environment::Preview>,
    ) -> Result<(), String> {
        if self.embeddings.is_some() && preview != Some(crate::environment::Preview::Subway20) {
            return Err("20.0 value weights require the mainland 20.0 preview".into());
        }
        Ok(())
    }

    fn has_context(&self) -> bool {
        self.format == "frontier-season-v3"
    }

    /// Dense-only probes use neutral values for absent role features.
    pub fn predict(&self, x: &[f32; INPUTS]) -> f32 {
        if self.embeddings.is_none() {
            return self.forward(x);
        }
        let mut extended = [0.; season::CONTEXT_WIDTH];
        extended[..INPUTS].copy_from_slice(x);
        self.forward(if self.has_context() {
            &extended
        } else {
            &extended[..season::WIDTH]
        })
    }

    /// Same token pooling as the training sampler. Each bag is unordered.
    pub fn predict_season(&self, cards: &[Card], state: &season::State) -> Option<f32> {
        self.predict_context(cards, state, None)
    }

    pub fn predict_context(
        &self,
        cards: &[Card],
        state: &season::State,
        context: Option<&[usize; season::CONTEXT]>,
    ) -> Option<f32> {
        let table = self.embeddings.as_ref()?;
        let mut x = [0.; season::CONTEXT_WIDTH];
        x[..season::DENSE].copy_from_slice(&state.dense);
        let mut offset = 0;
        for ((out, n), scale) in x[season::DENSE..]
            .chunks_exact_mut(season::EMBED)
            .zip(season::GROUPS)
            .zip([1., 1., 2., 2., 3., 2., 2.])
        {
            for &token in &state.tokens[offset..offset + n] {
                if token == 0 {
                    continue;
                }
                let card = cards.get(token - 1)?;
                if let Some(w) = table.get(&card.id) {
                    for (t, v) in out.iter_mut().zip(w) {
                        *t += v;
                    }
                }
            }
            for v in out {
                *v /= scale;
            }
            offset += n;
        }
        if !self.has_context() {
            return Some(self.forward(&x[..season::WIDTH]));
        }
        if let Some(tokens) = context {
            for ((pool, bucket), scale) in x[season::WIDTH..]
                .chunks_exact_mut(season::EMBED)
                .zip(tokens.chunks_exact(60))
                .zip([8., 5., 3., 8., 5., 3.])
            {
                for &t in bucket {
                    if t == 0 {
                        continue;
                    }
                    if let Some(vector) = table.get(&cards.get(t - 1)?.id) {
                        for (v, &a) in pool.iter_mut().zip(vector) {
                            *v += a;
                        }
                    }
                }
                for v in pool {
                    *v /= scale;
                }
            }
        }
        Some(self.forward(&x))
    }

    fn forward(&self, x: &[f32]) -> f32 {
        let h = linear::<WIDTH>(x, &self.layers[0]).map(|x| x.max(0.));
        let z = linear::<HIDDEN>(&h, &self.layers[1]).map(|x| x.max(0.));
        (0.5 * linear::<1>(&z, &self.layers[2])[0]).tanh()
    }

    pub fn value(&self, cards: &[Card], o: &Observation<'_>, plans: &[DeckPlan; 2]) -> f32 {
        if let Some(result) = &o.outcome {
            return f32::from(result.reward()[o.actor]);
        }
        if self.embeddings.is_some() {
            return self
                .predict_context(
                    cards,
                    &season::encode(cards, o, plans),
                    self.has_context()
                        .then(|| season::context(o, plans))
                        .as_ref(),
                )
                .expect("catalog-bound token");
        }
        self.predict(&inputs(cards, o, plans))
    }
}

/// Also used by the offline rollout sampler.
pub fn rollout(cards: &[Card], o: &Observation<'_>, plan: &DeckPlan) -> usize {
    super::search::best(strategy::scores(cards, o, plan).into_iter())
}

fn side_inputs(cards: &[Card], o: &Observation<'_>, plan: &DeckPlan, a: usize, x: &mut [f32]) {
    let p = &o.boards[a];
    let q = &o.boards[1 - a];
    let Some(target) = q.field.first() else {
        return;
    };
    let foe = cards[target.top()].stats();
    let hp = o.max_hp[1 - a][0].saturating_sub(target.damage);
    // Approximate damage for describing threat only. The engine decides
    // payments, legality, weakness and all actual knockouts.
    x[0] = f32::from(p.prize_count == 1);
    x[1] = f32::from(p.prize_count <= 2);
    x[2] = f32::from(p.prize_count <= foe.prizes);
    x[3] = p.deck_count.min(8) as f32 / 8.;
    x[4] = f32::from(p.deck_count < 2);
    x[5] = p.hand_count.min(4) as f32 / 4.;
    x[6] = f32::from(p.field.len() == 1);
    x[7] = f32::from(p.last_ko > 0 && p.last_ko + 1 >= o.turn);
    for (i, u) in p.field.iter().enumerate() {
        let s = cards[u.top()].stats();
        let health = o.max_hp[a][i].saturating_sub(u.damage) as f32;
        let quality = plan.priority(u.top());
        let h = features::holder(cards, o, a, u);
        let mut damage = [0u16; 3];
        let mut need = 5;
        for (j, attack) in s.attacks.iter().enumerate() {
            let info = if i == 0 && a == o.actor {
                o.attack_info.get(j)
            } else {
                None
            };
            let missing = info.map_or_else(
                || special::missing_for(cards, &u.energy, &attack.cost, h),
                |q| q.missing,
            );
            need = need.min(missing);
            let base = info.and_then(|q| q.scaled_damage).unwrap_or(attack.damage);
            let d = if foe.weakness == Some(s.element) {
                base.saturating_mul(2)
            } else if foe.resistance == Some(s.element) {
                base.saturating_sub(foe.resistance_amount)
            } else {
                base
            };
            for (n, out) in damage.iter_mut().enumerate() {
                if missing <= n {
                    *out = (*out).max(d);
                }
            }
        }
        let start = if i == 0 { 8 } else { 18 };
        let y = &mut x[start..start + 10];
        y[0] = y[0].max(quality);
        y[1] = y[1].max(health / 330.);
        y[2] = y[2].max(f32::from(s.prizes >= q.prize_count));
        y[3] = y[3].max(1. - need as f32 / 5.);
        for (j, d) in damage.iter().enumerate() {
            y[4 + j] = y[4 + j].max(f32::from(*d) / 300.);
            y[7 + j] = y[7 + j].max(f32::from(*d >= hp && hp > 0));
        }
        x[28] += quality / 5.;
        x[29] += quality * u.energy.len().min(3) as f32 / 5.;
        x[30] += f32::from(health >= 200.) / 3.;
        x[31] += f32::from(health <= 100.) / 3.;
        x[32] += f32::from(need <= 1 && damage[1] >= 100) / 3.;
        x[33] += f32::from(!s.printed_basic) / 3.;
        x[34] = x[34].max(health * quality / 300.);
        x[35] += f32::from(s.prizes > 1 && health <= 120.) / 3.;
    }
    for &id in p.discard {
        match &cards[id].kind {
            Kind::Pokemon(s) => {
                x[36] += plan.priority(id) / 6.;
                x[37] += f32::from(s.prizes > 1) / 3.;
            }
            Kind::Trainer(Trainer::Boss | Trainer::CounterCatcher | Trainer::Prime) => x[38] += 0.5,
            Kind::Trainer(t) if t.supporter() => x[39] += 0.1,
            _ => (),
        }
    }
}

pub fn inputs(cards: &[Card], o: &Observation<'_>, plans: &[DeckPlan; 2]) -> [f32; INPUTS] {
    let mut x = [0.; INPUTS];
    let me = o.actor;
    x[..64].copy_from_slice(&features::state(cards, o));
    side_inputs(cards, o, &plans[me], me, &mut x[64..104]);
    side_inputs(cards, o, &plans[1 - me], 1 - me, &mut x[104..144]);
    let y = &mut x[144..];
    for &id in o.hand {
        match &cards[id].kind {
            Kind::Pokemon(p) => {
                y[0] = y[0].max(plans[me].priority(id));
                y[1] = y[1].max(f32::from(p.printed_basic));
            }
            Kind::Trainer(t) => {
                use Trainer::*;
                y[2] = y[2].max(f32::from(
                    t.searches() || matches!(t, Arven | Vessel | BoxSearch | Jacq),
                ));
                y[3] = y[3].max(f32::from(matches!(
                    t,
                    Research | Lillie | Iono | Judge | Carmine | Draw3
                )));
                y[4] = y[4].max(f32::from(matches!(
                    t,
                    Boss | Catcher | CounterCatcher | Prime
                )));
                y[5] = y[5].max(f32::from(matches!(t, Switch | Turo | Prime)));
                y[6] = y[6].max(f32::from(matches!(t, Stretcher | Rod)));
                y[7] = y[7].max(f32::from(matches!(t, Candy)));
            }
            _ => (),
        }
    }
    for action in &o.actions {
        let i = match action {
            Action::Attack { .. }
            | Action::Borrow { .. }
            | Action::Copy { .. }
            | Action::Machine => 8,
            Action::Retreat { .. } => 9,
            Action::Evolve { .. } => 10,
            Action::Attach { slot: 0, .. } => 11,
            Action::Power { .. } => 12,
            Action::Place { .. } => 13,
            _ => continue,
        };
        y[i] = 1.;
    }
    y[14] = (o.actions.len() as f32).ln_1p() / 5.;
    y[15] = f32::from(o.turn <= 4);
    x.map(|n| n.clamp(-4., 4.))
}

/// Open-list mode, independent of the physical deck order.
pub fn public_plans(g: &crate::Game<'_>) -> [DeckPlan; 2] {
    g.public_decklists()
        .map(|d| DeckPlan::new(&g.catalog().cards, d))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{library::project_root, Catalog, Deck, Game};
    use rand::SeedableRng;
    use rand_chacha::ChaCha8Rng;

    #[test]
    fn specialists_are_restricted_to_their_catalog() {
        let mut net = FrontierValue::load(
            &project_root().join("models/registered/frontier.json"),
            "zh-CN",
        )
        .unwrap();
        for (own, other) in [("zh-CN", "en"), ("en", "zh-CN")] {
            net.regions = vec![own.into()];
            assert!(net.supports(own));
            assert!(!net.supports(other));
        }
        for invalid in [
            vec![],
            vec!["xx"],
            vec!["en", "zh-CN"],
            vec!["zh-CN", "zh-CN"],
            vec!["zh-CN", "en", "xx"],
        ] {
            net.regions = invalid.into_iter().map(String::from).collect();
            assert!(["zh-CN", "en", "xx"].iter().all(|r| !net.supports(r)));
        }
    }

    #[test]
    fn v25_only_uses_public_state_and_has_a_vector_for_every_preview_card() {
        let profile = serde_json::from_str(include_str!("../../configs/subway-20.json")).unwrap();
        let c = Catalog::standard("zh-CN", profile).unwrap();
        let path = project_root().join("reports/training/v25/zh-CN/frontier.json");
        assert!(FrontierValue::load(&path, "en").is_err());
        let net = FrontierValue::load(&path, "zh-CN").unwrap();
        assert!(net.check_environment(None).is_err());
        net.check_environment(c.environment().preview).unwrap();
        let table = net.embeddings.as_ref().unwrap();
        assert_eq!(table.len(), c.cards.len());
        assert!(c.cards.iter().all(|card| table.contains_key(&card.id)));
        let d = [c.subway_deck("1").unwrap(), c.subway_deck("95").unwrap()];
        let mut g = Game::new(&c, d.each_ref(), 25234, 1024).unwrap();
        while g.turn() == 0 {
            g.step(0).unwrap();
        }
        let mut rng = ChaCha8Rng::seed_from_u64(34);
        let plans = public_plans(&g);
        let o = g.observe();
        let baseline = net.value(&c.cards, &o, &plans);
        let features = season::encode(&c.cards, &o, &plans);
        assert!((-1.0..=1.0).contains(&baseline));
        for _ in 0..12 {
            let other = g.sample_world(&mut rng).unwrap();
            let alternate = season::encode(&c.cards, &other.observe(), &public_plans(&other));
            assert_eq!(features.dense, alternate.dense);
            assert_eq!(features.tokens, alternate.tokens);
            assert_eq!(net.predict_season(&c.cards, &alternate), Some(baseline));
        }
    }

    #[test]
    fn identical_public_views_and_registered_lists_produce_identical_values() {
        let root = project_root();
        let path = root.join("models/registered/frontier.json");
        assert!(FrontierValue::load(&path, "unknown").is_err());
        let mut rng = ChaCha8Rng::seed_from_u64(812);
        for (region, folder) in [("zh-CN", "fuzhou"), ("en", "en-event")] {
            let net = FrontierValue::load(&path, region).unwrap();
            let c = Catalog::standard(region, Default::default()).unwrap();
            let decks: [Deck; 2] = [1, 2].map(|n| {
                serde_json::from_slice(
                    &fs::read(root.join(format!("decks/{folder}/{n:02}.json"))).unwrap(),
                )
                .unwrap()
            });
            let mut g = Game::new(&c, decks.each_ref(), 82, 1024).unwrap();
            while g.turn() == 0 {
                g.step(0).unwrap();
            }
            let o = g.observe();
            let plans = public_plans(&g);
            let score = net.value(&c.cards, &o, &plans);
            assert!((-1.0..=1.0).contains(&score));
            for _ in 0..8 {
                let world = g.sample_world(&mut rng).unwrap();
                assert_eq!(
                    score,
                    net.value(&c.cards, &world.observe(), &public_plans(&world))
                );
            }
        }
    }
}
