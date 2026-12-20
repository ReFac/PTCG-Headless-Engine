//! Materialise a reproducible split before fitting any router. Only registered
//! tournament lists participate in this split.
use cardlab::{library::project_root, Catalog, Deck, Environment};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fs,
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
#[path = "zero/data.rs"]
mod data;
#[path = "league/events.rs"]
pub mod events;

fn changes(a: &Deck, b: &Deck) -> usize {
    // A replacement removes one copy and introduces one copy. Both lists
    // are canonical 60-card multisets, including basic energies.
    60 - a
        .iter()
        .map(|(k, &n)| n.min(b.get(k).copied().unwrap_or(0)))
        .sum::<usize>()
}

fn closest(deck: &Deck, pool: &[Deck]) -> usize {
    pool.iter().map(|d| changes(deck, d)).min().unwrap_or(60)
}

fn split(region: &str) -> Result<Value> {
    let root = project_root();
    let c = Catalog::standard(region, Default::default())?;
    let (hash, rows) = events::archive(region)?;
    let date = rows[0].date.clone();
    let event = rows[0].event.clone();
    let historical = Catalog::standard(
        region,
        Environment {
            as_of: Some(date.clone()),
            ..Default::default()
        },
    )?;
    let mut test = vec![];
    if region == "zh-CN" {
        for i in data::HOLDOUT {
            test.push(data::read(&root, &c, i)?);
        }
    } else {
        for i in 1..=32 {
            let file = root.join(format!("decks/en-event/{i:02}.json"));
            test.push(c.normalize_deck(&serde_json::from_slice(&fs::read(file)?)?)?);
        }
    }
    let previous = if region == "zh-CN" {
        data::training(&root, &c)?.0
    } else {
        vec![]
    };
    for deck in previous.iter().chain(&test) {
        historical.validate(deck)?;
        c.validate(deck)?;
    }
    let mut excluded = BTreeMap::new();
    let mut counts = BTreeMap::new();
    let mut eligible = BTreeMap::new();
    let mut seen = BTreeSet::new();
    let total = rows.len();
    for row in rows {
        let deck = c.normalize_deck(&row.deck)?;
        c.validate(&deck)?;
        let reason = if historical.validate(&row.deck).is_err() {
            "unverified_event_date"
        } else if !seen.insert(deck.clone()) {
            "duplicate_registration"
        } else if previous.contains(&deck) {
            "already_in_training"
        } else if closest(&deck, &test) <= 1 {
            "protected_event"
        } else {
            eligible.insert(row.rank, deck);
            continue;
        };
        excluded.insert(row.rank, reason);
        *counts.entry(reason).or_insert(0usize) += 1;
    }
    // Choose a new, untouched set of highly similar lists. A candidate must
    // have a training neighbour with 2..6 substitutions, and no one-edit twin.
    let mut order: Vec<_> = eligible.keys().copied().collect();
    order.sort_by_cached_key(|k| events::fingerprint(&serde_json::to_vec(&eligible[k]).unwrap()));
    let limit = (order.len() / 10).clamp(2, 32);
    let mut train: BTreeSet<_> = order.iter().copied().collect();
    let mut siblings = BTreeSet::new();
    let mut pinned = BTreeSet::new();
    for id in order {
        if siblings.len() == limit {
            break;
        }
        let d = &eligible[&id];
        if pinned.contains(&id)
            || closest(d, &previous) < 2
            || eligible.iter().any(|(&j, b)| id != j && changes(d, b) < 2)
        {
            continue;
        }
        let nearest = train
            .iter()
            .filter(|&&j| j != id)
            .map(|&j| (changes(d, &eligible[&j]), j))
            .min();
        if let Some((2..=6, peer)) = nearest {
            siblings.insert(id);
            train.remove(&id);
            pinned.insert(peer);
        }
    }
    if siblings.len() < 2 || train.len() < 8 {
        return Err("not enough matched tournament lists".into());
    }
    let mut actual = previous.clone();
    actual.extend(train.iter().map(|i| eligible[i].clone()));
    let distances: BTreeMap<_, _> = siblings
        .iter()
        .map(|&i| (i, closest(&eligible[&i], &actual)))
        .collect();
    if !distances.values().all(|n| (2..=6).contains(n)) {
        return Err("unexpected transfer distance".into());
    }
    let finals: &[usize] = if region == "zh-CN" { &data::TRAIN } else { &[] };
    Ok(
        json!({"fuzhou_train_ranks":finals, "training_fnv1a64":events::fingerprint(&serde_json::to_vec(&actual)?),
        "region":region,"event":event,"date":date,"archive_fnv1a64":hash,
        "registrations":total,"old_training_count":previous.len(),"train":train,
        "siblings":siblings,"nearest_training_edits":distances,"excluded":excluded,
        "exclusion_counts":counts,"new_training_count":train.len(),"real_training_total":actual.len()}),
    )
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let region = args
        .next()
        .ok_or("event_split en|zh-CN [--check|--training]")?;
    let mode = args.next();
    if !matches!(region.as_str(), "zh-CN" | "en")
        || !matches!(mode.as_deref(), None | Some("--check" | "--training"))
        || args.next().is_some()
    {
        return Err("event_split en|zh-CN [--check|--training]".into());
    }
    let value = split(&region)?;
    let dest = project_root().join(format!("data/events/{region}/split.json"));
    let text = serde_json::to_string_pretty(&value)? + "\n";
    if mode.is_some() {
        if fs::read_to_string(&dest)? != text {
            return Err("event split out of date".into());
        }
    } else {
        fs::write(&dest, text)?;
    }
    if mode.as_deref() == Some("--training") {
        let c = Catalog::standard(&region, Default::default())?;
        println!(
            "{}",
            serde_json::to_string(&events::training(&c, &region)?)?
        );
        return Ok(());
    }
    println!(
        "{} added {}, held out {}, excluded {}",
        region,
        value["new_training_count"],
        value["siblings"].as_array().unwrap().len(),
        value["exclusion_counts"]
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distance_is_per_copy_not_per_card_name() {
        let a = Deck::from([("a".into(), 58), ("b".into(), 2)]);
        let b = Deck::from([("a".into(), 58), ("c".into(), 2)]);
        assert_eq!(changes(&a, &b), 2);
        assert_eq!(changes(&b, &a), 2);
        assert_eq!(changes(&a, &a), 0);
    }
}
