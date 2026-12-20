//! Compare frozen hand estimators on identical tournament trajectories.
//! cargo run --locked --release --example hand_check -- zh-CN  # or en
use cardlab::{
    game::Reason,
    library::project_root,
    neural::{
        hand::{HandAudit, HandNet},
        Master, TurnGuard,
    },
    Catalog, Deck, Game, Phase,
};
use serde_json::{json, Value};
use std::{collections::BTreeSet, error::Error, fs};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
#[path = "zero/data.rs"]
pub mod data;
#[path = "league/events.rs"]
pub mod events;

const SAMPLES: usize = 128;
const ROUNDS: usize = 4;
const NAMES: [&str; 5] = ["heuristic", "uniform", "shared", "regional", "registered"];

/// A zero network gives every physical copy weight exp(0)=1, hence a
/// uniform fixed-size subset without replacement. Confirmed cards stay put.
fn uniform(net: &HandNet) -> Result<HandNet> {
    let mut value = serde_json::to_value(net)?;
    let weights = value["weights"].as_array_mut().ok_or("missing weights")?;
    weights.fill(json!(0.0));
    let model: HandNet = serde_json::from_value(value)?;
    model.validate()?;
    Ok(model)
}

fn checkpoints(region: &str) -> Result<([HandNet; 4], Value)> {
    let root = project_root().join("models");
    let mut sources = json!({});
    let mut load = |label: &str, file: String, scope| -> Result<HandNet> {
        let bytes = fs::read(root.join(&file))?;
        let net: HandNet = serde_json::from_slice(&bytes)?;
        net.validate()?;
        if net.region() != scope {
            return Err(format!("incorrect hand model region in {file}").into());
        }
        sources[label] = json!({"file":file, "fnv1a64":events::fingerprint(&bytes)});
        Ok(net)
    };
    let shared = load("shared", "hand.json".into(), None)?;
    let regional = load("regional", format!("hand-{region}.json"), Some(region))?;
    let registered = load(
        "registered",
        format!("registered/hand-{region}.json"),
        Some(region),
    )?;
    Ok(([uniform(&shared)?, shared, regional, registered], sources))
}

fn primary(c: &Catalog, region: &str) -> Result<Vec<(usize, Deck)>> {
    let root = project_root();
    if region == "zh-CN" {
        return data::HOLDOUT
            .into_iter()
            .map(|i| Ok((i, data::read(&root, c, i)?)))
            .collect();
    }
    (1..=32)
        .map(|i| {
            let bytes = fs::read(root.join(format!("decks/en-event/{i:02}.json")))?;
            let deck = c.normalize_deck(&serde_json::from_slice(&bytes)?)?;
            c.validate(&deck)?;
            Ok((i, deck))
        })
        .collect()
}

fn evaluate(c: &Catalog, decks: &[(usize, Deck)], nets: &[HandNet; 4], base: u64) -> Result<Value> {
    let mut audits: [HandAudit; 4] = std::array::from_fn(|_| HandAudit::default());
    let mut turns = 0;
    let mut interventions = 0;
    let games = ROUNDS * decks.len();
    for i in 0..games {
        let seed = base + i as u64;
        let shift = 1 + 2 * (i / decks.len());
        let pair = [
            &decks[i % decks.len()].1,
            &decks[(i + shift) % decks.len()].1,
        ];
        let mut game = Game::new(c, pair, seed, data::LIMIT)?;
        let mut guard = TurnGuard::default();
        let mut turn = 0;
        while game.outcome().is_none() {
            if turn != game.turn() && game.observe().phase == Phase::Main {
                turn = game.turn();
                turns += 1;
                let key = seed ^ (u64::from(turn) << 24) ^ 0x4f6e_6573;
                let mut scored = 0;
                for (audit, net) in audits.iter_mut().zip(nets) {
                    scored += usize::from(audit.score_replay(net, &game, key, SAMPLES));
                }
                if scored != 0 && scored != nets.len() {
                    return Err("hand samplers selected different decision points".into());
                }
            }
            // The controllers see no audit output or privileged hand labels.
            game.step(guard.check(&game, Master::demonstrate(&game)))?;
        }
        game.audit(pair)?;
        interventions += guard.interventions;
        if !matches!(
            game.outcome().unwrap().reason,
            Reason::Prizes
                | Reason::EmptyField
                | Reason::DeckOut
                | Reason::VictorySymbol
                | Reason::Simultaneous
        ) {
            return Err(format!("invalid finish on deal {seed}").into());
        }
    }
    let summaries = audits.each_ref().map(HandAudit::summary);
    let first = &summaries[0];
    if first["positions"] == 0 {
        return Err("no eligible positions".into());
    }
    let mut metrics = json!({});
    for field in ["presence_brier", "copies_mse"] {
        metrics[field]["heuristic"] = first[field][0].clone();
        for (name, row) in NAMES[1..].iter().zip(&summaries) {
            if row["eligible_card_rows"] != first["eligible_card_rows"]
                || row["positions"] != first["positions"]
                || row[field][0] != first[field][0]
            {
                return Err("inconsistent paired hand audit".into());
            }
            metrics[field][name] = row[field][1].clone();
        }
    }
    Ok(json!({
        "ranks":decks.iter().map(|(rank, _)| rank).collect::<Vec<_>>(),
        "distinct_lists":decks.iter().map(|(_, deck)| deck).collect::<BTreeSet<_>>().len(),
        "registrations_fnv1a64":events::fingerprint(&serde_json::to_vec(decks)?),
        "seed_start":base.to_string(), "games":games, "first_main_positions":turns,
        "positions":first["positions"], "eligible_card_rows":first["eligible_card_rows"],
        "guard_interventions":interventions, "scores":metrics
    }))
}

fn compare(region: &str) -> Result<Value> {
    let c = Catalog::standard(region, Default::default())?;
    let (nets, weights) = checkpoints(region)?;
    let mut seen: BTreeSet<_> = events::training(&c, region)?.into_iter().collect();
    let mut results = json!({});
    for (i, (split, decks)) in [
        ("primary", primary(&c, region)?),
        ("siblings", events::load(&c, region, false)?),
    ]
    .into_iter()
    .enumerate()
    {
        if decks.iter().any(|(_, deck)| seen.contains(deck)) {
            return Err("overlapping training or evaluation lists".into());
        }
        let base =
            0xec70_0000_0000_0000u64 | (u64::from(region == "en") << 48) | ((i as u64) << 40);
        results[split] = evaluate(&c, &decks, &nets, base)?;
        seen.extend(decks.into_iter().map(|(_, deck)| deck));
    }
    Ok(json!({
        "region":region, "models":weights, "samples_per_position":SAMPLES,
        "controller":"Master::demonstrate with TurnGuard on both seats",
        "schedule":"Four games per registration in each seat, cyclic offsets 1, 3, 5, 7. Each rank has equal weight in the schedule.",
        "protocol":"First main decision each turn with partial retention evidence and unknown slots. Same trajectories, positions and sampling seeds. Average loss per eligible rules identity with unknown copies, excluding confirmed copies. Lower is better.",
        "baselines":{"uniform":"Equal physical-copy weights without replacement","heuristic":"Master public retention heuristic"},
        "limitations":"Monte Carlo estimates on fixed bot trajectories. Positions in the same game are dependent. These losses do not measure wins or transfer to new tournaments.",
        "splits":results
    }))
}

fn main() -> Result<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let region = match args.as_slice() {
        [r] if matches!(r.as_str(), "zh-CN" | "en") => r,
        _ => return Err("hand_check zh-CN|en".into()),
    };
    println!("{}", serde_json::to_string_pretty(&compare(region)?)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archived_audits_bind_all_samplers_to_the_same_held_out_inputs() -> Result<()> {
        let mut seeds = BTreeSet::new();
        for region in ["zh-CN", "en"] {
            let c = Catalog::standard(region, Default::default())?;
            let bytes = fs::read(
                project_root().join(format!("reports/training/model-audit/hand-{region}.json")),
            )?;
            let report: Value = serde_json::from_slice(&bytes)?;
            assert_eq!(report["region"], region);
            assert_eq!(report["models"], checkpoints(region)?.1);
            assert_eq!(report["samples_per_position"], SAMPLES);
            let trained: BTreeSet<_> = events::training(&c, region)?.into_iter().collect();
            for (key, decks) in [
                ("primary", primary(&c, region)?),
                ("siblings", events::load(&c, region, false)?),
            ] {
                assert!(decks.iter().all(|(_, deck)| !trained.contains(deck)));
                let split = &report["splits"][key];
                assert_eq!(
                    split["registrations_fnv1a64"],
                    events::fingerprint(&serde_json::to_vec(&decks)?)
                );
                let base = split["seed_start"].as_str().unwrap().parse::<u64>()?;
                assert_eq!(split["games"], ROUNDS * decks.len());
                for i in 0..ROUNDS * decks.len() {
                    assert!(seeds.insert(base + i as u64));
                }
                let positions = split["positions"].as_u64().unwrap();
                assert!((1..=split["first_main_positions"].as_u64().unwrap()).contains(&positions));
                assert!(split["eligible_card_rows"].as_u64().unwrap() >= positions);
                for sampler in NAMES {
                    let scores = &split["scores"];
                    let brier = scores["presence_brier"][sampler].as_f64().unwrap();
                    assert!((0.0..=1.0).contains(&brier));
                    assert!(scores["copies_mse"][sampler].as_f64().unwrap() >= 0.);
                }
            }
        }
        Ok(())
    }
}
