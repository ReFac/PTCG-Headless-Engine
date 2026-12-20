//! Whole games using unmodified Fuzhou lists, from the coin flip through
//! the terminal observation. A retry needs only the ranks, policies and seed.
use super::*;
use crate::policy::{
    parallel_map,
    Policy::{self, Greedy, Random},
};
use std::collections::HashSet;

struct Entry<'a> {
    rank: usize,
    deck: Deck,
    inventory: Inventory<'a>,
}

impl<'a> Entry<'a> {
    fn new(catalog: &'a Catalog, rank: usize, deck: Deck) -> Self {
        let inventory = catalog
            .inventory(&deck)
            .unwrap_or_else(|e| panic!("rank {rank}: {e}"));
        Self {
            rank,
            deck,
            inventory,
        }
    }
}

fn entries(catalog: &Catalog) -> Vec<Entry<'_>> {
    let supported: HashSet<_> = catalog.cards.iter().map(|c| c.id.as_str()).collect();
    (1..=32)
        .map(|rank| {
            let path = format!("decks/fuzhou/{rank:02}.json");
            let deck: Deck = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
            assert_eq!(deck.values().sum::<usize>(), 60, "rank {rank}");
            assert!(
                deck.keys().all(|id| supported.contains(id.as_str())),
                "unsupported card at rank {rank}"
            );
            Entry::new(catalog, rank, deck)
        })
        .collect()
}

fn check_cards(g: &Game<'_>, players: [&Entry; 2], seed: u64, last: Option<&Action>) {
    g.audit_inventory(players.map(|p| &p.inventory))
        .unwrap_or_else(|err| {
            panic!(
                "ranks {:?}, seed {seed} turn {} step {} after {last:?}, pending {:?}: {err}",
                players.map(|p| p.rank),
                g.turn,
                g.steps,
                g.pending
            )
        });
}

// Repartition only unobserved cards. Keep public prize positions fixed, retain
// searchable deck contents, and never mutate the real game or its RNG.
// During a top-card or prize inspection the origin of visible_top varies by
// effect, so test these private windows with their own targeted fixtures.
fn compare_hidden(g: &Game<'_>, obs: &Observation<'_>, label: (&str, u64)) -> bool {
    if g.turn == 0
        || !obs.visible_top.is_empty()
        || obs.boards.iter().any(|p| !p.revealed_top.is_empty())
    {
        return false;
    }
    let mut copy = g.clone();
    let mut changed = false;
    for (seat, p) in copy.seats.iter_mut().enumerate() {
        let mut hidden = vec![];
        if seat != obs.actor && obs.inspected_hand.is_empty() {
            hidden.extend(p.hand.iter_mut());
        }
        if seat != obs.actor || obs.searchable.is_empty() {
            hidden.extend(p.deck.iter_mut());
        } else {
            // Full-deck inspection grants knowledge of contents, never order.
            p.deck.reverse();
        }
        hidden.extend(
            p.prizes
                .iter_mut()
                .enumerate()
                .filter_map(|(i, x)| (p.face_up & (1 << i) == 0).then_some(x)),
        );
        let mid = hidden.len() / 2;
        let (left, right) = hidden.split_at_mut(mid);
        for (x, y) in left.iter_mut().zip(right.iter_mut().rev()) {
            std::mem::swap(*x, *y);
        }
        let orig = &g.seats[seat];
        changed |= p.hand != orig.hand || p.deck != orig.deck || p.prizes != orig.prizes;
    }
    assert!(
        serde_json::to_vec(obs).unwrap() == serde_json::to_vec(&copy.observe()).unwrap(),
        "secret-dependent observation or legal actions in {label:?} step {} {:?} {:?}",
        g.steps,
        g.phase,
        g.pending
    );
    changed
}

fn episode(catalog: &Catalog, players: [&Entry; 2], policies: [Policy; 2], seed: u64) {
    let ranks = players.map(|p| p.rank);
    eprintln!("Fuzhou ranks {ranks:?}, policies {policies:?}, seed {seed}");
    let mut g = Game::new(catalog, players.map(|p| &p.deck), seed, 4096).unwrap();
    // Match the public batch runner's policy RNG, but exercise the step API.
    let mut rng = ChaCha8Rng::seed_from_u64(seed ^ 0xda92efc6733e435b);
    check_cards(&g, players, seed, None);
    loop {
        let obs = g.observe();
        if let Some(outcome) = obs.outcome {
            assert_ne!(
                outcome.reason,
                Reason::StepLimit,
                "stalled at turn {}",
                obs.turn
            );
            assert!(obs.terminated && !obs.truncated && obs.actions.is_empty());
            assert_eq!(obs.phase, Phase::Finished);
            assert_eq!(obs.reward.iter().sum::<i8>(), 0);
            break;
        }
        assert_eq!(obs.phase == Phase::Resolve, obs.pending.is_some());
        assert_eq!(obs.phase == Phase::Search, obs.search.is_some());
        assert!(
            !obs.actions.is_empty(),
            "no legal action at step {}, turn {}, phase {:?}, pending {:?}",
            obs.steps,
            obs.turn,
            obs.phase,
            obs.pending
        );
        let index = policies[obs.actor].choose(catalog, &obs, &mut rng);
        let action = obs.actions[index].clone();
        let steps = obs.steps;
        g.step(index).unwrap();
        assert_eq!(g.steps(), steps + 1);
        check_cards(&g, players, seed, Some(&action));
    }
}

#[test]
fn fuzhou_all_playable_ranks_finish_with_random_and_greedy_agents() {
    let lists = entries(zh_catalog());
    for (round, policies) in [
        [Greedy, Greedy],
        [Random, Random],
        [Greedy, Random],
        [Random, Greedy],
    ]
    .into_iter()
    .enumerate()
    {
        for (i, a) in lists.iter().enumerate() {
            let b = &lists[(i + round + 1) % lists.len()];
            let seed = 20261206 + (round * 32 + a.rank) as u64;
            episode(zh_catalog(), [a, b], policies, seed);
        }
    }
}

#[test]
#[ignore = "full ordered round robin, including mirror matches"]
fn fuzhou_every_ordered_pair() {
    let lists = entries(zh_catalog());
    for a in &lists {
        for b in &lists {
            let seed = (a.rank * 100 + b.rank) as u64;
            episode(zh_catalog(), [a, b], [Random, Greedy], seed);
        }
    }
}

fn totals<const N: usize>(runs: Vec<[usize; N]>) -> [usize; N] {
    std::array::from_fn(|i| runs.iter().map(|row| row[i]).sum())
}

#[test]
#[ignore = "local player view, all Fuzhou pairs and international diagnostic decks"]
fn player_decision_round_robin() {
    let trained: Policy = "trained".parse().unwrap();
    for region in ["zh-CN", "en"] {
        let c = Catalog::standard(region, Default::default()).unwrap();
        let decks = if region == "zh-CN" {
            entries(&c)
        } else {
            let mut lists: Vec<Deck> = vec![
                serde_json::from_str(include_str!("../../../decks/en-water.json")).unwrap(),
                serde_json::from_str(include_str!("../../../decks/en-fire.json")).unwrap(),
            ];
            for half in [94, 96, 98] {
                let mut deck = lists[1].clone();
                *deck.get_mut("sve-2").unwrap() -= 4;
                for id in [half, half + 1] {
                    deck.insert(format!("me6-{id}"), 2);
                }
                lists.push(deck);
            }
            lists
                .into_iter()
                .enumerate()
                .map(|(i, d)| Entry::new(&c, i, d))
                .collect()
        };
        let runs = parallel_map(decks.iter().enumerate(), |(i, a)| {
            let [mut games, mut decisions, mut pairs, mut steps, mut compared] = [0; 5];
            for (j, b) in decks.iter().enumerate() {
                let deal = Game::prepare(&c, [&a.deck, &b.deck], 1024).unwrap();
                for r in 0..if region == "en" { 40 } else { 1 } {
                    let seed = 30614 + (i * 10000 + j * 100 + r) as u64;
                    let player = (i + j + r) % 2;
                    let policy = [trained, Greedy, Random][(i + j + r) % 3];
                    let mut rng = ChaCha8Rng::seed_from_u64(seed ^ 0xda92efc6733e435b);
                    let mut g = deal(seed);
                    g.enable_player(player, None).unwrap();
                    while g.outcome.is_none() {
                        let obs = g.observe();
                        compared += usize::from(compare_hidden(&g, &obs, (region, seed)));
                        let n = policy.choose(&c, &obs, &mut rng);
                        let action = obs.actions[n].clone();
                        if matches!(
                            obs.pending,
                            Some(Pending::Claim { .. } | Pending::CheckOrder)
                        ) {
                            assert_eq!(player, obs.actor);
                            decisions += 1;
                        }
                        pairs += usize::from(matches!(action, Action::PairStadium { .. }));
                        g.apply(action);
                        check_cards(&g, [a, b], seed, None);
                        steps += 1;
                    }
                    assert_ne!(g.outcome.unwrap().reason, Reason::StepLimit);
                    games += 1;
                }
            }
            [games, decisions, pairs, steps, compared]
        });
        let [games, decisions, pairs, steps, compared] = totals(runs);
        assert_eq!(games, if region == "en" { 1000 } else { 1024 });
        assert!(compared > games);
        eprintln!("{region} {compared} live hidden-zone comparisons");
        assert!(decisions > 0);
        if region == "en" {
            assert!(pairs > 0);
        }
        eprintln!(
            "{region} [games, decisions, pairs, steps] [{games}, {decisions}, {pairs}, {steps}]"
        );
    }
}

#[test]
#[ignore = "9,920 Fuzhou games with the trained policy and per-step inventory audit"]
fn trained_fuzhou_timing_regression() {
    let c = Catalog::standard("zh-CN", Default::default()).unwrap();
    let lists = entries(&c);
    let trained: Policy = "trained".parse().unwrap();
    let runs = parallel_map(&lists, |a| {
        let [mut games, mut draws, mut actions, mut retained] = [0; 4];
        for b in &lists {
            if a.rank == b.rank {
                continue;
            }
            let deal = Game::prepare(&c, [&a.deck, &b.deck], 1024).unwrap();
            for seed in 42..=51 {
                let mut rng = ChaCha8Rng::seed_from_u64(seed ^ 0xda92efc6733e435b);
                let mut g = deal(seed);
                let mut saw_machine = false;
                while g.outcome.is_none() {
                    assert!(g.controls().is_none());
                    let mut view = g.observe();
                    let index = trained.choose(&c, &view, &mut rng);
                    let turn = g.turn;
                    g.apply(view.actions.swap_remove(index));
                    check_cards(&g, [a, b], seed, None);
                    actions += 1;
                    if turn != 0 && g.turn != turn && g.venue() == Some(Stadium::Tower) {
                        saw_machine |= g.seats[1 - g.current()]
                            .field
                            .iter()
                            .any(|u| u.tools().any(|id| c.cards[id].is_machine()));
                    }
                }
                let outcome = g.outcome.unwrap();
                assert!(!matches!(
                    outcome.reason,
                    Reason::StepLimit
                        | Reason::Conceded
                        | Reason::Time
                        | Reason::TiebreakRequired
                        | Reason::JudgeRequired
                ));
                games += 1;
                draws += usize::from(outcome.winner.is_none());
                retained += usize::from(saw_machine);
            }
        }
        [games, draws, actions, retained]
    });
    let [games, draws, actions, retained] = totals(runs);
    assert_eq!(games, 9920);
    assert!(retained > 0);
    eprintln!("trained Fuzhou {games} games, {draws} draws, {actions} steps, {retained} games with a retained machine");
}

#[test]
fn prepared_audit_checks_catalog_and_physical_cards_at_every_step() {
    let d = zh_fire();
    let expected = zh_catalog().inventory(&d).unwrap();
    let en: Deck = serde_json::from_str(include_str!("../../../decks/en-fire.json")).unwrap();
    let wrong = catalog().inventory(&en).unwrap();
    let mut g = Game::new(zh_catalog(), [&d; 2], 57, 1024).unwrap();
    g.audit_inventory([&expected; 2]).unwrap();
    assert!(g
        .audit_inventory([&expected, &wrong])
        .unwrap_err()
        .contains("catalog"));
    g.seats[1].deck.pop();
    let err = g.audit_inventory([&expected; 2]).unwrap_err();
    assert!(err.contains("seat 1"));
    assert_eq!(g.audit([&d; 2]).unwrap_err(), err);
}
