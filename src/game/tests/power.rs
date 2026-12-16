//! Multi-step interactions between cards from the Fuzhou lists.
//! Every choice goes through the actor's legal moves. Compare the exact cards
//! each side owns across every transition, even mid-search and mid-Knock Out.
use super::{attack_action as attack, power_action as activate, zh_stack as unit, *};

const MIRAIDON: &str = "cn-483294932e2f25ed";
const MAGNEMITE: &str = "cn-d7fda419bf5b1df1";
const MAGNETON: &str = "cn-f419cdf77394930a";
const HANDS: &str = "cn-ec9ed8b4df198dc7";
const DUSKULL: &str = "cn-3977e0dae39a47d7";
const DUSCLOPS: &str = "cn-c587b2ce46b1e3a5";
const DUSKNOIR: &str = "cn-42f96bbad8832f18";
const DREEPY: &str = "cn-de361ba85be18947";
const DRAKLOAK: &str = "cn-394f7fffcb268e84";
const DRAGAPULT: &str = "cn-8e5891c2d3fce94e";

// Fill the rest of each 60-card fixture with inert Basic Energy.
fn stock(g: &mut Game<'_>, top_first: &[Id]) {
    for p in &mut g.seats {
        p.deck.clear();
    }
    g.seats[0].deck.extend(top_first.iter().rev());
    let hands = g.inventory();
    for (p, owned) in g.seats.iter_mut().zip(hands) {
        p.deck.splice(..0, vec![zh("基本火能量"); 60 - owned.len()]);
    }
}

fn act(g: &mut Game<'_>, action: Action) {
    let before = g.inventory();
    assert!(before.iter().all(|v| v.len() == 60));
    assert!(
        g.legal().contains(&action),
        "illegal {action:?}, choices {:?}",
        g.legal()
    );
    choose(g, |a| *a == action);
    assert_eq!(before, g.inventory(), "ownership changed after {action:?}");
}

fn switch_to(target: usize) -> Action {
    Action::Play {
        hand: 0,
        target,
        source: 0,
        energy: 0,
    }
}

// Official Iron Valiant ex Q&A. Returning to the Bench does not refresh
// Tachyon Bits, while a second physical copy gets its own use.
#[test]
fn tachyon_bits_tracks_the_copy_across_switches_until_its_next_turn() {
    let mut g = zh_fixture();
    let valiant = cn("cn-a212d93fd44eddd5");
    g.seats[0].field = vec![g.seats[0].field[0].clone(), valiant.clone(), valiant];
    g.seats[0].hand = vec![zh("宝可梦交替"); 4];
    stock(&mut g, &[]);
    let hit = Action::Resolve { slot: 0, index: 0 };
    for slot in [1, 2] {
        act(&mut g, switch_to(slot));
        act(&mut g, hit.clone());
    }
    assert_eq!(g.seats[1].field[0].damage, 40);
    act(&mut g, switch_to(2));
    assert_eq!(g.phase, Phase::Main);
    act(&mut g, Action::End);
    act(&mut g, Action::End);
    act(&mut g, switch_to(2));
    act(&mut g, hit);
    assert_eq!(g.seats[1].field[0].damage, 60);
}

#[test]
fn switching_out_and_back_preserves_only_committed_uses() {
    for (key, link) in [
        ("cn-a212d93fd44eddd5", Link::Tachyon),
        ("cn-86c2fe2b4727c8cc", Link::AssaultHunt),
        ("cn-8a69a0917e40e6cc", Link::ThermalReactor),
    ] {
        let mut g = zh_fixture();
        g.seats[0].field[1] = cn(key);
        g.seats[0].field[0].energy = vec![zh("基本火能量"); 3];
        g.seats[0].hand = vec![zh("宝可梦交替"); 3];
        stock(&mut g, &[]);
        act(&mut g, switch_to(1));
        assert_eq!(g.pending, Some(Pending::Ability(link, 0)));
        let mut skipped = g.clone();
        act(&mut skipped, Action::Skip);
        act(&mut skipped, switch_to(1));
        act(&mut skipped, switch_to(1));
        assert_eq!(skipped.pending, Some(Pending::Ability(link, 0)));

        let target = Action::Resolve { slot: 1, index: 0 };
        act(&mut g, target.clone());
        if link == Link::ThermalReactor {
            // Multiple transfers are parts of a single activation.
            act(&mut g, target);
            act(&mut g, Action::Skip);
            assert_eq!(g.seats[0].field[0].energy.len(), 2);
        }
        act(&mut g, switch_to(1));
        act(&mut g, switch_to(1));
        assert_eq!(g.phase, Phase::Main, "{link:?} fired twice");
    }
}

// Official Bouffalant Q&A. Curly Wall counts the species, applies just
// once, and combines with the different Ability on the Active copy.
#[test]
fn bouffalant_checks_name_for_partners_and_ability_for_damage_reduction() {
    let mut g = zh_fixture();
    let wall = cn("cn-babe846db517348c");
    g.seats[1].field = vec![cn("cn-398c4d55cf9741a4"), wall.clone()];
    assert_eq!(g.armor(1, 0), 80);
    g.seats[1].field.push(wall);
    assert_eq!(g.armor(1, 1), 60);
    g.strike_damage(0, 100, false);
    assert_eq!(g.seats[1].field[0].damage, 20);
    g.seats[1].field.truncate(1);
    assert_eq!(g.armor(1, 0), 20);
    g.seats[1].field.push(cn("cn-0789f4f19dd80292"));
    assert_eq!(g.armor(1, 0), 20);
}

// Official Arbok Q&A. Damp affects the field, never the card still in hand.
#[test]
fn potent_glare_checks_the_printed_ability_before_damp_applies() {
    let mut g = zh_fixture();
    g.seats[0].field[1] = cn(DUSKULL);
    g.seats[0].hand = vec![zh(DUSCLOPS)];
    g.seats[1].field = vec![cn("cn-77bf951ac41d42fe"), cn("cn-f3a17bdfba1dc07b")];
    let evolve = Action::Evolve { hand: 0, slot: 1 };
    assert!(!g.legal().contains(&evolve));
    g.seats[1].switch(1);
    stock(&mut g, &[]);
    act(&mut g, evolve);
    assert!(!g.legal().contains(&activate(1)));
    // The other Psyduck has no Damp, despite its identical name.
    g.seats[1].field[0] = cn("cn-c066826afa730c5f");
    assert!(g.legal().contains(&activate(1)));
}

#[test]
fn tandem_chains_from_a_new_miraidon_until_the_bench_is_full() {
    let mut g = zh_fixture();
    g.seats[0].field.push(unit(&[MIRAIDON]));
    stock(
        &mut g,
        &[
            zh(MIRAIDON),
            zh(MAGNEMITE),
            zh(HANDS),
            zh(MAGNETON),
            zh(DUSKULL),
            zh("基本雷能量"),
        ],
    );
    assert!(g.observe().searchable.is_empty());
    act(&mut g, activate(2));
    let pick = |key: &str| Action::Pick { card: zh(key) };
    assert_eq!(g.search, Some((Trainer::FindLightning, 2)));
    assert_eq!(g.legal().len(), 4); // Three Lightning Basics and stop.
    for key in [MIRAIDON, MAGNEMITE, HANDS] {
        assert!(g.legal().contains(&pick(key)));
    }
    act(&mut g, pick(MIRAIDON));
    act(&mut g, pick(MAGNEMITE));
    assert_eq!(g.phase, Phase::Main);
    assert_eq!(g.seats[0].field[3].top(), zh(MIRAIDON));
    assert!(!g.legal().contains(&activate(2)));
    act(&mut g, activate(3));
    act(&mut g, pick(HANDS));
    assert_eq!(g.phase, Phase::Main);
    assert_eq!(g.seats[0].field.len(), 6);
    assert_eq!(g.seats[0].field[5].top(), zh(HANDS));
    assert!(g.seats[0].hand.is_empty());
    assert!(g.observe().searchable.is_empty());
}

#[test]
fn magneton_finishes_three_attachments_then_iron_hands_takes_an_extra_prize() {
    let mut g = zh_fixture();
    let lightning = zh("基本雷能量");
    let psychic = zh("基本超能量");
    g.seats[0].field[0] = unit(&[MAGNEMITE, MAGNETON]);
    g.seats[0].field.push(unit(&[HANDS]));
    g.seats[0].hand.push(lightning);
    g.seats[0].discard = vec![zh("夜光能量"), lightning, psychic, lightning];
    g.seats[1].field[0].damage = 10;
    stock(&mut g, &[]);
    let mut blocked = g.clone();
    blocked.seats[1].field[1] = unit(&["cn-f3a17bdfba1dc07b"]); // Psyduck, Damp
    assert!(!blocked.legal().contains(&activate(0)));
    act(&mut g, activate(0));
    assert!(!g.legal().contains(&Action::Resolve { slot: 2, index: 0 }));
    assert!(!g.legal().contains(&Action::Resolve { slot: 1, index: 1 }));
    for remaining in (1..=3).rev() {
        assert_eq!(g.pending, Some(Pending::Magnet(remaining)));
        assert_eq!(g.seats[1].prizes.len(), 6);
        act(&mut g, Action::Resolve { slot: 2, index: 1 });
    }
    assert_eq!((g.actor, g.phase), (0, Phase::Promote));
    assert_eq!(g.seats[1].prizes.len(), 5);
    act(&mut g, Action::Promote { slot: 1 });
    assert_eq!(g.seats[0].field[0].energy, [lightning, psychic, lightning]);
    assert!(!g.legal().contains(&attack(1)));
    act(&mut g, Action::Attach { hand: 0, slot: 0 });
    act(&mut g, attack(1));
    assert_eq!(g.seats[0].prizes.len(), 4);
    assert_eq!((g.actor, g.phase), (1, Phase::Promote));
    act(&mut g, Action::Promote { slot: 0 });
    assert_eq!((g.actor, g.turn), (1, 4));
}

#[test]
fn iron_bundle_discards_attachments_and_the_opponent_chooses_the_switch() {
    let mut g = zh_fixture();
    let mut bundle = unit(&["cn-bd7d5bb361715363"]);
    bundle.energy.push(zh("基本水能量"));
    bundle.tool = Some(zh("气球"));
    g.seats[0].field.push(bundle);
    g.seats[0].hand.push(zh("薄雾能量"));
    g.seats[1].field.push(unit(&[DUSKULL]));
    g.seats[1].field[0].status.poisoned = true;
    g.seats[1].hand.push(zh("基本雷能量"));
    stock(&mut g, &[]);
    act(&mut g, activate(2));
    assert_eq!(g.actor, 1);
    assert_eq!(g.observe().hand, &[zh("基本雷能量")]);
    assert_eq!(g.seats[0].discard.len(), 3);
    assert_eq!(
        g.legal(),
        vec![
            Action::Resolve { slot: 1, index: 0 },
            Action::Resolve { slot: 2, index: 0 }
        ]
    );
    act(&mut g, Action::Resolve { slot: 2, index: 0 });
    assert_eq!((g.actor, g.turn, g.phase), (0, 3, Phase::Main));
    assert_eq!(g.observe().hand, &[zh("薄雾能量")]);
    assert_eq!(g.seats[1].field[0].top(), zh(DUSKULL));
    assert!(!g.seats[1].field[2].status.poisoned);
    assert_eq!(g.seats[1].prizes.len(), 6);
    assert_eq!(g.seats[0].last_ko, 0);
}

#[test]
fn gardevoir_and_munkidori_can_reopen_a_lethal_attachment_target() {
    let mut g = zh_fixture();
    let psychic = zh("基本超能量");
    let mist = zh("薄雾能量");
    let luminous = zh("夜光能量");
    g.seats[0].field[0] = unit(&["cn-ed66476190797f78"]); // Munkidori
    g.seats[0].field[0].damage = 70;
    g.seats[0].field[0].energy.push(luminous);
    g.seats[0].field[1] = unit(&["cn-584429a8e0bf90f6", "cn-fc2d984b61fad765"]); // Ralts, Kirlia
    g.seats[0].hand = vec![zh("cn-4f9a5f1e59b903fb"), mist]; // Gardevoir ex
    g.seats[0].discard = vec![mist, psychic, psychic];
    g.seats[1].field[1].energy.push(mist);
    g.seats[1].field[1].damage = 100;
    stock(&mut g, &[]);
    act(&mut g, Action::Evolve { hand: 0, slot: 1 });
    let embrace = Action::Power {
        slot: 1,
        source: 0,
        target: 0,
        index: 1,
        count: 0,
    };
    let transfer = Action::Power {
        slot: 0,
        source: 0,
        target: 1,
        index: 0,
        count: 3,
    };
    act(&mut g, embrace.clone());
    assert_eq!(g.seats[0].field[0].damage, 90);
    assert!(!g.legal().contains(&embrace)); // 90 + 20 would exactly reach 110 HP.
    let mut disabled = g.clone();
    act(&mut disabled, Action::Attach { hand: 0, slot: 0 });
    assert!(!disabled.legal().contains(&transfer)); // Luminous no longer supplies Darkness.
    act(&mut g, transfer);
    assert_eq!(g.seats[0].field[0].damage, 60);
    assert_eq!(g.seats[0].prizes.len(), 5);
    assert_eq!(g.seats[1].field.len(), 1); // Mist does not protect from Abilities.
    assert!(!g
        .legal()
        .iter()
        .any(|a| matches!(a, Action::Power { slot: 0, .. })));
    act(&mut g, embrace);
    assert!(!g.attached);
    assert_eq!(g.seats[0].field[0].energy, [luminous, psychic, psychic]);
    assert_eq!(g.seats[0].field[0].damage, 80);
    assert_eq!(g.seats[0].discard, [mist]);
    act(&mut g, attack(0));
    assert_eq!(g.seats[1].field[0].damage, 60);
    assert_eq!(
        g.seats[1].field[0].status.special,
        Some(Condition::Confused)
    );
}

#[test]
fn dusknoir_knocks_out_both_actives_and_waits_for_two_promotions() {
    let mut g = zh_fixture();
    g.seats[0].field[0] = unit(&[DUSKULL, DUSCLOPS, DUSKNOIR]);
    g.seats[0].field[0].tool = Some(zh("气球"));
    g.seats[0].field[0].energy.push(zh("基本超能量"));
    g.seats[1].field[0].energy.push(zh("薄雾能量"));
    stock(&mut g, &[]);
    act(&mut g, activate(0));
    for seat in &g.seats {
        assert!(seat.promote);
        assert_eq!(seat.prizes.len(), 5);
        assert_eq!(seat.last_damage_ko, 0); // Counters, not attack damage.
    }
    assert_eq!(g.seats[0].discard.len(), 5);
    assert_eq!(g.seats[1].discard.len(), 2);
    for actor in [1, 0] {
        assert_eq!((g.actor, g.phase), (actor, Phase::Promote));
        act(&mut g, Action::Promote { slot: 0 });
    }
    assert_eq!((g.actor, g.turn, g.phase), (0, 3, Phase::Main));
}

#[test]
fn recon_into_dragapult_changes_neo_upper_and_defers_knockout_until_all_six_counters() {
    let mut g = zh_fixture();
    g.seats[0].field[0] = unit(&[DREEPY, DRAKLOAK]);
    g.seats[0].field[0].energy.push(zh("新冲天能量"));
    g.seats[1].field[0] = unit(&["卡比兽ex"]);
    g.seats[1].field[1].energy.push(zh("薄雾能量"));
    g.seats[1]
        .field
        .extend([unit(&[DUSKULL]), unit(&[MIRAIDON])]);
    g.seats[1].field[2].damage = 50;
    let dragon = zh(DRAGAPULT);
    let bottom = zh("气球");
    stock(&mut g, &[dragon, bottom]);
    assert!(!g.legal().contains(&attack(0))); // Neo Upper counts as one Colorless.
    assert!(g.observe().visible_top.is_empty());
    act(&mut g, activate(0));
    assert_eq!(g.observe().visible_top, [dragon, bottom]);
    act(&mut g, Action::Resolve { slot: 0, index: 0 });
    assert_eq!(g.seats[0].hand, [dragon]);
    assert_eq!(g.seats[0].deck.first(), Some(&bottom));
    assert!(g.observe().visible_top.is_empty());
    assert!(!g.legal().contains(&activate(0)));
    act(&mut g, Action::Evolve { hand: 0, slot: 0 });
    act(&mut g, attack(1)); // Now the same Energy pays both Fire and Psychic.
    assert_eq!(g.seats[1].field[0].damage, 200);
    for remaining in (1..=6).rev() {
        assert_eq!(g.pending, Some(Pending::Spread(remaining)));
        assert_eq!(g.actor, 0);
        assert_eq!(g.seats[0].prizes.len(), 6);
        assert_eq!(g.seats[1].field.len(), 4);
        assert!(!g.legal().contains(&Action::Resolve { slot: 1, index: 0 }));
        let slot = if remaining == 6 { 2 } else { 3 };
        act(&mut g, Action::Resolve { slot, index: 0 });
    }
    assert_eq!((g.actor, g.turn, g.phase), (1, 4, Phase::Main));
    assert_eq!(g.seats[0].prizes.len(), 5);
    assert_eq!(g.seats[1].field.len(), 3);
    assert_eq!(g.seats[1].field[1].damage, 0);
    assert_eq!(g.seats[1].field[2].damage, 50);
    assert_eq!(g.seats[1].last_damage_ko, 0);
}

#[test]
fn noctowl_trigger_requires_tera_and_can_be_suppressed_declined_or_resolved() {
    let mut g = zh_fixture();
    g.seats[0].field[1] = unit(&["cn-3479f1e910de1f7b"]); // Hoothoot
    g.seats[0].hand.push(zh("cn-f43225dbacff24c5")); // Noctowl
    let evolve = Action::Evolve { hand: 0, slot: 1 };
    let trainers = [zh("气球"), zh("重力山"), zh("裁判"), zh("伤药")];
    let mut without_tera = g.clone();
    stock(&mut without_tera, &trainers);
    act(&mut without_tera, evolve.clone());
    assert_eq!(without_tera.phase, Phase::Main);
    g.seats[0].field[0] = unit(&[DREEPY, DRAKLOAK, DRAGAPULT]);
    let mut watch = g.clone();
    watch.stadium = Some((1, zh("火箭队的监视塔")));
    stock(&mut watch, &trainers);
    act(&mut watch, evolve.clone());
    assert_eq!(watch.phase, Phase::Main);
    stock(&mut g, &trainers);
    act(&mut g, evolve);
    assert_eq!(g.pending, Some(Pending::Jewels));
    let mut decline = g.clone();
    act(&mut decline, Action::Skip);
    assert_eq!(decline.phase, Phase::Main);
    assert!(decline.seats[0].hand.is_empty());
    act(&mut g, Action::Resolve { slot: 0, index: 0 });
    assert_eq!(g.legal().len(), 5);
    for card in trainers {
        assert!(g.legal().contains(&Action::Pick { card }));
    }
    for &card in &trainers[..2] {
        act(&mut g, Action::Pick { card });
    }
    assert_eq!(g.phase, Phase::Main);
    assert_eq!(g.seats[0].hand, trainers[..2]);
    assert_eq!(g.observe().boards[0].public_picks, &trainers[..2]);
}

#[test]
fn hawlucha_only_pairs_different_bench_targets_and_awards_both_prizes_together() {
    let mut g = zh_fixture();
    g.seats[0].hand.push(zh("cn-7f0e80a6454f1dfe"));
    g.seats[1]
        .field
        .extend([unit(&[DUSKULL]), unit(&[DUSKULL])]);
    for target in &mut g.seats[1].field[2..] {
        target.damage = 50;
    }
    stock(&mut g, &[]);
    act(&mut g, Action::Place { hand: 0 });
    assert_eq!(g.pending, Some(Pending::Hawk));
    let choices = g.legal();
    assert_eq!(choices.len(), 4); // Three pairs plus decline.
    assert!(choices.contains(&Action::Skip));
    assert!(choices.iter().all(|a| match a {
        Action::Resolve { slot, index } => *slot > 0 && slot < index,
        _ => *a == Action::Skip,
    }));
    act(&mut g, Action::Resolve { slot: 2, index: 3 });
    assert_eq!(g.seats[0].prizes.len(), 4);
    assert_eq!(g.seats[1].field.len(), 2);
    assert_eq!(g.seats[1].discard, [zh(DUSKULL); 2]);
    assert_eq!((g.actor, g.phase), (0, Phase::Main));
}
