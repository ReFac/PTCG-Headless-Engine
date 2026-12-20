//! Offline diagnostics. The seed, deck recipes and choice indices make the
//! complete trace unsuitable for agent input, even when "public" is redacted.
use cardlab::{
    game::{Inventory, Observation, Status},
    policy::Policy,
    Catalog, Deck, Environment, Game,
};
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, BufWriter, Write},
    process::ExitCode,
};

const LIMIT: u32 = 1024;
const USAGE: &str = "trace record <en|zh-CN> <deck0.json> <deck1.json> <seed> <output.jsonl> [greedy|random|trained|zero] [greedy|random|trained|zero] [--env <environment.json>]\ntrace replay <output.jsonl>";
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Inputs {
    region: String,
    seed: u64,
    policies: [Policy; 2],
    // Counts, never an ordered deck. Replay reads no paths from a trace.
    decks: [Deck; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    environment: Option<Environment>,
}

impl Inputs {
    fn cards(&self) -> Result<Catalog> {
        let environment = self.environment.clone().unwrap_or_default();
        Ok(Catalog::standard(&self.region, environment)?)
    }

    fn decks(&self) -> [&Deck; 2] {
        [&self.decks[0], &self.decks[1]]
    }
}

// Same reproducible FNV-1a fingerprint as the card revision checks. This is a
// consistency check, not authentication of a file from an untrusted source.
fn digest(value: &impl Serialize) -> Result<String> {
    let hash = serde_json::to_vec(value)?
        .iter()
        .fold(0xcbf29ce484222325u64, |h, &b| {
            (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
        });
    Ok(format!("{hash:016x}"))
}

fn model_digest(policies: &[Policy; 2]) -> Result<Option<String>> {
    let [a, b] = policies.each_ref().map(|policy| match policy {
        Policy::Trained(weights) => digest(weights).map(Some),
        Policy::Zero(weights) => digest(weights).map(Some),
        Policy::Random | Policy::Greedy => Ok(None),
    });
    // Preserve the original digest for a single model or a mirror match.
    Ok(match (a?, b?) {
        (Some(a), Some(b)) if a != b => Some(digest(&[a, b])?),
        (a, b) => a.or(b),
    })
}

#[derive(Default)]
struct Side {
    draws: u32,
    knockouts: u32,
    deck: usize,
    prizes: usize,
    held: usize,
    discard: usize,
    promote: bool,
    field: Vec<Value>,
}

impl Side {
    fn delta(&self, after: &Self) -> Value {
        let mut changed = Vec::new();
        for slot in 0..self.field.len().max(after.field.len()) {
            let before = self.field.get(slot);
            let now = after.field.get(slot);
            if before != now {
                changed.push(json!({"slot":slot, "before":before, "after":now}));
            }
        }
        json!({
            "drawn":after.draws-self.draws,
            "knocked_out":after.knockouts-self.knockouts,
            "prizes_taken":self.prizes.saturating_sub(after.prizes),
            "prizes_left":after.prizes,
            "deck_delta":after.deck as i32-self.deck as i32,
            "hand_count_delta":after.held as i32-self.held as i32,
            "discard_delta":after.discard as i32-self.discard as i32,
            "needs_promotion":after.promote,
            "field":changed,
        })
    }
}

// Whitelist public data. In setup even the actor can see information that
// must stay out of public output, so defer the entire opening until turn 1.
fn snapshot(catalog: &Catalog, obs: &Observation<'_>, counts: [(u32, u32); 2]) -> [Side; 2] {
    std::array::from_fn(|i| {
        if obs.turn == 0 {
            return Side {
                deck: 60,
                ..Side::default()
            };
        }
        let b = &obs.boards[i];
        let field = b
            .field
            .iter()
            .enumerate()
            .map(|(slot, u)| {
                let card = &catalog.cards[u.top()];
                let mut unit = json!({
                    "id":card.id, "name":card.name,
                    "max_hp":obs.max_hp[i][slot],
                    // Pending self-KO markers are not damage counters.
                    "counters":(u.damage%10==0).then_some(u.damage/10),
                    "energy":u.energy.iter().map(|&id|&catalog.cards[id].id).collect::<Vec<_>>(),
                    "tool":u.tool.map(|id|&catalog.cards[id].id),
                });
                if u.status != Status::default() {
                    unit["status"] = json!(u.status);
                }
                unit
            })
            .collect();
        Side {
            draws: counts[i].0,
            knockouts: counts[i].1,
            deck: b.deck_count,
            prizes: b.prize_count,
            held: b.hand_count,
            discard: b.discard.len(),
            promote: b.needs_promotion,
            field,
        }
    })
}

struct Session<'a> {
    inputs: &'a Inputs,
    catalog: &'a Catalog,
    game: Game<'a>,
    inventory: [Inventory<'a>; 2],
    rng: ChaCha8Rng,
}

impl<'a> Session<'a> {
    fn new(inputs: &'a Inputs, catalog: &'a Catalog) -> Result<Self> {
        let game = Game::new(catalog, inputs.decks(), inputs.seed, LIMIT)?;
        let [a, b] = inputs.decks();
        let inventory = [catalog.inventory(a)?, catalog.inventory(b)?];
        game.audit_inventory(inventory.each_ref())
            .map_err(|e| format!("initial audit: {e}"))?;
        // Keep this stream in sync with cardlab::policy::play.
        let rng = ChaCha8Rng::seed_from_u64(inputs.seed ^ 0xda92efc6733e435b);
        Ok(Self {
            inputs,
            catalog,
            game,
            inventory,
            rng,
        })
    }

    fn header(&self) -> Result<Value> {
        Ok(json!({"kind":"header","version":1,"limit":LIMIT,
            "offline":self.inputs, "inputs_digest":digest(self.inputs)?,
            "model_digest":model_digest(&self.inputs.policies)?,
            "catalog_digest":digest(&self.catalog.cards.as_ref())?,
            "initial_digest":digest(&self.game.observe())?}))
    }

    fn advance(&mut self, recorded: Option<&Value>) -> Result<Value> {
        let obs = self.game.observe();
        let step = obs.steps + 1;
        let actor = obs.actor;
        let turn = obs.turn;
        let phase = obs.phase;
        if obs.actions.is_empty() {
            return Err(format!("step {step}: no legal action").into());
        }
        let chosen = self.inputs.policies[actor].choose(self.catalog, &obs, &mut self.rng);
        let index = match recorded {
            None => chosen,
            Some(row) => {
                if row["step"] != step {
                    return Err(format!("step {step}: sequence mismatch").into());
                }
                let index = row["index"]
                    .as_u64()
                    .and_then(|n| usize::try_from(n).ok())
                    .ok_or_else(|| format!("step {step}: invalid index"))?;
                if index != chosen {
                    return Err(format!(
                        "step {step}: index mismatch, expected {chosen}, found {index}"
                    )
                    .into());
                }
                index
            }
        };
        let action = &obs.actions[index];
        let kind = serde_json::to_value(action)?["action"].clone();
        let action_digest = digest(action)?;
        let before = snapshot(self.catalog, &obs, self.game.audit_counts());
        self.game
            .step(index)
            .map_err(|e| format!("step {step}: {e}"))?;
        self.game
            .audit_inventory(self.inventory.each_ref())
            .map_err(|e| format!("step {step}: audit failed: {e}"))?;
        let obs = self.game.observe();
        let after = snapshot(self.catalog, &obs, self.game.audit_counts());
        let public = if obs.turn == 0 {
            Value::Null
        } else {
            let mut state = json!({"turn":obs.turn,
                "coins":self.game.audit_coins(),
                "stadium":obs.stadium.map(|(owner,id)|(owner,&self.catalog.cards[id].id)),
                "seats":[before[0].delta(&after[0]),before[1].delta(&after[1])]});
            if let Some(right) = obs.stadium_partner {
                state["stadium_partner"] = json!(self.catalog.cards[right].id);
            }
            state
        };
        Ok(
            json!({"kind":"step","step":step,"actor":actor,"turn":turn,"phase":phase,
            "index":index,"action":kind,"action_digest":action_digest,
            "state_digest":digest(&obs)?,"public":public}),
        )
    }

    fn summary(&self) -> Value {
        let obs = self.game.observe();
        json!({"kind":"end","steps":obs.steps,"turns":obs.turn,"outcome":obs.outcome,
            "reward":obs.reward,"truncated":obs.truncated,"counts":self.game.audit_counts()})
    }
}

fn record(session: &mut Session<'_>, mut output: impl Write) -> Result<Value> {
    writeln!(output, "{}", session.header()?)?;
    while session.game.outcome().is_none() {
        writeln!(output, "{}", session.advance(None)?)?;
    }
    let end = session.summary();
    writeln!(output, "{end}")?;
    output.flush()?;
    Ok(end)
}

// Report the first differing field without echoing private values into errors.
fn difference(expected: &Value, actual: &Value) -> Option<String> {
    if actual == expected {
        return None;
    }
    match (expected, actual) {
        (Value::Object(a), Value::Object(b)) => {
            for (k, v) in a {
                let Some(other) = b.get(k) else {
                    return Some(format!(".{k} (missing)"));
                };
                if let Some(path) = difference(v, other) {
                    return Some(format!(".{k}{path}"));
                }
            }
            Some(" (extra field)".into())
        }
        (Value::Array(a), Value::Array(b)) => {
            for (i, (x, y)) in a.iter().zip(b).enumerate() {
                if let Some(path) = difference(x, y) {
                    return Some(format!("[{i}]{path}"));
                }
            }
            Some(".length".into())
        }
        _ => Some(String::new()),
    }
}

fn check(label: &str, expected: &Value, actual: &Value) -> Result<()> {
    if let Some(path) = difference(expected, actual) {
        return Err(format!("{label}: mismatch at record{path}").into());
    }
    Ok(())
}

fn read_row(reader: &mut impl BufRead, label: &str) -> Result<Value> {
    let mut row = String::new();
    if reader.read_line(&mut row)? == 0 {
        return Err(format!("{label}: unexpected end of trace").into());
    }
    serde_json::from_str(&row).map_err(|e| format!("{label}: {e}").into())
}

fn replay(mut reader: impl BufRead) -> Result<Value> {
    let header = read_row(&mut reader, "header")?;
    let inputs: Inputs = serde_json::from_value(header["offline"].clone())
        .map_err(|e| format!("header: invalid inputs: {e}"))?;
    let catalog = inputs.cards().map_err(|e| format!("header: {e}"))?;
    let mut session = Session::new(&inputs, &catalog).map_err(|e| format!("header: {e}"))?;
    check("header", &session.header()?, &header)?;
    while session.game.outcome().is_none() {
        let label = format!("step {}", session.game.steps() + 1);
        let row = read_row(&mut reader, &label)?;
        let expected = session.advance(Some(&row))?;
        check(&label, &expected, &row)?;
    }
    let end = session.summary();
    check("end", &end, &read_row(&mut reader, "end")?)?;
    if !reader.fill_buf()?.is_empty() {
        return Err("unexpected data after end".into());
    }
    Ok(end)
}

fn run() -> Result<()> {
    let mut args: Vec<_> = std::env::args().skip(1).collect();
    let mut environment = None;
    if let Some(pos) = args.iter().position(|s| s == "--env") {
        if args[0] != "record"
            || pos + 1 >= args.len()
            || args[pos + 1..].iter().any(|s| s == "--env")
        {
            return Err(USAGE.into());
        }
        environment = Some(serde_json::from_slice(&fs::read(&args[pos + 1])?)?);
        args.drain(pos..=pos + 1);
    }
    match args.first().map(String::as_str) {
        Some("record") if (6..=8).contains(&args.len()) => {
            let policy = |i| {
                args.get(i)
                    .map(String::as_str)
                    .unwrap_or("greedy")
                    .parse::<Policy>()
            };
            let inputs = Inputs {
                region: args[1].clone(),
                decks: [
                    serde_json::from_slice(&fs::read(&args[2])?)?,
                    serde_json::from_slice(&fs::read(&args[3])?)?,
                ],
                seed: args[4].parse()?,
                policies: [policy(6)?, policy(7)?],
                environment,
            };
            let catalog = inputs.cards()?;
            let mut session = Session::new(&inputs, &catalog)?;
            let mut opts = OpenOptions::new();
            opts.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                opts.mode(0o600);
            }
            let output = BufWriter::new(opts.open(&args[5])?);
            println!("{}", record(&mut session, output)?);
        }
        Some("replay") if args.len() == 2 => {
            let result = replay(BufReader::new(File::open(&args[1])?))?;
            println!("{}", json!({"verified":true,"summary":result}));
        }
        Some("--help" | "-h") => println!("{USAGE}"),
        _ => return Err(USAGE.into()),
    }
    Ok(())
}
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("trace: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs(policies: [Policy; 2]) -> Inputs {
        Inputs {
            region: "zh-CN".to_owned(),
            seed: 42,
            policies,
            environment: None,
            decks: [
                serde_json::from_str(include_str!("../decks/fuzhou/05.json")).unwrap(),
                serde_json::from_str(include_str!("../decks/fuzhou/08.json")).unwrap(),
            ],
        }
    }

    fn rows(policies: [Policy; 2]) -> Vec<Value> {
        run_rows(inputs(policies))
    }

    fn run_rows(input: Inputs) -> Vec<Value> {
        let catalog = input.cards().unwrap();
        let mut session = Session::new(&input, &catalog).unwrap();
        let mut output = Vec::new();
        let end = record(&mut session, &mut output).unwrap();
        let mut reference = Game::new(&catalog, input.decks(), input.seed, LIMIT).unwrap();
        let outcome = cardlab::policy::play(&catalog, &mut reference, input.policies, input.seed);
        assert_eq!(end["outcome"], json!(outcome));
        assert_eq!(end["steps"], reference.steps());
        assert_eq!(end["counts"], json!(reference.audit_counts()));
        output
            .lines()
            .map(|line| serde_json::from_str(&line.unwrap()).unwrap())
            .collect()
    }

    #[test]
    fn embedded_environment_replays_and_checks_region_and_copy_limits() {
        let mut input = inputs([Policy::Greedy; 2]);
        let (id, count) = input.decks[0]
            .iter()
            .find(|(_, count)| **count > 1)
            .unwrap();
        let mut env = Environment {
            label: "test list limits".into(),
            region: Some("en".into()),
            ..Environment::default()
        };
        input.environment = Some(env.clone());
        assert!(input.cards().err().unwrap().to_string().contains("region"));
        env.region = Some("zh-CN".into());
        env.limits.insert(id.clone(), count - 1);
        input.environment = Some(env.clone());
        let restricted = input.cards().unwrap();
        assert!(Session::new(&input, &restricted).is_err());
        env.limits.insert(id.clone(), *count);
        input.environment = Some(env);
        let mut rows = run_rows(input);
        assert_eq!(
            rows[0]["offline"]["environment"]["label"],
            "test list limits"
        );
        assert_eq!(verify(&rows).unwrap(), *rows.last().unwrap());
        rows[0]["offline"]["environment"]["label"] = json!("modified");
        let error = verify(&rows).unwrap_err().to_string();
        assert!(
            error.contains("header: mismatch at record.inputs_digest"),
            "{error}"
        );
    }

    #[test]
    fn end_draw_changes_the_match_and_replays_from_the_header() {
        let baseline = rows([Policy::Greedy; 2]);
        let mut trial = inputs([Policy::Greedy; 2]);
        trial.environment = Some(
            serde_json::from_value(json!({
                "version":1, "label":"extra draw", "region":"zh-CN",
                "modifiers":[{"key":"draw","op":"end_draw","amount":1}]
            }))
            .unwrap(),
        );
        let mut records = run_rows(trial);
        assert_ne!(records.last(), baseline.last());
        assert_eq!(verify(&records).unwrap(), *records.last().unwrap());
        records[0]["offline"]["environment"]["modifiers"][0]["amount"] = json!(2);
        let error = verify(&records).unwrap_err().to_string();
        assert!(error.contains("header: mismatch"), "{error}");
    }

    fn verify(rows: &[Value]) -> Result<Value> {
        let mut output = Vec::new();
        for row in rows {
            writeln!(output, "{row}")?;
        }
        replay(output.as_slice())
    }

    #[test]
    fn replay_matches_batch_and_exact_counts() {
        for policies in [[Policy::Greedy; 2], [Policy::Random, Policy::Greedy]] {
            let rows = rows(policies);
            let end = verify(&rows).unwrap();
            assert_eq!(end, *rows.last().unwrap());
            let steps = &rows[1..rows.len() - 1];
            for i in 0..2 {
                for (n, key) in ["drawn", "knocked_out"].into_iter().enumerate() {
                    let total: u64 = steps
                        .iter()
                        .filter_map(|r| r["public"]["seats"][i][key].as_u64())
                        .sum();
                    assert_eq!(total, end["counts"][i][n].as_u64().unwrap());
                }
                let taken: u64 = steps
                    .iter()
                    .filter_map(|r| r["public"]["seats"][i]["prizes_taken"].as_u64())
                    .sum();
                assert_eq!(
                    taken
                        + steps.last().unwrap()["public"]["seats"][i]["prizes_left"]
                            .as_u64()
                            .unwrap(),
                    6
                );
            }
        }
    }

    fn no_private_data(v: &Value) {
        match v {
            Value::Array(items) => items.iter().for_each(no_private_data),
            Value::Object(map) => {
                for (key, v) in map {
                    assert!(!matches!(
                        key.as_str(),
                        "hand"
                            | "deck"
                            | "decks"
                            | "prizes"
                            | "visible_top"
                            | "searchable"
                            | "actions"
                            | "pending"
                            | "reveals"
                            | "seed"
                            | "choice"
                    ));
                    no_private_data(v);
                }
            }
            _ => {}
        }
    }

    #[test]
    fn concealed_opening_and_searches_never_emit_the_observation() {
        let rows = rows([Policy::Greedy; 2]);
        let steps = &rows[1..rows.len() - 1];
        assert!(steps[0]["public"].is_null());
        assert!(steps
            .iter()
            .any(|r| r["phase"] == "search" || r["phase"] == "resolve"));
        for row in steps {
            no_private_data(row);
            assert!(row["action"].is_string());
            if row["public"].is_object() {
                assert!(row["public"]["turn"].as_u64().unwrap() > 0);
                for key in ["index", "state_digest", "action_digest", "actor"] {
                    assert!(row["public"].get(key).is_none());
                }
            }
        }
    }

    #[test]
    fn reject_first_changed_action_state_or_public_count() {
        let original = rows([Policy::Greedy; 2]);
        let mut changed = original.clone();
        changed[2]["index"] = json!(99999);
        changed[3]["state_digest"] = json!("wrong");
        let error = verify(&changed).unwrap_err().to_string();
        assert!(error.contains("step 2: index mismatch"), "{error}");
        changed[2] = original[2].clone();
        let error = verify(&changed).unwrap_err().to_string();
        assert!(
            error.contains("step 3: mismatch at record.state_digest"),
            "{error}"
        );
        let mut changed = original;
        let row = changed
            .iter_mut()
            .find(|r| r["public"].is_object())
            .unwrap();
        row["public"]["seats"][1]["drawn"] = json!(999);
        let error = verify(&changed).unwrap_err().to_string();
        assert!(error.contains(".public.seats[1].drawn"), "{error}");
    }

    #[test]
    fn reject_header_change_missing_or_extra_rows() {
        let mut rows = rows([Policy::Random; 2]);
        let last = rows.pop().unwrap();
        assert!(verify(&rows)
            .unwrap_err()
            .to_string()
            .contains("unexpected end"));
        rows.push(last.clone());
        rows.push(last);
        assert!(verify(&rows).unwrap_err().to_string().contains("after end"));
        rows.pop();
        rows[0]["catalog_digest"] = json!("wrong");
        assert!(verify(&rows)
            .unwrap_err()
            .to_string()
            .contains("header: mismatch at record.catalog_digest"));
    }

    #[test]
    fn trace_binds_both_weights_and_preserves_single_model_headers() {
        let prior = cardlab::learned::PRIOR;
        let weights = cardlab::zero::Weights::default();
        let trained = Policy::Trained(prior);
        let zero = Policy::Zero(weights);
        let left = digest(&prior).unwrap();
        let right = digest(&weights).unwrap();
        assert_eq!(json!([trained, zero]), json!(["trained", "zero"]));
        assert_eq!(model_digest(&[trained; 2]).unwrap(), Some(left.clone()));
        assert_eq!(
            model_digest(&[Policy::Greedy, zero]).unwrap(),
            Some(right.clone())
        );
        assert_eq!(
            model_digest(&[trained, zero]).unwrap(),
            Some(digest(&[left, right]).unwrap())
        );
    }

    #[test]
    fn trained_replay_binds_the_default_weights() {
        let mut rows = rows(["trained".parse::<Policy>().unwrap(), Policy::Greedy]);
        assert!(rows[0]["model_digest"].is_string());
        assert_eq!(verify(&rows).unwrap(), *rows.last().unwrap());
        rows[0]["model_digest"] = json!("wrong");
        let error = verify(&rows).unwrap_err().to_string();
        assert!(
            error.contains("header: mismatch at record.model_digest"),
            "{error}"
        );
    }

    #[test]
    fn per_step_audit_rejects_physical_cards_from_another_deck() {
        let input = inputs([Policy::Greedy; 2]);
        let catalog = input.cards().unwrap();
        let mut session = Session::new(&input, &catalog).unwrap();
        session.game = Game::new(&catalog, [&input.decks[0]; 2], input.seed, LIMIT).unwrap();
        let error = session.advance(None).unwrap_err().to_string();
        assert!(error.contains("step 1: audit failed"), "{error}");
    }
}
