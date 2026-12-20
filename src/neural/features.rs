//! Fixed-width public observations and legal action descriptors. Card IDs are
//! passed separately to the learned embeddings. No deck order or seed is used.
use crate::{
    cards::{Card, Effect, Kind, Trainer},
    game::{
        extra::Follow as F,
        items::{Item, Selection},
        Observation, Pending, Unit,
    },
    links::Link as L,
    mechanics::Power as P,
    special::{self, Holder},
    Action,
};

pub const STATE: usize = 64;
pub const ACTION: usize = 64;

fn flag(b: bool) -> f32 {
    u8::from(b) as f32
}

pub(super) fn holder(cards: &[Card], o: &Observation<'_>, side: usize, unit: &Unit) -> Holder {
    let b = &o.boards[side];
    Holder::new(
        &cards[unit.top()],
        b.prize_count > o.boards[1 - side].prize_count,
    )
    .with_growth(b.active_powers.contains(&Some(P::Link(L::WildGrowth))))
}

fn category(c: &Card) -> usize {
    match &c.kind {
        Kind::Pokemon(s) => usize::from(!s.printed_basic),
        Kind::Energy(_) => 2,
        Kind::Special(_) => 3,
        Kind::Trainer(t) if t.supporter() => 4,
        Kind::Trainer(_) => 5,
        Kind::Tool(_) => 6,
        Kind::Stadium(_) => 7,
    }
}

pub fn state(cards: &[Card], o: &Observation<'_>) -> [f32; STATE] {
    let mut x = [0.; STATE];
    let a = o.actor;
    x[..16].copy_from_slice(&[
        (o.turn as f32 / 20.).min(2.),
        flag(o.first == Some(a)),
        flag(o.attached),
        flag(o.supported),
        flag(o.retreated),
        flag(o.stadium.is_some()),
        flag(o.stadium_used),
        flag(o.stadium_played),
        flag(o.turn <= 2),
        flag(o.search.is_some()),
        flag(o.pending.is_some()),
        flag(o.turn == 0),
        o.drawn_this_turn.len() as f32 / 6.,
        o.played_this_turn.len() as f32 / 6.,
        flag(o.attack_info.iter().any(|m| m.missing == 0)),
        (o.boards[1 - a].prize_count as f32 - o.boards[a].prize_count as f32) / 6.,
    ]);
    for &id in o.hand {
        x[16 + category(&cards[id])] += 0.25;
    }
    for (k, side) in [a, 1 - a].into_iter().enumerate() {
        let b = &o.boards[side];
        let y = &mut x[24 + 20 * k..44 + 20 * k];
        y[0] = b.prize_count as f32 / 6.;
        y[1] = b.hand_count as f32 / 8.;
        y[2] = b.deck_count as f32 / 50.;
        y[3] = b.field.len() as f32 / 6.;
        y[4] = b.retreat_cost.unwrap_or_default() as f32 / 4.;
        y[5] = flag(o.turn > 0 && b.item_lock_until >= o.turn);
        y[6] = b
            .discard
            .iter()
            .filter(|&&i| matches!(cards[i].kind, Kind::Energy(_)))
            .count() as f32
            / 8.;
        for (i, u) in b.field.iter().enumerate() {
            let s = cards[u.top()].stats();
            let hp = o.max_hp[side][i].saturating_sub(u.damage) as f32 / 300.;
            let h = holder(cards, o, side, u);
            let units = special::total_units(cards, &u.energy, h) as f32 / 4.;
            let ready = if i == 0 && side == a && !o.attack_info.is_empty() {
                o.attack_info.iter().any(|m| m.missing == 0)
            } else {
                s.attacks
                    .iter()
                    .any(|m| special::missing_for(cards, &u.energy, &m.cost, h) == 0)
            };
            if i == 0 {
                y[7] = hp;
                y[8] = u.damage as f32 / 300.;
                y[9] = units;
                y[10] = flag(ready);
                y[11] = s.prizes as f32 / 3.;
                y[12] = flag(u.status.special.is_some() || u.status.poisoned || u.status.burned);
                y[13] = flag(u.tool.is_some());
                y[14] = flag(
                    o.boards[1 - side]
                        .field
                        .first()
                        .is_some_and(|v| s.weakness == Some(cards[v.top()].stats().element)),
                );
            } else {
                y[15] += hp / 5.;
                y[16] += units / 3.;
                y[17] += flag(ready) / 3.;
            }
            y[18] += flag(b.active_powers.get(i).is_some_and(Option::is_some) && !u.used) / 4.;
            y[19] += flag(s.prizes > 1) / 4.;
        }
    }
    x
}

type Ids = [Option<usize>; 4];

// Primary card, source, target, and payment. For multi-card payments all
// remaining slots can carry costs. Opaque branch numbers are never card IDs.
pub fn ids(cards: &[Card], o: &Observation<'_>, action: &Action) -> Ids {
    use Action::*;
    let p = &o.boards[o.actor];
    let q = &o.boards[1 - o.actor];
    let own = |i: usize| p.field.get(i).map(Unit::top);
    let foe = |i: usize| q.field.get(i).map(Unit::top);
    let h = |i: usize| o.hand.get(i).copied();
    let energy = |slot: usize, i: usize| p.field.get(slot)?.energy.get(i).copied();
    let n = None;
    match *action {
        Place { hand } | Stadium { hand } => [h(hand), n, n, n],
        PairStadium { left, right } => [h(left), h(right), n, n],
        UseStadium => [o.stadium.map(|(_, i)| i), o.stadium_partner, n, n],
        Pick { card } => [Some(card), n, n, n],
        Evolve { hand, slot } | Equip { hand, slot } | Attach { hand, slot } => {
            [h(hand), n, own(slot), n]
        }
        Dismiss { slot } | Promote { slot } => [own(slot), n, n, n],
        Retreat { slot, ref pay } => [
            own(0),
            n,
            own(slot),
            pay.first().and_then(|&i| energy(0, i)),
        ],
        Machine => [p.field.first().and_then(|u| u.tool), own(0), foe(0), n],
        Ultra {
            hand,
            discard: [i, j],
        } => [h(hand), n, h(i), h(j)],
        Attack { ref discard, .. } | Copy { ref discard, .. } | Borrow { ref discard, .. } => {
            let (card, slot) = match *action {
                Copy { .. } => (foe(0), 0),
                Borrow { source, slot, .. } => (Some(source), slot),
                _ => (own(0), 0),
            };
            [
                card,
                own(slot),
                foe(0),
                discard.first().and_then(|&i| energy(slot, i)),
            ]
        }
        Play {
            hand,
            target,
            source,
            energy: i,
        } => {
            let card = h(hand);
            let cost = |x: usize| x.checked_add(usize::from(x >= hand)).and_then(h);
            use Trainer::*;
            let [src, dst, pay] = match card.and_then(|id| cards.get(id)).map(|c| &c.kind) {
                Some(Kind::Trainer(t)) => match t {
                    Boss | Catcher | CounterCatcher | Prime => [own(source), foe(target), n],
                    Hammer => [
                        n,
                        foe(target),
                        q.field.get(target).and_then(|u| u.energy.get(i)).copied(),
                    ],
                    Candy => [cost(source), own(target), n],
                    EnergySwitch => [own(source), own(target), energy(source, i)],
                    Switch | Potion | Nurse | Turo => [n, own(target), n],
                    Stretcher => [n, p.discard.get(target).copied(), n],
                    Vessel => [n, n, cost(target)],
                    BoxSearch => [cost(target), cost(source), cost(i)],
                    Extra(Item::Retrieval) => [n, cost(target), cost(source)],
                    _ => [n; 3],
                },
                _ => [n; 3],
            };
            [card, src, dst, pay]
        }
        Power {
            slot,
            source,
            target,
            index,
            ..
        } => {
            let skill = p.active_powers.get(slot).copied().flatten();
            let [src, dst, pay] = match skill {
                Some(P::Transfer | P::Link(L::SolarTransfer)) => {
                    [own(source), own(target), energy(source, index)]
                }
                Some(P::MoveDamage) => [own(source), foe(target), n],
                Some(
                    P::Bomb
                    | P::Link(
                        L::MysteriousComet
                        | L::Bouquet
                        | L::Teaser
                        | L::PrimalWing
                        | L::MortalShuriken,
                    ),
                ) => [n, foe(target), n],
                Some(
                    P::Embrace
                    | P::Link(
                        L::Dynamo
                        | L::Generator
                        | L::RockHeal
                        | L::Charge
                        | L::SeethingSpirit
                        | L::MagneticAbsorption,
                    ),
                ) => [n, own(target), p.discard.get(index).copied()],
                Some(
                    P::Teal
                    | P::Link(
                        L::FireFlow
                        | L::WaterFlow
                        | L::ElectricFlow
                        | L::StoneArms
                        | L::HandCharge
                        | L::PsyDraw
                        | L::Trio
                        | L::TherapyAttach
                        | L::ExcitedTurbo
                        | L::LethargicCharge
                        | L::SpitefulEvolution
                        | L::BuddyBoost
                        | L::RipeningCharge,
                    ),
                ) => [n, own(target), h(index)],
                Some(
                    P::Motor
                    | P::Link(
                        L::Cycle
                        | L::BurnCost
                        | L::Materials
                        | L::Trade
                        | L::FlaringMagic
                        | L::DrawToFive
                        | L::SwapTop,
                    ),
                ) => [n, n, h(index)],
                Some(P::Link(L::Reconstruction)) => [n, h(target), h(index)],
                Some(P::Link(L::RecoverSmall)) => [n, p.discard.get(index).copied(), n],
                Some(P::Link(L::StrangeBehavior | L::RocketBrain)) => [own(index), own(target), n],
                Some(P::Link(l @ (L::FireOff | L::BubbleGathering | L::WashOut))) => [
                    own(target),
                    own(if l == L::BubbleGathering { slot } else { 0 }),
                    energy(target, index),
                ],
                Some(
                    P::FirstAid(_)
                    | P::Link(
                        L::GrassHeal
                        | L::NightGate
                        | L::Torrent
                        | L::Freedom
                        | L::Chains
                        | L::Showtime
                        | L::SoothingFlower
                        | L::ExcitedHeal
                        | L::GoldenFlame,
                    ),
                ) => [n, own(target), n],
                _ => [n; 3],
            };
            [own(slot), src, dst, pay]
        }
        Resolve { slot, index } => {
            use Pending::*;
            let d = p.discard.get(index).copied();
            let top = o.visible_top.get(index).copied();
            let card = cards.get(index).map(|_| index);
            let (id, to) = match o.pending {
                Some(Claim { .. }) => (
                    p.face_up_prizes
                        .iter()
                        .find(|(i, _)| *i == index)
                        .map(|v| v.1),
                    n,
                ),
                Some(Snipe(_) | Arc(_) | Spread(_) | Shadow | Follow(F::Wave)) => (n, foe(slot)),
                Some(Hawk) => (foe(index), foe(slot)),
                Some(Blower) => (n, own(slot)),
                Some(Trim(s)) => (
                    n,
                    o.boards
                        .get(s)
                        .and_then(|b| b.field.get(slot))
                        .map(Unit::top),
                ),
                Some(Follow(F::HandFuel(..))) => (h(index), n),
                Some(Follow(F::HandCharge)) => (h(index), own(slot)),
                Some(Follow(F::Gather | F::BoardFuel(..))) => (energy(slot, index), own(slot)),
                Some(Share(_)) => (energy(0, index), own(slot)),
                Some(
                    MachineEvo(_)
                    | Turbo(_)
                    | Pump(..)
                    | FirePump(..)
                    | Item(Selection::CrispinAttach(_)),
                ) => (card, own(slot)),
                Some(
                    Charge(..)
                    | Magnet(_)
                    | Follow(F::FireRecycle(_))
                    | Item(Selection::Trumpet(_) | Selection::Sada(_)),
                ) => (d, own(slot)),
                Some(
                    Ash(_) | City(_) | Rod(_) | Restore(_) | Item(Selection::Retrieval { .. }),
                ) => (d, n),
                Some(
                    Generator(_)
                    | Ability(
                        L::MetalMaker
                        | L::TopThree
                        | L::TopDragon
                        | L::EvolveAttach
                        | L::FullBloom
                        | L::EnergizedSteps
                        | L::RulersRoar,
                        _,
                    ),
                ) => (top, own(slot)),
                Some(Attract | Recon | Item(Selection::Pokegear)) => (top, n),
                Some(Follow(F::Replace | F::Diverse(..)) | PsychicEnergy(_)) => (card, n),
                _ if o.searchable.contains(&index) || o.inspected_hand.contains(&index) => {
                    (card, n)
                }
                _ => (n, n),
            };
            [id, n, to, n]
        }
        First { .. } | Ready | Bonus { .. } | StopSearch | End | Skip => [n; 4],
    }
}

// Field target coordinates, calculated only when the context actually
// identifies the unit. This also distinguishes equally named damaged copies.
fn unit_features(x: &mut [f32], cards: &[Card], o: &Observation<'_>, side: usize, slot: usize) {
    let Some(u) = o.boards[side].field.get(slot) else {
        return;
    };
    let s = cards[u.top()].stats();
    let h = holder(cards, o, side, u);
    x[40] = flag(side != o.actor);
    x[41] = flag(slot == 0);
    x[42] = o.max_hp[side][slot].saturating_sub(u.damage) as f32 / 300.;
    x[43] = u.damage as f32 / 300.;
    x[44] = s.prizes as f32 / 3.;
    x[45] = special::total_units(cards, &u.energy, h) as f32 / 4.;
    x[46] = s
        .attacks
        .iter()
        .filter(|m| special::missing_for(cards, &u.energy, &m.cost, h) == 0)
        .map(|m| m.damage)
        .max()
        .unwrap_or(0) as f32
        / 250.;
    x[47] = flag(s.power.is_some());
}

fn attachment(x: &mut [f32], cards: &[Card], o: &Observation<'_>, slot: usize, id: usize) {
    let Some(u) = o.boards[o.actor].field.get(slot) else {
        return;
    };
    let h = holder(cards, o, o.actor, u);
    let mut after = [0; 61];
    if u.energy.len() >= after.len() {
        return;
    }
    after[..u.energy.len()].copy_from_slice(&u.energy);
    after[u.energy.len()] = id;
    let after = &after[..=u.energy.len()];
    let s = cards[u.top()].stats();
    for (i, m) in s.attacks.iter().enumerate() {
        let quote = o.attack_info.get(i).filter(|_| slot == 0);
        let (cost, discount) =
            quote.map_or((m.cost.as_slice(), 0), |q| (&q.cost[..], q.any_discount));
        let remaining =
            |e: &[usize]| special::missing_for(cards, e, cost, h).saturating_sub(discount);
        let before = quote.map_or_else(|| remaining(&u.energy), |q| q.missing);
        let now = remaining(after);
        x[55] = x[55].max(flag(now < before));
        x[56] = x[56].max(flag(now == 0 && before > 0));
        x[57] = x[57].max(flag(now == 1));
        if now == 0 {
            x[58] = x[58].max(m.damage as f32 / 250.);
        }
    }
    x[59] = flag(matches!(cards[id].kind,Kind::Energy(e) if e==s.element));
    x[60] = special::units(cards, id, h) as f32 / 3.;
}

// Observable estimates only. Coin effects use their expectation. Damage
// prevention, substitutions and final knockouts belong to the simulator.
fn attack(
    x: &mut [f32],
    cards: &[Card],
    o: &Observation<'_>,
    act: &Action,
    id: usize,
    index: usize,
) {
    let a = o.actor;
    let p = &o.boards[a];
    let q = &o.boards[1 - a];
    let (Some(u), Some(v)) = (p.field.first(), q.field.first()) else {
        return;
    };
    let Some(Kind::Pokemon(s)) = cards.get(id).map(|c| &c.kind) else {
        return;
    };
    let Some(m) = s.attacks.get(index) else {
        return;
    };
    let them = cards[v.top()].stats();
    let quote = o
        .attack_info
        .get(index)
        .filter(|_| matches!(act, Action::Attack { .. }));
    let mut d = quote.and_then(|x| x.scaled_damage).unwrap_or(m.damage) as f32;
    let energy = |side, unit: &Unit| {
        special::total_units(cards, &unit.energy, holder(cards, o, side, unit)) as f32
    };
    let basics = |zone: &[usize]| {
        zone.iter()
            .filter(|&&i| matches!(cards[i].kind, Kind::Energy(_)))
            .count() as f32
    };
    use Effect::*;
    match m.effect {
        HandFuel(n) => d = basics(o.hand) * n as f32,
        BoardFuel(n) => d = p.field.iter().map(|w| basics(&w.energy)).sum::<f32>() * n as f32,
        HandPower => d = 10. * o.hand.len() as f32,
        Storm => d += 50. * (6. - q.prize_count as f32),
        Ember => d += 30. * (6. - q.prize_count as f32),
        EnergyBoth => d += 30. * (energy(a, u) + energy(1 - a, v)),
        EnergyFoe => d += 20. * energy(1 - a, v),
        Moon => d += 20. * (p.field.len() + q.field.len() - 2) as f32,
        BenchScale(n) => d = (p.field.len() - 1) as f32 * n as f32,
        Volley(n) | Aim(n) => d = n as f32,
        Tail => d = 2. * u.damage as f32,
        EnergySnipe(n) => d = energy(a, u) * n as f32,
        CoinRequired => d *= 0.5,
        CoinBonus(n) => d += n as f32 * 0.5,
        FlipDamage(n, v) => d += n as f32 * v as f32 * 0.5,
        _ => {}
    }
    let weak = them.weakness == Some(cards[u.top()].stats().element);
    let resist = them.resistance == Some(cards[u.top()].stats().element);
    let estimate = d * (1. + flag(weak)) - flag(resist) * them.resistance_amount as f32;
    x[55] = m.damage as f32 / 250.;
    x[56] = d.min(1000.) / 250.;
    x[57] = flag(weak);
    x[58] = flag(resist);
    x[59] = flag(estimate >= o.max_hp[1 - a][0].saturating_sub(v.damage) as f32);
    x[60] = quote.map_or(m.cost.len(), |q| q.cost.len()) as f32 / 4.;
    x[61] = index as f32 / 3.;
    x[62] = flag(matches!(
        m.effect,
        Arc(_) | Splash(_) | Volley(_) | Spread | SpreadTwo | Snipe | Aim(_)
    ));
    x[63] = flag(matches!(
        m.effect,
        Discard(_) | DiscardAll | Recoil(_) | RecoilBurn(_) | SelfConfuse
    ));
}

pub fn action(cards: &[Card], o: &Observation<'_>, act: &Action) -> [f32; ACTION] {
    use Action::*;
    let mut x = [0.; ACTION];
    let a = o.actor;
    let p = &o.boards[a];
    let roles = ids(cards, o, act);
    if let Some(id) = roles[0] {
        let c = &cards[id];
        x[24 + category(c)] = 1.;
        x[32] = flag(c.ace());
        x[33] = flag(p.field.iter().any(|u| u.top() == id));
        if let Kind::Pokemon(s) = &c.kind {
            x[34] = s.hp as f32 / 300.;
            x[35] = s.prizes as f32 / 3.;
            x[36] = flag(s.power.is_some());
            x[37] = flag(s.attacks.iter().any(|m| m.cost.len() <= 1));
            x[38] = flag(
                p.field
                    .iter()
                    .any(|u| s.evolves_from.as_ref() == Some(&cards[u.top()].name)),
            );
            x[39]=flag(o.hand.iter().any(|&i|matches!(&cards[i].kind,Kind::Pokemon(t) if t.evolves_from.as_ref()==Some(&c.name))));
        }
    }
    let slot_features = |x: &mut [f32], slot| unit_features(x, cards, o, a, slot);
    let enemy = |x: &mut [f32], slot| unit_features(x, cards, o, 1 - a, slot);
    let kind = match *act {
        First { go_first } => {
            x[55] = flag(go_first);
            0
        }
        Place { .. } => {
            x[55] = flag(p.field.is_empty());
            1
        }
        Ready => 2,
        Bonus { draw } => {
            x[55] = draw as f32 / 5.;
            3
        }
        Promote { slot } => {
            slot_features(&mut x, slot);
            4
        }
        Retreat { slot, ref pay } => {
            slot_features(&mut x, slot);
            x[55] = pay.len() as f32 / 4.;
            5
        }
        Attach { slot, .. } => {
            slot_features(&mut x, slot);
            if let Some(id) = roles[0] {
                attachment(&mut x, cards, o, slot, id);
            }
            6
        }
        Evolve { slot, .. } => {
            slot_features(&mut x, slot);
            7
        }
        Play { target, .. } => {
            if let Some(Kind::Trainer(t)) = roles[0].map(|id| &cards[id].kind) {
                x[55] = flag(t.supporter());
                x[56] = flag(t.searches());
                x[57] = flag(t.to_bench());
                x[58] = flag(matches!(
                    t,
                    Trainer::Research
                        | Trainer::Lillie
                        | Trainer::Iono
                        | Trainer::Judge
                        | Trainer::Carmine
                        | Trainer::Draw3
                ));
                x[59] = flag(matches!(t, Trainer::Candy));
                match t {
                    Trainer::Boss
                    | Trainer::Catcher
                    | Trainer::CounterCatcher
                    | Trainer::Prime
                    | Trainer::Hammer => enemy(&mut x, target),
                    Trainer::Switch
                    | Trainer::Potion
                    | Trainer::Nurse
                    | Trainer::Turo
                    | Trainer::Candy
                    | Trainer::EnergySwitch => slot_features(&mut x, target),
                    _ => {}
                }
            }
            8
        }
        Ultra { .. } => {
            for &id in roles[2..].iter().flatten() {
                let c = &cards[id];
                x[48 + category(c)] += 0.5;
                x[56] += flag(c.ace());
                x[57] += flag(o.hand.iter().filter(|&&i| i == id).take(2).count() > 1) * 0.5;
                x[58] += flag(
                    matches!(&c.kind,Kind::Pokemon(s) if p.field.iter().any(|u|s.evolves_from.as_ref()==Some(&cards[u.top()].name))),
                ) * 0.5;
            }
            9
        }
        Stadium { .. } | PairStadium { .. } => 10,
        UseStadium => 11,
        Equip { slot, .. } => {
            slot_features(&mut x, slot);
            12
        }
        Attack { attack: i, .. } | Copy { attack: i, .. } | Borrow { attack: i, .. } => {
            enemy(&mut x, 0);
            if let Some(id) = roles[0] {
                attack(&mut x, cards, o, act, id, i);
            }
            match act {
                Attack { .. } => 13,
                Copy { .. } => 14,
                _ => 15,
            }
        }
        Machine => 16,
        Pick { .. } => 17,
        StopSearch => 18,
        Resolve { slot, index } => {
            if let Some(id) = roles[2] {
                let side = if matches!(
                    o.pending,
                    Some(
                        Pending::Snipe(_)
                            | Pending::Spread(_)
                            | Pending::Shadow
                            | Pending::Arc(_)
                            | Pending::Hawk
                            | Pending::Follow(F::Wave)
                    )
                ) {
                    1 - a
                } else {
                    a
                };
                if o.boards[side]
                    .field
                    .get(slot)
                    .is_some_and(|u| u.top() == id)
                {
                    unit_features(&mut x, cards, o, side, slot);
                }
            }
            if roles[0].is_none() && !matches!(o.pending, Some(Pending::Claim { .. })) {
                x[55] = slot.min(8) as f32 / 8.;
                x[56] = index.min(10) as f32 / 10.;
            }
            19
        }
        Skip => 20,
        End => 21,
        Dismiss { slot } => {
            slot_features(&mut x, slot);
            22
        }
        Power {
            slot,
            source,
            target,
            count,
            ..
        } => {
            let power = p.active_powers.get(slot).copied().flatten();
            if matches!(
                power,
                Some(
                    P::MoveDamage
                        | P::Bomb
                        | P::Link(
                            L::MysteriousComet
                                | L::Bouquet
                                | L::Teaser
                                | L::PrimalWing
                                | L::MortalShuriken
                        )
                )
            ) {
                enemy(&mut x, target);
            } else if roles[2].is_some() && power != Some(P::Link(L::Reconstruction)) {
                slot_features(&mut x, target);
            }
            x[55] = flag(slot == 0);
            x[56] = flag(source == 0);
            x[57] = flag(target == 0);
            x[58] = count.min(20) as f32 / 5.;
            x[59] = flag(roles[3].is_some());
            x[60] = flag(source > target);
            if let Some(u) = p.field.get(source) {
                x[61] = u.damage as f32 / 300.;
            }
            if let Some(id) =
                roles[3].filter(|&i| matches!(cards[i].kind, Kind::Energy(_) | Kind::Special(_)))
            {
                x[62]=flag(p.field.get(target).is_some_and(|u| matches!(cards[id].kind,Kind::Energy(e) if e==cards[u.top()].stats().element)));
            }
            23
        }
    };
    x[kind] = 1.;
    x
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Catalog, Deck, Game};
    use rand::{Rng, SeedableRng};
    use rand_chacha::ChaCha8Rng;

    #[test]
    fn discard_pairs_are_distinct_and_unrevealed_prizes_have_no_id() {
        let c = Catalog::standard("zh-CN", Default::default()).unwrap();
        let deck: Deck = serde_json::from_str(include_str!("../../decks/fuzhou/05.json")).unwrap();
        let game = Game::new(&c, [&deck, &deck], 1, 1024).unwrap();
        let mut view = game.observe();
        let cards = &c.cards;
        let ball = cards
            .iter()
            .position(|c| matches!(c.kind, Kind::Trainer(Trainer::UltraBall)))
            .unwrap();
        let basic = cards.iter().position(Card::basic).unwrap();
        let energy = cards
            .iter()
            .position(|c| matches!(c.kind, Kind::Energy(_)))
            .unwrap();
        let supporter = cards
            .iter()
            .position(|c| matches!(c.kind,Kind::Trainer(t) if t.supporter()))
            .unwrap();
        let hand = [ball, basic, energy, supporter];
        view.hand = &hand;
        let pay = |i| Action::Ultra {
            hand: 0,
            discard: [1, i],
        };
        assert_eq!(
            ids(cards, &view, &pay(2)),
            [Some(ball), None, Some(basic), Some(energy)]
        );
        assert_eq!(
            ids(cards, &view, &pay(3)),
            [Some(ball), None, Some(basic), Some(supporter)]
        );
        assert_ne!(action(cards, &view, &pay(2)), action(cards, &view, &pay(3)));
        view.pending = Some(Pending::Claim {
            remaining: 1,
            selected: 0,
        });
        let pick = |index| Action::Resolve { slot: 0, index };
        assert_eq!(ids(cards, &view, &pick(3)), [None; 4]);
        assert_eq!(
            action(cards, &view, &pick(3)),
            action(cards, &view, &pick(1))
        );
        view.boards[view.actor].face_up_prizes.push((3, basic));
        assert_eq!(ids(cards, &view, &pick(3))[0], Some(basic));
        assert_eq!(ids(cards, &view, &pick(1)), [None; 4]);
    }

    #[test]
    fn legal_choices_are_finite_throughout_full_games() {
        let c = Catalog::standard("zh-CN", Default::default()).unwrap();
        let decks: [Deck; 2] = [
            include_str!("../../decks/fuzhou/05.json"),
            include_str!("../../decks/fuzhou/08.json"),
        ]
        .map(|s| serde_json::from_str(s).unwrap());
        let deal = Game::prepare(&c, [&decks[0], &decks[1]], 1024).unwrap();
        let mut rng = ChaCha8Rng::seed_from_u64(435);
        for seed in 0..4 {
            let mut game = deal(seed);
            while game.outcome().is_none() {
                let mut view = game.observe();
                assert!(state(&c.cards, &view).iter().all(|x| x.is_finite()));
                for act in &view.actions {
                    let f = action(&c.cards, &view, act);
                    assert!(f.iter().all(|x| x.is_finite()));
                    assert_eq!(f[..24].iter().sum::<f32>(), 1.);
                    assert!(ids(&c.cards, &view, act)
                        .iter()
                        .flatten()
                        .all(|&id| id < c.cards.len()));
                }
                let i = rng.gen_range(0..view.actions.len());
                game.apply(view.actions.swap_remove(i));
            }
        }
    }
}
