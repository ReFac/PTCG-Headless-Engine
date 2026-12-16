use super::*;
use crate::formula::{scalar, Factor::*};

#[test]
fn bench_pair_requires_two_distinct_top_cards_in_both_languages() {
    for (mut g, active, first, second) in [
        (fixture(), id("sv9-63"), id("sv5-113"), id("sv9-62")),
        (
            zh_fixture(),
            zh("cn-179127f53fec82af"),
            zh("cn-094685b3c7db8c9e"),
            zh("cn-cc24f9f0d24e246c"),
        ),
    ] {
        g.seats[0].field = vec![
            Unit::new(active, 0),
            Unit::new(first, 0),
            Unit::new(first, 0),
        ];
        g.seats[1].field.push(Unit::new(second, 0));
        assert_eq!(g.observe().attack_info[1].scaled_damage, Some(130));
        g.seats[0].field[1].stack.push(second);
        assert_eq!(g.observe().attack_info[1].scaled_damage, Some(280));
        g.seats[0].field.pop();
        // A card buried under an evolution does not count as a teammate.
        assert_eq!(g.observe().attack_info[1].factor, Some(0));
    }
}

#[test]
fn round_counts_live_moves_only_and_matches_resolved_damage() {
    let mut g = zh_fixture();
    let start = zh("cn-3c89d794d593dfe4");
    let mut attacker = Unit::new(start, 0);
    attacker.energy = vec![zh("基本水能量"); 2];
    g.seats[0].field[0] = attacker;
    let mut bench = Unit::new(start, 0);
    bench.stack.push(zh("cn-f10ff11ad248b855"));
    g.seats[0].field.push(bench);
    g.seats[0].discard.push(start);
    g.seats[1].field.push(Unit::new(start, 0));
    let info = &g.observe().attack_info[0];
    assert_eq!((info.factor, info.scaled_damage), (Some(2), Some(40)));
    choose(&mut g, |a| matches!(a, Action::Attack { attack: 0, .. }));
    assert_eq!(g.seats[1].field[0].damage, 40);
}

#[test]
fn discard_move_counts_copies_but_not_field_hands_or_opponents() {
    let mut g = zh_fixture();
    let bird = zh("cn-96899a109758f86a");
    let other = zh("cn-89452d3186cf634f");
    g.seats[0].field[0] = Unit::new(bird, 0);
    g.seats[0].hand.push(other);
    g.seats[1].discard.push(other);
    assert_eq!(g.observe().attack_info[1].scaled_damage, Some(0));
    g.seats[0].discard = vec![bird, other, other, zh("基本超能量")];
    assert_eq!(g.observe().attack_info[1].scaled_damage, Some(60));
    g.seats[0].discard.remove(0);
    assert_eq!(g.observe().attack_info[1].scaled_damage, Some(40));
}

#[test]
fn typed_energy_tracks_live_wildcards_without_counting_them_as_basic() {
    let mut g = zh_fixture();
    let mut attacker = Unit::new(zh("cn-9d1f3a5591381651"), 0);
    attacker.energy = vec![zh("基本火能量"), zh("基本水能量"), zh("夜光能量")];
    g.seats[0].field[0] = attacker;
    assert_eq!(g.observe().attack_info[0].scaled_damage, Some(110));
    g.seats[0].field[0].energy.push(zh("薄雾能量"));
    assert_eq!(g.observe().attack_info[0].scaled_damage, Some(60));
    assert_eq!(g.factor(0, OurBasicCards), 2);
    assert_eq!(g.factor(0, OurSpecialCards), 2);
    g.seats[0].field[1].energy = vec![zh("基本火能量"), zh("基本雷能量")];
    assert_eq!(g.factor(0, OurBasicEnergyTypes), 3);
    assert_eq!(g.factor(0, OurAllColored(Element::Fire)), 2);
    let mut en = fixture();
    en.seats[0].field[0] = Unit::new(id("me2pt5-10"), 0);
    en.seats[0].field[0].energy.push(id("sv5-162"));
    assert_eq!(en.observe().attack_info[0].scaled_damage, Some(170));
    assert_eq!(en.factor(0, OurSpecialCards), 1);
}

#[test]
fn typed_presence_stays_boolean_and_bench_diversity_deduplicates() {
    let mut g = zh_fixture();
    g.seats[0].field[0] = Unit::new(zh("cn-1bb6d8353cf1dd44"), 0);
    assert_eq!(g.observe().attack_info[1].scaled_damage, Some(80));
    let metal = Unit::new(zh("cn-094685b3c7db8c9e"), 0);
    g.seats[0].field.extend([metal.clone(), metal]);
    assert_eq!(g.observe().attack_info[1].scaled_damage, Some(160));
    g.seats[0].field[0] = Unit::new(zh("cn-a209832861ee6b32"), 0);
    assert_eq!(g.observe().attack_info[1].scaled_damage, Some(110));
}

#[test]
fn supporter_must_have_been_played_this_turn() {
    let mut g = zh_fixture();
    g.seats[0].field[0] = Unit::new(zh("cn-ebce935f3ec24fb7"), 0);
    g.seats[0].hand = vec![zh("莉莉艾的决心")];
    assert_eq!(g.observe().attack_info[1].scaled_damage, Some(70));
    choose(&mut g, |a| matches!(a, Action::Play { hand: 0, .. }));
    assert_eq!(g.observe().attack_info[1].scaled_damage, Some(140));
    choose(&mut g, |a| matches!(a, Action::End));
    choose(&mut g, |a| matches!(a, Action::End));
    assert_eq!(g.observe().attack_info[1].scaled_damage, Some(70));
}

#[test]
fn revenge_uses_only_the_previous_turn_damage_knockout() {
    let mut g = zh_fixture();
    g.seats[0].field[0] = Unit::new(zh("cn-0cffb3c9e97e7905"), 0);
    g.seats[0].last_ko = g.turn - 1;
    g.seats[0].last_damage_ko = g.turn - 2;
    assert_eq!(g.observe().attack_info[0].scaled_damage, Some(50));
    g.seats[0].last_damage_ko = g.turn - 1;
    assert_eq!(g.observe().attack_info[0].scaled_damage, Some(130));
    g.seats[0].last_damage_ko = g.turn;
    assert_eq!(g.observe().attack_info[0].factor, Some(0));
}

#[test]
fn damage_across_opposing_field_uses_counters_and_ignores_own_damage() {
    let mut g = fixture();
    g.seats[0].field[0] = Unit::new(id("sv8-80"), 0);
    g.seats[0].field[0].damage = 40;
    g.seats[1].field[0].damage = 20;
    let mut bench = Unit::new(id("sv5-19"), 0);
    bench.damage = 30;
    g.seats[1].field.push(bench);
    assert_eq!(g.observe().attack_info[0].scaled_damage, Some(60));
    g.seats[1].field[1].damage = 0;
    assert_eq!(g.observe().attack_info[0].scaled_damage, Some(30));
}

#[test]
fn suppressed_powers_do_not_count_and_conditions_do_not_stack_booleans() {
    let mut g = zh_fixture();
    g.seats[0].field[0] = Unit::new(zh("cn-796568e55c900f72"), 0);
    g.seats[1].field[0] = Unit::new(zh("cn-483294932e2f25ed"), 0);
    assert_eq!(g.observe().attack_info[0].scaled_damage, Some(60));
    g.seats[0].field[0] = Unit::new(zh("cn-39c15ba775273eeb"), 0);
    assert_eq!(g.factor(0, TheirPowerCount), 0);
    g.seats[1].field[0].status.poisoned = true;
    g.seats[1].field[0].status.burned = true;
    g.seats[1].field[0].status.special = Some(Condition::Confused);
    assert_eq!(g.factor(0, TheirConditions), 3);
    assert_eq!(g.factor(0, TheirConditioned), 1);
    assert_eq!(g.factor(1, TheirConditioned), 0);
}

#[test]
fn conditions_use_correct_seat_comparisons_and_card_counts() {
    let mut g = fixture();
    g.seats[0].field[0] = Unit::new(id("sv8-38"), 0);
    g.seats[1].prizes.truncate(5);
    assert_eq!(g.factor(0, TheirPrizesAtMost(4)), 0);
    assert_eq!(g.factor(1, BehindOnPrizes), 0);
    g.seats[1].prizes.pop();
    assert_eq!(g.factor(0, TheirPrizesAtMost(4)), 1);
    assert_eq!(g.factor(0, BehindOnPrizes), 1);
    g.seats[1].discard = vec![id("sv5-162"), id("sve-1"), id("me3-72")];
    assert_eq!(g.factor(0, TheirItemsInDiscard), 1);
    assert_eq!(g.factor(0, TheirEnergyCardsInDiscard), 2);
    assert_eq!(g.factor(0, TheirBasicEnergyInDiscard), 1);
    assert_eq!(g.factor(1, OurEnergyCardsInDiscard), 2);
}

#[test]
fn unknown_clauses_and_untrusted_names_fail_closed() {
    for text in [
        "If your opponent has 200 or fewer Prize cards remaining, this attack does 90 more damage.",
        "If your opponent has -1 or fewer Prize cards remaining, this attack does 90 more damage.",
        "If this Pokémon has any Lightning Energy attached, this attack does 80 more damage. Draw a card.",
        "If your opponent's Active Pokémon is Poisoned and Burned, this attack does 20 more damage.",
        "If Arbitrary Name is on your Bench, this attack does 90 more damage.",
        "如果自己的备战区中有「铁哑铃」「未知」的话，则追加造成150伤害。",
        "追加造成这只宝可梦身上附着的【未知】能量数量×30伤害。",
    ] {
        assert_eq!(scalar(text,"10+"),None,"{text}");
    }
}

#[test]
fn traits_count_live_affiliations_and_discarded_non_pokemon_cards() {
    let mut g = zh_fixture();
    let mut partner = Unit::new(zh("cn-eaabfed8eaa785a5"), 0);
    partner.energy = vec![zh("夜光能量")];
    g.seats[0].field.push(partner);
    g.seats[0].field[0].energy = vec![zh("基本雷能量"); 2];
    assert_eq!(
        g.factor(0, OurAffiliatedEnergy("奇树的", "Iono", Element::Lightning)),
        1
    );
    g.seats[0].discard = vec![zh("驱劲能量 古代"), zh("基本火能量")];
    assert_eq!(g.factor(0, OurAncientDiscard), 1);
    assert_eq!(g.factor(0, TheirFuture), 0);
    g.seats[1]
        .field
        .push(Unit::new(zh("cn-55be5e6b6a509da5"), 0));
    assert_eq!(g.factor(0, TheirFuture), 1);
}
