use super::super::tests::{catalog, id, no_play, pick, play, setup, step};
use super::*;

fn mon(test: impl Fn(&Card) -> bool) -> Id {
    catalog()
        .cards
        .iter()
        .position(|c| is_mon(c) && test(c))
        .expect("catalog fixture")
}
#[test]
fn checked_translations_use_the_same_instruction() {
    // English-only cards have no Chinese counterpart. For a shared card,
    // compare the specific localized version, not just any matching program.
    let en = Catalog::standard("en", Default::default()).unwrap();
    let mut count = [0, 0];
    let mut shared = 0;
    for (n, cat) in [catalog(), &en].into_iter().enumerate() {
        for c in cat.cards.iter() {
            let Kind::Trainer(Trainer::Extra(Item::Program(card))) = c.kind else {
                continue;
            };
            count[n] += 1;
            if n == 1 {
                let versions = &en.identity(&c.id).unwrap()["versions"];
                if let Some(zh) = versions["zh-CN"][0].as_str() {
                    let local = catalog().lookup(zh).unwrap();
                    assert!(
                        matches!(local.kind,Kind::Trainer(Trainer::Extra(Item::Program(x))) if x==card),
                        "{} / {}",
                        c.name,
                        local.name
                    );
                    shared += 1;
                }
            }
            let sub = cat.source(&c.id).unwrap()["subtypes"].as_array().unwrap();
            assert_eq!(
                card.is_supporter(),
                sub.iter().any(|x| x == "支援者" || x == "Supporter"),
                "{}",
                c.name
            );
            assert_eq!(
                card.is_ace(),
                sub.iter().any(|x| x == "ACE SPEC"),
                "{}",
                c.name
            );
        }
    }
    assert!(
        count[0] >= 122 && count[1] >= 122 && shared >= 80,
        "{count:?}, {shared} shared"
    );
}

#[test]
fn each_registered_trainer_makes_progress_without_losing_cards() {
    let mew = id("梦幻ex");
    let fire = id("基本火能量");
    let future = mon(|c| c.stats().future);
    let team = mon(rocket);
    let n = mon(|c| ally(c, "N的", "N"));
    let dragon = mon(|c| c.stats().element == Element::Dragon);
    let electric = mon(|c| c.stats().element == Element::Lightning);
    let ogre = id("厄诡椪 碧草面具ex");
    for c in catalog().cards.iter() {
        let Kind::Trainer(Trainer::Extra(Item::Program(card))) = c.kind else {
            continue;
        };
        let mut g = setup(&c.name);
        if matches!(card, Bell | Teaser) {
            g.first = 1;
            g.turn = 2;
        }
        let [p, q] = &mut g.seats;
        if card != Cassiopeia {
            p.hand.extend([mew, fire])
        }
        q.hand = vec![mew, fire, id("赤松"), id("超级球"), fire, mew];
        p.discard = vec![id("赤松"), mew, fire, fire, id("妮莫"), ogre];
        p.deck = vec![
            fire,
            mew,
            fire,
            n,
            team,
            ogre,
            id("气球"),
            id("超级球"),
            id("赤松"),
            future,
            mew,
            fire,
        ];
        p.last_ko = 2;
        p.rocket_ko = 2;
        q.prizes.pop();
        let target = match card {
            Giovanni => team,
            Mask => ogre,
            Elixir => dragon,
            Clemont => electric,
            _ => mew,
        };
        p.field[0] = Unit::new(target, 0);
        p.field[0].damage = if card == Bianca {
            g.catalog.cards[target].stats().hp - 10
        } else {
            10
        };
        for id in [
            if card == Giovanni { team } else { n },
            future,
            id("猛恶菇"),
            id("吉雉鸡ex"),
        ] {
            p.field.push(Unit::new(id, 0))
        }
        q.field.push(Unit::new(mew, 0));
        q.field[0].status.poisoned = true;
        p.field[0].energy = vec![fire, fire];
        p.field[1].energy = vec![fire, fire];
        q.field[0].energy = vec![fire, id("薄雾能量")];
        let before = g.inventory();
        for last in [false, true] {
            let mut g = g.clone();
            let pos = g
                .legal()
                .iter()
                .position(|x| matches!(x, Action::Play { hand: 0, .. }))
                .unwrap_or_else(|| panic!("{} {card:?}", c.name));
            g.step(pos).unwrap();
            for _ in 0..24 {
                assert_eq!(g.inventory(), before, "{}", c.name);
                if g.phase != Phase::Resolve {
                    break;
                }
                let moves = g.observe().actions;
                assert!(!moves.is_empty(), "{}", c.name);
                g.step(if last { moves.len() - 1 } else { 0 }).unwrap();
            }
            assert_ne!(g.phase, Phase::Resolve, "{}", c.name);
            if g.phase == Phase::Main {
                assert_eq!(g.actor, g.current(), "{}", c.name)
            }
        }
    }
}

#[test]
fn chosen_prize_and_random_hand_card_stay_distinct_until_swap() {
    let mut g = setup("火箭队的妨碍机器人");
    let q = &mut g.seats[1];
    q.hand = vec![id("梦幻ex")];
    q.prizes = vec![id("基本水能量"), id("基本火能量")];
    q.face_up = 1;
    q.known_prizes = q.prizes.clone();
    q.known_prizes.sort_unstable();
    play(&mut g);
    assert_eq!(g.legal(), [resolve(0, 1)]);
    pick(&mut g, 0, 1);
    assert_eq!(g.observe().boards[1].face_up_prizes.len(), 2);
    assert!(g.observe().inspected_hand.is_empty());
    pick(&mut g, 0, 0);
    assert_eq!(g.seats[1].hand, [id("基本火能量")]);
    assert_eq!(g.seats[1].prizes[1], id("梦幻ex"));
    assert_eq!(g.seats[1].face_up, 3);
    let mut expected = g.seats[1].prizes.clone();
    expected.sort_unstable();
    assert_eq!(g.seats[1].known_prizes, expected);
    g.seats[0].hand.push(id("火箭队的妨碍机器人"));
    no_play(&g);
    let mut h = setup("调换票");
    h.seats[0].face_up = 4;
    h.seats[0].known_prizes = h.seats[0].prizes.clone();
    h.seats[0].known_prizes.sort_unstable();
    play(&mut h);
    assert_eq!(h.seats[0].face_up, 0);
    assert!(h.remembered_prizes().is_empty());
    assert!(h.observe().boards[0].face_up_prizes.is_empty());
}

#[test]
fn bother_bot_updates_only_the_revealed_hand_copy_after_swap_or_decline() {
    let shown = id("妮莫");
    let prize = id("基本火能量");
    for (copies, known) in [(1, 1), (1, 0), (2, 1), (2, 2)] {
        let mut g = setup("火箭队的妨碍机器人");
        let q = &mut g.seats[1];
        q.hand = vec![shown; copies];
        q.known_hand = vec![shown; known];
        q.prizes = vec![prize];
        // Prepare matching registrations so hidden-world sampling checks
        // the inventory as well as the confirmed counts.
        for p in &mut g.seats {
            p.deck =
                vec![id("基本水能量"); 60 - p.field.len() - p.hand.len() - p.prizes.len()];
        }
        g.decklists = Arc::new(g.inventory());
        play(&mut g);
        pick(&mut g, 0, 0);
        let mut declined = g.clone();
        step(&mut declined, Action::Skip);
        pick(&mut g, 0, 0);

        let mut swapped = vec![shown; known.saturating_sub(1)];
        swapped.push(prize);
        for (game, mut expected, face_up) in [
            (&g, swapped, shown),
            (&declined, vec![shown; known.max(1)], prize),
        ] {
            expected.sort_unstable();
            let mut actual = game.seats[1].known_hand.clone();
            actual.sort_unstable();
            assert_eq!(actual, expected);
            assert_eq!(game.observe().boards[1].face_up_prizes, [(0, face_up)]);
            let mut world = game
                .sample_inferred(&mut ChaCha8Rng::seed_from_u64(37))
                .unwrap();
            assert_eq!(world.inventory(), game.inventory());
            assert_eq!(world.seats[1].prizes, [face_up]);
            let hand = &mut world.seats[1].hand;
            for k in expected {
                let i = hand.iter().position(|&id| id == k).unwrap();
                hand.swap_remove(i);
            }
        }
    }
}

#[test]
fn tyme_does_not_identify_the_printing_by_name() {
    let cards = &catalog().cards;
    let low = mon(|c| {
        cards
            .iter()
            .any(|d| is_mon(d) && d.name == c.name && d.stats().hp > c.stats().hp)
    });
    let high = mon(|c| c.name == cards[low].name && c.stats().hp > cards[low].stats().hp);
    let mut announcements = vec![];
    for selected in [low, high] {
        let mut g = setup("泰姆");
        g.seats[0].hand.push(selected);
        play(&mut g);
        pick(&mut g, 0, 0);
        assert_eq!(g.actor, 1);
        announcements.push(serde_json::to_string(&g.observe()).unwrap());
        pick(&mut g, 0, cards[low].stats().hp as usize);
        step(&mut g, Action::Skip);
        assert_eq!(g.actor, 0);
        assert_eq!(g.seats[1].hand.len(), if selected == low { 4 } else { 0 });
        assert_eq!(g.seats[0].hand.last(), Some(&selected));
        assert_eq!(g.seats[0].hand.len(), if selected == low { 1 } else { 5 });
    }
    assert_eq!(announcements[0], announcements[1]);
}

fn stadium(name: &str) -> Game<'static> {
    let mut g = setup(name);
    step(&mut g, Action::Stadium { hand: 0 });
    g
}

#[test]
fn grand_tree_is_an_ace_and_requires_two_successive_evolutions_on_the_same_slot() {
    let mut g = stadium("伟大巨树");
    assert!(g.catalog.cards[id("伟大巨树")].ace());
    let top = mon(|c| c.stats().stage2);
    let middle = mon(|c| Some(&c.name) == g.catalog.cards[top].stats().evolves_from.as_ref());
    let base = mon(|c| Some(&c.name) == g.catalog.cards[middle].stats().evolves_from.as_ref());
    g.seats[0].field = vec![Unit::new(base, 3), Unit::new(base, 3)];
    g.seats[0].deck = vec![top, middle, middle];
    assert!(!g.legal().contains(&Action::UseStadium));
    g.seats[0].field[0].entered = 0;
    g.turn = 1;
    assert!(!g.legal().contains(&Action::UseStadium));
    g.turn = 3;
    step(&mut g, Action::UseStadium);
    assert_eq!(g.legal(), [resolve(0, middle), Action::Skip]);
    pick(&mut g, 0, middle);
    assert_eq!(g.legal(), [resolve(0, top), Action::Skip]);
    pick(&mut g, 0, top);
    assert_eq!(g.seats[0].field[0].stack, [base, middle, top]);
    assert_eq!(g.seats[0].deck, [middle]);
    assert!(g.seats[0].played.iter().all(|&i| i != middle && i != top));
    assert!(!g.legal().contains(&Action::UseStadium));
}

#[test]
fn venue_payments_apply_only_to_the_right_cards() {
    let mut g = stadium("自行车道");
    let hand = vec![id("薄雾能量"), id("基本火能量")];
    g.seats[0].hand = hand.clone();
    let drawn = *g.seats[0].deck.last().unwrap();
    step(&mut g, Action::UseStadium);
    assert_eq!(g.legal(), [resolve(0, 1)]);
    pick(&mut g, 0, 1);
    assert_eq!(g.seats[0].hand, [hand[0], drawn]);
    assert_eq!(g.seats[0].discard, [hand[1]]);
    assert!(!g.legal().contains(&Action::UseStadium));
    let mut g = stadium("月光之丘");
    g.seats[0].field.push(Unit::new(id("梦幻ex"), 0));
    g.seats[0].hand = hand;
    g.seats[0].field[0].damage = 20;
    g.seats[0].field[1].damage = 40;
    assert!(!g.legal().contains(&Action::UseStadium));
    g.seats[0].hand.push(id("基本超能量"));
    step(&mut g, Action::UseStadium);
    pick(&mut g, 0, 2);
    assert_eq!(g.seats[0].field[0].damage, 0);
    assert_eq!(g.seats[0].field[1].damage, 10);
    let mut g = stadium("夜间学院");
    g.seats[0].hand.push(id("基本火能量"));
    step(&mut g, Action::UseStadium);
    pick(&mut g, 0, 0);
    assert_eq!(g.seats[0].deck.last(), Some(&id("基本火能量")));
    assert!(g.seats[0].public_picks.is_empty());
}

#[test]
fn mesagoza_flips_once_and_on_heads_only_finds_pokemon() {
    let mut branches = [false; 2];
    for seed in 0..24 {
        let mut g = stadium("桌台市");
        g.seats[0].deck = vec![id("梦幻ex"), id("基本水能量")];
        g.rng = ChaCha8Rng::seed_from_u64(seed);
        step(&mut g, Action::UseStadium);
        let heads = g.coins[0];
        branches[usize::from(heads)] = true;
        if heads {
            assert_eq!(g.phase, Phase::Search);
            assert_eq!(
                g.legal(),
                [
                    Action::Pick {
                        card: id("梦幻ex")
                    },
                    Action::StopSearch
                ]
            );
            step(
                &mut g,
                Action::Pick {
                    card: id("梦幻ex")
                },
            );
            assert_eq!(g.seats[0].public_picks, [id("梦幻ex")]);
        }
        assert_eq!(g.phase, Phase::Main);
        assert!(!g.legal().contains(&Action::UseStadium));
    }
    assert_eq!(branches, [true, true]);
}

#[test]
fn snow_mountain_only_counts_energy_attached_from_hand_to_non_water_basics() {
    let mut g = stadium("灾祸雪山");
    let water =
        mon(|c| c.basic() && c.stats().element == Element::Water && c.stats().power.is_none());
    for (target, damage) in [(water, 0), (id("梦幻ex"), 20)] {
        let mut t = g.clone();
        t.seats[0].field[0] = Unit::new(target, 0);
        t.seats[0].hand.push(id("基本水能量"));
        step(&mut t, Action::Attach { hand: 0, slot: 0 });
        assert_eq!(t.seats[0].field[0].damage, damage);
    }
    g.seats[0].hand.push(id("也慈"));
    g.seats[0].deck = vec![id("基本火能量"); 2];
    play(&mut g);
    pick(&mut g, 0, id("基本火能量"));
    pick(&mut g, 0, id("基本火能量"));
    assert_eq!(g.seats[0].field[0].damage, 0);
    assert!(g.seats[0].trainer.geeta);
    assert!(!g
        .legal()
        .iter()
        .any(|a| matches!(a, Action::Attack { .. } | Action::Machine)));
}

#[test]
fn poppy_cannot_split_a_pair_between_two_recipients() {
    let mut g = setup("波琵");
    let p = &mut g.seats[0];
    p.field = vec![Unit::new(id("梦幻ex"), 0); 3];
    p.field[1].energy = vec![id("基本火能量"), id("基本水能量")];
    play(&mut g);
    pick(&mut g, 5, 1);
    assert_eq!(g.legal(), [resolve(5, 0), Action::Skip]);
    pick(&mut g, 5, 0);
    assert!(g.seats[0].field[1].energy.is_empty());
    assert_eq!(
        g.seats[0].field[2].energy,
        [id("基本水能量"), id("基本火能量")]
    );
}

#[test]
fn janine_selects_different_targets_before_the_search_and_poisons_only_on_attachment() {
    let mut g = setup("阿杏的秘招");
    let dark = id("基本恶能量");
    g.seats[0].field = vec![Unit::new(id("吉雉鸡ex"), 0); 2];
    g.seats[0].deck = vec![dark, dark, id("基本火能量")];
    play(&mut g);
    assert!(g.observe().visible_top.is_empty());
    pick(&mut g, 0, 0);
    assert_eq!(g.legal(), [resolve(1, 0), Action::Skip]);
    pick(&mut g, 1, 0);
    let mut failed = g.clone();
    step(&mut failed, Action::Skip);
    assert!(!failed.seats[0].field[0].status.poisoned);
    pick(&mut g, 1, dark);
    assert_eq!(g.legal(), [resolve(0, dark), Action::Skip]);
    pick(&mut g, 0, dark);
    assert!(g.seats[0].field[0].status.poisoned);
    assert!(!g.seats[0].field[1].status.poisoned);
}

#[test]
fn trimmer_changes_the_resolver_and_hides_the_opposing_hand() {
    let mut g = setup("手持修剪器");
    g.seats[0].hand.extend([id("基本火能量"); 6]);
    g.seats[1].hand = vec![id("基本水能量"); 7];
    play(&mut g);
    assert_eq!(g.actor, 1);
    assert!(g.observe().inspected_hand.is_empty());
    pick(&mut g, 0, 0);
    pick(&mut g, 0, 0);
    assert_eq!(g.actor, 0);
    assert_eq!(g.seats[1].hand.len(), 5);
    pick(&mut g, 0, 0);
    assert_eq!(g.phase, Phase::Main);
    assert_eq!(g.seats[0].hand.len(), 5);
}

fn mimic(opposing: &[Id]) -> Game<'static> {
    let mut g = setup("基本火能量");
    g.seats[1].hand = opposing.to_vec();
    g.supported = true;
    let mime = g
        .catalog
        .cards
        .iter()
        .position(|c| c.id == "cn-491969c903130789")
        .unwrap();
    g.seats[0].field[0] = Unit::new(mime, 0);
    g.seats[0].field[0].energy.push(id("基本火能量"));
    step(
        &mut g,
        Action::Attack {
            attack: 0,
            discard: vec![],
        },
    );
    g
}

#[test]
fn look_alike_show_keeps_the_supporter_with_its_owner_and_completes_search_before_turn_end() {
    let arven = id("派帕");
    let item = id("超级球");
    let tool = id("气球");
    let mut g = mimic(&[arven, item, arven]);
    g.seats[0].deck = vec![tool, item];
    let before = g.inventory();
    assert_eq!(g.observe().inspected_hand.len(), 3);
    assert_eq!(g.legal(), [resolve(0, arven), Action::Skip]);
    pick(&mut g, 0, arven);
    assert!(g.observe().inspected_hand.is_empty());
    assert_eq!(g.turn, 3);
    assert_eq!(g.phase, Phase::Search);
    step(&mut g, Action::Pick { card: item });
    assert_eq!(g.turn, 3);
    step(&mut g, Action::Pick { card: tool });
    assert_eq!(g.turn, 4);
    assert!(!g.mimicking);
    assert!(g.seats[0].discard.is_empty());
    assert_eq!(g.seats[0].public_picks, [item, tool]);
    assert_eq!(g.seats[1].hand[..3], [arven, item, arven]);
    assert_eq!(g.inventory(), before);
}

#[test]
fn look_alike_show_copies_effects_with_costs_targets_and_turn_end_effects() {
    let cost = id("艾莉丝的斗志");
    let boss = id("老大的指令");
    let mut g = mimic(&[cost, boss]);
    let bench = id("吉雉鸡ex");
    g.seats[1].field.push(Unit::new(bench, 0));
    let mut other = g.clone();
    pick(&mut other, 1, boss);
    assert_eq!(other.seats[1].field[0].top(), bench);
    assert_eq!(other.turn, 4);
    pick(&mut g, 0, cost);
    assert_eq!(g.turn, 3);
    pick(&mut g, 0, 0);
    assert_eq!(g.turn, 4);
    assert_eq!(g.seats[0].hand.len(), 6);
    assert_eq!(g.seats[0].discard, [id("基本火能量")]);
    let mut end = mimic(&[id("阿枫")]);
    pick(&mut end, 0, id("阿枫"));
    assert_eq!(end.turn, 4);
    assert_eq!(end.seats[0].hand.len(), 8);
    let mut empty = mimic(&[id("超级球")]);
    assert_eq!(empty.legal(), [Action::Skip]);
    step(&mut empty, Action::Skip);
    assert_eq!(empty.turn, 4);
}

#[test]
fn tool_rack_distinguishes_individual_discards_from_a_full_clear() {
    let mut g = setup("可怕的哥哥");
    let first = id("气球");
    let second = id("勇气护符");
    let q = &mut g.seats[1];
    q.field[0] = Unit::new(id("普隆隆姆ex"), 0);
    q.field[0].attach_tool(first);
    q.field[0].attach_tool(second);
    q.field[0].energy = vec![id("薄雾能量"), id("基本火能量")];
    let mut clear = g.clone();
    let mut scrap = g.clone();
    play(&mut g);
    pick(&mut g, 0, 3);
    assert_eq!(g.seats[1].field[0].tools().collect::<Vec<_>>(), [first]);
    assert_eq!(g.seats[1].discard, [second, id("薄雾能量")]);
    clear.seats[0].hand = vec![id("百万吨吹风机")];
    play(&mut clear);
    assert!(clear.seats[1].field[0].tools().next().is_none());
    assert_eq!(clear.seats[1].discard, [first, second, id("薄雾能量")]);
    scrap.seats[0].hand = vec![id("道具拆除器")];
    play(&mut scrap);
    pick(&mut scrap, 0, 3);
    pick(&mut scrap, 0, 1);
    assert_eq!(scrap.seats[1].discard, [second, first]);
}

#[test]
fn flute_exposes_only_the_shrinking_public_window_and_never_a_sixth_card() {
    let mut g = setup("配乐之笛");
    let mew = id("梦幻ex");
    let secret = id("吉雉鸡ex");
    g.seats[1].deck = vec![secret, mew, mew, mew, mew, mew];
    assert!(g.observe().boards[1].revealed_top.is_empty());
    play(&mut g);
    for remaining in (1..=5).rev() {
        let view = g.observe();
        assert!(view.visible_top.is_empty());
        assert_eq!(view.boards[1].revealed_top, vec![mew; remaining]);
        assert_eq!(view.actions.len(), remaining + 1);
        pick(&mut g, 0, 0);
    }
    assert_eq!(g.seats[1].deck, [secret]);
    assert_eq!(g.seats[1].field.len(), 6);
    assert!(g.observe().boards[1].revealed_top.is_empty());
}

#[test]
fn rika_cannot_reveal_the_fifth_card_or_shuffle_it_into_the_bottom_group() {
    let mut g = setup("辛俐");
    let fire = id("基本火能量");
    let water = id("基本水能量");
    let hidden = id("吉雉鸡ex");
    let mew = id("梦幻ex");
    g.seats[0].deck = vec![hidden, mew, fire, mew, water];
    play(&mut g);
    assert_eq!(g.observe().visible_top, [water, mew, fire, mew]);
    assert!(!g.legal().contains(&Action::Skip));
    pick(&mut g, 0, 2);
    assert_eq!(g.observe().visible_top, [water, mew, mew]);
    pick(&mut g, 0, 0);
    assert_eq!(g.seats[0].hand, [fire, water]);
    assert_eq!(g.seats[0].deck, [mew, mew, hidden]);
    assert!(g.seats[0].public_picks.is_empty());
}

#[test]
fn deduction_chooses_exact_order_and_may_instead_bottom_the_whole_window() {
    let mut g = setup("推理套装");
    let fire = id("基本火能量");
    let water = id("基本水能量");
    let mew = id("梦幻ex");
    let hidden = id("吉雉鸡ex");
    g.seats[0].deck = vec![hidden, fire, water, mew];
    play(&mut g);
    let mut bottom = g.clone();
    step(&mut bottom, Action::Skip);
    assert_eq!(bottom.seats[0].deck.last(), Some(&hidden));
    pick(&mut g, 0, 2);
    assert_eq!(g.observe().visible_top, [mew, water]);
    pick(&mut g, 0, 0);
    pick(&mut g, 0, 0);
    assert_eq!(g.seats[0].deck, [hidden, water, mew, fire]);
}

#[test]
fn discard_locks_distinguish_recovery_recycling_and_attachment() {
    let mut g = setup("能量回收");
    let colony = mon(|c| c.stats().power == Some(Power::Link(Link::SlimeColony)));
    g.seats[1].field[0] = Unit::new(colony, 0);
    g.seats[0].discard = vec![id("基本火能量")];
    no_play(&g);
    g.seats[0].hand = vec![id("能量贴纸")];
    g.seats[0].field.push(Unit::new(id("梦幻ex"), 0));
    assert!(g.legal().iter().any(|x| matches!(x, Action::Play { .. })));
    let sand = mon(|c| c.stats().power == Some(Power::Link(Link::SandHide)));
    g.seats[1].field[0] = Unit::new(sand, 0);
    g.seats[0].hand = vec![id("朋友手册")];
    g.seats[0].discard = vec![id("赤松")];
    no_play(&g);
    g.seats[0].hand = vec![id("奇迹耳机")];
    play(&mut g);
    pick(&mut g, 0, 0);
    assert_eq!(g.seats[0].hand, [id("赤松")]);
}
