use super::*;
use crate::policy::Policy;

#[test]
fn first_turn_and_energy_constraints() {
    let mut g = fixture();
    g.turn = 1;
    g.seats[0].hand = vec![id("sve-3"), id("sve-3"), id("rsv10pt5-81"), id("sv6-145")];
    choose(&mut g, |a| matches!(a, Action::Attach { .. }));
    assert!(!g.legal().iter().any(|a| matches!(
        a,
        Action::Attach { .. } | Action::Attack { .. } | Action::Play { hand: 1, .. }
    )));
    choose(&mut g, |a| matches!(a, Action::Play { hand: 2, .. }));
    assert!(g.supported);
    assert_eq!(g.seats[0].hand.len(), 5);
    assert!(!g.legal().iter().any(|a|matches!(a,Action::Play{hand,..} if matches!(catalog().cards[g.seats[0].hand[*hand]].kind,Kind::Trainer(t) if t.supporter()))));
}
#[test]
fn evolution_preserves_damage_and_energy_clears_status() {
    let mut g = fixture();
    let mut u = en("sv5-3");
    u.damage = 20;
    u.energy.push(id("sve-1"));
    u.status.poisoned = true;
    u.status.no_attack_until = 5;
    g.seats[0].field[0] = u;
    g.seats[0].hand.push(id("sv5-4"));
    g.first = 1;
    g.turn = 2;
    assert!(!g.legal().iter().any(|a| matches!(a, Action::Evolve { .. })));
    g.first = 0;
    g.turn = 3;
    g.seats[0].field[0].entered = 3;
    assert!(!g.legal().iter().any(|a| matches!(a, Action::Evolve { .. })));
    g.seats[0].field[0].entered = 0;
    choose(&mut g, |a| matches!(a, Action::Evolve { .. }));
    let u = &g.seats[0].field[0];
    assert_eq!(u.stack.len(), 2);
    assert_eq!(u.damage, 20);
    assert_eq!(u.energy.len(), 1);
    assert_eq!(u.status, Status::default());
}
#[test]
fn colored_cost_and_distinct_payments() {
    let mut u = en("sv5-44");
    u.energy = vec![id("sve-2"), id("sve-3"), id("sve-2")];
    let cost = &catalog().cards[u.top()].stats().attacks[1].cost;
    assert_eq!(u.missing(&catalog().cards, cost), 1);
    assert_eq!(u.payments(2).len(), 2);
    u.energy.push(id("sve-3"));
    assert_eq!(u.missing(&catalog().cards, cost), 0);
}
#[test]
fn weakness_double_prize_and_promotion() {
    let mut g = fixture();
    g.seats[0].field[0].energy = vec![id("sve-3"); 3];
    g.seats[1].field.push(en("sv5-3"));
    choose(&mut g, |a| matches!(a, Action::Attack { attack: 1, .. }));
    assert_eq!(g.seats[0].prizes.len(), 4);
    assert_eq!(g.seats[0].hand.len(), 2);
    assert_eq!(g.phase, Phase::Promote);
    assert_eq!(g.actor, 1);
    choose(&mut g, |a| matches!(a, Action::Promote { .. }));
    assert_eq!((g.turn, g.actor, g.seats[1].hand.len()), (4, 1, 1));
}
#[test]
fn simultaneous_ko_compares_win_conditions() {
    let mut g = fixture();
    for p in &mut g.seats {
        p.field[0].damage = 300
    }
    let mut h = g.clone();
    g.resolve_knockouts();
    assert_eq!(g.outcome().unwrap().reason, Reason::Simultaneous);
    h.seats[0].prizes.truncate(2);
    h.resolve_knockouts();
    assert_eq!(h.outcome().unwrap().reward(), [1, -1]);
}
#[test]
fn checkup_promotes_next_player_first() {
    let mut g = fixture();
    for p in &mut g.seats {
        let u = &mut p.field[0];
        u.damage = catalog().cards[u.top()].stats().hp - 10;
        u.status.poisoned = true;
        p.field.push(en("sv5-3"));
    }
    end(&mut g);
    assert_eq!((g.phase, g.actor), (Phase::Promote, 1));
    g.step(0).unwrap();
    assert_eq!((g.phase, g.actor), (Phase::Promote, 0));
    g.step(0).unwrap();
    assert_eq!((g.phase, g.turn, g.actor), (Phase::Main, 4, 1));
}
#[test]
fn paralysis_expires_only_after_owners_turn() {
    let mut g = fixture();
    let u = &mut g.seats[1].field[0];
    u.status.apply(Condition::Asleep);
    u.status.apply(Condition::Paralyzed);
    u.energy.push(id("sve-2"));
    u.status.poisoned = true;
    end(&mut g);
    assert_eq!(g.seats[1].field[0].damage, 10);
    assert!(!g.legal().iter().any(|a| matches!(a, Action::Attack { .. })));
    end(&mut g);
    let u = &g.seats[1].field[0];
    assert_eq!(u.status.special, None);
    assert_eq!(u.damage, 20);
}
#[test]
fn empty_deck_loses_only_on_mandatory_draw() {
    let mut g = fixture();
    g.seats[1].deck.truncate(1);
    for _ in 0..2 {
        end(&mut g);
        assert!(g.outcome.is_none())
    }
    end(&mut g);
    assert_eq!(
        g.outcome,
        Some(Outcome {
            winner: Some(0),
            reason: Reason::DeckOut
        })
    );
}
#[test]
fn hidden_cards_and_illegal_step_do_not_change_view() {
    let mut g = fixture();
    g.seats[1].hand.push(id("sv5-4"));
    let before = serde_json::to_string(&g.observe()).unwrap();
    g.seats[1].hand[0] = id("sv5-44");
    g.seats[0].deck.reverse();
    g.seats[1].prizes.reverse();
    assert!(g.step(9999).is_err());
    assert_eq!(before, serde_json::to_string(&g.observe()).unwrap());
}
#[test]
fn seeded_random_episodes_preserve_zones() {
    for region in ["en", "zh-CN"] {
        let c = Catalog::load(format!("data/{region}.jsonl")).unwrap();
        let decks = ["fire", "water"].map(|n| {
            serde_json::from_str::<Deck>(
                &std::fs::read_to_string(format!("decks/{region}-{n}.json")).unwrap(),
            )
            .unwrap()
        });
        for seed in 0..40 {
            let mut g = Game::new(&c, [&decks[0], &decks[1]], seed, 1024).unwrap();
            let mut rng = ChaCha8Rng::seed_from_u64(seed);
            while g.outcome().is_none() {
                let obs = g.observe();
                assert!(!obs.actions.is_empty());
                let i = Policy::Random.choose(&c, &obs, &mut rng);
                g.step(i).unwrap();
                for (p, d) in g.seats.iter().zip(&decks) {
                    let mut all = Deck::new();
                    for &idx in p
                        .hand
                        .iter()
                        .chain(&p.deck)
                        .chain(&p.discard)
                        .chain(&p.prizes)
                        .chain(p.field.iter().flat_map(|u| u.stack.iter().chain(&u.energy)))
                    {
                        *all.entry(c.cards[idx].id.clone()).or_default() += 1;
                    }
                    assert_eq!(&all, d);
                    assert!(p.field.len() <= 6);
                }
            }
            assert!(g.legal().is_empty());
            assert_eq!(g.observe().reward.iter().sum::<i8>(), 0);
        }
    }
}
#[test]
fn search_only_after_commitment_no_order_leak() {
    let mut g = fixture();
    g.seats[0].hand = vec![id("me3-72")];
    let mut h = g.clone();
    h.seats[0].deck.fill(id("sv9-25"));
    assert_eq!(h.legal(), g.legal());
    assert!(g.observe().searchable.is_empty());
    choose(&mut g, |a| matches!(a, Action::Play { .. }));
    let before = serde_json::to_string(&g.observe()).unwrap();
    g.seats[0].deck.reverse();
    assert_eq!(before, serde_json::to_string(&g.observe()).unwrap());
    choose(&mut g, |a| matches!(a, Action::Pick { .. }));
    assert_eq!(g.phase, Phase::Main);
    assert!(g.observe().searchable.is_empty());
    assert_eq!(g.seats[0].public_picks, g.seats[0].hand);
    choose(&mut h, |a| matches!(a, Action::Play { .. }));
    assert_eq!(h.legal(), vec![Action::StopSearch]);
}
#[test]
fn ultra_ball_discard_indices_are_pre_action() {
    let mut g = fixture();
    g.seats[0].hand = vec![id("sve-3"), id("me1-131"), id("sve-1"), id("sve-2")];
    choose(&mut g, |a| {
        matches!(
            a,
            Action::Ultra {
                discard: [0, 2],
                ..
            }
        )
    });
    assert_eq!(g.phase, Phase::Search);
    assert_eq!(g.seats[0].hand, vec![id("sve-2")]);
    assert_eq!(g.seats[0].discard.len(), 3);
    choose(&mut g, |a| matches!(a, Action::Pick { .. }));
    assert_eq!(g.seats[0].hand.len(), 2);
}
#[test]
fn truncation_is_distinct_from_win_and_draw() {
    let mut g = fixture();
    g.limit = 1;
    end(&mut g);
    let o = g.observe();
    assert!(o.truncated && !o.terminated);
    assert_eq!(o.reward, [0, 0]);
}
#[test]
fn invalid_decks_and_unsupported_cards_are_rejected() {
    for row in [
        r#"{"sve-3":60}"#,
        r#"{"sve-3":55,"sv5-3":3,"me1-13":2}"#,
        r#"{"sve-3":58,"sv5-3":1}"#,
        r#"{"sve-3":59,"invented":1}"#,
    ] {
        assert!(catalog()
            .validate(&serde_json::from_str(row).unwrap())
            .is_err());
    }
    let mut c = catalog().source("sv5-3").unwrap().clone();
    c["attacks"][0]["text"] = "Unknown effect".into();
    assert!(Catalog::parse(&c.to_string()).unwrap().cards.is_empty());
}

fn cn_fixture() -> Game<'static> {
    let c = zh_catalog();
    let basic = c.cards.iter().position(Card::basic).unwrap();
    active_game(c, &zh_fire(), 77, [basic; 2])
}

#[test]
fn iono_shuffles_only_hands_to_bottom_and_draws_per_player() {
    let mut g = cn_fixture();
    let iono = g
        .catalog
        .cards
        .iter()
        .position(|c| c.name == "奇树")
        .unwrap();
    let ids: Vec<_> = g
        .catalog
        .cards
        .iter()
        .enumerate()
        .filter_map(|(i, c)| matches!(c.kind, Kind::Energy(_)).then_some(i))
        .collect();
    let mut rng = g.rng.clone();
    let mut expected_bottom = [ids[4..].to_vec(), ids[4..].to_vec()];
    for (i, p) in g.seats.iter_mut().enumerate() {
        p.deck = ids[..4].to_vec();
        p.hand = expected_bottom[i].clone();
        expected_bottom[i].shuffle(&mut rng);
        p.prizes.truncate(2 + i);
    }
    g.seats[0].hand.insert(0, iono);
    choose(&mut g, |a| matches!(a, Action::Play { hand: 0, .. }));
    assert!(g.supported);
    assert_eq!(g.seats[0].discard, [iono]);
    for (i, p) in g.seats.iter().enumerate() {
        assert_eq!(&p.deck[..4], &expected_bottom[i]);
        assert_eq!(&p.deck[4..], &ids[..2 - i]);
        assert_eq!(
            p.hand,
            ids[2 - i..4].iter().rev().copied().collect::<Vec<_>>()
        );
    }
}

#[test]
fn iono_needs_at_least_one_card_to_return_across_both_players() {
    let mut g = cn_fixture();
    let iono = g
        .catalog
        .cards
        .iter()
        .position(|c| c.name == "奇树")
        .unwrap();
    g.seats[0].hand.push(iono);
    assert!(!g.legal().iter().any(|a| matches!(a, Action::Play { .. })));
    let card = g.seats[1].deck.pop().unwrap();
    g.seats[1].hand.push(card);
    g.seats[1].deck.clear();
    choose(&mut g, |a| matches!(a, Action::Play { .. }));
    assert_eq!(g.seats[0].hand.len(), 6);
    assert_eq!(g.seats[1].hand, [card]);
    assert!(g.outcome().is_none());
}

#[test]
fn counter_catcher_requires_more_prizes_and_an_opposing_bench() {
    let mut g = cn_fixture();
    let catcher = g
        .catalog
        .cards
        .iter()
        .position(|c| c.name == "反击捕捉器")
        .unwrap();
    g.seats[0].hand.push(catcher);
    g.seats[1].prizes.truncate(5);
    let can_play = |game: &Game<'_>| {
        game.legal()
            .iter()
            .any(|a| matches!(a, Action::Play { .. }))
    };
    assert!(!can_play(&g));
    let choices: Vec<_> = g
        .catalog
        .cards
        .iter()
        .enumerate()
        .filter_map(|(i, c)| c.basic().then_some(i))
        .take(3)
        .collect();
    for &id in &choices[1..] {
        g.seats[1].field.push(Unit::new(id, 0));
    }
    let prize = g.seats[0].prizes.pop().unwrap();
    assert!(!can_play(&g));
    let next = g.seats[0].prizes.pop().unwrap();
    assert!(!can_play(&g));
    g.seats[0].prizes.extend([next, prize]);
    g.seats[1].field[0].status.burned = true;
    choose(&mut g, |a| matches!(a, Action::Play { target: 2, .. }));
    assert_eq!(g.seats[1].field[0].top(), choices[2]);
    assert_eq!(g.seats[1].field[2].top(), choices[0]);
    assert!(!g.seats[1].field[2].status.burned);
    assert_eq!(g.seats[0].discard, [catcher]);
    assert!(!g.supported);
}

#[test]
fn every_standard_card_keeps_hidden_zones_out_of_uncommitted_actions() {
    // A per-card differential probe, not a legal deck generator. Change the
    // contents of hidden zones but keep counts and every public card fixed.
    for region in ["zh-CN", "en"] {
        let c = Catalog::standard(region, Default::default()).unwrap();
        let deck: Deck =
            serde_json::from_slice(&std::fs::read(format!("decks/{region}-fire.json")).unwrap())
                .unwrap();
        let mut g = turn_three(&c, &deck, 42);
        let basic = c.cards.iter().position(Card::basic).unwrap();
        let energy = |element| {
            c.cards
                .iter()
                .position(|c| matches!(c.kind,Kind::Energy(e) if e==element))
                .unwrap()
        };
        let fire = energy(Element::Fire);
        let water = energy(Element::Water);
        let supporter = c
            .cards
            .iter()
            .position(|c| Trainer::FindSupporter.accepts(c))
            .unwrap();
        for s in &mut g.seats {
            s.field = vec![Unit::new(basic, 0), Unit::new(basic, 0)];
            s.face_up = 1;
            s.discard = vec![fire, basic];
        }
        for (index, card) in c.cards.iter().enumerate() {
            let active = if matches!(card.kind, Kind::Pokemon(_)) {
                index
            } else {
                basic
            };
            let mut unit = Unit::new(active, 0);
            for &e in c.cards[active]
                .stats()
                .attacks
                .iter()
                .flat_map(|m| &m.cost)
                .take(8)
            {
                unit.energy.push(if e == Element::Colorless {
                    fire
                } else {
                    energy(e)
                });
            }
            g.seats[0].field[0] = unit;
            g.seats[0].hand = vec![index, water, basic, fire];
            g.seats[0].deck = vec![basic, fire, supporter, index];
            g.seats[0].prizes = vec![basic, water, water, water, water, water];
            g.seats[1].deck = vec![basic, fire, water, index];
            g.seats[1].hand = vec![supporter, index, basic];
            g.seats[1].prizes = vec![fire, water, water, water, water, water];
            let before = serde_json::to_vec(&g.observe()).unwrap();
            for seat in &mut g.seats {
                seat.deck.swap_with_slice(&mut seat.prizes[1..5]);
            }
            let q = &mut g.seats[1];
            q.hand.swap_with_slice(&mut q.deck[..3]);
            let after = serde_json::to_vec(&g.observe()).unwrap();
            assert!(
                before == after,
                "{region} {} discloses a hidden-zone difference",
                card.id
            );
        }
    }
}
