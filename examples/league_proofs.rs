//! cargo run --release --locked --example league_proofs > target/proofs.json
//! One Transfer self-play deal per ordered pair of distinct training lists.
//! At the first provable decision of a turn, branch *before* the real choice.
//! Alternative winning lines count as conversions even when their first
//! actions differ. This conditional audit is not a head-to-head win rate.
use cardlab::{
    game::Reason,
    library::project_root,
    neural::{Master, TurnGuard},
    Catalog, Deck, Game,
};
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use serde::Serialize;
use serde_json::json;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[path = "zero/data.rs"]
mod data;

const BASE: u64 = 0xcd00_0000_0000_0000;
const BUDGET: usize = 32;

#[derive(Serialize)]
struct Opportunity {
    deal: usize,
    ranks: [usize; 2],
    seat: usize,
    turn: u32,
    step: u32,
    certificate: Vec<usize>,
    transfer_first: usize,
    league_first: usize,
    transfer_won_turn: bool,
    league_won_turn: bool,
}

fn won_turn(g: &Game, seat: usize, turn: u32) -> bool {
    g.turn() == turn && g.outcome().is_some_and(|end| end.winner == Some(seat))
}

// Replay the League runtime's choice at every step on the real deal, not
// on the prover's redacted state. Stop the audit on any failed proof.
fn certify(mut g: Game, lists: [&Deck; 2], league: &Master) -> Result<Vec<usize>> {
    let (a, turn) = (g.actor(), g.turn());
    let mut rng = ChaCha8Rng::seed_from_u64(998);
    let mut path = Vec::new();
    while g.outcome().is_none() && path.len() < 5 {
        if g.actor() != a || g.turn() != turn {
            return Err("certificate changed actor or turn".into());
        }
        let i = g
            .proven_win(BUDGET)
            .ok_or("certificate continuation unavailable")?;
        if league.choose(&g, &mut rng, BUDGET) != i {
            return Err("league failed to follow certificate".into());
        }
        path.push(i);
        g.step(i)?;
    }
    g.audit(lists)?;
    if !won_turn(&g, a, turn) {
        return Err("false winning certificate".into());
    }
    Ok(path)
}

fn league_policy(
    mut g: Game,
    lists: [&Deck; 2],
    league: &Master,
    transfer: &Master,
) -> Result<(usize, bool)> {
    let (a, turn) = (g.actor(), g.turn());
    let mut guard = TurnGuard::default();
    let mut first = None;
    while g.turn() == turn && g.outcome().is_none() {
        let policy = if g.actor() == a { league } else { transfer };
        let i = guard.check(&g, policy.policy(&g));
        first.get_or_insert(i);
        g.step(i)?;
    }
    g.audit(lists)?;
    if g.outcome().is_some_and(|r| r.reason == Reason::StepLimit) {
        return Err("cutoff in policy branch".into());
    }
    Ok((first.ok_or("empty branch")?, won_turn(&g, a, turn)))
}

fn main() -> Result<()> {
    let root = project_root();
    let c = Catalog::standard("zh-CN", Default::default())?;
    let (decks, signature) = data::training(&root, &c)?;
    let models = root.join("models");
    let base = models.join("transfer.bin");
    let transfer = Master::load(&base, &c)?;
    let league = Master::load_league(
        &c,
        &base,
        &models.join("league.json"),
        &models.join("hand.json"),
    )?;
    let mut games = 0;
    let mut records: Vec<Opportunity> = Vec::new();
    let mut turns = 0;
    let mut guarded = 0;
    let mut games_with_proof = 0;
    for (j, d) in decks.iter().enumerate() {
        for (k, e) in decks.iter().enumerate() {
            if j == k {
                continue;
            }
            let lists = [d, e];
            let mut g = Game::new(&c, lists, BASE + games as u64, data::LIMIT)?;
            let mut guard = TurnGuard::default();
            let mut found = false;
            while g.outcome().is_none() {
                let turn = g.turn();
                let mut opportunity = None;
                while g.outcome().is_none() && g.turn() == turn {
                    let pick = guard.check(&g, transfer.policy(&g));
                    if opportunity.is_none()
                        && g.legal().len() > 1
                        && g.proven_win(BUDGET).is_some()
                    {
                        let certificate = certify(g.clone(), lists, &league)?;
                        let (league_first, league_won_turn) =
                            league_policy(g.clone(), lists, &league, &transfer)?;
                        opportunity = Some(Opportunity {
                            deal: games,
                            ranks: [data::TRAIN[j], data::TRAIN[k]],
                            seat: g.actor(),
                            turn,
                            step: g.steps(),
                            certificate,
                            transfer_first: pick,
                            league_first,
                            transfer_won_turn: false,
                            league_won_turn,
                        });
                    }
                    g.step(pick)?;
                }
                if turn > 0 {
                    turns += 1;
                }
                if let Some(mut row) = opportunity {
                    row.transfer_won_turn = won_turn(&g, row.seat, turn);
                    records.push(row);
                    found = true;
                }
            }
            if g.outcome().unwrap().reason == Reason::StepLimit {
                return Err("cutoff in original match".into());
            }
            g.audit(lists)?;
            guarded += guard.interventions;
            games_with_proof += usize::from(found);
            games += 1;
        }
    }
    if records.is_empty() {
        return Err("no certificates observed".into());
    }
    let n = records.len();
    let transfer_misses = records.iter().filter(|r| !r.transfer_won_turn).count();
    let league_misses = records.iter().filter(|r| !r.league_won_turn).count();
    let summary = json!({
        "region":"zh-CN","training_ranks":data::TRAIN,"signature":signature,"games":games,"turns":turns,
        "seed_base":BASE.to_string(),"proof_budget":BUDGET,"games_with_proof":games_with_proof,
        "transfer_guard_interventions":guarded,
        "protocol":"Transfer policy (sims=0) self-play. First non-forced certificate per turn only. Replay the unsearched League policy and League with proofs on that same decision. Opponent uses Transfer. Seed = seed_base + zero-based deal. Step and action indices are zero-based.",
        "opportunities":n,
        "transfer_policy":{"different_first":records.iter().filter(|r|r.transfer_first!=r.certificate[0]).count(),"missed":transfer_misses,"won_turn":n-transfer_misses},
        "league_policy":{"different_first":records.iter().filter(|r|r.league_first!=r.certificate[0]).count(),"missed":league_misses,"won_turn":n-league_misses},
        "league_with_proofs":{"missed":0,"verified_won_turn":n},
        "multi_step":records.iter().filter(|r|r.certificate.len()>1).count(),
        "records":records
    });
    println!("{summary}");
    Ok(())
}
