//! Drag gestures point to entries in the same action list as the buttons.
//! A slot is always the engine's current index, even during promotion.
use super::*;
use crate::game::{extra::Follow, items::program::Instruction, techniques::Technique};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Hand(usize),
    Unit(usize),
    Stadium,
    Prize(usize),
    // A visible card in the action list, identified by this choice's index.
    Choice { action: usize, card: usize },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    Active(usize),
    Bench,
    Unit(usize, usize),
    Stadium,
    Play,
    Discard,
    Hand,
    Deck,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct Route {
    pub source: Source,
    pub target: Target,
    pub action: usize,
}

fn trainer_target(trainer: Trainer, actor: usize, target: usize) -> Target {
    use Trainer::*;
    match trainer {
        Boss | Catcher | CounterCatcher | Prime | Hammer => Target::Unit(1 - actor, target),
        Switch | Potion | Nurse | Turo | Candy | EnergySwitch => Target::Unit(actor, target),
        Stretcher => Target::Discard,
        // Many trainers are committed before any target is selected. An
        // encoded 0 may also be a hand cost, never assume it means Active.
        _ => Target::Play,
    }
}

/// A declaration can commit two cards. Unlike a drag route, each hand
/// index here identifies the particular physical card the engine will use.
pub(in crate::client) fn played_cards(
    catalog: &Catalog,
    v: &Observation<'_>,
    action: &Action,
    mut emit: impl FnMut(usize, Target),
) {
    use Action::*;
    match *action {
        Place { hand } => emit(
            hand,
            if v.boards[v.actor].field.is_empty() {
                Target::Active(v.actor)
            } else {
                Target::Bench
            },
        ),
        Attach { hand, slot } | Evolve { hand, slot } | Equip { hand, slot } => {
            emit(hand, Target::Unit(v.actor, slot))
        }
        Stadium { hand } => emit(hand, Target::Stadium),
        PairStadium { left, right } => {
            emit(left, Target::Stadium);
            emit(right, Target::Stadium);
        }
        Ultra { hand, .. } => emit(hand, Target::Play),
        Play { hand, target, .. } => {
            if let Some(Kind::Trainer(t)) = v.hand.get(hand).map(|&id| &catalog.cards[id].kind) {
                emit(hand, trainer_target(*t, v.actor, target))
            }
        }
        // Only hand-to-field abilities are plays. Do not publish cards used
        // to pay a cost or placed back in a private zone.
        Power {
            slot,
            target,
            index,
            ..
        } => {
            if let Some(power) = v.boards[v.actor].active_powers.get(slot).copied().flatten() {
                if let Some(to @ Target::Unit(..)) = power_targets(power, v.actor, slot, target).1 {
                    emit(index, to);
                }
            }
        }
        Resolve { slot, index } if attaches_from_hand(v.pending) => {
            emit(index, Target::Unit(v.actor, slot));
        }
        _ => {}
    }
}

fn attaches_from_hand(pending: Option<Pending>) -> bool {
    matches!(
        pending,
        Some(
            Pending::Follow(Follow::HandCharge)
                | Pending::Ability(L::FieryFighting | L::BuddyBoost, _)
                | Pending::Item(Selection::Program(Stage::Hand(Instruction::Boss, _)))
        )
    )
}

/// The first destination is for dragging the holder. The second is for
/// dragging a specific hand card used by the ability, when applicable.
fn power_targets(
    power: Power,
    actor: usize,
    slot: usize,
    target: usize,
) -> (Target, Option<Target>) {
    use L::*;
    let friendly = Target::Unit(actor, target);
    match power {
        Power::Bomb
        | Power::MoveDamage
        | Power::Link(MysteriousComet | Bouquet | Teaser | PrimalWing | MortalShuriken) => {
            (Target::Unit(1 - actor, target), None)
        }
        Power::Teal
        | Power::Link(
            FireFlow | WaterFlow | ElectricFlow | StoneArms | HandCharge | PsyDraw | Trio
            | TherapyAttach | ExcitedTurbo | LethargicCharge | SpitefulEvolution | BuddyBoost
            | RipeningCharge,
        ) => (friendly, Some(friendly)),
        Power::Link(DrawToFive | SwapTop) => (Target::Play, Some(Target::Deck)),
        Power::Motor
        | Power::Link(Cycle | BurnCost | Materials | Trade | FlaringMagic | IncendiarySong) => {
            (Target::Play, Some(Target::Discard))
        }
        Power::Link(Showtime | ExcitedDash | Freedom | NightGate | Torrent)
            if slot != 0 && slot == target =>
        {
            (Target::Unit(actor, 0), None)
        }
        Power::Transfer
        | Power::FirstAid(_)
        | Power::Embrace
        | Power::Link(
            SolarTransfer | GrassHeal | NightGate | Torrent | Freedom | Chains | SoothingFlower
            | ExcitedHeal | Dynamo | Generator | RockHeal | Charge | SeethingSpirit
            | MagneticAbsorption | StrangeBehavior | RocketBrain | GoldenFlame | ActiveHeal
            | EvolutionHeal | SelfHeal | Nurse | FireOff | WashOut | BubbleGathering,
        ) => (friendly, None),
        _ => (Target::Play, None),
    }
}

/// The engine uses different indices for deck searches and visible piles.
/// Only show cards explicitly offered by the resolver to this player.
fn offered_card(v: &Observation<'_>, slot: usize, index: usize) -> Option<(usize, Target)> {
    use crate::mechanics::Stadium;
    use Decision as D;
    use Pending as P;
    use Selection as S;
    let unit = Target::Unit(v.actor, slot);
    let discard = v.boards[v.actor].discard;
    let foe_discard = v.boards[1 - v.actor].discard;
    let pending = v.pending?;
    let target = match pending {
        P::Item(S::Pokegear) | P::Recon | P::Attract => {
            return Some((*v.visible_top.get(index)?, Target::Hand));
        }
        P::Generator(_) => return Some((*v.visible_top.get(index)?, unit)),
        P::Item(S::Trumpet(_) | S::Sada(_)) | P::Charge(..) | P::Magnet(_) => {
            return Some((*discard.get(index)?, unit));
        }
        P::Item(S::Retrieval { .. }) | P::Ash(_) | P::City(_) | P::Rod(_) | P::Restore(_) => {
            return Some((*discard.get(index)?, Target::Hand));
        }
        P::Item(S::Program(stage)) => match stage {
            Stage::Look(Instruction::Flute, ..) => {
                return Some((
                    *v.boards[1 - v.actor].revealed_top.get(index)?,
                    Target::Bench,
                ));
            }
            Stage::Arrange(..) => return Some((*v.visible_top.get(index)?, Target::Deck)),
            Stage::Look(..) => return Some((*v.visible_top.get(index)?, Target::Hand)),
            Stage::Recover(
                Instruction::Tome
                | Instruction::Mela
                | Instruction::NBoost
                | Instruction::Reboot
                | Instruction::Sticker
                | Instruction::Patch
                | Instruction::Rosa
                | Instruction::Philippe,
                ..,
            ) => return Some((*discard.get(index)?, unit)),
            Stage::Recover(..) => return Some((*discard.get(index)?, Target::Hand)),
            Stage::Inspect(..) => {
                return v
                    .inspected_hand
                    .contains(&index)
                    .then_some((index, Target::Discard));
            }
            Stage::Find(
                Instruction::Geeta
                | Instruction::Coin
                | Instruction::Janine
                | Instruction::Misty
                | Instruction::Salvatore,
                ..,
            )
            | Stage::Venue(Stadium::GrandTree, _) => unit,
            Stage::Find(..) => Target::Hand,
            _ => return None,
        },
        P::Ability(link, n) => match link {
            L::MetalMaker
            | L::TopThree
            | L::TopDragon
            | L::EvolveAttach
            | L::FullBloom
            | L::EnergizedSteps => return Some((*v.visible_top.get(index)?, unit)),
            L::RulersRoar if n >= 16 => return Some((*v.visible_top.get(index)?, unit)),
            L::StarGazing | L::EnergizingPresent => {
                return Some((*v.visible_top.get(index)?, Target::Hand));
            }
            L::BugTurbo if n % 5 != 0 => return Some((*discard.get(index)?, unit)),
            L::DinoCry | L::AlloyBuild => return Some((*discard.get(index)?, unit)),
            L::Messenger if slot == 1 => return Some((*discard.get(index)?, Target::Hand)),
            L::ReturnSupporter => return Some((*foe_discard.get(index)?, Target::Deck)),
            L::Dig | L::CastOffShell | L::MultiplyingCocoon if n >= 1 => {
                return v
                    .searchable
                    .contains(&index)
                    .then_some((index, Target::Hand));
            }
            L::Flock | L::CarryIn if n >= 1 => {
                return v
                    .searchable
                    .contains(&index)
                    .then_some((index, Target::Bench));
            }
            L::GatheringBlossoms
            | L::ScentCollection
            | L::NighttimeManeuvers
            | L::Electrogenesis
            | L::RisingSun
            | L::JourneyBond
            | L::RocketCall
            | L::ShiveryChill => {
                return v
                    .searchable
                    .contains(&index)
                    .then_some((index, Target::Hand));
            }
            L::DualEngine
            | L::ExplosiveEnergy
            | L::EmergencyEvolution
            | L::SinisterSurge
            | L::FrilledGenerator => {
                return v.searchable.contains(&index).then_some((index, unit));
            }
            _ => return None,
        },
        P::PsychicEnergy(_)
        | P::Equipment(Event::Hope(..))
        | P::MachineEvo(_)
        | P::Turbo(_)
        | P::Pump(..)
        | P::FirePump(..) => {
            return v.searchable.contains(&index).then_some((index, unit));
        }
        P::Item(S::CrispinAttach(_)) | P::Arena(D::Delta(_)) => unit,
        P::Item(S::Trolley(_)) | P::Arena(D::Lumiose | D::Quarry(_)) => Target::Bench,
        P::Item(S::Codebreaking { .. }) => Target::Deck,
        P::Item(S::CrispinHand | S::Pro(_) | S::ColressStadium | S::ColressEnergy | S::Orb)
        | P::Arena(D::Fire | D::Lightning) => Target::Hand,
        _ => return None,
    };
    // Trainer choices carry card IDs from item_private, including the
    // restricted list for Ciphermaniac's second pick. Stadium searches
    // instead use the full searchable list. Never combine the two sources.
    let visible = if matches!(pending, P::Item(_)) {
        &v.visible_top
    } else {
        &v.searchable
    };
    visible.contains(&index).then_some((index, target))
}

pub fn routes(catalog: &Catalog, v: &Observation<'_>) -> Vec<Route> {
    use Action::*;
    use Pending as P;
    let actor = v.actor;
    let board = &v.boards[actor];
    let own = |slot| Target::Unit(actor, slot);
    let enemy = |slot| Target::Unit(1 - actor, slot);
    let mut out = Vec::new();
    for (action, choice) in v.actions.iter().enumerate() {
        let mut bind = |source, target| {
            out.push(Route {
                source,
                target,
                action,
            })
        };
        // Game::legal emits a single representative for identical hand IDs.
        // Bind every copy to this action without merging same-name versions.
        let mut copies = |hand: usize, target| {
            let Some(&id) = v.hand.get(hand) else {
                return;
            };
            for (i, &card) in v.hand.iter().enumerate() {
                if card == id {
                    bind(Source::Hand(i), target);
                }
            }
        };
        let choice_source = |card| Source::Choice { action, card };
        match *choice {
            Pick { card } => {
                if let Some((trainer, _)) = v.search {
                    let to = if trainer.to_bench() {
                        Target::Bench
                    } else {
                        Target::Hand
                    };
                    bind(choice_source(card), to);
                }
            }
            Place { .. }
            | Attach { .. }
            | Evolve { .. }
            | Equip { .. }
            | Stadium { .. }
            | PairStadium { .. }
            | Ultra { .. }
            | Play { .. } => played_cards(catalog, v, choice, copies),
            UseStadium => bind(Source::Stadium, Target::Play),
            Promote { slot } => bind(Source::Unit(slot), Target::Active(actor)),
            Dismiss { slot } => bind(Source::Unit(slot), Target::Discard),
            Retreat { slot, .. } => {
                bind(Source::Unit(0), own(slot));
                bind(Source::Unit(slot), own(0));
            }
            Attack { .. } | Copy { .. } | Machine => bind(Source::Unit(0), enemy(0)),
            Borrow { slot, .. } => bind(Source::Unit(slot), enemy(0)),
            Power {
                slot,
                target,
                index,
                ..
            } => {
                if let Some(power) = board.active_powers.get(slot).copied().flatten() {
                    let (to, hand_target) = power_targets(power, actor, slot, target);
                    if let Some(dest) = hand_target {
                        if power == super::Power::Motor {
                            // Motor emits one action per physical energy.
                            bind(Source::Hand(index), dest);
                        } else {
                            copies(index, dest);
                        }
                    }
                    // Dragging a card onto itself is indistinguishable from
                    // canceling, so self-targeted powers use the play zone.
                    bind(
                        Source::Unit(slot),
                        if to == own(slot) { Target::Play } else { to },
                    );
                }
            }
            // Resolve.index can mean a card ID, a slot, or an effect branch.
            // Only bind pending effects whose positions we can identify.
            Resolve { slot, index } => match v.pending {
                Some(P::Claim { .. }) => bind(Source::Prize(index), Target::Hand),
                Some(
                    P::Ability(L::DeepSeaDraw, _)
                    | P::Item(Selection::Program(Stage::Hand(
                        Instruction::Kofu | Instruction::Dendra | Instruction::Perrin,
                        _,
                    ))),
                ) => copies(index, Target::Deck),
                Some(P::Trim(owner)) if owner == actor => bind(Source::Unit(slot), Target::Discard),
                Some(P::Arena(Decision::Garden | Decision::Prism(_))) => {
                    // Here the engine enumerates every physical position.
                    bind(Source::Hand(index), Target::Discard);
                }
                Some(
                    P::Follow(Follow::HandFuel(..))
                    | P::Process(Technique::ChosenLoss)
                    | P::Item(Selection::Program(Stage::Hand(
                        Instruction::Gwynn
                        | Instruction::Naveen
                        | Instruction::Morty
                        | Instruction::Iris
                        | Instruction::Radar
                        | Instruction::Canari
                        | Instruction::Xerosic
                        | Instruction::Trimmer,
                        _,
                    ))),
                ) => copies(index, Target::Discard),
                pending if attaches_from_hand(pending) => copies(index, own(slot)),
                Some(
                    P::Arena(Decision::Surf)
                    | P::Blower
                    | P::Process(
                        Technique::Pivot(_) | Technique::PoisonPivot | Technique::ForceSwitch,
                    ),
                ) => {
                    bind(Source::Unit(0), own(slot));
                    bind(Source::Unit(slot), own(0));
                }
                Some(P::Share(_) | P::Process(Technique::FriendlyArc(_))) => {
                    bind(Source::Unit(0), own(slot))
                }
                Some(
                    P::Snipe(_)
                    | P::Shadow
                    | P::Arc(_)
                    | P::Spread(_)
                    | P::Follow(Follow::Wave)
                    | P::Process(Technique::Spread(_) | Technique::Pull(_)),
                ) => {
                    bind(Source::Unit(0), enemy(slot));
                }
                _ => {
                    if let Some((card, to)) = offered_card(v, slot, index) {
                        bind(choice_source(card), to);
                    }
                }
            },
            First { .. } | Ready | Bonus { .. } | End | StopSearch | Skip => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::fixtures::fixture;

    fn choices(list: &[Route], source: Source, target: Target) -> Vec<usize> {
        list.iter()
            .filter(|r| r.source == source && r.target == target)
            .map(|r| r.action)
            .collect()
    }

    #[test]
    fn routes_follow_real_player_decisions_and_stay_off_for_the_model() {
        for lang in ["zh-CN", "en"] {
            let (catalog, decks) = fixture(lang);
            let mut battle = Battle::new(catalog, decks, [None, Some(Policy::Greedy)], 42).unwrap();
            let mut rng = ChaCha8Rng::seed_from_u64(15);
            let mut started = false;
            let mut attached = false;
            let mut attacked = false;
            while !battle.ended() {
                let (labels, paths) = battle.decisions();
                if !battle.human_turn() {
                    assert!(paths.is_empty());
                    battle.step(None).unwrap();
                    continue;
                }
                let view = battle.game.observe();
                for (i, path) in paths.iter().enumerate() {
                    assert!(path.action < labels.len());
                    assert!(!paths[..i].contains(path));
                    match path.source {
                        Source::Hand(n) => assert!(n < view.hand.len()),
                        Source::Unit(n) => assert!(n < view.boards[0].field.len()),
                        Source::Prize(n) => assert!(n < view.boards[0].prize_count),
                        Source::Stadium => assert!(view.stadium.is_some()),
                        Source::Choice { action, card } => {
                            assert_eq!(action, path.action);
                            assert!(
                                view.searchable.contains(&card)
                                    || view.visible_top.contains(&card)
                                    || view.inspected_hand.contains(&card)
                                    || view.boards[0].discard.contains(&card)
                                    || view.boards[1].discard.contains(&card)
                                    || view.boards[1].revealed_top.contains(&card)
                            );
                        }
                    }
                    if let Target::Unit(seat, slot) = path.target {
                        assert!(slot < view.boards[seat].field.len());
                    }
                }
                let i = Policy::Greedy.choose(catalog, &view, &mut rng);
                match view.actions[i] {
                    Action::Place { hand } => {
                        let to = if view.boards[0].field.is_empty() {
                            started = true;
                            Target::Active(0)
                        } else {
                            Target::Bench
                        };
                        assert_eq!(choices(&paths, Source::Hand(hand), to), [i]);
                    }
                    Action::Attach { hand, slot } => {
                        attached = true;
                        for (n, &id) in view.hand.iter().enumerate() {
                            if id == view.hand[hand] {
                                assert!(choices(&paths, Source::Hand(n), Target::Unit(0, slot))
                                    .contains(&i));
                            }
                        }
                    }
                    Action::Attack { .. } => {
                        attacked = true;
                        assert!(choices(&paths, Source::Unit(0), Target::Unit(1, 0)).contains(&i));
                    }
                    _ => {}
                }
                battle.step(Some(i)).unwrap();
            }
            assert!(started && attached && attacked);
            assert!(battle.decisions().1.is_empty());
        }
    }

    #[test]
    fn different_payments_and_targets_keep_their_own_action_indices() {
        let (c, decks) = fixture("en");
        let g = Game::new(c, decks, 42, 1024).unwrap();
        let mut v = g.observe();
        v.actor = 0;
        v.actions = vec![
            Action::Retreat {
                slot: 1,
                pay: vec![0],
            },
            Action::End,
            Action::Retreat {
                slot: 1,
                pay: vec![1],
            },
            Action::Retreat {
                slot: 2,
                pay: vec![0],
            },
        ];
        let paths = routes(c, &v);
        assert_eq!(choices(&paths, Source::Unit(0), Target::Unit(0, 1)), [0, 2]);
        assert_eq!(choices(&paths, Source::Unit(1), Target::Unit(0, 0)), [0, 2]);
        assert_eq!(choices(&paths, Source::Unit(0), Target::Unit(0, 2)), [3]);
        assert!(choices(&paths, Source::Unit(0), Target::Unit(1, 1)).is_empty());
        v.actions = vec![Action::Promote { slot: 0 }];
        assert_eq!(
            choices(&routes(c, &v), Source::Unit(0), Target::Active(0)),
            [0]
        );
    }

    #[test]
    fn hand_copies_keep_normal_and_ability_attachments_distinct() {
        let (c, decks) = fixture("en");
        let g = Game::new(c, decks, 42, 1024).unwrap();
        let mut v = g.observe();
        v.actor = 0;
        v.hand = &[1, 3, 1];
        v.boards[0].active_powers = vec![Some(Power::Teal)];
        v.actions = vec![
            Action::Attach { hand: 0, slot: 0 },
            Action::Power {
                slot: 0,
                source: 0,
                target: 0,
                index: 0,
                count: 0,
            },
        ];
        let paths = routes(c, &v);
        for i in [0, 2] {
            assert_eq!(choices(&paths, Source::Hand(i), Target::Unit(0, 0)), [0, 1]);
        }
        assert_eq!(choices(&paths, Source::Unit(0), Target::Play), [1]);
        assert_eq!(paths.len(), 5);
        v.turn = 1;
        let mut events = vec![];
        cues::declare(&mut events, c, &v, &v.actions[1], true);
        assert_eq!(
            events,
            [Cue::Play {
                seat: 0,
                card: 1,
                hand: None,
                target: Target::Unit(0, 0)
            }]
        );
        events.clear();
        v.pending = Some(Pending::Follow(Follow::HandCharge));
        let missing = Action::Resolve {
            slot: 0,
            index: usize::MAX,
        };
        cues::declare(&mut events, c, &v, &missing, true);
        let missing = Action::Power {
            slot: 0,
            source: 0,
            target: 0,
            index: usize::MAX,
            count: 0,
        };
        cues::declare(&mut events, c, &v, &missing, true);
        assert!(events.is_empty());
        v.pending = None;
        v.boards[0].active_powers = vec![Some(Power::Motor)];
        cues::declare(&mut events, c, &v, &v.actions[1], true);
        assert!(events.is_empty());
        v.actions = vec![Action::PairStadium { left: 0, right: 1 }];
        let pair = routes(c, &v);
        assert_eq!(pair.len(), 3);
        for i in 0..3 {
            assert_eq!(choices(&pair, Source::Hand(i), Target::Stadium), [0]);
        }
        cues::declare(&mut events, c, &v, &v.actions[0], false);
        assert_eq!(events.len(), 2);
        for (i, cue) in events.into_iter().enumerate() {
            assert_eq!(
                cue,
                Cue::Play {
                    seat: 0,
                    card: v.hand[i],
                    hand: Some(i),
                    target: Target::Stadium
                }
            );
        }
    }

    #[test]
    fn trainer_targets_distinguish_field_slots_from_costs() {
        assert_eq!(trainer_target(Trainer::Boss, 0, 2), Target::Unit(1, 2));
        assert_eq!(trainer_target(Trainer::Potion, 0, 0), Target::Unit(0, 0));
        assert_eq!(trainer_target(Trainer::Stretcher, 0, 3), Target::Discard);
        assert_eq!(trainer_target(Trainer::Vessel, 0, 2), Target::Play);
        assert_eq!(trainer_target(Trainer::Draw3, 0, 0), Target::Play);
    }

    #[test]
    fn search_results_use_the_destination_and_index_kind_of_the_effect() {
        let (c, decks) = fixture("zh-CN");
        let g = Game::new(c, decks, 42, 1024).unwrap();
        let mut v = g.observe();
        v.actions = vec![Action::Pick { card: 7 }, Action::StopSearch];
        v.searchable = vec![7];
        let source = Source::Choice { action: 0, card: 7 };
        for (trainer, target) in [
            (Trainer::Poffin, Target::Bench),
            (Trainer::FindAny, Target::Hand),
        ] {
            v.search = Some((trainer, 1));
            assert_eq!(
                routes(c, &v),
                [Route {
                    source,
                    target,
                    action: 0
                }]
            );
        }
        v.search = None;
        v.searchable.clear();
        v.actions = vec![Action::Resolve { slot: 0, index: 1 }];
        v.pending = Some(Pending::Item(Selection::Pokegear));
        assert!(routes(c, &v).is_empty());
        v.visible_top = vec![3, 7];
        assert_eq!(choices(&routes(c, &v), source, Target::Hand), [0]);
    }

    #[test]
    fn trainer_searches_only_offer_the_card_ids_in_the_private_item_view() {
        use crate::cards::Element;
        let (c, decks) = fixture("zh-CN");
        let g = Game::new(c, decks, 42, 1024).unwrap();
        let mut v = g.observe();
        v.actions = vec![Action::Skip, Action::Resolve { slot: 0, index: 7 }];
        let source = Source::Choice { action: 1, card: 7 };
        let unit = Target::Unit(v.actor, 0);
        for (selection, target) in [
            (Selection::CrispinHand, Target::Hand),
            (Selection::CrispinAttach(Element::Water), unit),
            (Selection::Codebreaking { second: false }, Target::Deck),
            (Selection::Codebreaking { second: true }, Target::Deck),
            (Selection::Trolley(2), Target::Bench),
            (Selection::ColressStadium, Target::Hand),
            (Selection::ColressEnergy, Target::Hand),
            (Selection::Pro(0), Target::Hand),
            (Selection::Orb, Target::Hand),
        ] {
            v.pending = Some(Pending::Item(selection));
            v.searchable.clear();
            v.visible_top = vec![3, 7, 7];
            assert_eq!(
                choices(&routes(c, &v), source, target),
                [1],
                "{selection:?}"
            );
            v.searchable = vec![7];
            v.visible_top.clear();
            assert!(routes(c, &v).is_empty(), "{selection:?}");
        }
        // Stadium searches use the other collection even for the same id.
        v.pending = Some(Pending::Arena(Decision::Lumiose));
        assert_eq!(choices(&routes(c, &v), source, Target::Bench), [1]);
        v.searchable.clear();
        v.visible_top = vec![7];
        assert!(routes(c, &v).is_empty());
    }

    #[test]
    fn resolve_indices_are_context_specific_even_when_cards_are_identical() {
        let (c, decks) = fixture("zh-CN");
        let g = Game::new(c, decks, 42, 1024).unwrap();
        let mut v = g.observe();
        v.hand = &[2, 2];
        v.actions = vec![Action::Resolve { slot: 0, index: 1 }];
        v.pending = Some(Pending::Claim {
            remaining: 1,
            selected: 1,
        });
        assert_eq!(
            routes(c, &v),
            [Route {
                source: Source::Prize(1),
                target: Target::Hand,
                action: 0
            }]
        );
        v.pending = Some(Pending::Arena(Decision::Prism(1)));
        assert_eq!(
            routes(c, &v),
            [Route {
                source: Source::Hand(1),
                target: Target::Discard,
                action: 0
            }]
        );
        v.pending = Some(Pending::CheckOrder);
        assert!(routes(c, &v).is_empty());
    }
}
