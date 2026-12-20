//! Offline policy comparison. The generated teachers are not available to
//! any policy. Each model sees the exact same non-forced decisions.
use super::{record, Result};
use cardlab::{
    neural::{Master, Model},
    Catalog,
};
use serde_json::{json, Value};
use std::{path::Path, thread};

/// Count exact index agreement, including target and payment. A correct
/// play of the same card on another target is therefore still a mismatch.
pub(super) fn compare(
    c: &Catalog,
    region: &str,
    checkpoint: &Path,
    round: usize,
    v1: &Model,
) -> Result<Value> {
    let model = Master::load(checkpoint, c)?;
    let no_ids = model.without_card_inputs();
    let rows = record::generate(c, region, round)?;
    let n = thread::available_parallelism()?.get().min(16);
    let run = |worker: usize| {
        let mut total = [0u64; 4];
        let mut target = [0u64; 4];
        let mut covered = 0;
        for id in (worker..rows.len()).step_by(n) {
            let mut tested = false;
            rows[id].play(c, |g, index| {
                let o = g.observe();
                if o.actions.len() < 2 {
                    return;
                }
                let hits = [
                    1,
                    u64::from(model.policy(g) == index),
                    u64::from(no_ids.policy(g) == index),
                    u64::from(v1.choose(g, &mut rand::thread_rng(), 0) == index),
                ];
                let plays = record::plays(c, o.hand, &o.actions[index], id);
                tested |= plays;
                for (i, h) in hits.into_iter().enumerate() {
                    total[i] += h;
                    if plays {
                        target[i] += h;
                    }
                }
            })?;
            covered += u64::from(tested);
        }
        Ok::<_, String>((total, target, covered))
    };
    let mut all = [0u64; 4];
    let mut chosen = [0u64; 4];
    let mut cards = 0;
    thread::scope(|pool| {
        let tasks: Vec<_> = (0..n).map(|i| pool.spawn(move || run(i))).collect();
        for task in tasks {
            let (total, target, covered) = task.join().map_err(|_| "exam thread panicked")??;
            cards += covered;
            for i in 0..4 {
                all[i] += total[i];
                chosen[i] += target[i];
            }
        }
        Ok::<_, String>(())
    })?;
    let stats = |[count, student, masked, v1]: [u64; 4]| {
        json!({
            "choices": count, "student": student, "no_card_inputs": masked, "v1": v1
        })
    };
    Ok(json!({
        "region": region, "round": round, "games": rows.len(),
        "non_forced": stats(all), "focus_plays": stats(chosen),
        "cards_with_nonforced_focus_play": cards
    }))
}

/// Every regional card gets an independent natural deal, without the
/// demonstration filter. Both raw policies play each deal in both seats.
pub(super) fn duels(
    c: &Catalog,
    region: &str,
    checkpoint: &Path,
    v1: &Model,
    guarded: bool,
) -> Result<Value> {
    use cardlab::{game::Reason, Game};
    use rand::{rngs::StdRng, SeedableRng};
    let model = Master::load(checkpoint, c)?;
    let n = thread::available_parallelism()?.get().min(16);
    let base = if region == "en" {
        0xb201_0000_0000_0000
    } else {
        0xb101_0000_0000_0000
    };
    let run = |worker: usize| {
        let mut records = vec![];
        for id in (worker..c.cards.len()).step_by(n) {
            let d = super::pool::focus(c, id)?;
            let deal = Game::prepare(c, [&d, &d], super::data::LIMIT)?;
            let seed = base + id as u64;
            let mut pair = [None; 2];
            let mut interventions = 0;
            for (seat, result) in pair.iter_mut().enumerate() {
                let mut g = deal(seed);
                let mut guard = cardlab::neural::TurnGuard::default();
                let mut rng = StdRng::seed_from_u64(1);
                while g.outcome().is_none() {
                    let index = if g.actor() == seat {
                        model.policy(&g)
                    } else {
                        v1.choose(&g, &mut rng, 0)
                    };
                    g.step(if guarded {
                        guard.check(&g, index)
                    } else {
                        index
                    })?;
                }
                interventions += guard.interventions;
                g.audit([&d, &d])?;
                let outcome = g.outcome().unwrap();
                if outcome.reason != Reason::StepLimit {
                    *result = Some(outcome.reward()[seat]);
                }
            }
            records.push((id, pair, interventions));
        }
        Ok::<_, String>(records)
    };
    let mut records = vec![];
    thread::scope(|pool| {
        let tasks: Vec<_> = (0..n).map(|i| pool.spawn(move || run(i))).collect();
        for task in tasks {
            records.extend(task.join().map_err(|_| "duel worker panicked")??);
        }
        Ok::<_, String>(())
    })?;
    records.sort_unstable_by_key(|(id, _, _)| *id);
    let interventions = records.iter().map(|x| x.2).sum::<usize>();
    let records: Vec<_> = records
        .into_iter()
        .map(|(id, pair, _)| (id, pair))
        .collect();
    let mut wdl = [0usize; 3];
    let mut truncated = vec![];
    for (id, pair) in &records {
        if let [Some(a), Some(b)] = *pair {
            for r in [a, b] {
                wdl[(1 - r) as usize] += 1;
            }
        } else {
            truncated.push(&c.cards[*id].id);
        }
    }
    Ok(json!({
        "region":region,"seed_start":base.to_string(),"pairs":records.len(),
        "truncated_pairs":truncated,"wins":wdl[0],"draws":wdl[1],"losses":wdl[2],
        "sims":[0,0],"opponent":"neural","records":records,"guarded":guarded,"interventions":interventions
    }))
}

#[cfg(test)]
mod tests {
    use cardlab::{
        game::Reason,
        library::project_root,
        neural::{Master, Model, TurnGuard},
        Action, Catalog, Game,
    };
    use rand::{rngs::StdRng, SeedableRng};

    #[test]
    fn reentering_the_same_rocket_brain_position_does_not_stall_the_turn() {
        let c = Catalog::standard("en", Default::default()).unwrap();
        let id = c
            .cards
            .iter()
            .position(|card| card.id == "sv10-89")
            .unwrap();
        let deck = crate::pool::focus(&c, id).unwrap();
        let models = project_root().join("models");
        let v1 = Model::load(models.join("neural.json")).unwrap();
        let master = Master::load(&models.join("master.bin"), &c).unwrap();
        let mut rng = StdRng::seed_from_u64(1);
        let mut g = Game::new(
            &c,
            [&deck, &deck],
            0xb201_0000_0000_0000 + 1022,
            crate::data::LIMIT,
        )
        .unwrap();
        let mut guard = TurnGuard::default();
        while g.outcome().is_none() {
            let i = if g.actor() == 0 {
                master.policy(&g)
            } else {
                v1.choose(&g, &mut rng, 0)
            };
            let chosen = guard.check(&g, i);
            if i != chosen {
                let actions = g.legal();
                assert!(matches!(actions[i], Action::Power { .. }));
                assert!(!matches!(actions[chosen], Action::Power { .. }));
            }
            g.step(chosen).unwrap();
        }
        assert!(guard.interventions > 0);
        assert_ne!(g.outcome().unwrap().reason, Reason::StepLimit);
        g.audit([&deck, &deck]).unwrap();
    }
}
