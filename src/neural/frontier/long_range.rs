//! Compare finalists in the same sampled worlds. A short rollout is useful
//! for screening large menus, but can miss setup costs that pay off much later.

use crate::{game::Observation, Action};
use std::mem::discriminant;

// Stop at the start of our next turn after completing the requested number
// of our turns and their replies. Promotion can put us in control on their turn.
pub(super) fn horizon(start: u32, first: usize, root: usize, turns: usize) -> u32 {
    let start = start.max(1);
    let owner = first ^ ((start - 1) as usize & 1);
    start + u32::from(owner != root) + 2 * turns as u32
}

// Paired differences against a fixed short-horizon leader. Uncertain long
// rollouts should not overturn a sound short line on a single lucky draw.
#[derive(Default)]
pub(super) struct Lead {
    sum: f32,
    squares: f32,
    count: usize,
}
impl Lead {
    pub(super) fn update(&mut self, difference: f32) {
        self.sum += difference;
        self.squares += difference * difference;
        self.count += 1;
    }
    pub(super) fn advantage(&self) -> f32 {
        if self.count < 2 {
            return 0.;
        }
        let n = self.count as f32;
        let variance = (self.squares - self.sum * self.sum / n).max(0.) / (n - 1.);
        (self.sum / n - 1.5 * (variance / n).sqrt() - 0.75 / n).max(0.)
    }
    pub(super) fn decisive(&self, challenger_leads: bool) -> bool {
        if self.count < 8 || (self.sum > 0.) != challenger_leads {
            return false;
        }
        let n = self.count as f32;
        let variance = (self.squares - self.sum * self.sum / n).max(0.) / (n - 1.);
        self.sum.abs() > 2. * (n * variance).sqrt() + 2.
    }
}

// Spend extra exchanges on the prize race and decisions that can end an
// offensive turn. Setup actions retain the full short-comparison budget.
pub(super) fn critical(o: &Observation<'_>) -> bool {
    o.boards.iter().any(|p| p.prize_count <= 3)
        || o.actions
            .iter()
            .any(|a| matches!(a, Action::Attack { .. } | Action::Borrow { .. }))
}

/// A new observation can change a multi-action plan. Only the current actor's
/// visible menu and cards decide whether to spend the long comparison budget.
pub(super) fn reconsider(o: &Observation<'_>) -> bool {
    use crate::game::Phase;
    o.turn > 0
        && o.actions.len() > 1
        && match o.phase {
            Phase::Promote | Phase::Search => true,
            Phase::Resolve => {
                !o.visible_top.is_empty()
                    || !o.inspected_hand.is_empty()
                    || !o.searchable.is_empty()
            }
            _ => false,
        }
}

pub(super) struct Menu<'a> {
    actions: &'a [Action],
    diversify: bool,
    record: Option<&'a mut Vec<(usize, f32)>>,
    reserve: usize,
}

impl<'a> Menu<'a> {
    pub(super) fn new(actions: &'a [Action], diversify: bool) -> Self {
        Self {
            actions,
            diversify,
            record: None,
            reserve: 0,
        }
    }

    pub(super) fn record(mut self, sink: Option<&'a mut Vec<(usize, f32)>>) -> Self {
        self.record = sink;
        self
    }

    pub(super) fn reserve(mut self, n: usize) -> Self {
        self.reserve = n;
        self
    }

    pub(super) fn finalists(&self, order: &mut Vec<usize>, keep: usize) {
        if order.len() <= keep {
            return;
        }
        let actions = self.actions;
        if self.diversify {
            // First offer one slot per line. Preserve ranked alternatives
            // when different payments are the only remaining choices.
            for n in 1..keep {
                let Some(j) = (n..order.len()).find(|&j| {
                    !order[..n]
                        .iter()
                        .any(|&i| same_line(&actions[i], &actions[order[j]]))
                }) else {
                    break;
                };
                order[n..=j].rotate_right(1);
            }
        } else {
            let distinct =
                |&i: &usize| discriminant(&actions[i]) != discriminant(&actions[order[0]]);
            if let Some(j) = order.iter().position(distinct) {
                if j >= keep {
                    order.swap(keep - 1, j);
                }
            }
        }
        order.truncate(keep);
    }
}

fn same_line(a: &Action, b: &Action) -> bool {
    use Action::*;
    match (a, b) {
        (Ultra { hand: x, .. }, Ultra { hand: y, .. })
        | (Retreat { slot: x, .. }, Retreat { slot: y, .. })
        | (Attack { attack: x, .. }, Attack { attack: y, .. }) => x == y,
        _ => a == b,
    }
}

/// Budget counts individual branch evaluations at all depths, including any
/// unfinished work. No scores are changed until an entire batch completes.
pub(super) fn select<W>(
    scores: &[f32],
    menu: Menu<'_>,
    mut budget: usize,
    turns: usize,
    prior: f32,
    mut sample: impl FnMut() -> Option<W>,
    mut eval: impl FnMut(&W, usize, usize) -> Option<f32>,
) -> usize {
    let (width, floor) = match budget {
        0..=63 => (6, 0.015_f32),
        64..=159 => (9, 0.011),
        160..=511 => (12, 0.009),
        _ => (16, 0.004),
    };
    // Budget tiers govern the width and prior even when Q probes are enabled.
    budget = budget.saturating_sub(menu.reserve);
    let prior = prior.max(floor);
    let mut order: Vec<_> = (0..scores.len()).filter(|&i| scores[i] > -90.).collect();
    order.sort_by(|&a, &b| scores[b].total_cmp(&scores[a]));
    if budget < 2 || order.len() < 2 {
        return super::best(scores.iter().copied());
    }
    // Filter before diversifying. A masked action cannot displace a live one.
    menu.finalists(&mut order, width.min(budget));
    let mut sum = vec![0.; scores.len()];
    let mut visits = 0;
    let mut batch = [0.; 16];
    let reserve = (budget / 4).max(6).min(budget - order.len());
    let mut leader = order[0];
    // Successive halving gives top actions more short comparisons than a
    // single flat screen. Keep one different action family when available.
    while budget - reserve >= order.len() {
        let k = order.len();
        let phases = if k <= 3 {
            1
        } else {
            k.next_power_of_two().ilog2() as usize
        };
        let rounds = ((budget - reserve) / phases / k).max(1);
        for _ in 0..rounds {
            let Some(w) = sample() else { return leader };
            for (&i, v) in order.iter().zip(&mut batch) {
                let Some(value) = eval(&w, i, 0) else {
                    return leader;
                };
                *v = value;
            }
            for (&i, &v) in order.iter().zip(&batch) {
                sum[i] += v;
            }
            visits += 1;
            budget -= k;
            let rank = |i: usize| sum[i] / visits as f32 + prior * scores[i].max(-15.);
            for &i in &order {
                if rank(i) > rank(leader) {
                    leader = i;
                }
            }
        }
        let rank = |i: usize| sum[i] / visits as f32 + prior * scores[i].max(-15.);
        order.sort_by(|&a, &b| rank(b).total_cmp(&rank(a)));
        leader = order[0];
        if k <= 3 {
            break;
        }
        menu.finalists(&mut order, k.div_ceil(2).max(3));
    }
    // Allow two distinct lines to prove themselves; every challenger faces
    // the same worlds as the anchor. Discard any partially evaluated world.
    let k = order.len().min(3);
    order.truncate(k);
    let anchor = leader;
    let short = |i: usize| sum[i] / visits as f32 + prior * scores[i].max(-15.);
    let mut evidence: [Lead; 2] = Default::default();
    while budget >= k {
        let Some(w) = sample() else { break };
        for (&i, v) in order.iter().zip(&mut batch) {
            let Some(value) = eval(&w, i, turns) else {
                return leader;
            };
            *v = value;
        }
        budget -= k;
        let mut best = short(anchor);
        leader = anchor;
        for (j, &i) in order.iter().enumerate().skip(1) {
            let lead = &mut evidence[j - 1];
            lead.update(batch[j] - batch[0]);
            let score = short(i) + 0.55 * lead.advantage();
            if score > best {
                best = score;
                leader = i;
            }
        }
        if k == 2 && evidence[0].decisive(leader != anchor) {
            break;
        }
    }
    // Only complete deep comparison groups are eligible for the conditional
    // actor. Treat the frozen search scores as a bounded log-prior. This
    // also preserves both tied alternatives and the exact search winner.
    if let Some(sink) = menu.record.filter(|_| evidence[0].count > 0) {
        let score = |j: usize| {
            short(order[j])
                + if j == 0 {
                    0.
                } else {
                    0.55 * evidence[j - 1].advantage()
                }
        };
        let top = (0..k).map(score).fold(f32::NEG_INFINITY, f32::max);
        for (j, &i) in order.iter().enumerate() {
            sink.push((i, (4. * (score(j) - top)).clamp(-4., 0.)));
        }
    }
    leader
}

/// The conditional PPO policy learned logit changes relative to the
/// frozen anchor. Center within the shortlist to remove arbitrary logit
/// shifts. A search gap over 0.035 in value units cannot be overturned.
fn residual(leader: usize, shortlist: &[(usize, f32)], base: &[f32], trained: &[f32]) -> usize {
    let mut best = (leader, 0.);
    let shift = trained[leader] - base[leader];
    for &(i, offset) in shortlist {
        let change = trained[i] - base[i] - shift;
        let score = offset + 0.4 * change.clamp(-0.35, 0.35);
        if score > best.1 {
            best = (i, score);
        }
    }
    best.0
}

pub(super) fn rerank(
    g: &crate::Game<'_>,
    leader: usize,
    shortlist: &[(usize, f32)],
    anchor: &crate::neural::relations::Relations,
    actor: &crate::neural::relations::Relations,
) -> usize {
    let (state, actions) = crate::neural::mentor::features(g);
    let memory = crate::neural::relations::Memory::visible(g);
    match (
        anchor.predict(&state, &actions, &memory),
        actor.predict(&state, &actions, &memory),
    ) {
        (Ok(base), Ok(trained)) => residual(leader, shortlist, &base, &trained),
        _ => leader,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{library::project_root, neural::Frontier, Catalog, Deck, Game};
    use rand::SeedableRng;
    use rand_chacha::ChaCha8Rng;
    use std::time::Instant;

    #[test]
    fn finalist_policy_can_break_close_ties_but_never_revive_pruned_actions() {
        let base = [3., 1., 2.];
        let shortlist = [(2, 0.), (0, -0.06)];
        assert_eq!(residual(2, &shortlist, &base, &base), 2);
        assert_eq!(residual(2, &shortlist, &base, &[5., 100., 4.]), 2);
        assert_eq!(residual(2, &shortlist, &base, &[5.2, 100., 4.]), 0);
        assert_eq!(
            residual(2, &[(2, 0.), (0, -0.15)], &base, &[50., 100., 4.]),
            2
        );
    }

    #[test]
    fn short_screen_keeps_a_different_play_among_many_payments() {
        let mut actions: Vec<_> = (2..14)
            .map(|k| Action::Ultra {
                hand: 0,
                discard: [1, k],
            })
            .collect();
        actions.push(Action::Retreat {
            slot: 1,
            pay: vec![0],
        });
        let mut scores = vec![0.; 13];
        scores[12] = -0.1;
        let selected = crate::neural::response::weighted(
            &scores,
            96,
            0.01,
            |order, width| Menu::new(&actions, true).finalists(order, width),
            || Some(()),
            |_, i| if i == 12 { 1. } else { 0. },
        );
        assert_eq!(selected, 12);
    }

    #[test]
    fn payment_alternatives_fill_spare_slots_but_dont_hide_targets() {
        let actions = [
            Action::Ultra {
                hand: 0,
                discard: [1, 2],
            },
            Action::Ultra {
                hand: 0,
                discard: [1, 3],
            },
            Action::Retreat {
                slot: 1,
                pay: vec![0],
            },
            Action::Retreat {
                slot: 1,
                pay: vec![1],
            },
            Action::Retreat {
                slot: 2,
                pay: vec![0],
            },
            Action::Attack {
                attack: 0,
                discard: vec![0],
            },
            Action::Attack {
                attack: 0,
                discard: vec![1],
            },
            Action::Attack {
                attack: 1,
                discard: vec![],
            },
        ];
        let mut order: Vec<_> = (0..actions.len()).collect();
        let menu = Menu::new(&actions, true);
        menu.finalists(&mut order, 6);
        assert_eq!(order, [0, 2, 4, 5, 7, 1]);
        order = vec![1, 0, 7, 5];
        menu.finalists(&mut order, 3);
        assert_eq!(order, [1, 7, 5]);
    }

    #[test]
    fn a_revealed_choice_gets_a_fresh_review_but_a_forced_payment_does_not() {
        use crate::game::Phase;
        let c = Catalog::standard("en", Default::default()).unwrap();
        let deck: Deck = serde_json::from_str(include_str!("../../../decks/en-fire.json")).unwrap();
        let g = Game::new(&c, [&deck; 2], 482, 1024).unwrap();
        let mut o = g.observe();
        o.actions = vec![Action::Skip, Action::Resolve { slot: 0, index: 0 }];
        o.phase = Phase::Search;
        assert!(!reconsider(&o));
        o.turn = 4;
        assert!(reconsider(&o));
        o.phase = Phase::Promote;
        assert!(reconsider(&o));
        o.phase = Phase::Resolve;
        assert!(!reconsider(&o));
        o.visible_top.push(0);
        assert!(reconsider(&o));
        o.actions.pop();
        assert!(!reconsider(&o));
    }

    #[test]
    fn extended_lookahead_tracks_both_prize_counts_and_legal_attacks() {
        let c = Catalog::standard("en", Default::default()).unwrap();
        let deck: Deck = serde_json::from_str(include_str!("../../../decks/en-fire.json")).unwrap();
        let mut g = Game::new(&c, [&deck; 2], 482, 1024).unwrap();
        while g.turn() == 0 {
            g.step(0).unwrap();
        }
        let mut o = g.observe();
        o.actions = vec![Action::End, Action::UseStadium];
        assert!(!critical(&o));
        for side in [0, 1] {
            o.boards[side].prize_count = 3;
            assert!(critical(&o));
            o.boards[side].prize_count = 4;
            assert!(!critical(&o));
        }
        o.actions.push(Action::Attack {
            attack: 0,
            discard: vec![],
        });
        assert!(critical(&o));
    }

    #[test]
    fn deep_votes_can_recover_delayed_payoffs_without_unpaired_comparisons() {
        let mut menu: Vec<_> = (0..12).map(|slot| Action::Promote { slot }).collect();
        menu.push(Action::End);
        let mut scores = vec![0.; menu.len()];
        scores[0] = -100.;
        scores[1] = 0.1;
        scores[12] = -1.;
        for cap in 0..=256 {
            let mut worlds = 0;
            let mut batches = vec![];
            let pick = select(
                &scores,
                Menu::new(&menu, false),
                cap,
                7,
                0.01,
                || {
                    worlds += 1;
                    Some(worlds)
                },
                |&world, i, depth| {
                    if world > batches.len() {
                        batches.push((depth, Vec::new()));
                    }
                    let (d, ids) = &mut batches[world - 1];
                    assert_eq!(*d, depth);
                    assert!(i != 0 && !ids.contains(&i));
                    ids.push(i);
                    Some(if i == 12 {
                        if depth == 0 {
                            -0.1
                        } else {
                            1.
                        }
                    } else {
                        0.
                    })
                },
            );
            assert!(batches.iter().map(|(_, v)| v.len()).sum::<usize>() <= cap);
            assert_eq!(worlds, batches.len());
            for pair in batches.windows(2) {
                assert!(pair[1].1.iter().all(|i| pair[0].1.contains(i)));
            }
            if cap >= 16 {
                assert_eq!(batches[0].0, 0);
                assert_eq!(batches.last().unwrap().0, 7);
                assert_eq!(pick, 12);
            }
        }
    }

    #[test]
    fn only_completed_long_comparisons_are_exposed_to_the_learner() {
        let actions = [Action::End, Action::UseStadium, Action::Skip];
        for (budget, complete) in [(3, true), (18, false), (18, true)] {
            let mut sink = vec![];
            let leader = select(
                &[0., -1., -100.],
                Menu::new(&actions, true).record(Some(&mut sink)),
                budget,
                6,
                0.01,
                || Some(()),
                |_, i, depth| match depth {
                    0 => Some(0.),
                    6 if complete || i == 0 => Some(i as f32),
                    _ => None,
                },
            );
            if budget == 18 && complete {
                assert_eq!(leader, 1);
                assert_eq!(sink.len(), 2);
                assert_eq!(sink[1], (leader, 0.));
                assert!(sink[0].0 == 0 && (-4.0..0.).contains(&sink[0].1));
            } else {
                assert!(sink.is_empty());
            }
        }
    }

    #[test]
    fn masked_families_cannot_displace_real_candidates() {
        let menu = [
            Action::Promote { slot: 0 },
            Action::Promote { slot: 1 },
            Action::Promote { slot: 2 },
            Action::Promote { slot: 3 },
            Action::Skip,
            Action::End,
        ];
        let mut seen = vec![];
        select(
            &[0., -1., -2., -3., -100., -100.],
            Menu::new(&menu, false),
            4,
            5,
            0.01,
            || Some(()),
            |_, i, _| {
                seen.push(i);
                Some(0.)
            },
        );
        assert_eq!(seen, vec![0, 1, 2, 3]);
    }

    #[test]
    fn noisy_rollouts_do_not_overturn_a_stable_short_line() {
        let mut lead = Lead::default();
        for diff in [2., -1., 0., 0., 0., -1., 1., 1.] {
            lead.update(diff);
        }
        assert_eq!(lead.advantage(), 0.);
    }

    #[test]
    fn interruption_discards_the_incomplete_world() {
        let mut n = 0;
        let action = select(
            &[0.1, 0.],
            Menu::new(&[Action::Skip, Action::End], false),
            100,
            8,
            0.01,
            || Some(()),
            |_, i, _| {
                n += 1;
                match n {
                    1 | 2 => Some(i as f32 * 0.1),
                    3 => Some(-1.),
                    _ => None,
                }
            },
        );
        assert_eq!((action, n), (1, 4));
    }

    #[test]
    fn early_stop_requires_deep_evidence_agreeing_with_the_leader() {
        let mut lead = Lead::default();
        for _ in 0..7 {
            lead.update(1.);
        }
        assert!(!lead.decisive(true));
        lead.update(1.);
        assert!(lead.decisive(true));
        assert!(!lead.decisive(false));
        for _ in 0..8 {
            lead.update(-1.);
        }
        assert!(!lead.decisive(true) && !lead.decisive(false));
    }

    #[test]
    fn complete_exchanges_count_own_turns_even_during_opposing_promotions() {
        assert_eq!(horizon(0, 1, 0, 5), 12);
        assert_eq!(horizon(0, 1, 1, 5), 11);
        assert_eq!(horizon(4, 1, 1, 8), 21);
        assert_eq!(horizon(4, 1, 0, 8), 20);
    }

    fn planner(c: &Catalog) -> Frontier {
        Frontier::load(
            c,
            "en",
            &project_root().join("models/registered/planning-en.json"),
        )
        .unwrap()
    }

    #[test]
    fn a_real_branch_reaches_five_and_ten_own_turns_and_obeys_deadlines() {
        // Neither side can deal damage. Every branch should reach the
        // forecast boundary without an intervening win or knockout.
        let c = Catalog::standard("en", Default::default()).unwrap();
        let net = planner(&c).with_long_range(10).unwrap();
        let deck: Deck = [("sv6-128".to_owned(), 4), ("sve-2".to_owned(), 56)].into();
        let mut g = Game::new(&c, [&deck; 2], 9133, 1024).unwrap();
        while g.turn() == 0 {
            g.step(0).unwrap();
        }
        let initial = g.observe();
        let plans = super::super::public_plans(&g);
        for depth in [5, 10] {
            let mut branch = g.clone();
            branch.apply(Action::End);
            let value = net.forecast(
                &mut branch,
                &initial,
                &plans,
                (1, depth, crate::neural::frontier::Route::Static),
                None,
            );
            assert!(value.unwrap().is_finite());
            assert_eq!(branch.turn(), 1 + 2 * depth as u32);
            assert_eq!(branch.actor(), initial.actor);
            branch.audit([&deck; 2]).unwrap();
        }
        let mut branch = g.clone();
        branch.apply(Action::End);
        assert_eq!(
            net.forecast(
                &mut branch,
                &initial,
                &plans,
                (1, 10, crate::neural::frontier::Route::Static),
                Some(Instant::now())
            ),
            None
        );
        assert_eq!(branch.turn(), 2);
        assert_eq!(g.turn(), 1);

        // Both players pass until deck-out is in range. This time the result
        // must come from the game rather than a leaf-network prediction.
        while g.turn() < 86 {
            assert!(g.legal().contains(&Action::End));
            g.apply(Action::End);
        }
        let initial = g.observe();
        let mut branch = g.clone();
        branch.apply(Action::End);
        let reward = net.forecast(
            &mut branch,
            &initial,
            &plans,
            (2, 10, crate::neural::frontier::Route::Static),
            None,
        );
        let outcome = branch.outcome().unwrap();
        assert_eq!(outcome.reason, crate::game::Reason::DeckOut);
        assert_eq!(reward, Some(f32::from(outcome.reward()[initial.actor])));
        branch.audit([&deck; 2]).unwrap();
    }

    #[test]
    fn long_plans_respect_the_acting_view_and_reject_conflicting_controllers() {
        let c = Catalog::standard("en", Default::default()).unwrap();
        let deck: Deck = serde_json::from_str(include_str!("../../../decks/en-fire.json")).unwrap();
        let mut g = Game::new(&c, [&deck; 2], 482, 1024).unwrap();
        while g.turn() == 0 {
            g.step(0).unwrap();
        }
        let mut rng = ChaCha8Rng::seed_from_u64(9919);
        let alternate = g.sample_world(&mut rng).unwrap();
        for variant in [7, 18, 19] {
            let mut second = rng.clone();
            let net = planner(&c)
                .with_search_variant(variant)
                .unwrap()
                .with_long_range(5)
                .unwrap();
            let pick = net.choose(&g, &mut rng, 48);
            assert!(pick < g.legal().len());
            assert_eq!(pick, net.choose(&alternate, &mut second, 48));
            assert_eq!(rng, second);
            for budget in [0, 18] {
                let (leader, candidates) = net.league_move(&g, &mut rng, budget, true);
                let other = net.league_move(&alternate, &mut second, budget, true);
                assert_eq!(other.0, leader);
                assert_eq!(other.1, candidates);
                assert_eq!(rng, second);
                assert_eq!(candidates.is_empty(), budget == 0);
                if budget > 0 {
                    assert!(candidates.contains(&(leader, 0.)));
                }
            }
            assert!(net.with_search_variant(11).is_err());
        }
        assert!(planner(&c)
            .with_search_variant(12)
            .unwrap()
            .with_long_range(5)
            .is_err());
        for turns in [4, 11] {
            assert!(planner(&c).with_long_range(turns).is_err());
        }
    }

    #[test]
    fn relation_ablation_preserves_search_and_pimc_exclusion_works_in_both_orders() {
        let c = Catalog::standard("zh-CN", Default::default()).unwrap();
        let deck: Deck =
            serde_json::from_str(include_str!("../../../decks/zh-CN-fire.json")).unwrap();
        let mut g = Game::new(&c, [&deck; 2], 482, 1024).unwrap();
        while g.turn() == 0 {
            g.step(0).unwrap();
        }
        let models = project_root().join("models");
        let weights = models.join("experimental/relations-zh-CN/policy.json");
        let bot =
            || Frontier::load(&c, "zh-CN", &models.join("registered/planning-zh-CN.json")).unwrap();
        let mut rng = ChaCha8Rng::seed_from_u64(8123);
        let mut other = rng.clone();
        let net = bot().with_long_range(5).unwrap();
        let expected = net.choose(&g, &mut rng, 24);
        let net = net.with_relations(&weights, 0.).unwrap();
        assert_eq!(net.choose(&g, &mut other, 24), expected);
        assert_eq!(rng, other);
        assert!(bot()
            .with_search_variant(11)
            .unwrap()
            .with_relations(&weights, 1.)
            .is_err());
        assert!(bot()
            .with_relations(&weights, 1.)
            .unwrap()
            .with_search_variant(11)
            .is_err());
    }
}
