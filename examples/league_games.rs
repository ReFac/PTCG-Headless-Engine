//! On-policy, offline PPO rollouts. Emit only the learning seat's decisions.
//! Each complete game contributes terminal rewards, including losses.
use cardlab::{
    game::Reason,
    library::project_root,
    neural::{
        experts::CONTEXT,
        league::{League, FEATURES, WIDTH},
        tokens::{DIM, TOKENS},
        Master, TurnGuard,
    },
    Catalog, Deck, Game,
};
use rand::{seq::SliceRandom, Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use std::{
    fs::File,
    io::{BufWriter, Write},
    path::Path,
    thread,
};
#[path = "league/batch.rs"]
mod batch;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[path = "zero/data.rs"]
mod data;
#[path = "league/events.rs"]
pub mod events;

const USAGE: &str =
    "league_games CURRENT HISTORY ITERATION GAMES OUTPUT TRAIN_RANK_OR_0 [en|zh-CN] [--events] [--batch | --field FIELD.json]";

fn training_region(rank: usize, args: &[String]) -> Result<&'static str> {
    match (rank, args) {
        (0, []) => Err("registered training requires one region".into()),
        (0, [r]) if r == "en" => Ok("en"),
        (0, [r]) if r == "zh-CN" => Ok("zh-CN"),
        (_, []) if data::TRAIN.contains(&rank) => Ok("zh-CN"),
        (_, []) => Err("not a training rank".into()),
        (_, [_]) if rank != 0 => Err("select either a training rank or a region".into()),
        _ => Err(USAGE.into()),
    }
}

fn seed_start(region: &str, regional: bool, rank: usize, epoch: u16) -> u64 {
    // Preserve historical bilingual and single-list deals. The 32 low
    // bits index games, the next 16 identify a local training iteration.
    let prefix = if regional { 0xdfu64 } else { 0xde };
    (prefix << 56)
        | (u64::from(region == "en") << 55)
        | ((rank as u64) << 48)
        | (u64::from(epoch) << 32)
}

// Sample list indices only. Both sides always play an entire registered 60.
struct EventPool {
    peers: Vec<Vec<usize>>,
}
impl EventPool {
    fn new(real: &[Deck]) -> Self {
        let mut peers = vec![vec![]; real.len()];
        for (i, deck) in real.iter().enumerate() {
            for (j, rival) in real.iter().enumerate().skip(i + 1) {
                let shared: usize = deck
                    .iter()
                    .map(|(k, &n)| n.min(rival.get(k).copied().unwrap_or_default()))
                    .sum();
                if (54..60).contains(&shared) {
                    peers[i].push(j);
                    peers[j].push(i);
                }
            }
        }
        Self { peers }
    }

    fn draw(&self, rng: &mut impl Rng, fixed: Option<usize>) -> [usize; 2] {
        let a = fixed.unwrap_or_else(|| rng.gen_range(0..self.peers.len()));
        let peers = &self.peers[a];
        let b = match rng.gen_range(0..5) {
            0 => a,
            1 if !peers.is_empty() => peers[rng.gen_range(0..peers.len())],
            _ => rng.gen_range(0..self.peers.len()),
        };
        [a, b]
    }
}

struct Arena<'a> {
    catalog: &'a Catalog,
    decks: Vec<Deck>,
    base: Master,
    current: &'a League,
    history: &'a League,
    specialist: Option<usize>,
    event_pool: EventPool,
    curriculum: Option<Curriculum>,
}

struct Curriculum {
    opponents: [League; 2],
    learners: Vec<usize>,
}

#[derive(serde::Deserialize)]
struct Field {
    region: String,
    training_fnv1a64: String,
    representatives: [Representative; 8],
}
#[derive(serde::Deserialize)]
struct Representative {
    group: usize,
    training_index: usize,
}

fn learners(
    field: Option<&str>,
    region: &str,
    hash: &str,
    n: usize,
    start: u64,
) -> Result<Vec<usize>> {
    let mut ids = if let Some(path) = field {
        let field: Field = serde_json::from_slice(&std::fs::read(path)?)?;
        if field.region != region
            || field.training_fnv1a64 != hash
            || field
                .representatives
                .iter()
                .enumerate()
                .any(|(k, r)| r.group != k || r.training_index >= n)
        {
            return Err("field does not match the training split".into());
        }
        let ids = field.representatives.map(|r| r.training_index);
        if ids.iter().collect::<std::collections::BTreeSet<_>>().len() != ids.len() {
            return Err("duplicate specialist deck".into());
        }
        ids.to_vec()
    } else {
        (0..n).collect()
    };
    ids.shuffle(&mut ChaCha8Rng::seed_from_u64(start ^ 0x64df_409e));
    Ok(ids)
}
struct Rollout {
    data: Vec<f32>,
    steps: usize,
    reward: i8,
    guards: usize,
    indices: [usize; 2],
    opponent: usize,
}

impl Arena<'_> {
    fn stride(&self) -> usize {
        5 + WIDTH * FEATURES
            + usize::from(self.current.has_planning()) * TOKENS * DIM
            + if self.current.has_experts() {
                CONTEXT
            } else {
                0
            }
    }

    fn play(
        &self,
        seed: u64,
        gpu: Option<&std::sync::mpsc::Sender<batch::Request>>,
    ) -> std::result::Result<Rollout, String> {
        let mut rng = ChaCha8Rng::seed_from_u64(seed ^ 0x715c_29da);
        let learner = rng.gen_range(0..2);
        let fixed = self
            .curriculum
            .as_ref()
            .map(|x| x.learners[(seed as u32 as usize) % x.learners.len()])
            .or(self.specialist);
        let indices = self.event_pool.draw(&mut rng, fixed);
        let mut lists = indices.map(|id| &self.decks[id]);
        lists.swap(0, learner);
        // Every block includes the current policy, a previous snapshot and
        // three frozen opponents from the same verified tournament lineage.
        let (opponent, rival) = if let Some(field) = &self.curriculum {
            // Use each rival twice per ten games. The learner seat is random.
            let game = seed as u32 as usize;
            let k = (game / 2 + game) % 5;
            (
                k,
                match k {
                    0 => Some(self.current),
                    1 => Some(self.history),
                    2 | 3 => Some(&field.opponents[k - 2]),
                    _ => None,
                },
            )
        } else {
            match rng.gen_range(0..5) {
                0 => (1, Some(self.history)),
                1 | 2 => (0, Some(self.current)),
                _ => (4, None),
            }
        };
        let mut g = Game::new(self.catalog, lists, seed, data::LIMIT)?;
        let own_context = self.current.context(&g, learner);
        let rival_context = rival.and_then(|net| net.context(&g, 1 - learner));
        let mut guard = TurnGuard::default();
        let mut batch = vec![];
        let mut guards = 0;
        while g.outcome().is_none() {
            let training = g.actor() == learner;
            let action = if g.legal().len() == 1 {
                0
            } else if training || rival.is_some() {
                let choices = self.base.options(&g);
                let net = if training {
                    self.current
                } else {
                    rival.unwrap()
                };
                let context = if training {
                    own_context.as_ref()
                } else {
                    rival_context.as_ref()
                };
                let input = net.observation(&g, self.base.hand_network());
                let (p, value) = match gpu {
                    Some(tx) if training => batch::ask(tx, &choices, context)?,
                    _ => net.evaluate_position(&choices, context, input.as_ref()),
                };
                let slot = if training {
                    let mut sample = rng.gen::<f32>();
                    p.iter()
                        .position(|x| {
                            sample -= x;
                            sample < 0.
                        })
                        .unwrap_or(p.len() - 1)
                } else {
                    (0..p.len()).max_by(|&i, &j| p[i].total_cmp(&p[j])).unwrap()
                };
                let candidate = choices[slot].index;
                let picked = guard.check(&g, candidate);
                if training && picked == candidate {
                    batch.extend_from_slice(&[
                        choices.len() as f32,
                        slot as f32,
                        p[slot].ln(),
                        value,
                        0.,
                    ]);
                    for c in &choices {
                        batch.extend_from_slice(&c.x);
                    }
                    batch.resize(batch.len() + FEATURES * (WIDTH - choices.len()), 0.);
                    if let Some(x) = context {
                        batch.extend_from_slice(x);
                    }
                    if let Some(x) = input {
                        batch.extend_from_slice(x.as_flattened());
                    }
                }
                guards += usize::from(picked != candidate);
                picked
            } else {
                let i = self.base.choose(&g, &mut rng, 1);
                let pick = guard.check(&g, i);
                guards += usize::from(pick != i);
                pick
            };
            g.step(action)?;
        }
        let end = g.outcome().unwrap();
        g.audit(lists)?;
        if end.reason == Reason::StepLimit {
            return Ok(Rollout {
                data: Vec::new(),
                steps: 0,
                reward: 0,
                guards,
                indices,
                opponent,
            });
        }
        if !matches!(
            end.reason,
            Reason::Prizes
                | Reason::EmptyField
                | Reason::DeckOut
                | Reason::Simultaneous
                | Reason::VictorySymbol
        ) {
            return Err(format!("invalid finish {:?}", end.reason));
        }
        let reward = end.reward()[learner];
        for r in batch.chunks_exact_mut(self.stride()) {
            r[4] = reward as f32;
        }
        Ok(Rollout {
            data: batch,
            steps: g.steps() as usize,
            reward,
            guards,
            indices,
            opponent,
        })
    }
}

fn main() -> Result<()> {
    let mut args: Vec<_> = std::env::args().skip(1).collect();
    let field = if args.len() >= 2 && args[args.len() - 2] == "--field" {
        let path = args.pop();
        args.pop();
        path
    } else {
        None
    };
    let batched = args.last().is_some_and(|s| s == "--batch");
    if batched {
        args.pop();
    }
    let events = args.last().is_some_and(|s| s == "--events");
    if events {
        args.pop();
    }
    let [current, history, index, games, out, rank, tail @ ..] = args.as_slice() else {
        return Err(USAGE.into());
    };
    let rank = rank.parse::<usize>()?;
    let region = training_region(rank, tail)?;

    let epoch = index.parse::<u16>()?;
    let n = games.parse::<u32>()? as usize;
    if n < 2 || !n.is_multiple_of(2) {
        return Err("even positive games required".into());
    }
    let models = std::env::var_os("PTCG_REGISTERED_MODELS")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| project_root().join("models/registered"));
    let now = League::load_for(Path::new(current), region)?;
    let past = League::load_for(Path::new(history), region)?;
    let c = Catalog::standard(region, Default::default())?;
    let decks = events::training(&c, region)?;
    let hash = events::fingerprint(&serde_json::to_vec(&decks)?);
    let transfer = models.join("transfer.bin");
    for policy in [&now, &past] {
        if policy.region() != Some(region)
            || policy
                .registered
                .as_ref()
                .is_none_or(|r| r.training_fnv1a64 != hash)
        {
            return Err("wrong or unverified registration pool".into());
        }
        policy.check_components(&transfer, &models.join(format!("hand-{region}.json")))?;
    }
    let start = seed_start(region, !tail.is_empty(), rank, epoch);
    let mut base = Master::load(&transfer, &c)?;
    if (field.is_some() && !now.has_planning()) || (now.has_planning() && (batched || rank != 0)) {
        return Err(
            "planning requires unbatched regional rollouts, optionally with --field".into(),
        );
    }
    let curriculum = if now.has_planning() {
        let hand = models.join(format!("hand-{region}.json"));
        base.install_hand(serde_json::from_slice(&std::fs::read(&hand)?)?)?;
        let opponent = |prefix: &str| -> Result<League> {
            let policy = League::load_for(&models.join(format!("{prefix}-{region}.json")), region)?;
            if policy.region() != Some(region)
                || policy
                    .registered
                    .as_ref()
                    .is_none_or(|v| v.training_fnv1a64 != hash)
            {
                return Err("wrong frozen registration pool".into());
            }
            policy.check_components(&transfer, &hand)?;
            Ok(policy)
        };
        Some(Curriculum {
            opponents: [opponent("league")?, opponent("event")?],
            learners: learners(field.as_deref(), region, &hash, decks.len(), start)?,
        })
    } else {
        None
    };
    let mut rivals = [[0usize; 3]; 5];
    let mut seats = vec![[0usize; 2]; decks.len()];
    let arena = Arena {
        event_pool: EventPool::new(&decks),
        catalog: &c,
        decks,
        base,
        curriculum,
        current: &now,
        history: &past,
        specialist: data::TRAIN.iter().position(|&i| i == rank),
    };
    let count = n;
    let mut file = BufWriter::new(File::create_new(out)?);
    let workers = if batched {
        count.min(64)
    } else {
        thread::available_parallelism()?.get().min(count).min(20)
    };
    let mut results = [0; 3];
    let (mut skipped, mut guards, mut steps, mut samples) = (0, 0, 0, 0);
    // Bounded output buffer, deterministic order regardless of worker count.
    for offset in (0..count).step_by(64) {
        let rows = thread::scope(|s| {
            let (tx, rx) = std::sync::mpsc::channel();
            let tx = batched.then_some(tx);
            let mut handles = vec![];
            for j in 0..workers {
                let arena = &arena;
                let sender = tx.clone();
                handles.push(s.spawn(move || {
                    (offset + j..(offset + 64).min(count))
                        .step_by(workers)
                        .map(|i| (i, arena.play(start + i as u64, sender.as_ref())))
                        .collect::<Vec<_>>()
                }));
            }
            drop(tx);
            if batched {
                batch::serve(rx).map_err(|e| e.to_string())?;
            }
            let mut games = vec![];
            for h in handles {
                games.extend(h.join().map_err(|_| "league worker failed".to_string())?);
            }
            games.sort_by_key(|x| x.0);
            Ok::<_, String>(games)
        })?;
        for (_, row) in rows {
            let Rollout {
                data,
                steps: t,
                reward: r,
                guards: interventions,
                indices,
                opponent,
            } = row?;
            if t == 0 {
                skipped += 1;
                continue;
            }
            for side in 0..2 {
                seats[indices[side]][side] += 1;
            }
            steps += t;
            guards += interventions;
            results[(r + 1) as usize] += 1;
            rivals[opponent][(r + 1) as usize] += 1;
            samples += data.len() / arena.stride();
            let bytes: Vec<u8> = data.into_iter().flat_map(f32::to_le_bytes).collect();
            file.write_all(&bytes)?;
        }
    }
    let mut report = [
        serde_json::json!({"region":region,"training_fnv1a64":hash,"learner_opponent_counts":seats,"loss_draw_win":results,"truncated":skipped,"steps":steps,"examples":samples,"guard":guards,"seed":start.to_string()}),
    ];
    if now.has_planning() {
        report[0]["opponent_ldw"] = serde_json::json!(rivals);
    }
    file.flush()?;
    if batched {
        std::io::stdout().write_all(&0_u32.to_le_bytes())?;
    }
    println!("{}", serde_json::to_string(&report)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_side_only_draws_registered_decks() {
        let decks = [0, 1, 6, 15].map(|n| Deck::from([("a".into(), 60 - n), ("b".into(), n)]));
        let pool = EventPool::new(&decks);
        assert_eq!(pool.peers, [vec![1, 2], vec![0, 2], vec![0, 1], vec![]]);
        let mut rng = ChaCha8Rng::seed_from_u64(42);
        let mut seen = [[false; 4]; 2];
        for _ in 0..4096 {
            let indices = pool.draw(&mut rng, None);
            for i in 0..2 {
                seen[i][indices[i]] = true;
            }
            assert_eq!(pool.draw(&mut rng, Some(2))[0], 2);
        }
        assert_eq!(seen, [[true; 4]; 2]);
    }

    #[test]
    fn a_regional_run_assigns_every_game_to_one_region() {
        assert!(training_region(0, &[]).is_err());
        assert_eq!(training_region(17, &[]).unwrap(), "zh-CN");
        for region in ["zh-CN", "en"] {
            assert_eq!(training_region(0, &[region.into()]).unwrap(), region);
            assert!(training_region(17, &[region.into()]).is_err());
        }
        assert!(training_region(data::HOLDOUT[0], &[]).is_err());
        assert!(training_region(0, &["ja".into()]).is_err());
        assert!(training_region(0, &["zh-CN".into(), "en".into()]).is_err());
    }

    #[test]
    fn fresh_deals_never_overlap_previous_training_or_the_other_region() {
        assert_eq!(seed_start("zh-CN", false, 0, 0), 0xde00_0000_0000_0000);
        assert_eq!(seed_start("en", false, 0, 1), 0xde80_0001_0000_0000);
        let mut blocks = std::collections::BTreeSet::new();
        for epoch in [0, 1, u16::MAX] {
            for region in ["zh-CN", "en"] {
                for regional in [false, true] {
                    assert!(blocks.insert(seed_start(region, regional, 0, epoch) >> 32));
                }
            }
            for rank in data::TRAIN {
                assert!(blocks.insert(seed_start("zh-CN", false, rank, epoch) >> 32));
            }
        }
    }
}
