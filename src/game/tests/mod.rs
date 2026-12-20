//! Shared English and Simplified Chinese game fixtures and scenario tests.
use super::*;
use std::sync::OnceLock;

mod ability;
mod ability_english;
mod core;
mod editions;
mod english;
mod expansion;
mod extra;
mod factor;
mod field;
mod greedy;
mod interaction;
mod link;
mod power;
mod scenario;
mod setup;
mod stress;
mod technique;
mod timing;
mod trainer_choices;

pub(crate) fn catalog() -> &'static Catalog {
    static C: OnceLock<Catalog> = OnceLock::new();
    C.get_or_init(|| Catalog::load("data/en.jsonl").unwrap())
}

pub(super) fn id(s: &str) -> Id {
    catalog().cards.iter().position(|c| c.id == s).unwrap()
}

fn turn_three<'a>(catalog: &'a Catalog, deck: &Deck, seed: u64) -> Game<'a> {
    let mut g = Game::new(catalog, [deck; 2], seed, 1024).unwrap();
    g.first = 0;
    g.actor = 0;
    g.turn = 3;
    g.phase = Phase::Main;
    g
}

pub(super) fn active_game<'a>(
    catalog: &'a Catalog,
    deck: &Deck,
    seed: u64,
    active: [Id; 2],
) -> Game<'a> {
    let mut g = turn_three(catalog, deck, seed);
    for (p, card) in g.seats.iter_mut().zip(active) {
        p.field.push(Unit::new(card, 0));
        p.prizes = p.deck.split_off(54);
    }
    g
}

pub(super) fn fixture() -> Game<'static> {
    let deck: Deck = serde_json::from_str(include_str!("../../../decks/en-fire.json")).unwrap();
    active_game(catalog(), &deck, 77, [id("sv5-44"), id("sv9-30")])
}

pub(crate) fn zh_catalog() -> &'static Catalog {
    static C: OnceLock<Catalog> = OnceLock::new();
    C.get_or_init(|| Catalog::load("data/zh-CN.jsonl").unwrap())
}

// Use a stable printing ID for Pokémon. Tools, Stadiums and Energy have unique names.
pub(super) fn zh(key: &str) -> Id {
    zh_catalog()
        .cards
        .iter()
        .position(|c| c.id == key || c.name == key)
        .unwrap_or_else(|| panic!("missing card {key}"))
}

pub(super) fn zh_fire() -> Deck {
    serde_json::from_str(include_str!("../../../decks/zh-CN-fire.json")).unwrap()
}

pub(super) fn zh_fixture() -> Game<'static> {
    let mut g = turn_three(zh_catalog(), &zh_fire(), 77);
    for seat in &mut g.seats {
        // Kangaskhan (130 HP, retreat 2) and Torkoal (130 HP, retreat 3).
        for key in ["cn-984053263ac7bde3", "cn-5db91ce5fd5bab76"] {
            let card = zh(key);
            let position = seat.deck.iter().position(|&v| v == card).unwrap();
            seat.deck.remove(position);
            seat.field.push(Unit::new(card, 0));
        }
        seat.prizes = seat.deck.split_off(seat.deck.len() - 6);
    }
    g
}

pub(super) fn en(key: &str) -> Unit {
    Unit::new(id(key), 0)
}

pub(super) fn cn(key: &str) -> Unit {
    Unit::new(zh(key), 0)
}

fn zh_stack(stack: &[&str]) -> Unit {
    let mut u = cn(stack[0]);
    u.stack.extend(stack[1..].iter().map(|key| zh(key)));
    u
}

// Pay each symbol with the first matching Basic Energy in this catalog.
fn armed(catalog: &Catalog, card: Id, attack: usize) -> Unit {
    let cards = &catalog.cards;
    let mut u = Unit::new(card, 0);
    for &e in &cards[card].stats().attacks[attack].cost {
        let matches_cost =
            |c: &Card| matches!(c.kind, Kind::Energy(k) if k == e || e == Element::Colorless);
        u.energy.push(cards.iter().position(matches_cost).unwrap());
    }
    u
}

pub(super) fn armed_cn(key: &str, attack: usize) -> Unit {
    armed(zh_catalog(), zh(key), attack)
}

pub(super) fn battle(key: &str, attack: usize) -> Game<'static> {
    let mut g = fixture();
    g.seats[0].field[0] = armed(g.catalog, id(key), attack);
    g
}

pub(super) fn owned(g: &Game<'_>, owner: usize) -> Vec<Id> {
    g.inventory().into_iter().nth(owner).unwrap()
}

pub(super) fn choose(g: &mut Game<'_>, f: impl Fn(&Action) -> bool) {
    let i = g
        .legal()
        .iter()
        .position(f)
        .expect("action should be legal");
    g.step(i).unwrap();
}

fn action_index(choices: &[Action], action: Action) -> usize {
    choices
        .iter()
        .position(|a| a == &action)
        .unwrap_or_else(|| panic!("missing {action:?} among {choices:?}"))
}

pub(super) fn act(g: &mut Game<'_>, action: Action) {
    g.step(action_index(&g.legal(), action)).unwrap();
}

pub(super) fn announce(g: &mut Game<'_>, which: usize) {
    choose(
        g,
        |a| matches!(a, Action::Attack { attack, .. } if *attack == which),
    )
}

fn use_power(g: &mut Game<'_>, slot: usize) {
    choose(
        g,
        |a| matches!(a, Action::Power { slot: i, .. } if *i == slot),
    )
}

pub(super) fn resolve(g: &mut Game<'_>, slot: usize, index: usize) {
    act(g, Action::Resolve { slot, index })
}

pub(super) fn end(g: &mut Game<'_>) {
    act(g, Action::End)
}

pub(super) fn skip(g: &mut Game<'_>) {
    act(g, Action::Skip)
}

fn attack_action(attack: usize) -> Action {
    Action::Attack {
        attack,
        discard: vec![],
    }
}

fn power_action(slot: usize) -> Action {
    Action::Power {
        slot,
        source: 0,
        target: 0,
        index: 0,
        count: 0,
    }
}
