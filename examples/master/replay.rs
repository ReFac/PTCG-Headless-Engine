//! Offline match logs for imitation learning. Replay seeds and both deck lists
//! belong in the verifier, never in the teacher's observation or model inputs.
use cardlab::{game::Reason, library::region_name, Catalog, Deck, Environment, Game};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs::File,
    io::{BufRead, BufReader},
    path::Path,
};

pub const LIMIT: u32 = 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Replay {
    version: u8,
    pub source: String,
    pub region: String,
    pub decks: [Deck; 2],
    pub seed: u64,
    pub seats: [bool; 2],
    pub actions: Vec<usize>,
    pub reward: [i8; 2],
    digest: String,
}

// Same FNV-1a over typed JSON as examples/trace.rs. Detects stale rules and
// accidental corruption. Does not authenticate a claimed teacher identity.
fn digest(value: &impl Serialize) -> Result<String, String> {
    let bytes = serde_json::to_vec(value).map_err(|e| e.to_string())?;
    let hash = bytes.into_iter().fold(0xcbf29ce484222325u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
    });
    Ok(format!("{hash:016x}"))
}

fn validate(source: &str, seats: [bool; 2]) -> Result<(), String> {
    if !matches!(source.split_once(':'), Some(("human" | "bot", name)) if !name.trim().is_empty())
        || source.chars().any(char::is_control)
    {
        return Err("expected human:<name> or bot:<name>".into());
    }
    if !seats.contains(&true) {
        return Err("select at least one teacher seat".into());
    }
    Ok(())
}

impl Replay {
    pub fn record(
        source: String,
        region: String,
        decks: [Deck; 2],
        seed: u64,
        seats: [bool; 2],
        c: &Catalog,
        mut choose: impl FnMut(&Game) -> usize,
    ) -> Result<Self, String> {
        validate(&source, seats)?;
        let region = region_name(&region)?.to_owned();
        c.verify_snapshot_region(&region)?;
        let mut game = Game::new(c, decks.each_ref(), seed, LIMIT)?;
        let inventory = [c.inventory(&decks[0])?, c.inventory(&decks[1])?];
        let mut actions = Vec::new();
        let mut states = Vec::new();
        loop {
            // Binds both the actor's information and ordered legal actions to
            // the selected index, including decisions during search and setup.
            states.push(digest(&game.observe())?);
            if game.outcome().is_some() {
                break;
            }
            let index = choose(&game);
            let step = game.steps() + 1;
            game.step(index).map_err(|e| format!("step {step}: {e}"))?;
            game.audit_inventory(inventory.each_ref())
                .map_err(|e| format!("step {step}: {e}"))?;
            actions.push(index);
        }
        let outcome = game.outcome().ok_or("incomplete match")?;
        if outcome.reason == Reason::StepLimit {
            return Err("truncated match cannot teach a result".into());
        }
        let reward = outcome.reward();
        let version = 1;
        // Cover the cards in the registered decks without hashing the whole
        // regional catalog on every training example.
        let cards: Vec<_> = decks
            .iter()
            .flat_map(|deck| deck.keys())
            .map(|id| c.lookup(id))
            .collect();
        let digest = digest(&(
            version,
            &source,
            &region,
            &decks,
            seed,
            seats,
            c.environment(),
            cards,
            &actions,
            states,
            reward,
        ))?;
        Ok(Self {
            version,
            source,
            region,
            decks,
            seed,
            seats,
            actions,
            reward,
            digest,
        })
    }

    pub fn play(
        &self,
        c: &Catalog,
        mut on_step: impl FnMut(&Game, usize),
    ) -> Result<[i8; 2], String> {
        if self.version != 1 || self.actions.is_empty() || self.actions.len() > LIMIT as usize {
            return Err("unsupported replay version or length".into());
        }
        // Validate the entire trajectory before invoking any callback. A bad
        // final decision must not leave earlier gradients in the learner.
        let checked = Self::record(
            self.source.clone(),
            self.region.clone(),
            self.decks.clone(),
            self.seed,
            self.seats,
            c,
            |g| {
                self.actions
                    .get(g.steps() as usize)
                    .copied()
                    .unwrap_or(usize::MAX)
            },
        )?;
        if self.region != checked.region
            || self.actions != checked.actions
            || self.reward != checked.reward
            || self.digest != checked.digest
        {
            return Err("replay content or rules mismatch".into());
        }
        let mut game = Game::new(c, self.decks.each_ref(), self.seed, LIMIT)?;
        for &index in &self.actions {
            if self.seats[game.actor()] {
                on_step(&game, index);
            }
            game.step(index)?;
        }
        Ok(checked.reward)
    }
}

// Keep trace v1's serialization order for inputs_digest. Policy names are
// metadata. Importing recorded decisions never loads stale policy checkpoints.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Inputs {
    region: String,
    seed: u64,
    policies: [String; 2],
    decks: [Deck; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    environment: Option<Environment>,
}

pub fn import(
    path: &Path,
    source: String,
    seats: [bool; 2],
    c: &Catalog,
) -> Result<Replay, String> {
    let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    read_trace(BufReader::new(file), source, seats, c)
}

fn read_trace(
    reader: impl BufRead,
    source: String,
    seats: [bool; 2],
    c: &Catalog,
) -> Result<Replay, String> {
    validate(&source, seats)?;
    if !source.starts_with("bot:") {
        return Err("trace v1 contains engine policies".into());
    }
    let mut lines = reader.lines();
    let mut read = || -> Result<Value, String> {
        let line = lines
            .next()
            .ok_or("unexpected end of trace")?
            .map_err(|e| e.to_string())?;
        serde_json::from_str(&line).map_err(|e| e.to_string())
    };
    let header = read()?;
    let inputs: Inputs =
        serde_json::from_value(header["offline"].clone()).map_err(|e| e.to_string())?;
    if header["kind"] != "header"
        || header["version"] != 1
        || header["limit"] != LIMIT
        || header["inputs_digest"] != digest(&inputs)?
    {
        return Err("trace header or inputs mismatch".into());
    }
    if header["catalog_digest"] != digest(&c.cards.as_ref())? {
        return Err("trace catalog mismatch".into());
    }
    // Two catalogs may have identical legal cards and gameplay rules under
    // different labels or explicit marks. Recheck deck legality in Game::new.
    let rules = |e: &Environment| digest(&(&e.modifiers, &e.ability_gates));
    if rules(&inputs.environment.unwrap_or_default())? != rules(c.environment())? {
        return Err("trace environment mismatch".into());
    }
    let mut game = Game::new(c, inputs.decks.each_ref(), inputs.seed, LIMIT)?;
    if header["initial_digest"] != digest(&game.observe())? {
        return Err("trace opening mismatch".into());
    }
    let mut actions = Vec::new();
    while game.outcome().is_none() {
        let row = read()?;
        let obs = game.observe();
        let step = obs.steps + 1;
        let index = row["index"]
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .ok_or_else(|| format!("step {step}: invalid index"))?;
        let action = obs
            .actions
            .get(index)
            .ok_or_else(|| format!("step {step}: illegal action"))?;
        if row["kind"] != "step"
            || row["step"] != step
            || row["actor"] != obs.actor
            || row["turn"] != obs.turn
            || row["phase"] != json!(obs.phase)
            || row["action"] != json!(action)["action"]
            || row["action_digest"] != digest(action)?
        {
            return Err(format!("step {step}: trace action mismatch"));
        }
        game.step(index)?;
        // Ignore the rendered public annotations. The engine regenerates all
        // training data from verified observations, including hidden searches.
        if row["state_digest"] != digest(&game.observe())? {
            return Err(format!("step {step}: trace state mismatch"));
        }
        actions.push(index);
    }
    let obs = game.observe();
    if read()?
        != json!({"kind":"end","steps":obs.steps,"turns":obs.turn,"outcome":obs.outcome,
            "reward":obs.reward,"truncated":obs.truncated,"counts":game.audit_counts()})
        || lines.next().is_some()
    {
        return Err("trace result mismatch or extra rows".into());
    }
    Replay::record(
        source,
        inputs.region,
        inputs.decks,
        inputs.seed,
        seats,
        c,
        |g| actions[g.steps() as usize],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use cardlab::{library::project_root, Action};
    use std::sync::OnceLock;

    fn english() -> &'static Catalog {
        static C: OnceLock<Catalog> = OnceLock::new();
        C.get_or_init(|| Catalog::standard("en", Environment::default()).unwrap())
    }

    fn recorded() -> Replay {
        let decks = [
            serde_json::from_str(include_str!("../../decks/en-fire.json")).unwrap(),
            serde_json::from_str(include_str!("../../decks/en-water.json")).unwrap(),
        ];
        Replay::record(
            "bot:pass".into(),
            "en".into(),
            decks,
            67,
            [false, true],
            english(),
            |g| {
                g.legal()
                    .iter()
                    .position(|a| matches!(a, Action::End | Action::Ready))
                    .unwrap_or(0)
            },
        )
        .unwrap()
    }

    #[test]
    fn round_trip_only_teaches_selected_seat_before_its_action() {
        let bytes = serde_json::to_vec(&recorded()).unwrap();
        let game: Replay = serde_json::from_slice(&bytes).unwrap();
        let mut taught = 0;
        let reward = game
            .play(english(), |g, index| {
                assert_eq!(g.actor(), 1);
                assert_eq!(index, game.actions[g.steps() as usize]);
                assert!(index < g.legal().len());
                assert!(g.outcome().is_none());
                taught += 1;
            })
            .unwrap();
        assert_eq!(reward, game.reward);
        assert!(taught > 0 && taught < game.actions.len());
    }

    #[test]
    fn corrupt_or_partial_matches_never_invoke_the_learner() {
        let mut game = recorded();
        let reject = |game: &Replay| {
            assert!(game
                .play(english(), |_, _| panic!("unverified training sample"))
                .is_err());
        };
        game.actions.push(0);
        reject(&game);
        game.actions.pop();
        let end = game.actions.pop().unwrap();
        reject(&game);
        game.actions.push(usize::MAX);
        reject(&game);
        *game.actions.last_mut().unwrap() = end;
        game.digest.clear();
        reject(&game);
        assert!(validate("human:", [true, true]).is_err());
        assert!(validate("unlabelled", [true, true]).is_err());
        assert!(validate("human:test", [false; 2]).is_err());
        assert!(validate("human:test", [true, false]).is_ok());
    }

    #[test]
    fn imports_engine_trace_and_rejects_state_or_result_tampering() {
        let c = Catalog::standard("zh-CN", Environment::default()).unwrap();
        let path = project_root().join("reports/engine/trace.jsonl");
        let game = import(&path, "bot:trace".into(), [true; 2], &c).unwrap();
        let mut taught = 0;
        game.play(&c, |_, _| taught += 1).unwrap();
        assert_eq!(taught, game.actions.len());
        let trace = std::fs::read_to_string(path).unwrap();
        let damaged = trace.replacen("\"state_digest\":\"", "\"state_digest\":\"bad", 1);
        for bad in [damaged, format!("{trace}{{}}\n")] {
            assert!(read_trace(bad.as_bytes(), "bot:trace".into(), [true; 2], &c).is_err());
        }
    }
}
