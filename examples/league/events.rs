//! Frozen rank selection for tournament experiments. A rank has meaning only
//! within one event and division. Neither rank nor label is passed to a network.
use super::Result;
use cardlab::{library::project_root, Catalog, Deck};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
};

#[derive(Deserialize)]
pub struct Entry {
    pub event: String,
    pub date: String,
    pub rank: usize,
    pub deck: Deck,
}

pub fn fingerprint(data: &[u8]) -> String {
    let hash = data.iter().fold(0xcbf29ce484222325u64, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x100000001b3)
    });
    format!("{hash:016x}")
}

pub fn archive(region: &str) -> Result<(String, Vec<Entry>)> {
    let raw = fs::read_to_string(project_root().join(format!("data/events/{region}/decks.jsonl")))?;
    let rows: Vec<Entry> = raw
        .lines()
        .map(serde_json::from_str)
        .collect::<std::result::Result<_, _>>()?;
    let first = rows.first().ok_or("missing registrations")?;
    if first.event.is_empty()
        || rows
            .iter()
            .any(|r| r.event != first.event || r.date != first.date || r.rank <= 32)
        || rows.windows(2).any(|w| w[0].rank >= w[1].rank)
    {
        return Err("expected one event and ascending placements after rank 32".into());
    }
    Ok((fingerprint(raw.as_bytes()), rows))
}

#[derive(Deserialize)]
struct Split {
    region: String,
    archive_fnv1a64: String,
    training_fnv1a64: String,
    fuzhou_train_ranks: Vec<usize>,
    train: BTreeSet<usize>,
    siblings: BTreeSet<usize>,
    excluded: BTreeMap<usize, String>,
}

fn split(region: &str) -> Result<Split> {
    let path = project_root().join(format!("data/events/{region}/split.json"));
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

pub fn load(c: &Catalog, region: &str, training: bool) -> Result<Vec<(usize, Deck)>> {
    select(c, region, training, &split(region)?)
}

fn select(c: &Catalog, region: &str, training: bool, s: &Split) -> Result<Vec<(usize, Deck)>> {
    let (hash, rows) = archive(region)?;
    if s.region != region
        || hash != s.archive_fnv1a64
        || !s.train.is_disjoint(&s.siblings)
        || s.train.len() + s.siblings.len() + s.excluded.len() != rows.len()
    {
        return Err("stale or overlapping event split, rerun event_split".into());
    }
    let ranks = if training { &s.train } else { &s.siblings };
    let mut out = vec![];
    for r in rows {
        if usize::from(s.train.contains(&r.rank))
            + usize::from(s.siblings.contains(&r.rank))
            + usize::from(s.excluded.contains_key(&r.rank))
            != 1
        {
            return Err("missing or repeated event rank".into());
        }
        if ranks.contains(&r.rank) {
            let deck = c.normalize_deck(&r.deck)?;
            c.validate(&deck)?;
            out.push((r.rank, deck));
        }
    }
    if out.len() < 2 {
        return Err("insufficient independent tournament registrations".into());
    }
    Ok(out)
}

/// Canonical, unmodified registrations in the same order as the event matrix.
pub fn training(c: &Catalog, region: &str) -> Result<Vec<Deck>> {
    let selection = split(region)?;
    let finals: &[usize] = if region == "zh-CN" {
        &super::data::TRAIN
    } else {
        &[]
    };
    let mut decks = if region == "zh-CN" {
        super::data::training(&project_root(), c)?.0
    } else {
        vec![]
    };
    decks.extend(
        select(c, region, true, &selection)?
            .into_iter()
            .map(|(_, deck)| deck),
    );
    if selection.fuzhou_train_ranks != finals
        || fingerprint(&serde_json::to_vec(&decks)?) != selection.training_fnv1a64
    {
        return Err("training lists differ from frozen tournament split".into());
    }
    if decks.iter().collect::<BTreeSet<_>>().len() != decks.len() {
        return Err("repeated tournament training deck".into());
    }
    Ok(decks)
}
