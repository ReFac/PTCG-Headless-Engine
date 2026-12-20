//! Open-decklist inputs in the acting player's frame. Rows are positional.
//!
//! 0 turn/resources and resolution phase, 1 own hand, 2/3 registrations,
//! 4/5 discard piles, 6/7 fields, 8 attack pressure (two half rows). Pairs
//! are always actor first. Rows 9/10/11 encode the rival hand's expected
//! counts, peak per-card presence probability and peak binary uncertainty.
//! Rows 12..16 are reserved for the caller's visible-history encoder.
//!
//! Only the visible observation, open registrations, public reveals and the
//! conditional hand model are available here. No physical deck order, card
//! index, name hash, ranking, game seed or hidden label is an input.
use super::{features, hand::HandNet};
use crate::{
    cards::{Card, Kind, Trainer as T},
    game::{
        items::{program::Instruction as P, Item as I},
        Observation, Phase, Unit,
    },
    special, Game,
};

pub const TOKENS: usize = 16;
pub const DIM: usize = 32;
type Row = [f32; DIM];

// Multi-label roles in the same feature order for every card zone. The last
// ten slots follow Element's order, sharing a type between a Pokémon and the
// corresponding basic Energy. Roles use compiled effects instead of strings.
#[repr(u32)]
#[derive(Clone, Copy)]
enum Role {
    Basic,
    Evolution,
    EvolutionTargetInPlay,
    Ability,
    MultiPrize,
    Energy,
    SpecialEnergy,
    Supporter,
    Item,
    Tool,
    Stadium,
    Ace,
    Search,
    Draw,
    Gust,
    DisruptHand,
    Switch,
    Accelerate,
    Candy,
    BonusPrize,
    Recovery,
    EnergyRemoval,
}
fn bit(role: Role) -> u32 {
    1 << role as u32
}
pub(super) fn roles(cards: &[Card], id: usize, field: &[Unit]) -> u32 {
    use Role::*;
    let c = &cards[id];
    let mut mask = if c.ace() { bit(Ace) } else { 0 };
    match &c.kind {
        Kind::Pokemon(s) => {
            mask |= bit(if s.printed_basic { Basic } else { Evolution })
                | (1 << (22 + s.element as u32));
            if s.power.is_some() {
                mask |= bit(Ability);
            }
            if s.prizes > 1 {
                mask |= bit(MultiPrize);
            }
            if s.evolves_from
                .as_ref()
                .is_some_and(|from| field.iter().any(|u| *from == cards[u.top()].name))
            {
                mask |= bit(EvolutionTargetInPlay);
            }
        }
        Kind::Energy(e) => mask |= bit(Energy) | (1 << (22 + *e as u32)),
        Kind::Special(s) => {
            mask |= bit(Energy) | bit(SpecialEnergy);
            if *s == special::Special::Jet {
                mask |= bit(Switch);
            }
        }
        Kind::Stadium(_) => mask |= bit(Stadium),
        Kind::Tool(_) => mask |= bit(Tool),
        Kind::Trainer(t) => {
            mask |= bit(if t.supporter() { Supporter } else { Item });
            if t.searches() {
                mask |= bit(Search);
            }
            mask |= match t {
                T::Boss | T::CounterCatcher | T::Catcher | T::Extra(I::Program(P::Lisia)) => {
                    bit(Gust)
                }
                T::Prime => bit(Gust) | bit(Switch),
                T::Switch | T::Turo | T::Extra(I::Program(P::Penny | P::Cyclone | P::Surfer)) => {
                    bit(Switch)
                }
                T::Iono | T::Judge | T::Extra(I::Program(P::Stamp | P::Archer)) => {
                    bit(DisruptHand) | bit(Draw)
                }
                T::Extra(I::Program(P::RedCard | P::Xerosic | P::Eri | P::Ortega)) => {
                    bit(DisruptHand)
                }
                T::Lillie
                | T::Draw3
                | T::Research
                | T::Carmine
                | T::Extra(I::Program(P::Morty | P::Lacey | P::Katy | P::Grusha)) => bit(Draw),
                T::Candy => bit(Candy),
                T::Arven
                | T::Vessel
                | T::BoxSearch
                | T::Hilda
                | T::Extra(
                    I::Orb
                    | I::Pro
                    | I::Pokegear
                    | I::Colress
                    | I::Trolley
                    | I::Codebreaking
                    | I::Program(P::Master | P::Great | P::MegaSignal | P::Dawn),
                ) => bit(Search),
                T::Generator
                | T::EnergySwitch
                | T::Extra(I::Trumpet | I::Program(P::Geeta | P::Janine | P::Patch | P::Elixir)) => {
                    bit(Accelerate)
                }
                T::Extra(I::Crispin) => bit(Accelerate) | bit(Search),
                T::Extra(I::Sada | I::Program(P::Mela)) => bit(Accelerate) | bit(Draw),
                T::Extra(I::Briar) => bit(BonusPrize),
                T::Rod
                | T::Stretcher
                | T::Extra(I::Retrieval | I::Program(P::MaxRod | P::Recycler | P::Retrieval)) => {
                    bit(Recovery)
                }
                T::Hammer | T::Extra(I::Program(P::Enhanced | P::Giacomo | P::Grunt)) => {
                    bit(EnergyRemoval)
                }
                _ => 0,
            };
        }
    }
    mask
}

fn each_role(mut mask: u32, mut f: impl FnMut(usize)) {
    while mask != 0 {
        f(mask.trailing_zeros() as usize);
        mask &= mask - 1;
    }
}

fn zone(cards: &[Card], ids: &[usize], field: &[Unit], scale: f32) -> Row {
    let mut row = [0.; DIM];
    for &id in ids {
        each_role(roles(cards, id, field), |i| row[i] += scale);
    }
    row
}

// Damage and costs are descriptors, not a second implementation of legality.
// Use the engine's cost and damage quotes when available. For other units
// measure printed attacks with the public energy supply and special values.
fn pressure(cards: &[Card], o: &Observation<'_>, side: usize, x: &mut [f32]) {
    let board = &o.boards[side];
    let rival = &o.boards[1 - side];
    let active = (!rival.needs_promotion)
        .then(|| rival.field.first())
        .flatten();
    let hp = active.map(|u| o.max_hp[1 - side][0].saturating_sub(u.damage));
    for (i, u) in board.field.iter().enumerate() {
        let bench = i > 0 || board.needs_promotion;
        let s = cards[u.top()].stats();
        let holder = features::holder(cards, o, side, u);
        let quote = !bench && side == o.actor;
        let mut ready = 0;
        let mut close = 0;
        let mut need = usize::MAX;
        for (j, m) in s.attacks.iter().enumerate() {
            let info = if quote { o.attack_info.get(j) } else { None };
            let missing = info.map_or_else(
                || special::missing_for(cards, &u.energy, &m.cost, holder),
                |q| q.missing,
            );
            let damage = info.and_then(|q| q.scaled_damage).unwrap_or(m.damage);
            need = need.min(missing);
            if missing == 0 {
                ready = ready.max(damage);
            }
            if missing <= 1 {
                close = close.max(damage);
            }
        }
        let weak = active.is_some_and(|v| cards[v.top()].stats().weakness == Some(s.element));
        if !bench {
            x[0] = need.min(5) as f32 / 5.;
            x[1] = ready as f32 / 300.;
            x[2] = close as f32 / 300.;
            x[3] = f32::from(weak);
            x[4] = f32::from(hp.is_some_and(|n| n > 0 && ready >= n));
            x[5] = f32::from(hp.is_some_and(|n| n > 0 && close >= n));
            x[6] = f32::from(s.prizes >= rival.prize_count && rival.prize_count > 0);
            x[7] = f32::from(u.entered == o.turn);
        } else {
            x[8] = x[8].max(ready as f32 / 300.);
            x[9] = x[9].max(close as f32 / 300.);
            x[10] += f32::from(weak && need <= 1) / 4.;
            x[11] += f32::from(need <= 1) / 4.;
            x[12] += f32::from(s.prizes > 1) / 4.;
            x[13] += f32::from(s.prizes >= rival.prize_count && rival.prize_count > 0) / 4.;
            x[14] += f32::from(o.max_hp[side][i].saturating_sub(u.damage) <= 100) / 4.;
            x[15] += f32::from(u.damage > 0) / 4.;
        }
    }
}

/// Encode an open-list bot decision. When the hand prior is disabled or not
/// applicable (e.g. a pending inspection), only confirmed cards are encoded.
pub fn encode(g: &Game<'_>, hand: Option<&HandNet>) -> [[f32; DIM]; TOKENS] {
    let o = g.observe();
    encode_view(g, &o, &features::state(&g.catalog().cards, &o), hand)
}

/// Reuse the same actor's observation and raw state within a single decision.
pub(super) fn encode_view(
    g: &Game<'_>,
    o: &Observation<'_>,
    base: &[f32; features::STATE],
    hand: Option<&HandNet>,
) -> [[f32; DIM]; TOKENS] {
    let mut out = [[0.; DIM]; TOKENS];
    let cards = &g.catalog().cards;
    let lists = g.public_decklists();
    let a = o.actor;
    let other = 1 - a;
    out[0][..16].copy_from_slice(&base[..16]);
    out[0][16..24].copy_from_slice(&[
        f32::from(o.phase == Phase::Main),
        f32::from(o.phase == Phase::Promote),
        f32::from(o.phase == Phase::Resolve),
        f32::from(o.phase == Phase::Search),
        f32::from(o.briar),
        f32::from(o.karate),
        f32::from(o.stadium_partner.is_some()),
        o.check_effects.len() as f32 / 4.,
    ]);
    out[1] = zone(cards, o.hand, o.boards[a].field, 0.25);
    for (j, side) in [a, other].into_iter().enumerate() {
        let b = &o.boards[side];
        let k = 24 + j * 3;
        out[0][k] = b.face_up_prizes.len() as f32 / 6.;
        out[0][k + 1] = f32::from(b.needs_promotion);
        out[0][k + 2] = b.field_limit.saturating_sub(b.field.len()) as f32 / 6.;
        out[2 + j] = zone(cards, lists[side], b.field, 1. / 16.);
        out[4 + j] = zone(cards, b.discard, b.field, 1. / 8.);
        let start = 24 + j * 20;
        out[6 + j][..20].copy_from_slice(&base[start..start + 20]);
        if let Some(u) = b.field.first().filter(|_| !b.needs_promotion) {
            let s = cards[u.top()].stats();
            out[6 + j][20] = f32::from(s.tera);
            out[6 + j][21] = f32::from(s.has_rule_box);
            out[6 + j][22 + s.element as usize] = 1.;
        }
        pressure(cards, o, side, &mut out[8][j * 16..(j + 1) * 16]);
    }
    let field = o.boards[other].field;
    let estimates = hand.and_then(|h| h.estimate_hand(g));
    if let Some(rows) = estimates {
        out[0][30] = 1.;
        for e in rows {
            let p = e.probability;
            out[0][31] += e.confirmed as f32 / 8.;
            each_role(roles(cards, e.card, field), |i| {
                out[9][i] += 0.25 * e.expected;
                // Multiple identities can share a role. Never add or multiply
                // their presence probabilities as if mutually independent.
                out[10][i] = out[10][i].max(p);
                out[11][i] = out[11][i].max(4. * p * (1. - p));
            });
        }
    } else {
        let known = if !o.inspected_hand.is_empty() {
            &o.inspected_hand[..]
        } else {
            g.revealed_hand()
        };
        out[0][31] = known.len() as f32 / 8.;
        out[9] = zone(cards, known, field, 0.25);
        out[10] = out[9].map(|v| f32::from(v > 0.));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        game::tests::{catalog, zh_catalog},
        Action, Deck,
    };
    use rand::SeedableRng;
    use rand_chacha::ChaCha8Rng;

    // Real registrations from each region. The hand model has never seen
    // either of the two English lists during training.
    fn fixture(zh: bool) -> (Game<'static>, HandNet) {
        let (c, d0, d1, net) = if zh {
            (
                zh_catalog(),
                include_str!("../../decks/fuzhou/01.json"),
                include_str!("../../decks/fuzhou/04.json"),
                include_str!("../../models/registered/hand-zh-CN.json"),
            )
        } else {
            (
                catalog(),
                include_str!("../../decks/en-event/01.json"),
                include_str!("../../decks/en-event/04.json"),
                include_str!("../../models/registered/hand-en.json"),
            )
        };
        let decks = [d0, d1].map(|s| serde_json::from_str::<Deck>(s).unwrap());
        let g = Game::new(c, decks.each_ref(), 171, 1024).unwrap();
        (g, serde_json::from_str(net).unwrap())
    }

    fn start(g: &mut Game<'_>) {
        while g.turn() == 0 {
            let idx = g
                .legal()
                .iter()
                .position(|a| *a == Action::Ready)
                .unwrap_or(0);
            g.step(idx).unwrap();
        }
        // After the first pass the rival had a chance to use part of its
        // opening hand. Check actual learned weights, not just a fresh deal.
        let end = g.legal().iter().position(|a| *a == Action::End).unwrap();
        g.step(end).unwrap();
        assert!(g.retention_slots().is_some());
    }

    fn copies(row: &Row) -> f32 {
        use Role::*;
        [Basic, Evolution, Energy, Supporter, Item, Tool, Stadium]
            .into_iter()
            .map(|r| row[r as usize])
            .sum()
    }

    #[test]
    fn distilled_inputs_match_the_separate_encoders_bit_for_bit() {
        use crate::{
            library::project_root,
            neural::{DeckPlan, Master},
            Catalog,
        };
        let path = project_root().join("models/registered/transfer.bin");
        for (region, text) in [
            ("zh-CN", include_str!("../../decks/fuzhou/04.json")),
            ("en", include_str!("../../decks/en-event/04.json")),
        ] {
            let c = Catalog::standard(region, Default::default()).unwrap();
            let deck: Deck = serde_json::from_str(text).unwrap();
            let mut g = Game::new(&c, [&deck; 2], 171, 1024).unwrap();
            let mut model = Master::load_transfer(&path, &c).unwrap();
            start(&mut g);
            let o = g.observe();
            let plan = DeckPlan::for_actor(&g);
            let mut rows = encode(&g, None);
            g.encode_recent(&mut rows[12..]);
            for transfer in [true, false] {
                if !transfer {
                    model.shared = None;
                }
                let old = model.leaf(&g.catalog().cards, &o, &plan);
                let x = model.leaf_inputs(&g);
                assert_eq!(x[0].to_bits(), old.to_bits());
                assert!(x[1..]
                    .iter()
                    .zip(rows.as_flattened())
                    .all(|(a, b)| a.to_bits() == b.to_bits()));
            }
        }
    }

    #[test]
    fn setup_is_masked_and_hand_belief_preserves_copy_mass() {
        for zh in [true, false] {
            let (mut g, net) = fixture(zh);
            let setup = encode(&g, Some(&net));
            assert_eq!(setup[0][30], 0.);
            assert_eq!(setup[9..12], [[0.; DIM]; 3]);
            start(&mut g);
            let o = g.observe();
            let x = encode(&g, Some(&net));
            assert!(x.iter().flatten().all(|v| v.is_finite()));
            assert_eq!(x[0][30], 1.);
            assert_eq!(copies(&x[1]) * 4., o.hand.len() as f32);
            for (j, side) in [o.actor, 1 - o.actor].into_iter().enumerate() {
                assert_eq!(copies(&x[2 + j]) * 16., 60.);
                assert_eq!(copies(&x[4 + j]) * 8., o.boards[side].discard.len() as f32);
                assert_eq!(x[6 + j][22..].iter().sum::<f32>(), 1.);
            }
            assert!((copies(&x[9]) * 4. - o.boards[1 - o.actor].hand_count as f32).abs() < 1e-4);
            assert!(x[10..12].iter().flatten().all(|p| (0.0..=1.0).contains(p)));
            assert!(x[11].iter().any(|&p| p > 0.));
            assert_eq!(x[12..], [[0.; DIM]; 4]);
            let ablated = encode(&g, None);
            assert_eq!(ablated[0][30], 0.);
            assert_eq!(ablated[1..9], x[1..9]);
            assert_eq!(copies(&ablated[9]) * 4., g.revealed_hand().len() as f32);
            assert_eq!(ablated[11], [0.; DIM]);
        }
    }

    #[test]
    fn same_actor_view_is_invariant_to_concealed_worlds() {
        for zh in [false, true] {
            let (mut g, net) = fixture(zh);
            start(&mut g);
            let mut rng = ChaCha8Rng::seed_from_u64(892);
            let x = encode(&g, Some(&net));
            for _ in 0..24 {
                // Resample face-down prizes, rival hand, draw piles and PRNG.
                let world = g.sample_world(&mut rng).unwrap();
                assert_eq!(x, encode(&world, Some(&net)));
            }
        }
    }

    #[test]
    fn public_reveals_survive_while_resolving_a_choice() {
        use crate::neural::{Master, TurnGuard};
        for zh in [false, true] {
            let (mut g, net) = fixture(zh);
            let mut guard = TurnGuard::default();
            let mut seen = false;
            while g.outcome().is_none() {
                let o = g.observe();
                if !g.revealed_hand().is_empty() && o.inspected_hand.is_empty() {
                    let fallback = encode(&g, None);
                    let shown = zone(
                        &g.catalog().cards,
                        g.revealed_hand(),
                        o.boards[1 - o.actor].field,
                        0.25,
                    );
                    assert_eq!(fallback[9], shown);
                    let x = encode(&g, Some(&net));
                    for (i, &confirmed) in shown.iter().enumerate() {
                        if confirmed > 0. {
                            assert!(x[9][i] >= confirmed);
                            assert_eq!(x[10][i], 1.);
                        }
                    }
                    if o.pending.is_some() {
                        assert_eq!(x, fallback);
                        seen = true;
                        break;
                    }
                }
                let chosen = guard.check(&g, Master::demonstrate(&g));
                g.step(chosen).unwrap();
            }
            assert!(seen);
        }
    }

    #[test]
    fn gust_is_a_peak_of_single_card_marginals_not_their_sum() {
        for zh in [false, true] {
            let (mut g, net) = fixture(zh);
            start(&mut g);
            let x = encode(&g, Some(&net));
            let mut copies = 0.;
            let mut peak = 0f32;
            let mut uncertainty = 0f32;
            for row in net.estimate_hand(&g).unwrap() {
                if matches!(
                    g.catalog().cards[row.card].kind,
                    Kind::Trainer(
                        T::Boss
                            | T::Prime
                            | T::Catcher
                            | T::CounterCatcher
                            | T::Extra(I::Program(P::Lisia))
                    )
                ) {
                    copies += row.expected;
                    peak = peak.max(row.probability);
                    uncertainty = uncertainty.max(4. * row.probability * (1. - row.probability));
                }
            }
            let slot = Role::Gust as usize;
            assert!(copies > 0.);
            assert_eq!(x[9][slot] * 4., copies);
            assert_eq!(x[10][slot], peak);
            assert_eq!(x[11][slot], uncertainty);
        }
    }
}
