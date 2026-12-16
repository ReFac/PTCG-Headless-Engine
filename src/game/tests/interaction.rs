//! Synthetic board snapshots isolate effect combinations. These are not
//! tournament lists or evidence that all pairs can arise from legal openings.
use super::*;

fn standard(c: &Catalog, s: &str) -> Id {
    c.cards
        .iter()
        .position(|card| card.name == s || card.id == s)
        .unwrap()
}

fn pair_fixture(c: &Catalog) -> (Game<'_>, Id, Id) {
    let plain = standard(
        c,
        if c.cards[0].id.starts_with("cn-") {
            "cn-984053263ac7bde3"
        } else {
            "sv5-44"
        },
    );
    let energy = c
        .cards
        .iter()
        .position(|x| matches!(x.kind, Kind::Energy(Element::Water)))
        .unwrap();
    let deck = Deck::from([
        (c.cards[plain].id.clone(), 2),
        (c.cards[energy].id.clone(), 58),
    ]);
    let mut game = turn_three(c, &deck, 57);
    game.resume = Resume::NextTurn;
    for p in &mut game.seats {
        p.deck = vec![energy; 52];
        p.prizes = vec![energy; 6];
        p.field = vec![Unit::new(plain, 0), Unit::new(plain, 0)];
    }
    (game, plain, energy)
}

// Mirror identical physical roles across the two numeric seats. The seed,
// turn owner and all in-game choices travel with those roles.
fn mirror<'a>(g: &Game<'a>) -> Game<'a> {
    let mut h = g.clone();
    h.seats.swap(0, 1);
    h.stadium = g.stadium.map(|(owner, id)| (1 - owner, id));
    h.first = 1 - g.first;
    h.actor = 1 - g.actor;
    h.trim_first = 1 - g.trim_first;
    h
}
fn assert_same_board(g: &Game<'_>, h: &Game<'_>, pair: [&str; 2]) {
    assert_eq!(g.phase, h.phase, "{pair:?}");
    assert_eq!(g.venue(), h.venue(), "{pair:?}");
    assert_eq!(g.actor, 1 - h.actor, "{pair:?}");
    assert_eq!(g.turn, h.turn, "{pair:?}");
    assert_eq!(g.audit_coins(), h.audit_coins(), "{pair:?}");
    for a in 0..2 {
        let (p, q) = (&g.seats[a], &h.seats[1 - a]);
        assert_eq!(p.prizes, q.prizes, "{pair:?}");
        assert_eq!(p.hand, q.hand, "{pair:?}");
        assert_eq!(p.deck, q.deck, "{pair:?}");
        assert_eq!(p.legacy_used, q.legacy_used, "{pair:?}");
        assert_eq!(p.discard, q.discard, "{pair:?}");
        assert_eq!(p.promote, q.promote, "{pair:?}");
        assert_eq!(p.field.len(), q.field.len(), "{pair:?}");
        for (i, (u, v)) in p.field.iter().zip(&q.field).enumerate() {
            assert_eq!(
                (u.top(), u.damage, u.status),
                (v.top(), v.damage, v.status),
                "{pair:?}"
            );
            assert_eq!(u.energy, v.energy, "{pair:?}");
            assert!(u.tools().eq(v.tools()), "{pair:?}");
            assert_eq!(g.hp(a, i), h.hp(1 - a, i), "{pair:?}");
            assert_eq!(g.power(a, i), h.power(1 - a, i), "{pair:?}");
        }
    }
}

#[test]
fn checkup_coins_follow_the_players_when_the_same_roles_change_seats() {
    for seed in 0..8 {
        let mut g = fixture();
        g.rng = ChaCha8Rng::seed_from_u64(seed);
        for p in &mut g.seats {
            p.field[0].status.burned = true;
            p.field[0].status.special = Some(Condition::Asleep);
        }
        let mut h = mirror(&g);
        g.finish_turn();
        h.finish_turn();
        assert_same_board(&g, &h, ["burn", "sleep"]);
    }
}

#[test]
#[ignore = "all ordered pairs of in-play Ability sources in both Standard pools"]
fn all_ability_pairs_at_checkup_and_simultaneous_ko() {
    for region in ["zh-CN", "en"] {
        let c = Catalog::standard(region, Default::default()).unwrap();
        let (base, plain, energy) = pair_fixture(&c);
        let sources: Vec<_> = c
            .cards
            .iter()
            .enumerate()
            .filter(|(_, card)| {
                (matches!(card.kind, Kind::Pokemon(_)) || card.relic().is_some())
                    && card.stats().power.is_some()
            })
            .map(|(i, card)| {
                let deck = Deck::from([
                    (card.id.clone(), 1),
                    (c.cards[plain].id.clone(), 1),
                    (c.cards[energy].id.clone(), 58),
                ]);
                (i, c.inventory(&deck).unwrap())
            })
            .collect();
        assert!(sources.len() > 300);
        let mut windows = 0;
        for (a, left) in &sources {
            for (b, right) in &sources {
                let pair = [*a, *b].map(|i| c.cards[i].id.as_str());
                let mut g = base.clone();
                for (p, id) in g.seats.iter_mut().zip([*a, *b]) {
                    p.field[0] = Unit::new(id, 0);
                    p.field[0].status.poisoned = true;
                    p.field[0].status.burned = true;
                    p.field[0].status.special = Some(Condition::Asleep);
                }
                g.remember_suppression();
                g.cleanse();
                let mut ko = g.clone();
                let mut h = mirror(&g);
                g.start_checkup();
                h.start_checkup();
                assert_same_board(&g, &h, pair);
                g.audit_inventory([left, right])
                    .unwrap_or_else(|err| panic!("{pair:?}: {err}"));
                // Both Active stacks are knocked out in the same window. Both
                // seats must retain their Bench and promote exactly once.
                ko.resume = Resume::Main;
                for p in &mut ko.seats {
                    p.field[0].damage = 999;
                }
                let mut other = mirror(&ko);
                ko.settle_main();
                other.settle_main();
                assert_same_board(&ko, &other, pair);
                for expected in [1, 0] {
                    assert_eq!((ko.phase, ko.actor), (Phase::Promote, expected), "{pair:?}");
                    ko.step(0).unwrap();
                    other.step(0).unwrap();
                }
                assert_eq!(ko.phase, Phase::Main, "{pair:?}");
                assert_same_board(&ko, &other, pair);
                ko.audit_inventory([left, right])
                    .unwrap_or_else(|err| panic!("{pair:?}: {err}"));
                windows += 2;
            }
        }
        eprintln!(
            "{region} {} Ability sources, {} ordered pairs, {windows} paired checks",
            sources.len(),
            sources.len() * sources.len()
        );
    }
}

#[test]
#[ignore = "all Stadium, Tool and Special Energy triples on a fixed defender"]
fn stadium_tool_energy_interactions() {
    use crate::cards::StadiumHalf;
    for region in ["zh-CN", "en"] {
        let c = Catalog::standard(region, Default::default()).unwrap();
        let (base, _, _) = pair_fixture(&c);
        let mut total = 0;
        for (stadium, card) in c.cards.iter().enumerate() {
            let Kind::Stadium(venue) = card.kind else {
                continue;
            };
            let partner = match card.stadium_half {
                Some(StadiumHalf::Right) => continue,
                Some(StadiumHalf::Left) => {
                    Some(c.cards.iter().position(|r| card.pairs_with(r)).unwrap())
                }
                None => None,
            };
            for (tool, t) in c.cards.iter().enumerate() {
                let Kind::Tool(effect) = t.kind else { continue };
                for (energy, e) in c.cards.iter().enumerate() {
                    if !matches!(e.kind, Kind::Special(_)) {
                        continue;
                    }
                    let mut g = base.clone();
                    g.resume = Resume::Main;
                    g.stadium = Some((0, stadium));
                    g.stadium_partner = partner;
                    g.seats[0]
                        .deck
                        .truncate(51 - usize::from(partner.is_some()));
                    g.seats[1].deck.truncate(50);
                    let defender = &mut g.seats[1].field[0];
                    defender.attach_tool(tool);
                    defender.energy.push(energy);
                    g.enforce_energy();
                    g.cleanse();
                    let label = [t.id.as_str(), e.id.as_str()];
                    assert_eq!(g.venue(), Some(venue), "{label:?}");
                    assert_eq!(
                        g.has_tool(1, 0, effect),
                        venue != Stadium::Tower,
                        "{label:?}"
                    );
                    assert_eq!(g.seats[1].field[0].tool, Some(tool));
                    let mut h = mirror(&g);
                    let mut bare = g.clone();
                    bare.seats[1].field[0].remove_tool(0);
                    for game in [&mut g, &mut h, &mut bare] {
                        game.strike_damage(0, 600, false);
                    }
                    if venue == Stadium::Tower {
                        assert_eq!(g.hp(1, 0), bare.hp(1, 0), "{label:?}");
                        assert_eq!(
                            g.seats[1].field[0].damage, bare.seats[1].field[0].damage,
                            "{label:?}"
                        );
                    }
                    g.finish_turn();
                    h.finish_turn();
                    while matches!(g.phase, Phase::Resolve | Phase::Promote) {
                        assert_same_board(&g, &h, label);
                        assert_eq!(g.legal(), h.legal(), "{label:?}");
                        assert!(g.steps < 32, "{} {label:?}", card.id);
                        g.step(0).unwrap();
                        h.step(0).unwrap();
                    }
                    assert_same_board(&g, &h, label);
                    assert_eq!(g.phase, Phase::Main, "{} {label:?}", card.id);
                    assert_eq!(g.turn, 4, "{label:?}");
                    total += 1;
                }
            }
        }
        eprintln!("{region} {total} Stadium/Tool/Special Energy triples");
    }
}
