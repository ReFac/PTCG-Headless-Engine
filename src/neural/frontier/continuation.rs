//! Compact continuation policy. Training and sampled play share the same
//! features. Only the acting seat's observation and public registration enter.
use super::{conversion, development, frontier_tactics, strategy, strong_rollout, tempo, DeckPlan};
use crate::{
    cards::{Card, Kind},
    game::{Observation, Phase},
    neural::{features, league::linear, rival},
};
use serde::Deserialize;
use std::collections::HashMap;

const D: usize = 128;
const H: usize = 32;
pub const WIDTH: usize = D + 4;
pub type Row = [f32; WIDTH];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Policy {
    format: String,
    layers: [Vec<f32>; 2],
    // Keep source, auxiliary, target and payment offsets independent.
    cards: HashMap<String, [[f32; H]; 4]>,
    pub(super) rate: usize,
    #[serde(default)]
    memory: Option<Box<Memory>>,
    #[serde(default)]
    pub(super) plan_depth: usize,
    #[serde(default)]
    pub(super) relative: bool,
    #[serde(default)]
    pub(super) exchanges: bool,
    #[serde(default)]
    pub(super) allocation: bool,
    #[serde(default)]
    pub(super) stratified: bool,

    #[serde(default)]
    pub(super) adaptive: bool,
    #[serde(default)]
    pub(super) hand: Option<crate::neural::hand::HandNet>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Memory {
    cards: HashMap<String, [[f32; H]; 3]>,
    layer: Vec<f32>,
}

/// Only the acting player's hand and publicly visible field cards.
/// Card indices here refer to the current catalog, never print order.
pub fn situation(o: &Observation<'_>) -> [usize; 32] {
    let mut result = [0; 32];
    let mut hand = o.hand.to_vec();
    hand.sort_unstable();
    for (v, id) in result[..16].iter_mut().zip(hand) {
        *v = id + 1;
    }
    for (slice, b) in result[16..].chunks_exact_mut(8).zip([o.actor, 1 - o.actor]) {
        for (v, u) in slice.iter_mut().zip(o.boards[b].field) {
            *v = u.top() + 1;
        }
    }
    result
}

impl Memory {
    fn valid(&self) -> bool {
        !self.cards.is_empty()
            && self.cards.len() <= 2775
            && self.cards.keys().all(|k| k.starts_with("cn-"))
            && self.layer.len() == (H + 1) * H
            && self
                .cards
                .values()
                .flatten()
                .flatten()
                .chain(&self.layer)
                .all(|x| x.is_finite() && x.abs() <= 32.)
    }
    fn encode(&self, cards: &[Card], o: &Observation<'_>) -> [f32; H] {
        let mut state = [0.; H];
        for (i, id) in situation(o).into_iter().enumerate() {
            if id == 0 {
                continue;
            }
            let (group, scale) = match i {
                0..16 => (0, 0.4),
                16 => (1, 1.),
                17..24 => (1, 0.5),
                24 => (2, 1.),
                _ => (2, 0.5),
            };
            if let Some(v) = self.cards.get(&cards[id - 1].id) {
                for (x, w) in state.iter_mut().zip(v[group]) {
                    *x += scale * w;
                }
            }
        }
        state
    }
}

impl Policy {
    pub(super) fn valid(&self) -> bool {
        self.format == "continuation-v1"
            && self.plan_depth <= 6
            && (!self.allocation || self.exchanges)
            && (!self.stratified || (self.exchanges && self.hand.is_some()))
            && (!self.exchanges || self.relative)
            && (!self.relative || (self.adaptive && self.plan_depth > 0))
            && self.memory.as_ref().is_none_or(|m| m.valid())
            && self
                .hand
                .as_ref()
                .is_none_or(|net| net.region() == Some("zh-CN") && net.validate().is_ok())
            && (1..=4).contains(&self.rate)
            && self.layers[0].len() == (D + 1) * H
            && self.layers[1].len() == H + 1
            && !self.cards.is_empty()
            && self.cards.len() <= 2775
            && self.cards.keys().all(|k| k.starts_with("cn-"))
            && self
                .layers
                .iter()
                .flatten()
                .chain(self.cards.values().flatten().flatten())
                .all(|x| x.is_finite() && x.abs() <= 32.)
    }

    fn logit(&self, cards: &[Card], x: &Row, state: Option<&[f32; H]>) -> f32 {
        let mut h = linear::<H>(&x[..D], &self.layers[0]);
        for (role, &t) in x[D..].iter().enumerate() {
            if t > 0. {
                if let Some(w) = self.cards.get(&cards[t as usize - 1].id) {
                    for (v, bias) in h.iter_mut().zip(w[role]) {
                        *v += bias;
                    }
                }
            }
        }
        if let (Some(state), Some(m)) = (state, &self.memory) {
            for (v, s) in h.iter_mut().zip(state) {
                *v = (*v + *s).max(0.);
            }
            let residual = linear::<H>(&h, &m.layer);
            for (v, r) in h.iter_mut().zip(residual) {
                *v += r.max(0.);
            }
        }
        linear::<1>(&h.map(|v| v.max(0.)), &self.layers[1])[0]
    }

    pub(super) fn logits<'a>(
        &'a self,
        cards: &'a [Card],
        o: &'a Observation<'_>,
        p: &'a DeckPlan,
    ) -> impl Iterator<Item = f32> + 'a {
        let state = self.memory.as_ref().map(|m| m.encode(cards, o));
        rows(cards, o, p).map(move |x| self.logit(cards, &x, state.as_ref()))
    }

    pub(super) fn choose(&self, cards: &[Card], o: &Observation<'_>, p: &DeckPlan) -> usize {
        super::best(self.logits(cards, o, p))
    }
}

pub fn rows<'a>(
    cards: &'a [Card],
    o: &'a Observation<'_>,
    plan: &'a DeckPlan,
) -> impl Iterator<Item = Row> + 'a {
    let mut v = strategy::scores(cards, o, plan);
    frontier_tactics::adjust(cards, o, plan, &mut v, false, true);
    strong_rollout::choose(cards, o, plan, &mut v, true, true);
    development::adjust(cards, o, plan, &mut v, false);
    conversion::adjust(cards, o, plan, &mut v, false);
    tempo::adjust(cards, o, plan, &mut v, false);
    let peak = v.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let us = &o.boards[o.actor];
    let them = &o.boards[1 - o.actor];
    let can_attack = o.actions.iter().any(|a| {
        matches!(
            a,
            crate::Action::Attack { .. }
                | crate::Action::Copy { .. }
                | crate::Action::Borrow { .. }
        )
    });
    v.into_iter().enumerate().map(move |(i, score)| {
        let mut x = [0.; WIDTH];
        let gap = (score - peak).clamp(-24., 0.);
        x[..96].copy_from_slice(&rival::describe(cards, o, plan, i, gap + 8.));
        x[96..108].copy_from_slice(&[
            (score / 16.).clamp(-3., 3.),
            (peak / 16.).clamp(-3., 3.),
            f32::from(o.phase == Phase::Main),
            f32::from(o.phase == Phase::Search),
            f32::from(o.phase == Phase::Resolve),
            f32::from(o.phase == Phase::Setup),
            f32::from(can_attack),
            f32::from(us.deck_count < 8),
            f32::from(us.prize_count <= 2),
            f32::from(them.prize_count <= 2),
            f32::from(us.field.len() == 1),
            f32::from(them.field.len() == 1),
        ]);
        for (r, id) in features::ids(cards, o, &o.actions[i])
            .into_iter()
            .enumerate()
        {
            let Some(id) = id else { continue };
            x[D + r] = (id + 1) as f32;
            let s = &mut x[108 + 5 * r..113 + 5 * r];
            s[0] = o.hand.iter().filter(|&&k| k == id).count() as f32 / 2.;
            s[1] = f32::from(us.field.iter().any(|u| u.top() == id));
            s[2] = f32::from(cards[id].ace());
            match &cards[id].kind {
                Kind::Pokemon(mon) => {
                    s[3] = mon.prizes as f32 / 3.;
                    s[4] = f32::from(
                        us.field
                            .iter()
                            .any(|u| mon.evolves_from.as_ref() == Some(&cards[u.top()].name)),
                    );
                }
                Kind::Energy(_) | Kind::Special(_) => s[3] = -1.,
                Kind::Trainer(_) => s[4] = -1.,
                _ => {}
            }
        }
        x
    })
}

#[cfg(test)]
mod tests {
    use super::super::Frontier;
    use crate::{library::project_root, Catalog, Game};
    use rand::SeedableRng;
    use rand_chacha::ChaCha8Rng;
    use std::path::Path;

    fn load(c: &Catalog, root: &Path) -> Frontier {
        Frontier::load(
            c,
            "zh-CN",
            &root.join("models/registered/planning-zh-CN.json"),
        )
        .unwrap()
    }

    #[test]
    fn stratified_samples_and_hand_guesses_use_only_the_public_pool() {
        let root = project_root();
        let dir = root.join("reports/training/v27/zh-CN");
        let c = Catalog::standard(
            "zh-CN",
            serde_json::from_str(include_str!("../../../configs/subway-20.json")).unwrap(),
        )
        .unwrap();
        let agent = load(&c, &root)
            .with_search_variant(26)
            .unwrap()
            .with_valuation(&dir.join("stratified.json"))
            .unwrap()
            .with_value(&dir.join("context.json"), "zh-CN")
            .unwrap();
        let hand = agent.continuation().unwrap().hand.as_ref().unwrap();
        let a = c.subway_deck("19").unwrap();
        let b = c.subway_deck("73").unwrap();
        let mut rng = ChaCha8Rng::seed_from_u64(2707);
        let mut checked = 0;
        for seed in 42..54 {
            let mut g = Game::new(&c, [&a, &b], seed, 1024).unwrap();
            for _ in 0..100 {
                if g.outcome().is_some() {
                    break;
                }
                if let Some(guess) = hand.predict_unknown(&g) {
                    let alt = g.sample_world(&mut rng).unwrap();
                    assert_eq!(guess.len(), g.retention_slots().unwrap().0);
                    assert_eq!(Some(guess), hand.predict_unknown(&alt));
                    let sample = |game: &Game<'_>| {
                        let prior = hand.prepare(game);
                        let mut stream = ChaCha8Rng::seed_from_u64(2735);
                        let mut strata = crate::neural::hand::Strata::default();
                        (0..16)
                            .map(|_| {
                                let world =
                                    prior.stratified(game, &mut stream, &mut strata).unwrap();
                                assert_eq!(world.legal(), game.legal());
                                world.hand_label().to_vec()
                            })
                            .collect::<Vec<_>>()
                    };
                    assert_eq!(sample(&g), sample(&alt));
                    assert_eq!(
                        agent.choose(&g, &mut rng.clone(), 192),
                        agent.choose(&alt, &mut rng.clone(), 192)
                    );
                    checked += 1;
                    break;
                }
                g.step(agent.choose(&g, &mut rng, 0)).unwrap();
            }
            if checked == 3 {
                break;
            }
        }
        assert_eq!(checked, 3);
    }

    #[test]
    fn v26_rejects_wrong_mode_and_preserves_hidden_information() {
        let root = project_root();
        let dir = root.join("reports/training/v26/zh-CN");
        let config = dir.join("search.json");
        let original = Catalog::standard("zh-CN", Default::default()).unwrap();
        assert!(load(&original, &root)
            .with_search_variant(26)
            .unwrap()
            .with_valuation(&config)
            .is_err());
        let c = Catalog::standard(
            "zh-CN",
            serde_json::from_str(include_str!("../../../configs/subway-20.json")).unwrap(),
        )
        .unwrap();
        assert!(load(&c, &root)
            .with_search_variant(24)
            .unwrap()
            .with_valuation(&config)
            .is_err());
        let agent = || {
            load(&c, &root)
                .with_search_variant(26)
                .unwrap()
                .with_valuation(&config)
                .unwrap()
                .with_value(&dir.join("frontier.json"), "zh-CN")
                .unwrap()
        };
        assert!(agent().with_search_variant(24).is_err());
        let net = agent();
        let candidate = root.join("reports/training/v27/zh-CN");
        let next = load(&c, &root)
            .with_search_variant(26)
            .unwrap()
            .with_valuation(&candidate.join("search.json"))
            .unwrap()
            .with_value(&candidate.join("context.json"), "zh-CN")
            .unwrap();
        let paired = load(&c, &root)
            .with_search_variant(26)
            .unwrap()
            .with_valuation(&candidate.join("relative.json"))
            .unwrap()
            .with_value(&candidate.join("context.json"), "zh-CN")
            .unwrap();
        let mut invalid: super::Policy = serde_json::from_value(
            serde_json::from_slice::<serde_json::Value>(
                &std::fs::read(candidate.join("search.json")).unwrap(),
            )
            .unwrap()["continuation"]
                .clone(),
        )
        .unwrap();
        assert!(invalid.valid());
        invalid.relative = true;
        invalid.plan_depth = 0;
        assert!(!invalid.valid());
        invalid.plan_depth = 7;
        assert!(!invalid.valid());
        invalid.plan_depth = 3;
        invalid.memory.as_mut().unwrap().layer.pop();
        assert!(!invalid.valid());
        let adaptive = load(&c, &root)
            .with_search_variant(26)
            .unwrap()
            .with_valuation(&dir.join("adaptive.json"))
            .unwrap()
            .with_value(&dir.join("calibrated.json"), "zh-CN")
            .unwrap();
        let context =
            crate::neural::frontier_value::FrontierValue::load(&dir.join("context.json"), "zh-CN")
                .unwrap();
        let a = c.subway_deck("19").unwrap();
        let b = c.subway_deck("73").unwrap();
        let mut rng = ChaCha8Rng::seed_from_u64(26);
        let mut checked = 0;
        for seed in 42..50 {
            let mut g = Game::new(&c, [&a, &b], seed, 1024).unwrap();
            while g.turn() == 0 {
                let picked = net.choose(&g, &mut rng, 8);
                g.step(picked).unwrap();
            }
            if g.legal().len() < 2 {
                continue;
            }
            let alt = g.sample_world(&mut rng).unwrap();
            assert_eq!(
                serde_json::to_vec(&g.observe()).unwrap(),
                serde_json::to_vec(&alt.observe()).unwrap()
            );
            let plans = crate::neural::frontier_value::public_plans(&g);
            let public = crate::neural::season_value::context(&g.observe(), &plans);
            assert_eq!(
                public,
                crate::neural::season_value::context(&alt.observe(), &plans)
            );
            assert_eq!(public[..60].iter().filter(|&&i| i > 0).count(), 60);
            assert_eq!(public[180..240].iter().filter(|&&i| i > 0).count(), 60);
            assert_eq!(
                context.value(&c.cards, &g.observe(), &plans),
                context.value(&c.cards, &alt.observe(), &plans)
            );
            let logits = net.continuation_logits(&g).unwrap();
            assert_eq!(logits.len(), g.legal().len());
            assert!(logits.iter().all(|x| x.is_finite()));
            assert_eq!(logits, net.continuation_logits(&alt).unwrap());
            assert_eq!(
                super::situation(&g.observe()),
                super::situation(&alt.observe())
            );
            assert_eq!(
                next.continuation_logits(&g).unwrap(),
                next.continuation_logits(&alt).unwrap()
            );
            let mut other = rng.clone();
            assert_eq!(
                net.choose(&g, &mut rng, 36),
                net.choose(&alt, &mut other, 36)
            );
            if checked == 0 {
                let mut r = rng.clone();
                let mut alternate = r.clone();
                assert_eq!(
                    adaptive.choose(&g, &mut r, 384),
                    adaptive.choose(&alt, &mut alternate, 384)
                );
                let mut r = rng.clone();
                let mut alternate = r.clone();
                assert_eq!(
                    next.choose(&g, &mut r, 384),
                    next.choose(&alt, &mut alternate, 384)
                );
                let mut r = rng.clone();
                let mut alternate = r.clone();
                assert_eq!(
                    paired.choose(&g, &mut r, 384),
                    paired.choose(&alt, &mut alternate, 384)
                );
                let mut tree = super::super::adaptive::Follow::default();
                let policy = adaptive.continuation().unwrap();
                let plans = crate::neural::frontier_value::public_plans(&g);
                assert!(tree.choice(&g, &g.observe(), policy, &plans).is_none());
                let (arm, choice) = tree
                    .choice(&alt, &alt.observe(), policy, &plans)
                    .expect("same view");
                assert!(choice < alt.legal().len());
                tree.back_up(arm, 0.5);
                let mut later = alt.clone();
                later.step(choice).unwrap();
                if later.outcome().is_none() {
                    assert!(tree
                        .choice(&later, &later.observe(), policy, &plans)
                        .is_none());
                }
            }
            checked += 1;
        }
        assert!(checked >= 2);
    }
}
