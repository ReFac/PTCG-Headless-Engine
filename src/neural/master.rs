//! Self-contained student with one vector block per canonical rules identity.
//! Regional indices are bound at runtime and never written into the checkpoint.
use super::{search::best, *};
use crate::Game;
use std::{collections::BTreeMap, fs};

const FORMAT: &str = "master-v1";
const TRANSFER: &str = "master-transfer-v1";
#[derive(Serialize, Deserialize)]
struct Header {
    format: String,
    ids: Vec<String>,
    games: u64,
    seed: u64,
    teacher: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shared: Option<Model>,
}
pub struct Master {
    region: Option<&'static str>,
    ids: Vec<String>,
    pub(super) student: Model,
    pub(super) shared: Option<Model>,
    pub(super) league: Option<Box<league::League>>,
    pub(super) evaluator: leaf::Evaluator,
    pub(super) response: Option<Box<rival::Rival>>,
    pub(super) hand: Option<Box<hand::HandNet>>,
}
fn mapping(
    c: &Catalog,
    ids: &[String],
    allow_missing: bool,
) -> Result<Vec<Option<(String, usize)>>, String> {
    c.cards
        .iter()
        .map(|card| {
            let key = c
                .canonical_id(&card.id)
                .ok_or_else(|| format!("unlinked {}", card.id))?;
            let slot = match ids.binary_search_by(|k| k.as_str().cmp(key)) {
                Ok(slot) => slot,
                Err(_) if allow_missing => return Ok(None),
                Err(_) => return Err(format!("missing card {key}, retrain or expand student")),
            };
            Ok(Some((card.id.clone(), TABLE + slot * E)))
        })
        .collect()
}

impl Master {
    /// Transfer the old model's encoder and matching cards. All new rows
    /// start at zero. Frozen teacher is never mutated or needed for inference.
    pub fn bootstrap(
        teacher: &Model,
        origin: &Catalog,
        catalogs: &[&Catalog],
    ) -> Result<Self, String> {
        teacher.validate()?;
        let mut keys = BTreeSet::new();
        for c in catalogs {
            for card in &*c.cards {
                keys.insert(
                    c.canonical_id(&card.id)
                        .ok_or("missing canonical id")?
                        .to_owned(),
                );
            }
        }
        let ids: Vec<_> = keys.into_iter().collect();
        let mut student = teacher.clone();
        student.tokens = mapping(origin, &ids, false)?;
        student.weights.truncate(TABLE);
        student.weights.resize(TABLE + ids.len() * E, 0.);
        student.games = 0;
        for (i, token) in student.tokens.iter().enumerate() {
            if let (Some((_, dst)), Some(src)) = (token, teacher.token(&origin.cards, i)) {
                student.weights[*dst..*dst + E].copy_from_slice(&teacher.weights[src..src + E]);
            }
        }
        Ok(Self {
            region: origin.standard_region(),
            ids,
            student,
            shared: None,
            league: None,
            evaluator: Default::default(),
            response: None,
            hand: None,
        })
    }
    pub fn bind(&mut self, c: &Catalog) -> Result<(), String> {
        for expected in [
            self.league.as_ref().and_then(|m| m.region()),
            self.hand.as_ref().and_then(|m| m.region()),
        ]
        .into_iter()
        .flatten()
        {
            if c.standard_region() != Some(expected) {
                return Err("regional model cannot switch catalogs".into());
            }
        }
        self.student.tokens = mapping(c, &self.ids, false)?;
        self.region = c.standard_region();
        Ok(())
    }
    pub fn parameters(&self) -> usize {
        self.student.parameter_count() + self.shared.as_ref().map_or(0, Model::parameter_count)
    }
    pub fn count(&self) -> usize {
        self.ids.len()
    }
    pub fn save(&self, path: &Path) -> Result<(), String> {
        if self.league.is_some() || self.hand.is_some() {
            return Err("league actors use separate frozen base, policy and hand files".into());
        }
        let header = Header {
            format: if self.shared.is_some() {
                TRANSFER
            } else {
                FORMAT
            }
            .into(),
            shared: self.shared.clone(),
            ids: self.ids.clone(),
            games: self.student.games,
            seed: self.student.seed,
            teacher: self.student.signature.clone(),
        };
        let mut bytes = serde_json::to_vec(&header).map_err(|e| e.to_string())?;
        bytes.push(b'\n');
        for x in &self.student.weights {
            bytes.extend_from_slice(&x.to_le_bytes());
        }
        fs::write(path, bytes).map_err(|e| e.to_string())
    }
    pub fn load(path: &Path, c: &Catalog) -> Result<Self, String> {
        Self::read(path, c, false)
    }

    /// Opt-in inference on a newer catalog. Only a transfer checkpoint may
    /// omit embeddings. Unknown cards still need executable, linked rules.
    /// Loading for training, binding and benchmark entry remain strict.
    pub fn load_transfer(path: &Path, c: &Catalog) -> Result<Self, String> {
        Self::read(path, c, true)
    }

    /// Regional indices using the shared features alone for card identity.
    pub fn unembedded_indices(&self) -> impl Iterator<Item = usize> + '_ {
        self.student
            .tokens
            .iter()
            .enumerate()
            .filter_map(|(i, token)| token.is_none().then_some(i))
    }

    fn read(path: &Path, c: &Catalog, transfer_only: bool) -> Result<Self, String> {
        let file = fs::read(path).map_err(|e| e.to_string())?;
        let end = file
            .iter()
            .position(|&b| b == b'\n')
            .ok_or("missing master header")?;
        let h: Header = serde_json::from_slice(&file[..end]).map_err(|e| e.to_string())?;
        let data = &file[end + 1..];
        if transfer_only && h.shared.is_none() {
            return Err("expected a transfer checkpoint".into());
        }
        if let Some(head) = &h.shared {
            head.validate()?;
            if !head.tokens.is_empty() || head.card_count() != 0 {
                return Err("transfer network may not contain ID tokens".into());
            }
        }
        let expected = if h.shared.is_some() { TRANSFER } else { FORMAT };
        if h.format != expected
            || !h.ids.windows(2).all(|x| x[0] < x[1])
            || data.len() != 4 * (TABLE + h.ids.len() * E)
        {
            return Err("bad master format or parameter count".into());
        }
        let weights: Vec<_> = data
            .as_chunks::<4>()
            .0
            .iter()
            .copied()
            .map(f32::from_le_bytes)
            .collect();
        if weights.iter().any(|x| !x.is_finite() || x.abs() > 32.) {
            return Err("bad master parameter".into());
        }
        let student = Model {
            format: h.format,
            tokens: mapping(c, &h.ids, transfer_only)?,
            weights,
            games: h.games,
            seed: h.seed,
            signature: h.teacher,
        };
        Ok(Self {
            region: c.standard_region(),
            ids: h.ids,
            shared: h.shared,
            league: None,
            evaluator: Default::default(),
            response: None,
            hand: None,
            student,
        })
    }

    pub fn changed_cards(&self, initial: &Self) -> BTreeMap<&str, bool> {
        assert_eq!(self.ids, initial.ids);
        self.ids
            .iter()
            .enumerate()
            .map(|(i, k)| {
                let r = TABLE + i * E..TABLE + (i + 1) * E;
                (
                    k.as_str(),
                    self.student.weights[r.clone()] != initial.student.weights[r],
                )
            })
            .collect()
    }
    /// Actual card gradients before weight decay and Adam momentum.
    pub fn card_gradients(&self, batch: &Batch) -> Vec<String> {
        self.ids
            .iter()
            .zip(batch.grad[TABLE..].as_chunks::<E>().0.iter())
            .filter(|(_, v)| v.iter().any(|&x| x != 0.))
            .map(|(id, _)| id.clone())
            .collect()
    }
    /// Retain the frozen per-card model and train a second network shared
    /// across languages and card identities. Does not reset a fitted head.
    pub fn enable_transfer(&mut self, seed: u64) -> Result<(), String> {
        if self.shared.is_some() {
            return Err("transfer network already installed".into());
        }
        self.shared = Some(Model::fresh(seed));
        Ok(())
    }
    pub fn has_transfer(&self) -> bool {
        self.shared.is_some()
    }
    fn learner(&self) -> &Model {
        self.shared.as_ref().unwrap_or(&self.student)
    }
    pub fn optimizer(&self) -> Optimizer {
        Optimizer::new(self.learner())
    }
    pub fn batch(&self) -> Batch {
        Batch::new(self.learner())
    }
    pub fn update(&mut self, opt: &mut Optimizer, batch: &Batch, games: u64) {
        opt.update(
            self.shared.as_mut().unwrap_or(&mut self.student),
            batch,
            games,
        );
    }

    pub(super) fn actor_prediction(&self, g: &Game<'_>, o: &Observation<'_>) -> Prediction {
        let p = self
            .student
            .deck_predict(&g.catalog().cards, o, g.public_decklists()[o.actor]);
        if let Some(head) = &self.shared {
            head.transfer(&g.catalog().cards, o, &DeckPlan::for_actor(g), p)
        } else {
            p
        }
    }

    /// Only call on verified complete games. Values use the *acting*
    /// seat, including during the opposing player's turn.
    pub fn imitate(&self, g: &Game<'_>, index: usize, reward: [i8; 2], batch: &mut Batch) -> f32 {
        let o = g.observe();
        let p = self.actor_prediction(g, &o);
        batch.imitate(self.learner(), p, index, reward[o.actor])
    }
    pub fn demonstrate(g: &Game<'_>) -> usize {
        let o = g.observe();
        if o.actions.len() == 1 {
            return 0;
        }
        let plan = DeckPlan::for_actor(g);
        best(tactics::scores(&g.catalog().cards, &o, &plan).into_iter())
    }
    /// Diagnostic copy for measuring the contribution of learned identities.
    /// The common state and action features remain available to both heads.
    pub fn without_card_inputs(&self) -> Self {
        let mut student = self.student.clone();
        student.weights[TABLE..].fill(0.);
        Self {
            region: self.region,
            ids: self.ids.clone(),
            shared: self.shared.clone(),
            league: self.league.clone(),
            evaluator: self.evaluator.clone(),
            response: self.response.clone(),
            hand: self.hand.clone(),
            student,
        }
    }
    pub fn install_league(&mut self, policy: league::League) -> Result<(), String> {
        if policy.region().is_some() && policy.region() != self.region {
            return Err("league policy region mismatch".into());
        }
        if self
            .hand
            .as_ref()
            .is_some_and(|hand| hand.region() != policy.region())
        {
            return Err("policy and hand networks have different regions".into());
        }
        if !self.has_transfer() {
            return Err("league policy requires a transfer encoder".into());
        }
        self.evaluator = Default::default();
        self.response = None;
        self.league = Some(Box::new(policy));
        Ok(())
    }
    pub fn install_hand(&mut self, hand: hand::HandNet) -> Result<(), String> {
        if hand.region().is_some() && hand.region() != self.region {
            return Err("hand network region mismatch".into());
        }
        if self
            .league
            .as_ref()
            .is_some_and(|policy| hand.region() != policy.region())
        {
            return Err("policy and hand networks have different regions".into());
        }
        hand.validate()?;
        self.evaluator = Default::default();
        self.response = None;
        self.hand = Some(Box::new(hand));
        Ok(())
    }
    pub fn has_planning(&self) -> bool {
        self.league.as_ref().is_some_and(|net| net.has_planning())
    }
    pub fn use_planning_belief(&mut self, enabled: bool) {
        if let Some(net) = &mut self.league {
            net.use_belief(enabled);
        }
    }
    pub fn hand_network(&self) -> Option<&hand::HandNet> {
        self.hand.as_deref()
    }
    pub fn describe_matchup(&self, g: &Game) -> Option<serde_json::Value> {
        self.league.as_ref()?.describe_matchup(g)
    }
    pub fn load_league(
        c: &Catalog,
        base: &Path,
        actor: &Path,
        hand: &Path,
    ) -> Result<Self, String> {
        let mut m = Self::load_transfer(base, c)?;
        let policy = league::League::load(actor)?;
        policy.check_components(base, hand)?;
        m.install_league(policy)?;
        m.install_hand(
            serde_json::from_slice(&fs::read(hand).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?,
        )?;
        Ok(m)
    }
    pub(super) fn rerank(&self, g: &Game<'_>, o: &Observation<'_>, p: &mut Prediction) {
        if let Some(net) = &self.league {
            let options = self.encode_options(g, o, p);
            let (probs, value) = net.evaluate_game(g, &options, self.hand_network());
            for action in &mut p.moves {
                action.p = 0.;
            }
            for (a, prob) in options.iter().zip(probs) {
                p.moves[a.index].p = prob;
            }
            p.state.value = value;
        }
    }
    pub fn policy(&self, g: &Game<'_>) -> usize {
        let o = g.observe();
        if o.actions.len() == 1 {
            return 0;
        }
        let mut p = self.actor_prediction(g, &o);
        self.rerank(g, &o, &mut p);
        best(p.moves.iter().map(|a| a.p))
    }
    pub fn choose(&self, g: &Game<'_>, rng: &mut impl Rng, sims: usize) -> usize {
        let planning = self.has_planning();
        self.choose_with_search(g, rng, sims, planning, planning && self.response.is_none())
    }
}
