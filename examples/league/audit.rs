//! Round robin on the exact same registrations and deals for every matchup.
use super::*;
use cardlab::policy::Policy;
use rand::seq::SliceRandom;
use std::path::PathBuf;

const HELP: &str = "transfer_duel --audit zh-CN|en PAIRS_PER_POOL SIMS BLOCK [MODEL[@SIMS] ...]
Use 0..256 simulations per policy. Only response and leaf-distilled support up to 1024.";
const PLANNING: [&str; 9] = [
    "response",
    "planning",
    "plan-general",
    "plan-blind",
    "plan-puct",
    "plan-short",
    "plan-gumbel",
    "leaf-planning",
    "leaf-distilled",
];
fn roster(region: &str) -> Vec<&'static str> {
    let mut names = vec![
        "battle",
        "zero",
        "zero-latest",
        "master",
        "transfer",
        "league",
        "regional",
        "experts",
        "event",
        "real-transfer",
        "real-league",
        "real-event",
    ];
    if region == "zh-CN" {
        names.extend(["v1", "specialist-17"]);
    }
    names
}

fn load(c: &Catalog, region: &str, name: &str) -> Result<(Bot, Value)> {
    let root = project_root().join("models");
    let file = match name {
        "plan-general" => format!("registered/general-{region}.json"),
        _ if PLANNING.contains(&name) => format!("registered/planning-{region}.json"),
        "v1" => "neural.json".to_owned(),
        "master" | "transfer" => format!("{name}.bin"),
        "real-transfer" => "registered/transfer.bin".to_owned(),
        "regional" => format!("league-{region}.json"),
        "experts" | "event" => format!("{name}-{region}.json"),
        "real-league" | "real-event" => format!("registered/{}-{region}.json", &name[5..]),
        _ => format!("{name}.json"),
    };
    let path = if PLANNING.contains(&name) {
        std::env::var_os("PTCG_PLANNING_MODELS").map_or_else(
            || root.join(&file),
            |dir| PathBuf::from(dir).join(Path::new(&file).file_name().unwrap()),
        )
    } else {
        root.join(&file)
    };
    let mut parts = vec![path.clone()];
    let bot = match name {
        "battle" => Bot::Policy("trained".parse()?),
        "zero" | "zero-latest" => Bot::Policy(Policy::Zero(cardlab::zero::Weights::load(&path)?)),
        "v1" => Bot::Neural(Model::load(&path)?),
        "master" => Bot::Master(Master::load(&path, c)?),
        "transfer" | "real-transfer" => Bot::Master(Master::load_transfer(&path, c)?),
        _ => {
            let (mut model, files) = regional::load(c, region, &path, "candidate")?;
            parts.extend(files);
            if PLANNING.contains(&name) {
                if matches!(name, "leaf-distilled" | "response") {
                    let leaf = path.with_file_name(format!("leaf-{region}.json"));
                    model.install_leaf(&leaf)?;
                    parts.push(leaf);
                }
                if name == "response" {
                    let rival = path.with_file_name(format!("rival-{region}.json"));
                    model.install_response(&rival)?;
                    parts.push(rival);
                    Bot::Master(model)
                } else {
                    Bot::planning(model, name)?
                }
            } else {
                Bot::Master(model)
            }
        }
    };
    let mut hashes = BTreeMap::<PathBuf, String>::new();
    for p in parts {
        let key = if PLANNING.contains(&name) {
            PathBuf::from("registered").join(p.file_name().ok_or("malformed component path")?)
        } else {
            p.strip_prefix(&root)?.into()
        };
        hashes.insert(key, fingerprint(&fs::read(p)?));
    }
    Ok((bot, json!(hashes)))
}

// Half mirror, half cross. Shuffle whole rank cycles, never sample cards.
fn schedule(n: usize, count: usize, base: u64) -> Vec<[usize; 2]> {
    let mut rng = ChaCha8Rng::seed_from_u64(base ^ 0x9257_ccbe);
    let mut ids: Vec<_> = (0..n).collect();
    let mut out = Vec::with_capacity(count);
    while out.len() < count {
        ids.shuffle(&mut rng);
        for &a in &ids {
            let b = (a + rng.gen_range(1..n)) % n;
            out.push(if out.len().is_multiple_of(2) {
                [a, a]
            } else {
                [a, b]
            });
            if out.len() == count {
                break;
            }
        }
    }
    out
}

fn run_pool(
    c: &Catalog,
    region: &str,
    split: &str,
    count: usize,
    block: u64,
    policies: &[Bot],
    budgets: &[usize],
) -> Result<Value> {
    let decks = lists(c, region, split)?;
    let base = seed_start(region, split, block)?;
    let order = schedule(decks.len(), count, base);
    let pairs: Vec<_> = (0..policies.len())
        .flat_map(|i| (i + 1..policies.len()).map(move |j| [i, j]))
        .collect();
    let total = pairs.len() * count;
    let cursor = AtomicUsize::new(0);
    let worker = || -> std::result::Result<Vec<_>, String> {
        let mut outcomes = vec![];
        loop {
            let t = cursor.fetch_add(1, Ordering::Relaxed);
            if t >= total {
                break;
            }
            let id = t / pairs.len();
            let seed = base + id as u64;
            let players = pairs[t % pairs.len()];
            let lists = order[id].map(|k| &decks[k].1);
            let deal = Game::new(c, lists, seed, data::LIMIT)?;
            let duel = Duel {
                bots: players.map(|p| &policies[p]),
                forecasts: false,
                sims: players.map(|p| budgets[p]),
                timeout: Duration::from_secs(10),
            };
            let games = [0, 1].map(|seat| duel.play(c, deal.clone(), lists, seed, seat));
            outcomes.push((t, games));
        }
        Ok(outcomes)
    };
    let n = thread::available_parallelism()?.get().min(26).min(total);
    let mut rows = thread::scope(|s| {
        let jobs: Vec<_> = (0..n).map(|_| s.spawn(worker)).collect();
        let mut rows = Vec::with_capacity(total);
        for job in jobs {
            rows.extend(job.join().map_err(|_| "audit worker failed")??);
        }
        Ok::<_, String>(rows)
    })?;
    rows.sort_unstable_by_key(|(t, _)| *t);
    let results: Vec<_> = pairs
        .iter()
        .enumerate()
        .map(|(i, players)| {
            let mut games = String::new();
            let mut guards = [0; 2];
            let mut failures = vec![];
            for (id, (_, matches)) in rows.iter().skip(i).step_by(pairs.len()).enumerate() {
                for (seat, g) in matches.iter().enumerate() {
                    for (v, k) in guards.iter_mut().zip(g.guard) {
                        *v += k;
                    }
                    games.push(match g.result {
                        Finish::W => 'W',
                        Finish::D => 'D',
                        Finish::L => 'L',
                        other => {
                            failures.push(json!([id, seat, other]));
                            'X'
                        }
                    });
                }
            }
            json!({"players":players,"games":games,"guard":guards,"failures":failures})
        })
        .collect();
    let ranks: Vec<_> = order.iter().map(|p| p.map(|i| decks[i].0)).collect();
    Ok(
        json!({"pool":split,"seed_start":base.to_string(),"decks_fnv1a64":fingerprint(&serde_json::to_vec(&decks)?),"deals":ranks,"results":results}),
    )
}

pub(super) fn run(args: &[String]) -> Result<()> {
    let [region, count, sims, block, names @ ..] = args else {
        return Err(HELP.into());
    };
    let count = count.parse::<usize>()?;
    let sims = sims.parse::<usize>()?;
    let block = block.parse::<u64>()?;
    let allowed = roster(region);
    let names: Vec<_> = if names.is_empty() {
        allowed.clone()
    } else {
        names.iter().map(String::as_str).collect()
    };
    if !matches!(region.as_str(), "zh-CN" | "en")
        || !(2..=65536).contains(&count)
        || !count.is_multiple_of(2)
        || sims > 1024
        || names.len() < 2
        || names.iter().collect::<BTreeSet<_>>().len() != names.len()
    {
        return Err(HELP.into());
    }
    let c = Catalog::standard(region, Default::default())?;
    let mut policies = vec![];
    let mut files = vec![];
    let mut budgets = vec![];
    for label in &names {
        let (name, budget) = match label.split_once('@') {
            Some((model, n)) => (model, n.parse::<usize>()?),
            None => (*label, sims),
        };
        let max_sims = if matches!(name, "response" | "leaf-distilled") {
            1024
        } else {
            256
        };
        if (!allowed.contains(&name) && !PLANNING.contains(&name))
            || budget > max_sims
            || (label.contains('@') && matches!(name, "battle" | "zero" | "zero-latest"))
        {
            return Err(HELP.into());
        }
        budgets.push(budget);
        let (bot, keys) = load(&c, region, name)?;
        policies.push(bot);
        files.push(keys);
    }
    let mut pools = vec![];
    for pool in [if region == "en" { "event" } else { "holdout" }, "siblings"] {
        let start = Instant::now();
        pools.push(run_pool(
            &c, region, pool, count, block, &policies, &budgets,
        )?);
        eprintln!(
            "{region} {pool} default {sims} sims, {} games, {:.1}s",
            names.len() * (names.len() - 1) * count,
            start.elapsed().as_secs_f64()
        );
    }
    println!(
        "{}",
        json!({"region":region,"policies":names,"files":files,"pairs_per_pool":count,"search":sims,"block":block,"timeout_ms":10000,"step_limit":data::LIMIT,"pools":pools})
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registrations_cycle_and_alternate_mirrors() {
        for n in [8, 10, 32] {
            let deals = schedule(n, 128, 17);
            assert_eq!(deals, schedule(n, 128, 17));
            assert_ne!(deals, schedule(n, 128, 18));
            for cycle in deals.chunks(n) {
                assert_eq!(
                    cycle.iter().map(|p| p[0]).collect::<BTreeSet<_>>().len(),
                    cycle.len()
                );
            }
            for (i, [a, b]) in deals.into_iter().enumerate() {
                assert!(a < n && b < n);
                assert_eq!(a == b, i.is_multiple_of(2));
            }
        }
    }

    #[test]
    fn refuse_unscoped_models_and_conflicting_regions() {
        for args in [
            ["en", "2", "32", "1", "v1", "transfer"],
            ["en", "2", "32", "1", "master", "master"],
            ["zh-CN", "2", "32", "1", "../league", "master"],
            ["zh-CN", "2", "32", "1", "battle@0", "league"],
            ["zh-CN", "2", "32", "1", "league@257", "league@32"],
            ["zh-CN", "2", "32", "1", "response@1025", "leaf-distilled"],
            ["en", "2", "257", "1", "response", "plan-gumbel"],
        ] {
            assert!(run(&args.map(String::from)).is_err());
        }
    }
}
