//! Replay verification is a separate pass: no invalid game can contribute an
//! update. Reconstruct player views from the engine on every training epoch.
use super::{events, record::plays, Replay, Result, REGIONS};
use cardlab::{
    neural::{Master, Model},
    Catalog, Deck, Game,
};
use rand::{seq::SliceRandom, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde::Serialize;
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::{BufRead, BufReader, Write},
    path::Path,
};

// Verification for inspection is deliberately separate from admission to
// training. Even a non-teaching opponent must be an exact local registration.
fn training_pair(c: &Catalog, row: &Replay, allowed: &BTreeSet<Deck>) -> Result<[Deck; 2]> {
    let source = row.source.as_str();
    if !matches!(
        source,
        "bot:registered-tactics" | "bot:registered-cross" | "bot:trace"
    ) && !source.starts_with("human:")
        && !source
            .strip_prefix("bot:neural-v1-")
            .is_some_and(|n| n.parse::<usize>().is_ok_and(|v| v > 0))
    {
        return Err("not a registered training source".into());
    }
    let pair = [
        c.normalize_deck(&row.decks[0])?,
        c.normalize_deck(&row.decks[1])?,
    ];
    for (seat, deck) in pair.iter().enumerate() {
        if !allowed.contains(deck) {
            return Err(format!(
                "seat {seat} is outside the {} tournament training split",
                row.region
            )
            .into());
        }
    }
    Ok(pair)
}

#[derive(Default, Clone, Serialize)]
struct Exposure {
    hand: u64,
    legal: u64,
    played: u64,
    on_field: u64,
}
impl Exposure {
    fn collect(g: &Game, c: &Catalog, index: usize, rows: &mut [Self]) {
        let o = g.observe();
        for board in &o.boards {
            for unit in board.field {
                rows[unit.top()].on_field += 1;
            }
        }
        for (i, &id) in o.hand.iter().enumerate() {
            if !o.hand[..i].contains(&id) {
                let row = &mut rows[id];
                row.hand += 1;
                let uses = |a: &cardlab::Action| plays(c, o.hand, a, id);
                row.legal += u64::from(o.actions.iter().any(uses));
                row.played += u64::from(uses(&o.actions[index]));
            }
        }
    }
}
pub fn train(
    catalogs: [&Catalog; 2],
    initial: Master,
    mut learner: Master,
    log: &str,
    epochs: usize,
    model: &Path,
    out: &mut impl Write,
) -> Result<()> {
    let allowed = REGIONS
        .into_iter()
        .zip(catalogs)
        .map(|(region, c)| {
            Ok(events::training(c, region)?
                .into_iter()
                .collect::<BTreeSet<_>>())
        })
        .collect::<Result<Vec<_>>>()?;
    let mut seen = BTreeSet::new();
    let mut examples = Vec::new();
    let mut gradients = BTreeSet::new();
    let mut metrics = catalogs.map(|c| vec![Exposure::default(); c.cards.len()]);
    let mut sources = BTreeMap::new();
    for (line, s) in BufReader::new(File::open(log)?).lines().enumerate() {
        let row: Replay = serde_json::from_str(&s?)?;
        let idx = REGIONS
            .iter()
            .position(|&r| r == row.region)
            .ok_or("bad region")?;
        let c = catalogs[idx];
        let pair = training_pair(c, &row, &allowed[idx])
            .map_err(|e| format!("training record {}: {e}", line + 1))?;
        let key = (idx, row.seed, pair);
        if !seen.insert(key) {
            return Err(format!("duplicate deal at {}", line + 1).into());
        }

        *sources.entry(row.source.clone()).or_insert(0usize) += 1;
        examples.push((idx, row));
    }
    if examples.is_empty() || epochs == 0 {
        return Err("empty training run".into());
    }
    std::thread::scope(|scope| {
        let mut workers = Vec::new();
        let n = std::thread::available_parallelism()
            .map_or(1, usize::from)
            .min(16);
        for (i, chunk) in examples.chunks(examples.len().div_ceil(n)).enumerate() {
            workers.push(scope.spawn(move || {
                let mut local = catalogs.map(|c| vec![Exposure::default(); c.cards.len()]);
                for (j, (idx, row)) in chunk.iter().enumerate() {
                    let c = catalogs[*idx];
                    row.play(c, |g, index| {
                        Exposure::collect(g, c, index, &mut local[*idx])
                    })
                    .map_err(|e| format!("log block {i}, row {j}: {e}"))?;
                }
                Ok::<_, String>(local)
            }));
        }
        for t in workers {
            for (rows, local) in metrics
                .iter_mut()
                .zip(t.join().map_err(|_| "replay worker panicked")??)
            {
                for (a, b) in rows.iter_mut().zip(local) {
                    a.hand += b.hand;
                    a.legal += b.legal;
                    a.played += b.played;
                    a.on_field += b.on_field;
                }
            }
        }
        Ok::<_, String>(())
    })?;
    eprintln!("verified {} matches", examples.len());
    let mut rng = ChaCha8Rng::seed_from_u64(0x5a04_abcd);
    let mut opt = learner.optimizer();
    let mut progress = vec![];
    for epoch in 0..epochs {
        examples.shuffle(&mut rng);
        let mut total = 0u64;
        let mut nll = 0.;
        let mut error = 0.;
        for chunk in examples.chunks_mut(64) {
            let mut batch = learner.batch();
            chunk.sort_by_key(|x| x.0);
            for group in chunk.chunk_by(|a, b| a.0 == b.0) {
                let c = catalogs[group[0].0];
                learner.bind(c)?;
                for (_, r) in group {
                    let mut g = Game::new(c, r.decks.each_ref(), r.seed, super::data::LIMIT)?;
                    for &index in &r.actions {
                        if r.seats[g.actor()] {
                            nll += f64::from(learner.imitate(&g, index, r.reward, &mut batch));
                        }
                        g.step(index)?;
                    }
                }
            }
            error += batch.value_error;
            total += batch.examples;
            gradients.extend(learner.card_gradients(&batch));
            learner.update(&mut opt, &batch, chunk.len() as u64);
        }
        let result = json!({"epoch":epoch+1,"decisions":total,"cross_entropy":nll/total as f64,"value_mse":error/total as f64});
        eprintln!("{result}");
        progress.push(result);
    }
    let changed = learner.changed_cards(&initial);
    if learner.has_transfer() {
        if changed.values().any(|&x| x) {
            return Err("frozen card table changed".into());
        }
        let exposure: Vec<_> = metrics
            .iter()
            .enumerate()
            .map(|(i, stats)| {
                json!({
                      "region":REGIONS[i],"total":stats.len(),
                      "seen":stats.iter().filter(|x|x.hand>0).count(),
                      "played_or_deployed":stats.iter().filter(|x|x.played+x.on_field>0).count(),
                })
            })
            .collect();
        // A resumed transfer run already has a shared head in both models.
        let shared = Model::fresh(0).parameter_count();
        let report = json!({
            "frozen_card_ids":learner.count(),"frozen_parameters":learner.parameters()-shared,
            "shared_parameters":shared,
            "sources":sources,"games":examples.len(),"progress":progress,"exposure":exposure,
        });
        learner.save(model)?;
        serde_json::to_writer_pretty(out, &report)?;
        return Ok(());
    }
    let mut reports = vec![];
    for (i, c) in catalogs.into_iter().enumerate() {
        let stats = &metrics[i];
        let cards: Vec<_> = c
            .cards
            .iter()
            .zip(stats)
            .map(|(card, exposure)| {
                let id = c.canonical_id(&card.id).expect("registered identity");
                json!({
                    "id": card.id, "key": id, "nonzero_gradient": gradients.contains(id),
                    "updated": changed[id], "decisions": exposure
                })
            })
            .collect();
        reports.push(json!({
            "region": REGIONS[i], "total": stats.len(),
            "seen": stats.iter().filter(|x| x.hand > 0).count(),
            "legal": stats.iter().filter(|x| x.legal > 0).count(),
            "played": stats.iter().filter(|x| x.played > 0).count(),
            "played_or_deployed": stats.iter().filter(|x| x.played + x.on_field > 0).count(),
            "cards": cards
        }));
    }
    let updated = changed.values().filter(|&&x| x).count();
    let report = json!({
        "nonzero_gradient": gradients.len(), "unique": learner.count(), "updated": updated,
        "parameters": learner.parameters(), "sources": sources, "games": examples.len(),
        "progress": progress, "catalogs": reports
    });
    learner.save(model)?;
    serde_json::to_writer(out, &report)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_inspection_survives_stricter_training_admission() {
        let region = "en";
        let c = Catalog::standard(region, Default::default()).unwrap();
        let decks = events::training(&c, region).unwrap();
        let allowed: BTreeSet<_> = decks.iter().cloned().collect();
        let reserved = events::load(&c, region, false).unwrap().remove(0).1;
        let sample = |source: &str, pair| {
            Replay::record(
                source.into(),
                region.into(),
                pair,
                598,
                [true, false],
                &c,
                Master::demonstrate,
            )
            .unwrap()
        };
        let pair = [decks[0].clone(), decks[1].clone()];
        let valid = sample("human:review", pair.clone());
        assert_eq!(training_pair(&c, &valid, &allowed).unwrap(), pair);
        for side in [0, 1] {
            let mut outsider = pair.clone();
            outsider[side] = reserved.clone();
            let row = sample("human:review", outsider);
            row.play(&c, |_, _| {}).unwrap();
            assert!(training_pair(&c, &row, &allowed).is_err());
        }
        for source in [
            "bot:tactics:10",
            "bot:master-cross-pool",
            "bot:master-cross-variants",
        ] {
            let row = sample(source, pair.clone());
            row.play(&c, |_, _| {}).unwrap();
            assert!(training_pair(&c, &row, &allowed).is_err());
        }
    }
}
