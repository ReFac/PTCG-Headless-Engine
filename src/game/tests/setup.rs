use super::*;
use serde_json::Value;

fn sparse(c: &Catalog) -> Deck {
    let basic = c.cards.iter().find(|x| x.basic()).unwrap();
    let energy = c
        .cards
        .iter()
        .find(|x| matches!(x.kind, Kind::Energy(_)))
        .unwrap();
    Deck::from([(basic.id.clone(), 1), (energy.id.clone(), 59)])
}

fn deal<'a>(c: &'a Catalog, deck: &Deck, seed: u64, judge: Option<MulliganJudge>) -> Game<'a> {
    let mut g = Game::new(c, [deck, deck], seed, 256).unwrap();
    if let Some(judge) = judge {
        g = g.with_mulligan_judge(judge);
    }
    choose(&mut g, |a| matches!(a, Action::First { go_first: true }));
    g
}

fn commit(g: &mut Game<'_>) {
    choose(g, |a| matches!(a, Action::Place { .. }));
    choose(g, |a| *a == Action::Ready);
}

#[test]
fn every_local_printing_has_the_expected_opening_role() {
    for region in ["zh-CN", "en"] {
        let c = Catalog::standard(region, Default::default()).unwrap();
        let rows = crate::library::read_snapshot(format!("data/{region}.jsonl")).unwrap();
        let raw = Catalog::parse(&rows).unwrap();
        let mut g = deal(&c, &sparse(&c), 9, None);
        g.actor = 0;
        let basic = c.cards.iter().position(Card::basic).unwrap();
        let energy = c
            .cards
            .iter()
            .position(|x| matches!(x.kind, Kind::Energy(_)))
            .unwrap();
        let mut totals = [0usize; 4];
        let mut checked = std::collections::HashSet::new();
        let indices: std::collections::HashMap<_, _> = c
            .cards
            .iter()
            .enumerate()
            .map(|(i, c)| (c.id.as_str(), i))
            .collect();
        // Cross-check all source versions against the de-duplicated Standard
        // catalog, not just the entries encountered in our example decks.
        for line in rows.lines() {
            let v: Value = serde_json::from_str(line).unwrap();
            let key = v["id"].as_str().unwrap();
            let active = c.lookup(key);
            let card = active.unwrap_or_else(|| {
                assert_eq!(c.exclusion(key), Some("outside_environment"), "{key}");
                raw.lookup(key).unwrap()
            });
            let basic_tag = v["category"] == "pokemon"
                && v["subtypes"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|t| t == "基础" || t == "Basic");
            let expected = match key {
                "cn-3477b80d7f05ad17" => OpeningRole::OptionalActiveOrBench,
                "me1-28" => OpeningRole::OptionalActive,
                _ if basic_tag => OpeningRole::Basic,
                _ => OpeningRole::Ineligible,
            };
            assert_eq!(card.basic(), basic_tag, "{key}");
            assert_eq!(card.opening_role(), expected, "{key}");
            if active.is_none() || !checked.insert(&card.id) {
                continue;
            }
            totals[expected as usize] += 1;
            let id = indices[card.id.as_str()];
            g.seats[0].field.clear();
            g.seats[0].hand = vec![energy; 7];
            g.seats[0].hand[0] = id;
            let choices = g.legal();
            assert_eq!(choices.contains(&Action::Skip), !basic_tag, "{key}");
            assert_eq!(
                choices.contains(&Action::Place { hand: 0 }),
                expected != OpeningRole::Ineligible,
                "{key}"
            );
            g.seats[0].field.push(Unit::new(basic, 0));
            assert_eq!(
                g.legal().contains(&Action::Place { hand: 0 }),
                matches!(
                    expected,
                    OpeningRole::Basic | OpeningRole::OptionalActiveOrBench
                ),
                "{key}"
            );
        }
        assert_eq!(totals.iter().sum::<usize>(), c.cards.len());
        eprintln!("{region} active cards [Basic, Active only, optional Active or Bench, unavailable] {totals:?}");
    }
}

#[test]
fn missing_or_contradictory_stage_is_not_a_basic() {
    let c = catalog();
    let row = c.source("sv5-44").unwrap();
    for (field, value) in [
        ("stage", Value::Null),
        ("stage", "Stage 1".into()),
        ("evolves_from", "anything".into()),
        ("subtypes", serde_json::json!(["Basic", "Stage 2"])),
    ] {
        let mut wrong = row.clone();
        wrong[field] = value;
        let catalog = Catalog::parse(&wrong.to_string()).unwrap();
        assert!(catalog.cards.is_empty(), "{field}");
    }
}

#[test]
fn optional_starters_require_a_real_basic_in_deck_and_allow_either_choice() {
    for (c, optional) in [
        (zh_fixture().catalog, "cn-3477b80d7f05ad17"),
        (catalog(), "me1-28"),
    ] {
        let mut d = sparse(c);
        let energy = d.iter().find(|(_, n)| **n == 59).unwrap().0.clone();
        let basic = d.iter().find(|(_, n)| **n == 1).unwrap().0.clone();
        d.remove(&basic);
        d.insert(energy.clone(), 56);
        d.insert(optional.into(), 4);
        assert_eq!(c.expand(&d).unwrap_err(), "missing Basic Pokémon");
        d.insert(basic, 1);
        d.insert(energy, 55);
        // Both hands get only optional starters. Declining one must give
        // the opponent a chance to commit before disclosing that hand.
        let mut g = (0..500)
            .map(|s| deal(c, &d, s, None))
            .find(|g| {
                g.seats.iter().all(|p| {
                    p.mulligans == 0
                        && !p.hand.iter().any(|&id| c.cards[id].basic())
                        && p.hand
                            .iter()
                            .filter(|&&id| c.cards[id].id == optional)
                            .count()
                            >= 2
                })
            })
            .unwrap();
        let a = g.actor();
        let mut accepted = g.clone();
        choose(&mut accepted, |a| matches!(a, Action::Place { .. }));
        assert_eq!(
            accepted
                .legal()
                .iter()
                .any(|a| matches!(a, Action::Place { .. })),
            optional.starts_with("cn-")
        );
        assert!(!accepted.legal().contains(&Action::Skip));
        let hand = g.seats[a].hand.clone();
        choose(&mut g, |a| *a == Action::Skip);
        g.audit([&d, &d]).unwrap();
        assert_eq!(g.actor(), 1 - a);
        let obs = g.observe();
        assert!(obs.boards[a].mulligan_announced);
        assert!(obs.boards[a].reveals.is_empty());
        assert_eq!(obs.boards[a].mulligans, 0);
        assert_eq!(obs.boards[a].hand_count, 7);
        assert!(obs.boards[a].field.is_empty());
        assert_eq!(g.seats[a].reveals[0], hand);
        choose(&mut g, |a| *a == Action::Skip);
        g.audit([&d, &d]).unwrap();
        for p in &g.observe().boards {
            assert!(p.mulligans >= 1);
            assert_eq!(p.prize_count, 6);
            assert_eq!(p.hand_count, 7);
        }
    }
}

#[test]
fn mutual_mulligans_cancel_and_bonus_is_committed_once() {
    let c = catalog();
    let d = sparse(c);
    let mut g = (0..500)
        .map(|s| deal(c, &d, s, None))
        .find(|g| g.seats.iter().all(|p| p.mulligans > 0) && (2..8).contains(&g.bonus(g.actor)))
        .unwrap();
    let a = g.actor;
    let diff = g.bonus(a);
    let common = g.seats[a].mulligans;
    assert!(g.observe().boards[1 - a].mulligan_announced);
    // Only the declaration is public. Doubling the excess should not change
    // a single observation field before this player commits to their setup.
    let mut extra = g.clone();
    let hidden = &mut extra.seats[1 - a];
    hidden.mulligans += diff;
    hidden.reveals.extend_from_within(common..);
    assert_eq!(
        serde_json::to_value(g.observe()).unwrap(),
        serde_json::to_value(extra.observe()).unwrap()
    );
    for p in &g.observe().boards {
        assert_eq!(p.reveals.len(), common);
        assert!(p
            .reveals
            .iter()
            .all(|h| h.len() == 7 && h.iter().all(|&i| !c.cards[i].basic())));
    }
    commit(&mut g);
    assert!(g.observe().boards[a].field.is_empty());
    assert_eq!(g.observe().boards[a].hand_count, 7);
    commit(&mut g);
    assert_eq!(g.actor, a);
    assert!(!g.observe().boards[1 - a].mulligan_announced);
    assert_eq!(g.observe().boards[1 - a].reveals.len(), common + diff);
    assert_eq!(
        g.legal(),
        (0..=diff)
            .map(|draw| Action::Bonus { draw })
            .collect::<Vec<_>>()
    );
    let active = g.seats[a].field[0].top();
    for draw in [0, 1, diff] {
        let mut play = g.clone();
        choose(&mut play, |a| *a == Action::Bonus { draw });
        assert_eq!(play.seats[a].hand.len(), 6 + draw);
        assert_eq!(play.seats[a].field[0].top(), active);
        assert_eq!(play.legal(), vec![Action::Ready]);
        choose(&mut play, |a| *a == Action::Ready);
        assert_eq!(play.turn(), 1);
        assert_eq!(play.observe().drawn_this_turn.len(), 1);
        play.audit([&d, &d]).unwrap();
    }
}

#[test]
fn judge_paths_reveal_only_the_search_and_preserve_all_sixty_cards() {
    let c = catalog();
    let d = sparse(c);
    for (judge, n) in [
        (MulliganJudge::International, 8),
        (MulliganJudge::Mainland, 9),
    ] {
        let mut g = (0..500)
            .map(|s| deal(c, &d, s, Some(judge)))
            .find(|g| g.seats.iter().all(|p| p.judge_reveal.len() > 7))
            .unwrap();
        for p in &g.seats {
            assert_eq!(p.mulligans, n);
            assert_eq!(p.hand.len(), 7);
            assert_eq!(p.prizes.len(), 6);
            assert!(c.cards[*p.judge_reveal.last().unwrap()].basic());
            assert!(p
                .judge_reveal
                .iter()
                .rev()
                .skip(1)
                .all(|&id| !c.cards[id].basic()));
            assert!(p.hand.contains(p.judge_reveal.last().unwrap()));
        }
        assert!(g.observe().boards[1 - g.actor].judge_reveal.is_empty());
        commit(&mut g);
        commit(&mut g);
        if judge == MulliganJudge::Mainland {
            let mut seen = [false; 2];
            for _ in 0..2 {
                let a = g.actor();
                assert!(!seen[a]);
                seen[a] = true;
                assert_eq!(g.phase, Phase::Bonus);
                let max = g.seats[1 - a].judge_reveal.len().div_ceil(7);
                assert_eq!(g.legal().last(), Some(&Action::Bonus { draw: max }));
                choose(&mut g, |a| *a == Action::Bonus { draw: 0 });
                choose(&mut g, |a| *a == Action::Ready);
            }
        }
        assert_eq!(g.turn(), 1);
        g.audit([&d, &d]).unwrap();
    }
}

#[test]
fn bonus_allows_a_new_basic_on_the_bench_but_never_a_new_active() {
    let c = catalog();
    let own = Deck::from([
        ("sv5-44".into(), 4),
        ("me1-28".into(), 4),
        ("sve-1".into(), 52),
    ]);
    let other = sparse(c);
    let mut g = (0..1000)
        .find_map(|seed| {
            let mut g = Game::new(c, [&own, &other], seed, 256).unwrap();
            choose(&mut g, |a| matches!(a, Action::First { go_first: true }));
            let n = g.bonus(0);
            let p = &g.seats[0];
            let takes = p.deck.iter().rev().take(n);
            if p.mulligans > 0
                || !(2..12).contains(&n)
                || !p.hand.iter().any(|&i| c.cards[i].basic())
                || !takes.clone().any(|&i| c.cards[i].basic())
                || !takes.clone().any(|&i| c.cards[i].id == "me1-28")
            {
                return None;
            }
            Some(g)
        })
        .unwrap();
    let initial = g.seats[0].hand.clone();
    choose(
        &mut g,
        |a| matches!(a,Action::Place{hand} if c.cards[initial[*hand]].basic()),
    );
    choose(&mut g, |a| *a == Action::Ready);
    let mut alternate = g.clone();
    alternate.seats[0].field[0] = Unit::new(id("me1-28"), 0);
    assert_eq!(
        serde_json::to_value(g.observe()).unwrap(),
        serde_json::to_value(alternate.observe()).unwrap()
    );
    commit(&mut g);
    let draw = g.bonus(0);
    choose(&mut g, |a| *a == Action::Bonus { draw });
    let hand = &g.seats[0].hand;
    assert!(hand[6..].iter().any(|&i| c.cards[i].basic()));
    assert!(hand[6..].iter().any(|&i| c.cards[i].id == "me1-28"));
    assert!(g.legal().iter().all(|a| matches!(a, Action::Ready)
        || matches!(a,Action::Place{hand:i} if c.cards[hand[*i]].basic())));
    choose(&mut g, |a| matches!(a, Action::Place { .. }));
    assert_eq!(g.seats[0].field.len(), 2);
    assert_eq!(g.seats[0].field[0].top(), id("sv5-44"));
    g.audit([&own, &other]).unwrap();
}

#[test]
fn a_long_natural_streak_yields_to_the_step_budget_without_forcing_a_basic() {
    let c = catalog();
    // A reproducible streak of 64 failed hands in a legitimate 1-Basic deck.
    let d = Deck::from([("sv5-44".into(), 1), ("sve-1".into(), 59)]);
    let mut g = deal(c, &d, 1175, None);
    if g.legal() != [Action::Skip] {
        commit(&mut g);
    }
    assert_eq!(g.legal(), [Action::Skip]);
    let who = g.actor;
    let failed = g.seats[who].mulligans;
    assert!(failed > 9);
    choose(&mut g, |a| *a == Action::Skip);
    assert!(g.seats[who].mulligans > failed);
    assert!(g.seats[who].judge_reveal.is_empty());
    g.audit([&d, &d]).unwrap();
}

#[test]
fn judge_compensation_uses_only_unmatched_failures_and_extra_mainland_reveals() {
    let c = catalog();
    let d = sparse(c);
    for judge in [MulliganJudge::International, MulliganJudge::Mainland] {
        let mut g = (0..200)
            .map(|seed| deal(c, &d, seed, Some(judge)))
            .find(|g| {
                let me = &g.seats[g.actor];
                let other = &g.seats[1 - g.actor];
                me.mulligans > 0 && me.judge_reveal.is_empty() && other.judge_reveal.len() > 7
            })
            .unwrap();
        let first = g.actor;
        let me = &g.seats[first];
        let other = &g.seats[1 - first];
        let max = other.mulligans - me.mulligans
            + match judge {
                MulliganJudge::Mainland => other.judge_reveal.len().div_ceil(7),
                MulliganJudge::International => 0,
            };
        assert!(g.observe().boards[1 - first].judge_reveal.is_empty());
        commit(&mut g);
        commit(&mut g);
        assert_eq!(g.actor, first);
        assert!(!g.observe().boards[1 - first].judge_reveal.is_empty());
        assert_eq!(g.legal().last(), Some(&Action::Bonus { draw: max }));
        choose(&mut g, |a| *a == Action::Bonus { draw: max });
        choose(&mut g, |a| *a == Action::Ready);
        assert_eq!(g.turn(), 1);
        g.audit([&d, &d]).unwrap();
    }
}
