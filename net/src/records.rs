//! Owner-only match journals. Both recipes and the seed are required to
//! reproduce a deal. Never send this file or a training batch to a peer.
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use cardlab::{client::Duel, Catalog, Deck, Game};
use rand::{rngs::OsRng, RngCore};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};

type Result<T> = std::result::Result<T, String>;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Header {
    version: u8,
    match_id: String,
    region: String,
    printings: bool,
    catalog_sha256: String,
    decks: [Deck; 2],
    seed: u64,
}

#[derive(Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Decision {
    revision: usize,
    turn: u64,
    phase: String,
    seat: usize,
    choice: Option<usize>,
    action: Value,
    digest: String,
}

#[derive(Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Finish {
    revision: usize,
    outcome: Value,
    reward: [i8; 2],
    digest: String,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum Entry {
    Start(Header),
    Step(Decision),
    End(Finish),
    Abort { revision: usize, reason: String },
}

fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}

// Match IDs are independent of both the pairing secret and the shuffle.
fn new_id() -> Result<String> {
    let mut bytes = [0; 16];
    OsRng.try_fill_bytes(&mut bytes).map_err(error)?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

fn private_file(path: &Path) -> Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
        .open(path)
        .map_err(|e| format!("{}: {e}", path.display()))
}

fn line(out: &mut impl Write, value: &impl Serialize) -> Result<()> {
    let mut bytes = serde_json::to_vec(value).map_err(error)?;
    bytes.push(b'\n');
    out.write_all(&bytes).map_err(error)
}

// Bind the ordered legal actions and preceding moves to the decision. This
// catches corruption and rules drift. It does not attest a player's identity.
fn digest(value: &impl Serialize) -> Result<String> {
    let bytes = serde_json::to_vec(value).map_err(error)?;
    Ok(URL_SAFE_NO_PAD.encode(Sha256::digest(bytes)))
}

// Card and Environment are typed structs with ordered collections. Serialize
// them directly so downstream serde_json::preserve_order cannot change bytes.
pub fn catalog_digest(c: &Catalog) -> Result<String> {
    let ids: Vec<_> = (0..c.cards.len()).map(|i| c.deck_key(i)).collect();
    digest(&(c.environment(), &c.cards[..], ids))
}

impl Decision {
    fn capture(
        prev: &str,
        view: &mut Value,
        revision: usize,
        seat: usize,
        choice: Option<usize>,
    ) -> Result<Self> {
        // A GUI and a CLI may enable different serde_json map backends.
        view.sort_all_objects();
        let action = match choice {
            Some(i) => view["actions"].get(i).ok_or("invalid decision")?.clone(),
            None => json!({"action":"concede"}),
        };
        Ok(Self {
            revision,
            turn: view["turn"].as_u64().ok_or("missing turn")?,
            phase: view["phase"].as_str().ok_or("missing phase")?.to_owned(),
            seat,
            choice,
            action,
            digest: digest(&(prev, revision, seat, choice, view))?,
        })
    }
}

impl Finish {
    fn capture(prev: &str, duel: &Duel<'_>) -> Result<Self> {
        let mut view = duel.observation();
        view.sort_all_objects();
        Ok(Self {
            revision: duel.revision(),
            outcome: view["outcome"].clone(),
            reward: serde_json::from_value(view["reward"].clone()).map_err(error)?,
            digest: digest(&(prev, &view))?,
        })
    }
}

pub struct Recorder {
    path: PathBuf,
    file: File,
    prev: String,
    revision: usize,
    finished: bool,
}

impl Recorder {
    pub fn new(
        dir: &Path,
        region: &str,
        catalog: &Catalog,
        decks: [&Deck; 2],
        seed: u64,
    ) -> Result<Self> {
        let region = cardlab::library::region_name(region)?;
        if catalog.scope()["region"] != region {
            return Err("recording requires the matching regional catalog".into());
        }
        for deck in decks {
            catalog.inventory(deck)?;
        }
        let match_id = new_id()?;
        let path = dir.join(format!("pair-{match_id}.jsonl"));
        let header = Header {
            version: 1,
            match_id,
            region: region.to_owned(),
            printings: catalog.printing(0).is_some(),
            catalog_sha256: catalog_digest(catalog)?,
            decks: decks.map(Clone::clone),
            seed,
        };
        let prev = digest(&header)?;
        fs::create_dir_all(dir).map_err(error)?;
        let mut file = private_file(&path)?;
        line(&mut file, &Entry::Start(header))?;
        Ok(Self {
            path,
            file,
            prev,
            revision: 0,
            finished: false,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn is_finished(&self) -> bool {
        self.finished
    }

    /// Only accepted engine decisions enter the journal. After a write error
    /// the game has already moved, so the server must close this session.
    pub fn apply(
        &mut self,
        duel: &mut Duel<'_>,
        seat: usize,
        revision: usize,
        choice: Option<usize>,
    ) -> Result<()> {
        if self.finished || revision != self.revision || revision != duel.revision() {
            return Err("stale or closed recording".into());
        }
        let step = Decision::capture(&self.prev, &mut duel.observation(), revision, seat, choice)?;
        duel.apply(seat, revision, choice)?;
        self.finished = true;
        self.prev.clone_from(&step.digest);
        self.revision = duel.revision();
        line(&mut self.file, &Entry::Step(step))?;
        if duel.ended() {
            line(
                &mut self.file,
                &Entry::End(Finish::capture(&self.prev, duel)?),
            )?;
            self.file.sync_data().map_err(error)?;
        } else {
            self.finished = false;
        }
        Ok(())
    }

    pub fn abort(&mut self, reason: &str) -> Result<()> {
        if self.finished {
            return Ok(());
        }
        self.finished = true;
        // Network errors may contain addresses or handshake data.
        let reason = match reason {
            "timeout" | "disconnect" | "shutdown" => reason,
            _ => "interrupted",
        };
        line(
            &mut self.file,
            &Entry::Abort {
                revision: self.revision,
                reason: reason.into(),
            },
        )?;
        self.file.sync_data().map_err(error)
    }
}

// The file is a compact journal. Observations can be large, so regenerate one
// at a time and publish a new output only after verifying the terminal result.
fn read(input: &Path) -> Result<(Header, Vec<Decision>, Finish)> {
    const LIMIT: u64 = 16 * 1024 * 1024;
    let mut text = String::new();
    File::open(input)
        .map_err(error)?
        .take(LIMIT + 1)
        .read_to_string(&mut text)
        .map_err(error)?;
    if text.len() > LIMIT as usize {
        return Err("journal too large".into());
    }
    let mut rows = text.lines();
    let parse = |s: &str| serde_json::from_str::<Entry>(s).map_err(error);
    let Some(Entry::Start(start)) = rows.next().map(parse).transpose()? else {
        return Err("missing match header".into());
    };
    let Some(Entry::End(end)) = rows.next_back().map(parse).transpose()? else {
        return Err("incomplete or aborted game cannot teach a result".into());
    };
    if start.version != 1 || rows.clone().count() > Duel::STEP_LIMIT as usize + 1 {
        return Err("unsupported journal version or length".into());
    }
    let steps = rows
        .map(|row| match parse(row)? {
            Entry::Step(step) => Ok(step),
            _ => Err("unexpected journal event".to_owned()),
        })
        .collect::<Result<Vec<_>>>()?;
    Ok((start, steps, end))
}

/// The JSONL policy label indexes the authoritative observation.actions.
/// A concession contributes the outcome but never a synthetic policy move.
pub fn export(input: &Path, output: &Path) -> Result<usize> {
    convert(input, output, false)
}

/// Private input for `master annotate`. Only emit matches that can also be
/// replayed by the compact AI rules, which automate certain human choices.
pub fn annotate(input: &Path, output: &Path) -> Result<usize> {
    convert(input, output, true)
}

fn convert(input: &Path, output: &Path, annotation: bool) -> Result<usize> {
    let (start, steps, end) = read(input)?;
    let temp = output.with_file_name(format!(".pair-{}.tmp", new_id()?));
    let mut file = private_file(&temp)?;
    let result = (|| {
        let n = verify(&start, steps, &end, annotation, &mut file, None)?;
        file.sync_all().map_err(error)?;
        // Destination and temporary file share a directory. Unlike rename,
        // hard_link cannot replace an existing dataset.
        fs::hard_link(&temp, output).map_err(|e| format!("{}: {e}", output.display()))?;
        Ok(n)
    })();
    let _ = fs::remove_file(temp);
    result
}

/// Rebuild a completed host journal from seat one's perspective. No frames
/// escape if the catalog, any decision or the final result fails verification.
pub fn replay(input: &Path) -> Result<(String, Vec<cardlab::client::PeerFrame>)> {
    let (start, steps, end) = read(input)?;
    if !start.printings {
        return Err("the desktop needs a printed catalog".into());
    }
    let mut frames = Vec::new();
    verify(
        &start,
        steps,
        &end,
        false,
        &mut std::io::sink(),
        Some(&mut frames),
    )?;
    Ok((start.region, frames))
}

fn verify(
    start: &Header,
    steps: Vec<Decision>,
    end: &Finish,
    annotation: bool,
    out: &mut impl Write,
    mut replay: Option<&mut Vec<cardlab::client::PeerFrame>>,
) -> Result<usize> {
    let catalog = Catalog::standard(&start.region, Default::default())?;
    let catalog = if start.printings {
        catalog.with_printings()?
    } else {
        catalog
    };
    if catalog_digest(&catalog)? != start.catalog_sha256 {
        return Err("the recorded card catalog or environment has changed".into());
    }
    if start
        .decks
        .iter()
        .any(|deck| deck.len() > 60 || deck.values().any(|n| !(1..=60).contains(n)))
    {
        return Err("invalid recorded deck counts".into());
    }
    let mut duel = Duel::new(&catalog, start.decks.each_ref(), start.seed)?;
    if let Some(frames) = &mut replay {
        frames.push(duel.frame(0));
    }
    let mut automatic = annotation
        .then(|| {
            Game::new(
                &catalog,
                start.decks.each_ref(),
                start.seed,
                Duel::STEP_LIMIT,
            )
        })
        .transpose()?;
    let mut prev = digest(start)?;
    let mut count = 0;
    let mut actions = Vec::new();
    for step in steps {
        let mut view = duel.observation();
        if step != Decision::capture(&prev, &mut view, duel.revision(), step.seat, step.choice)? {
            return Err(format!(
                "recorded decision {} differs from replay",
                step.revision
            ));
        }
        duel.apply(step.seat, step.revision, step.choice)?;
        if let Some(frames) = &mut replay {
            frames.push(duel.frame(0));
        }
        prev = step.digest;
        if let Some(index) = step.choice {
            count += 1;
            if let Some(g) = &mut automatic {
                if json!(g.observe()) != view {
                    return Err(format!(
                        "step {} requires human controls; use export",
                        step.revision
                    ));
                }
                g.step(index)?;
                actions.push(step.action);
            } else {
                line(
                    out,
                    &json!({
                        "version":1, "source":"human:pair", "region":start.region,
                        "match_id":start.match_id, "catalog_sha256":start.catalog_sha256,
                        "revision":step.revision, "seat":step.seat, "observation":view,
                        "action_index":index, "action":step.action,
                        "reward":end.reward[step.seat], "terminal_reason":end.outcome["reason"]
                    }),
                )?;
            }
        }
    }
    if !duel.ended()
        || *end != Finish::capture(&prev, &duel)?
        || duel.observation()["truncated"] == true
    {
        return Err("unverified or truncated result".into());
    }
    if annotation {
        write_annotation(start, &catalog, actions, end, out)?;
    }
    Ok(count)
}

fn write_annotation(
    start: &Header,
    catalog: &Catalog,
    actions: Vec<Value>,
    end: &Finish,
    out: &mut impl Write,
) -> Result<()> {
    if end.outcome["reason"] == "conceded" {
        return Err("master annotate cannot represent concessions; use export".into());
    }
    // The existing trainer uses logical cards without cosmetic print indices.
    let compact = Catalog::standard(&start.region, Default::default())?;
    let decks = [
        catalog.normalize_deck(&start.decks[0])?,
        catalog.normalize_deck(&start.decks[1])?,
    ];
    let mut g = Game::new(&compact, decks.each_ref(), start.seed, Duel::STEP_LIMIT)?;
    for (i, action) in actions.iter().enumerate() {
        let index = g
            .legal()
            .iter()
            .position(|a| serde_json::to_value(a).as_ref().ok() == Some(action))
            .ok_or_else(|| format!("step {i} has no equivalent AI action; use export"))?;
        g.step(index)?;
    }
    if json!(g.outcome()) != end.outcome {
        return Err("AI replay gives a different outcome; use export".into());
    }
    line(
        out,
        &json!({"source":"human:pair", "region":start.region, "decks":decks, "seed":start.seed,
        "seats":[true,true], "actions":actions}),
    )
}

#[cfg(test)]
mod tests;
