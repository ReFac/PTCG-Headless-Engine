//! Match state, legal actions and resolution of a single game.
mod abilities;
pub mod arena;
mod audit;
mod belief;
pub mod borrow;
mod cage;
pub mod calculation;
mod checkup;
mod energy;
pub mod equipment;
pub mod extra;
mod field;
mod field_modifiers;
mod frontier_world;
pub mod items;
mod knockout;
mod lethal;
mod link_choices;
mod links;
mod machines;
mod master_belief;
mod pimc_belief;
mod player;
mod policy_view;
mod powers;
mod public_plays;
mod quotes;
mod resolution;
mod scenario;
mod setup;
pub mod techniques;
mod timeout;
mod trainer_choices;

#[cfg(test)]
pub(crate) mod tests;

pub use audit::Inventory;
pub use checkup::CheckEffect;
pub use master_belief::HandEstimate;
pub use quotes::AttackInfo;
pub use setup::{MulliganJudge, OpeningRole};

use crate::{
    cards::{Card, Catalog, Condition, Deck, Effect, Element, Id, Kind, Trainer},
    environment::Operation,
    links::Link,
    mechanics::{Power, Stadium, Tool},
    special::{self, Special},
};
use audit::flip_coin;
use rand::{seq::SliceRandom, Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde::Serialize;
use std::sync::Arc;
use techniques::Technique;

#[derive(Debug, Clone, Default)]
struct Coins {
    events: Vec<bool>,
    defensive: Vec<usize>,
    forced: bool,
}
impl std::ops::Deref for Coins {
    type Target = [bool];
    fn deref(&self) -> &[bool] {
        &self.events
    }
}

#[derive(Default, Clone, Copy, Serialize, Debug, PartialEq, Eq)]
pub struct Status {
    #[serde(skip)]
    valley: bool,
    pub daydream: u32,
    pub poisoned: bool,
    pub poison_extra: u16,
    pub deep_sleep: bool,
    pub double_hesitation_until: u32,
    pub harden: Option<(u16, u32)>,
    pub delayed: Option<(u16, u32)>,
    pub effect_shield_until: u32,
    pub ancient_wall_until: u32,
    pub evolved_wall_until: u32,
    pub no_weakness_until: u32,
    pub weakness_override: Option<(Element, u32)>,
    pub confusion_extra: u16,
    pub mirror_until: u32,
    pub no_attach_until: u32,
    pub no_evolve_until: u32,
    pub ability_wall_until: u32,
    pub psy_protection_until: u32,
    pub evolution_shield_until: u32,
    pub burned_shield_until: u32,
    pub electrified_until: u32,
    pub future_wall_until: u32,
    pub bonus_prize_turn: u32,
    pub exit: Option<techniques::commands::Exit>,
    pub switch_to: Option<usize>,
    pub discard_turn: u32,
    pub next_power: Option<(u32, Option<usize>, u16, bool)>,
    pub surcharge: Option<(usize, usize, u32)>,
    pub spent_attack: Option<usize>,
    pub burned: bool,
    pub special: Option<Condition>,
    pub no_retreat_until: u32,
    pub no_attack_until: u32,
    pub shield_until: u32,
    pub basic_shield_until: u32,
    pub reduce_until: u32,
    pub reduction: u16,
    pub cooldown: Option<(usize, u32)>,
    pub disabled: Option<(usize, u32)>,
    pub weakened: Option<(u16, u32)>,
    pub vulnerable: Option<(u16, u32)>,
    pub hesitate_until: u32,
    pub damage_shield_until: u32,
    pub wall_until: u32,
    pub counter_stance: Option<(u16, u32)>,
}
impl Status {
    fn apply(&mut self, c: Condition) {
        match c {
            Condition::Poisoned => {
                self.poisoned = true;
                self.poison_extra = 0;
            }
            Condition::Burned => self.burned = true,
            _ => {
                self.deep_sleep = false;
                self.confusion_extra = 0;
                self.special = Some(c);
            }
        }
    }
    fn falters(self, turn: u32, rng: &mut ChaCha8Rng, coins: &mut Coins) -> bool {
        if self.double_hesitation_until >= turn {
            let first = flip_coin(rng, coins, false);
            let second = flip_coin(rng, coins, false);
            return !(first && second);
        }
        self.hesitate_until >= turn && !flip_coin(rng, coins, false)
    }
    fn wakes(self, rng: &mut ChaCha8Rng, coins: &mut Coins) -> bool {
        let first = flip_coin(rng, coins, false);
        let second = !self.deep_sleep || flip_coin(rng, coins, false);
        first && second
    }
    fn attack_weakness(self, printed: Option<Element>, turn: u32) -> Option<Element> {
        if self.no_weakness_until >= turn {
            return None;
        }
        self.weakness_override
            .filter(|&(_, end)| end >= turn)
            .map(|(e, _)| e)
            .or(printed)
    }
    fn after_resistance_bonus(self, turn: u32) -> u16 {
        self.vulnerable
            .filter(|&(_, target_turn)| target_turn == turn)
            .map_or(0, |(bonus, _)| bonus)
    }
    fn locked(self) -> bool {
        matches!(self.special, Some(Condition::Asleep | Condition::Paralyzed))
    }
}
#[derive(Clone, Serialize, Debug)]
pub struct Unit {
    // Previous slot, only while auditing a local transition.
    #[serde(skip)]
    audit_origin: Option<u8>,
    // Stays with the actual stack through switches, expires at the KO window.
    #[serde(skip)]
    lethal_hit: Option<Id>,
    #[serde(skip)]
    survived_hit: bool,
    #[serde(skip)]
    survival_order: Option<Link>,
    #[serde(skip)]
    attachment_triggers: [u16; 3],
    pub history: calculation::History,
    pub previous_move: Option<(u32, usize, Id)>,
    pub moved_active: bool,
    // Tracks the *continuous* activity of a mutual Ability lock, not its age in play.
    #[serde(skip)]
    suppression_live: bool,
    #[serde(skip)]
    from_hand: bool,
    #[serde(skip)]
    entering: bool,
    #[serde(skip)]
    double_heal: bool,
    pub heart_boost: u32,
    pub acerola_until: u32,
    pub used: bool,
    pub tool: Option<usize>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub extra_tools: Vec<Id>,
    pub stack: Vec<usize>,
    pub energy: Vec<usize>,
    pub damage: u16,
    pub status: Status,
    pub entered: u32,
}
impl Unit {
    pub fn top(&self) -> usize {
        *self.stack.last().unwrap()
    }
    fn new(i: Id, entered: u32) -> Self {
        Self {
            audit_origin: None,
            lethal_hit: None,
            survived_hit: false,
            survival_order: None,
            attachment_triggers: [0; 3],
            history: Default::default(),
            previous_move: None,
            moved_active: false,
            suppression_live: false,
            from_hand: false,
            entering: entered > 0,
            double_heal: false,
            heart_boost: 0,
            acerola_until: 0,
            used: false,
            tool: None,
            extra_tools: vec![],
            stack: vec![i],
            energy: vec![],
            damage: 0,
            status: Status::default(),
            entered,
        }
    }
    pub fn missing(&self, cards: &[Card], cost: &[Element]) -> usize {
        let holder = special::Holder::new(&cards[self.top()], false);
        special::missing_for(cards, &self.energy, cost, holder)
    }
    pub(crate) fn improves_cost(
        &self,
        cards: &[Card],
        after: &[Id],
        holder: special::Holder,
    ) -> bool {
        cards[self.top()].stats().attacks.iter().any(|m| {
            special::missing_for(cards, after, &m.cost, holder)
                < special::missing_for(cards, &self.energy, &m.cost, holder)
        })
    }
    #[cfg(test)]
    // Generate one index combination for each distinct multiset of basic Energy.
    fn payments(&self, n: usize) -> Vec<Vec<usize>> {
        fn visit(e: &[Id], start: usize, n: usize, p: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
            if n == 0 {
                out.push(p.clone());
                return;
            }
            if start + n > e.len() {
                return;
            }
            for i in start..=e.len() - n {
                if e[start..i].contains(&e[i]) {
                    continue;
                }
                p.push(i);
                visit(e, i + 1, n - 1, p, out);
                p.pop();
            }
        }
        let mut out = vec![];
        if n == 0 {
            return vec![vec![]];
        }
        if n == self.energy.len() {
            return vec![(0..n).collect()];
        }
        let mut order: Vec<_> = (0..self.energy.len()).collect();
        order.sort_by_key(|&i| self.energy[i]);
        let sorted: Vec<_> = order.iter().map(|&i| self.energy[i]).collect();
        visit(&sorted, 0, n, &mut vec![], &mut out);
        for pay in &mut out {
            for i in &mut *pay {
                *i = order[*i]
            }
            pay.sort_unstable()
        }
        out
    }
}

#[derive(Default, Clone)]
struct Seat {
    switched: Option<usize>,
    song_bonus: u16,
    legacy_used: bool,
    draw_count: u32,
    last_play: master_belief::LastPlay,
    knockout_count: u32,
    audit_knockouts: Option<Vec<audit::Exit>>,
    drawn: Vec<Id>,
    played: Vec<Id>,
    last_ko: u32,
    rocket_ko: u32,
    trainer: items::program::TurnTrainer,
    face_up: u16,
    tyme: Option<Id>,
    fighting_lost: u32,
    ethan_lost: u32,
    ancient_attack: u32,
    hop_lost: u32,
    prize_turn: u32,
    taken_in_turn: usize,
    badge_turn: u32,
    last_damage_ko: u32,
    item_lock: u32,
    locks: techniques::commands::Restrictions,
    deck: Vec<Id>,
    hand: Vec<Id>,
    prizes: Vec<Id>,
    // Private multiset inferred by the owner. Empty until legitimately seen.
    known_prizes: Vec<Id>,
    discard: Vec<Id>,
    field: Vec<Unit>,
    mulligans: usize,
    promote: bool,
    reveals: Vec<Vec<Id>>,
    judge_reveal: Vec<Id>,
    public_picks: Vec<Id>,
    known_hand: Vec<Id>,
    revealed_returns: Vec<Id>,
}
impl Seat {
    fn rocket_hand_target(&self, cards: &[Card]) -> usize {
        if self
            .field
            .iter()
            .all(|u| cards[u.top()].affiliation("火箭队的", "Team Rocket"))
        {
            8
        } else {
            5
        }
    }
    fn draw(&mut self, n: usize) {
        let start = self.deck.len().saturating_sub(n);
        self.draw_count += (self.deck.len() - start) as u32;
        self.drawn.extend(self.deck[start..].iter().rev());
        self.hand.extend(self.deck.drain(start..).rev());
    }
    fn switch(&mut self, i: usize) {
        self.switched = Some(i);
        self.field[0].status = Status::default();
        self.field[0].suppression_live = false;
        self.field.swap(0, i);
        self.field[0].moved_active = true;
    }
    fn discard_energy(&mut self, slot: usize, indices: &[usize]) {
        for &i in indices.iter().rev() {
            self.discard.push(self.field[slot].energy.remove(i))
        }
    }
}
#[derive(Clone, Copy, Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    ChooseFirst,
    Setup,
    Bonus,
    Main,
    Search,
    Resolve,
    Promote,
    Finished,
}
#[derive(Clone, Copy, Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    Prizes,
    EmptyField,
    VictorySymbol,
    DeckOut,
    Simultaneous,
    Conceded,
    Time,
    TiebreakRequired,
    JudgeRequired,
    StepLimit,
}
#[derive(Clone, Copy, Serialize, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub winner: Option<usize>,
    pub reason: Reason,
}
impl Outcome {
    pub fn reward(self) -> [i8; 2] {
        match self.winner {
            Some(0) => [1, -1],
            Some(1) => [-1, 1],
            _ => [0, 0],
        }
    }
}
#[derive(Clone, Serialize, Debug, PartialEq, Eq)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Action {
    Borrow {
        slot: usize,
        source: Id,
        attack: usize,
        discard: Vec<usize>,
    },
    Dismiss {
        slot: usize,
    },
    Machine,
    Power {
        slot: usize,
        source: usize,
        target: usize,
        index: usize,
        count: usize,
    },
    Stadium {
        hand: usize,
    },
    PairStadium {
        left: usize,
        right: usize,
    },
    UseStadium,
    Equip {
        hand: usize,
        slot: usize,
    },
    Resolve {
        slot: usize,
        index: usize,
    },
    Skip,
    Copy {
        attack: usize,
        discard: Vec<usize>,
    },
    First {
        go_first: bool,
    },
    Place {
        hand: usize,
    },
    Ready,
    Ultra {
        hand: usize,
        discard: [usize; 2],
    },
    Pick {
        card: usize,
    },
    StopSearch,
    Bonus {
        draw: usize,
    },
    Promote {
        slot: usize,
    },
    Evolve {
        hand: usize,
        slot: usize,
    },
    Attach {
        hand: usize,
        slot: usize,
    },
    Play {
        hand: usize,
        target: usize,
        source: usize,
        energy: usize,
    },
    Retreat {
        slot: usize,
        pay: Vec<usize>,
    },
    Attack {
        attack: usize,
        discard: Vec<usize>,
    },
    End,
}
#[derive(Serialize, Debug, Clone)]
pub struct Board<'a> {
    pub field: &'a [Unit],
    pub discard: &'a [usize],
    pub deck_count: usize,
    pub hand_count: usize,
    pub prize_count: usize,
    pub mulligans: usize,
    /// A no-Basic declaration is public before the seven cards are shown.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub mulligan_announced: bool,
    pub reveals: &'a [Vec<usize>],
    #[serde(skip_serializing_if = "<[usize]>::is_empty")]
    pub judge_reveal: &'a [usize],
    pub public_picks: &'a [usize],
    #[serde(skip_serializing_if = "<[usize]>::is_empty")]
    pub revealed_returns: &'a [usize],
    pub needs_promotion: bool,
    pub counters: Vec<u16>,
    pub active_powers: Vec<Option<Power>>,
    pub active_tools: Vec<Option<Tool>>,
    pub retreat_cost: Option<usize>,
    pub field_limit: usize,
    pub item_lock_until: u32,
    pub attack_restrictions: techniques::commands::Restrictions,
    pub legacy_used: bool,
    pub last_ko: u32,
    #[serde(skip_serializing_if = "items::program::TurnTrainer::empty")]
    pub trainer: items::program::TurnTrainer,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rocket_ko: Option<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub revealed_top: Vec<Id>,
    pub face_up_prizes: Vec<(usize, Id)>,
    pub fighting_lost: u32,
    pub ethan_lost: u32,
    pub ancient_attack: u32,
    pub hop_lost: u32,
    pub prize_turn: u32,
    pub taken_in_turn: usize,
    pub last_damage_ko: u32,
}
#[derive(Serialize, Debug, Clone)]
pub struct Observation<'a> {
    pub attack_info: Vec<AttackInfo>,
    pub drawn_this_turn: &'a [usize],
    pub played_this_turn: &'a [usize],
    pub coins: &'a [bool],
    pub briar: bool,
    pub karate: bool,
    pub stadium: Option<(usize, usize)>,
    /// Right half in the same shared zone, owned by the player in `stadium`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stadium_partner: Option<usize>,
    pub stadium_played: bool,
    pub stadium_used: bool,
    pub pending: Option<Pending>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub check_effects: Vec<CheckEffect>,
    /// Only public KO events are listed. Never expose the private prize queue.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub knockout_effects: Vec<(usize, Link, usize)>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub inspected_hand: Vec<usize>,
    /// Resolve.index selects one of these lists of opposing energy slots.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub energy_choices: Vec<Vec<usize>>,
    pub visible_top: Vec<usize>,
    pub max_hp: [Vec<u16>; 2],
    pub used_powers: &'a [Power],
    pub actor: usize,
    pub first: Option<usize>,
    pub turn: u32,
    pub phase: Phase,
    pub steps: u32,
    pub boards: [Board<'a>; 2],
    pub hand: &'a [usize],
    pub attached: bool,
    pub retreated: bool,
    pub supported: bool,
    pub actions: Vec<Action>,
    pub search: Option<(Trainer, usize)>,
    pub searchable: Vec<usize>,
    pub outcome: Option<Outcome>,
    pub reward: [i8; 2],
    pub terminated: bool,
    pub truncated: bool,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub enum Pending {
    Claim {
        remaining: usize,
        selected: u16,
    },
    CheckOrder,
    KnockoutOrder,
    AttachmentOrder {
        owner: usize,
        slot: usize,
        remaining: [u16; 3],
        ending: bool,
    },
    Borrow(borrow::Selection),
    PsychicEnergy(usize),
    Process(Technique),
    Ability(Link, usize),
    Equipment(equipment::Event),
    Arena(arena::Decision),
    Calculate(calculation::Choice),
    Follow(extra::Follow),
    Item(items::Selection),
    Ash(usize),
    MachineEvo(usize),
    Turbo(usize),
    Share(usize),
    BurnVenue,
    Arc(u16),
    BreakEnergy,
    Shadow,
    Attract,
    PumpStart(bool),
    Pump(usize, bool),
    FirePump(usize, usize),
    Magnet(usize),
    Blower,
    Recon,
    Generator(usize),
    Rod(usize),
    City(usize),
    Hawk,
    Jewels,
    Spread(usize),
    Snipe(u16),
    Charge(usize, usize),
    Restore(usize),
    Trim(usize),
}
#[derive(Clone, Copy, PartialEq)]
enum Resume {
    Main,
    EndTurn,
    Checkup,
    NextTurn,
}
#[derive(Clone)]
pub struct Game<'a> {
    player: Option<Box<player::Player>>,
    catalog: &'a Catalog,
    decklists: Arc<[Vec<Id>; 2]>,
    recent: [public_plays::Declaration; 4],
    seats: [Seat; 2],
    rng: ChaCha8Rng,
    coins: Coins,
    retry: Option<arena::Retry>,
    copied_source: Option<Id>,
    bench_attacker: Option<usize>,
    end_after_attachment: bool,
    actor: usize,
    first: usize,
    turn: u32,
    steps: u32,
    ai_timeouts: [u32; 2],
    limit: u32,
    phase: Phase,
    attached: bool,
    retreated: bool,
    supported: bool,
    briar: bool,
    karate: bool,
    stadium: Option<(usize, usize)>,
    stadium_partner: Option<usize>,
    stadium_played: bool,
    stadium_used: bool,
    pending: Option<Pending>,
    reactions: abilities::Reactions,
    used_powers: Vec<Power>,
    bench_hits: u16,
    hit: Option<(usize, usize, bool)>,
    box_search: bool,
    attack_search: bool,
    mimicking: bool,
    post_switch: Option<(usize, usize)>,
    trim_first: usize,
    resume: Resume,
    search: Option<(Trainer, usize)>,
    bonus_taken: [bool; 2],
    mulligan_judge: Option<MulliganJudge>,
    outcome: Option<Outcome>,
}
impl<'a> Game<'a> {
    pub fn new(
        catalog: &'a Catalog,
        decks: [&Deck; 2],
        seed: u64,
        limit: u32,
    ) -> Result<Self, String> {
        Ok(Self::prepare(catalog, decks, limit)?(seed))
    }

    /// Validate a matchup once and create independent games from their seeds.
    /// Deck order and RNG state match [`Game::new`] for every seed.
    pub fn prepare(
        catalog: &'a Catalog,
        decks: [&Deck; 2],
        limit: u32,
    ) -> Result<impl Fn(u64) -> Self + 'a, String> {
        if limit == 0 {
            return Err("step limit must be positive".into());
        }
        let initial = Arc::new([catalog.expand(decks[0])?, catalog.expand(decks[1])?]);
        Ok(move |seed| {
            let mut rng = ChaCha8Rng::seed_from_u64(seed);
            let actor = rng.gen_range(0..2);
            let seats = initial.each_ref().map(|deck| Seat {
                deck: deck.clone(),
                ..Seat::default()
            });
            Self {
                player: None,
                catalog,
                decklists: Arc::clone(&initial),
                recent: Default::default(),
                seats,
                rng,
                coins: Default::default(),
                retry: None,
                copied_source: None,
                bench_attacker: None,
                end_after_attachment: false,
                actor,
                first: actor,
                turn: 0,
                steps: 0,
                ai_timeouts: [0; 2],
                limit,
                phase: Phase::ChooseFirst,
                attached: false,
                retreated: false,
                supported: false,
                briar: false,
                karate: false,
                stadium: None,
                stadium_partner: None,
                stadium_played: false,
                stadium_used: false,
                pending: None,
                reactions: Default::default(),
                used_powers: vec![],
                bench_hits: 0,
                hit: None,
                box_search: false,
                attack_search: false,
                mimicking: false,
                post_switch: None,
                trim_first: 0,
                resume: Resume::Main,
                search: None,
                bonus_taken: [false; 2],
                mulligan_judge: None,
                outcome: None,
            }
        })
    }
    // The initial RNG bit represents heads (0) or tails (1). By default seat
    // zero calls heads. Assigning tails reverses only who chooses turn order.
    pub(crate) fn call_tails(&mut self) {
        assert!(self.steps == 0 && self.phase == Phase::ChooseFirst);
        self.actor ^= 1;
        self.first = self.actor;
    }

    pub fn actor(&self) -> usize {
        self.actor
    }
    pub fn outcome(&self) -> Option<Outcome> {
        self.outcome
    }
    pub fn steps(&self) -> u32 {
        self.steps
    }
    pub fn turn(&self) -> u32 {
        self.turn
    }
    fn current(&self) -> usize {
        self.first ^ ((self.turn.saturating_sub(1) as usize) & 1)
    }
    pub(crate) fn catalog(&self) -> &Catalog {
        self.catalog
    }

    /// The training scorer uses only visible units, its hand and legal actions.
    pub(crate) fn zero_view(&self) -> crate::zero::Visible<'_> {
        crate::zero::Visible {
            cards: &self.catalog.cards,
            own: &self.seats[self.actor].field,
            foe: if self.turn == 0 {
                &[]
            } else {
                &self.seats[1 - self.actor].field
            },
            hand: &self.seats[self.actor].hand,
        }
    }

    fn boards_for(&self, viewer: usize) -> [Board<'_>; 2] {
        std::array::from_fn(|i| {
            let p = &self.seats[i];
            let hidden = self.turn == 0 && i != viewer;
            // Automatic shuffles can run ahead. Until our own setup is
            // committed, disclose only simultaneous failed hands.
            let waiting = hidden && p.field.is_empty();
            let visible_failures = if waiting {
                p.mulligans.min(self.seats[viewer].mulligans)
            } else {
                p.mulligans
            };
            Board {
                field: if hidden { &[] } else { &p.field },
                discard: &p.discard,
                deck_count: p.deck.len(),
                hand_count: if hidden {
                    p.field.len() + p.hand.len()
                } else {
                    p.hand.len()
                },
                prize_count: p.prizes.len(),
                mulligans: visible_failures,
                mulligan_announced: p.mulligans > visible_failures,
                reveals: &p.reveals[..visible_failures],
                judge_reveal: if waiting { &[] } else { &p.judge_reveal },
                public_picks: &p.public_picks,
                revealed_returns: &p.revealed_returns,
                needs_promotion: p.promote,
                counters: if hidden {
                    vec![]
                } else {
                    p.field.iter().map(|u| u.damage / 10).collect()
                },
                // Even derived values must not disclose a face-down starter.
                active_powers: if self.turn == 0 {
                    vec![]
                } else {
                    (0..p.field.len()).map(|slot| self.power(i, slot)).collect()
                },
                active_tools: if self.turn == 0 {
                    vec![]
                } else {
                    (0..p.field.len()).map(|slot| self.tool(i, slot)).collect()
                },
                retreat_cost: (self.turn > 0 && !p.field.is_empty() && !p.promote)
                    .then(|| self.retreat(i)),
                field_limit: self.capacity(i),
                item_lock_until: p.item_lock,
                attack_restrictions: p.locks,
                legacy_used: p.legacy_used,
                last_ko: p.last_ko,
                trainer: p.trainer,
                rocket_ko: (p.rocket_ko > 0).then_some(p.rocket_ko),
                revealed_top: self.trainer_reveal(i),
                hop_lost: p.hop_lost,
                prize_turn: p.prize_turn,
                taken_in_turn: p.taken_in_turn,
                last_damage_ko: p.last_damage_ko,
                face_up_prizes: p
                    .prizes
                    .iter()
                    .copied()
                    .enumerate()
                    .filter(|(i, _)| p.face_up & (1 << i) != 0)
                    .collect(),
                fighting_lost: p.fighting_lost,
                ethan_lost: p.ethan_lost,
                ancient_attack: p.ancient_attack,
            }
        })
    }

    fn visible_hp(&self, boards: &[Board<'_>; 2]) -> [Vec<u16>; 2] {
        std::array::from_fn(|i| (0..boards[i].field.len()).map(|j| self.hp(i, j)).collect())
    }

    fn inspected_hand(&self) -> Vec<Id> {
        if self.phase == Phase::Resolve
            && (matches!(
                self.pending,
                Some(Pending::Process(
                    Technique::Inspect(_)
                        | Technique::Bait(_)
                        | Technique::Execute(
                            techniques::commands::Command::PeekLoss(_)
                                | techniques::commands::Command::International(
                                    techniques::commands::Intl::InspectHand(_)
                                )
                                | techniques::commands::Command::Plan(
                                    techniques::commands::InspectDeck::HandTools
                                )
                        )
                ))
            ) || matches!(
                self.pending,
                Some(
                    Pending::Ability(Link::EchoingVision | Link::Hunt, _)
                        | Pending::Ability(Link::Pillage | Link::InvitingWink, 1..)
                )
            ) || matches!(self.pending, Some(Pending::Item(items::Selection::Program(s))) if s.inspects_hand()))
        {
            let mut ids = self.seats[1 - self.actor].hand.clone();
            ids.sort_unstable();
            ids
        } else {
            vec![]
        }
    }

    pub fn observe(&self) -> Observation<'_> {
        let boards = self.boards_for(self.actor);
        let truncated = self.outcome.is_some_and(|o| o.reason == Reason::StepLimit);
        let max_hp = self.visible_hp(&boards);
        let attack_info = self.quotes();
        Observation {
            actions: self.legal_with_quotes(&attack_info),
            attack_info,
            drawn_this_turn: if self.turn == 0 {
                &[]
            } else {
                &self.seats[self.actor].drawn
            },
            played_this_turn: &self.seats[self.actor].played,
            coins: &self.coins,
            briar: self.briar,
            karate: self.karate,
            stadium: self.stadium,
            stadium_partner: self.stadium_partner,
            stadium_played: self.stadium_played,
            stadium_used: self.stadium_used,
            pending: self.pending,
            check_effects: self.check_effects(),
            knockout_effects: self.knockout_effects(),
            inspected_hand: self.inspected_hand(),
            energy_choices: match self.pending {
                Some(Pending::Calculate(s)) => self.payment_options(s),
                Some(Pending::Borrow(borrow::Selection::Payment(id, index))) => self.payments_for(
                    self.actor,
                    0,
                    self.catalog.cards[id].stats().attacks[index].effect,
                ),
                Some(Pending::Process(Technique::Execute(
                    techniques::commands::Command::Relocate(techniques::commands::Shift::Elements),
                ))) => self.elemental_payments(),
                Some(Pending::Process(Technique::Execute(techniques::commands::Command::Pay(
                    enemy,
                    f,
                    n,
                    ..,
                )))) => self.command_payments(enemy, f, n),
                Some(Pending::Process(Technique::DrainEnergy(n)))
                    if self.phase == Phase::Resolve =>
                {
                    self.opposing_payments(n)
                }
                _ => vec![],
            },
            visible_top: self.visible_top(),
            max_hp,
            used_powers: &self.used_powers,
            actor: self.actor,
            first: (self.phase != Phase::ChooseFirst).then_some(self.first),
            turn: self.turn,
            phase: self.phase,
            steps: self.steps,
            boards,
            hand: &self.seats[self.actor].hand,
            attached: self.attached,
            retreated: self.retreated,
            supported: self.supported,
            search: self.search,
            searchable: if self.phase == Phase::Search || self.deck_choice() {
                let mut ids = self.seats[self.actor].deck.clone();
                ids.sort_unstable();
                ids
            } else {
                vec![]
            },
            outcome: self.outcome,
            reward: self.outcome.map_or([0, 0], Outcome::reward),
            terminated: self.outcome.is_some() && !truncated,
            truncated,
        }
    }
    pub fn legal(&self) -> Vec<Action> {
        self.legal_with_quotes(&[])
    }
    fn legal_with_quotes(&self, quotes: &[AttackInfo]) -> Vec<Action> {
        use Action::*;
        let a = self.actor;
        let p = &self.seats[a];
        let q = &self.seats[1 - a];
        let cards = &self.catalog.cards;
        let mut out = vec![];
        match self.phase {
            Phase::Resolve => return self.resolutions(),
            Phase::ChooseFirst => return vec![First { go_first: true }, First { go_first: false }],
            Phase::Finished => return out,
            Phase::Bonus => {
                return (0..=self.bonus(a).min(p.deck.len()))
                    .map(|draw| Bonus { draw })
                    .collect()
            }
            Phase::Search => {
                // The commitment precedes target enumeration. Never encode deck order.
                let (t, _) = self.search.unwrap();
                let ids: std::collections::BTreeSet<_> = p
                    .deck
                    .iter()
                    .copied()
                    .filter(|&i| t.accepts(&cards[i]))
                    .collect();
                out.extend(ids.into_iter().map(|card| Pick { card }));
                if t != Trainer::FindAny || out.is_empty() {
                    out.push(StopSearch);
                }
                return out;
            }
            Phase::Promote => return (0..p.field.len()).map(|slot| Promote { slot }).collect(),
            _ => {}
        }
        let cap = self.capacity(a);
        for (hand, &i) in p.hand.iter().enumerate() {
            if p.hand[..hand].contains(&i) {
                continue;
            }
            let c = &cards[i];
            if self.turn > 0 && c.ace() && self.ace_locked(a) {
                continue;
            }
            if self.bench_from_hand(a, c) && p.field.len() < cap {
                out.push(Place { hand })
            }
            if self.phase == Phase::Setup {
                continue;
            }
            match &c.kind {
                Kind::Tool(_) if self.power(1 - a, 0) != Some(crate::mechanics::Power::Sea) => {
                    for slot in 0..p.field.len() {
                        if self.can_equip(a, slot) {
                            out.push(Equip { hand, slot })
                        }
                    }
                }
                Kind::Stadium(v)
                    if (if *v == crate::mechanics::Stadium::Ange {
                        self.venue() == Some(crate::mechanics::Stadium::Prism)
                    } else {
                        !self.stadium_played
                    }) && p.locks.venue_special != self.turn
                        && p.locks.venue != self.turn
                        && self.power(1 - a, 0) != Some(crate::mechanics::Power::HelixFossil)
                        && self.link(1 - a, 0) != Some(Link::MassiveBody)
                        && self.stadium.is_none_or(|(_, id)| cards[id].name != c.name) =>
                {
                    if c.stadium_half.is_none() {
                        out.push(Stadium { hand })
                    } else if let Some(right) = p.hand.iter().position(|&j| c.pairs_with(&cards[j]))
                    {
                        out.push(PairStadium { left: hand, right })
                    }
                }
                Kind::Energy(_) | Kind::Special(_) if !self.attached => {
                    for (slot, unit) in p.field.iter().enumerate() {
                        if unit.status.no_attach_until == self.turn
                            || (p.locks.venue_special == self.turn
                                && matches!(c.kind, Kind::Special(_)))
                            || !self.holder(a, unit).allows(c)
                        {
                            continue;
                        }
                        out.push(Attach { hand, slot })
                    }
                }
                Kind::Pokemon(s) if self.hand_mon_allowed(a, c) => {
                    for (slot, u) in p.field.iter().enumerate() {
                        let power = self.power(a, slot);
                        let rush = slot == 0 && power == Some(crate::mechanics::Power::Rush);
                        let rainbow = power == Some(crate::mechanics::Power::Rainbow)
                            && s.prizes == 2
                            && matches!(s.evolves_from.as_deref(), Some("伊布" | "Eevee"));
                        if p.locks.evolve != self.turn
                            && u.status.no_evolve_until != self.turn
                            && (rush
                                || self.accelerated(a, slot)
                                || (self.turn > 2
                                    && self.venue_for(a)
                                        == Some(crate::mechanics::Stadium::VitalForest)
                                    && s.element == Element::Grass
                                    && self.of_type(a, slot, Element::Grass))
                                || (self.turn > 2 && u.entered < self.turn))
                            && (rainbow || s.evolves_from.as_ref() == Some(&cards[u.top()].name))
                        {
                            out.push(Evolve { hand, slot })
                        }
                    }
                }
                Kind::Trainer(t) => {
                    use Trainer::*;
                    if t.supporter()
                        && (p.locks.supporter == self.turn
                            || self.supported
                            || (self.turn == 1
                                && !matches!(
                                    *t,
                                    Carmine
                                        | Trainer::Extra(items::Item::Program(
                                            items::program::Instruction::Proton
                                        ))
                                )))
                    {
                        continue;
                    }
                    if !t.supporter()
                        && (p.item_lock >= self.turn
                            || self.link(1 - a, 0) == Some(Link::ItemEmbargo)
                            || self.power(1 - a, 0) == Some(crate::mechanics::Power::Sea))
                    {
                        continue;
                    }
                    if let Trainer::Relic(k) = t {
                        if *k != equipment::Relic::Doll && p.field.len() < cap {
                            out.push(Place { hand })
                        }
                        continue;
                    }
                    if *t == Picnic && !self.healable(a) && !self.healable(1 - a) {
                        continue;
                    }
                    if let Trainer::Extra(i) = t {
                        self.item_actions(*i, hand, &mut out);
                        continue;
                    }
                    if self.extra_trainers(*t, hand, &mut out) {
                        continue;
                    }
                    if *t == Lantern && p.deck.is_empty() {
                        continue;
                    }
                    if t.searches() && (p.deck.is_empty() || (t.to_bench() && p.field.len() == cap))
                    {
                        continue;
                    }
                    if *t == UltraBall {
                        let mut costs = std::collections::HashSet::new();
                        for x in 0..p.hand.len() {
                            for y in x + 1..p.hand.len() {
                                if x == hand || y == hand {
                                    continue;
                                }
                                let mut pair = [p.hand[x], p.hand[y]];
                                pair.sort_unstable();
                                if costs.insert(pair) {
                                    out.push(Ultra {
                                        hand,
                                        discard: [x, y],
                                    })
                                }
                            }
                        }
                        continue;
                    }
                    let mut add = |target, source, energy| {
                        out.push(Play {
                            hand,
                            target,
                            source,
                            energy,
                        })
                    };
                    match t {
                        Switch => {
                            for i in 1..p.field.len() {
                                add(i, 0, 0)
                            }
                        }
                        CounterCatcher if p.prizes.len() <= q.prizes.len() => {}
                        Boss | Catcher | CounterCatcher => {
                            if self.trainer_protected(1 - a, 0, t.supporter()) {
                                continue;
                            }
                            for i in 1..q.field.len() {
                                if self.trainer_protected(1 - a, i, t.supporter()) {
                                    continue;
                                }
                                add(i, 0, 0)
                            }
                        }
                        Potion | Nurse => {
                            for (i, u) in p.field.iter().enumerate() {
                                let s = u.status;
                                if (u.damage > 0 && self.can_heal(a, i))
                                    || (*t == Nurse
                                        && (s.poisoned || s.burned || s.special.is_some()))
                                {
                                    add(i, 0, 0)
                                }
                            }
                        }
                        Hammer => {
                            for (i, u) in q.field.iter().enumerate() {
                                if self.trainer_protected(1 - a, i, false) {
                                    continue;
                                }
                                for e in 0..u.energy.len() {
                                    add(i, 0, e)
                                }
                            }
                        }
                        EnergySwitch => {
                            for (i, u) in p.field.iter().enumerate() {
                                for e in 0..u.energy.len() {
                                    if !matches!(cards[u.energy[e]].kind, Kind::Energy(_)) {
                                        continue;
                                    }
                                    for j in 0..p.field.len() {
                                        if i != j {
                                            add(j, i, e)
                                        }
                                    }
                                }
                            }
                        }
                        Stretcher if self.recovery_locked(a) => {}
                        Stretcher => {
                            for (i, &id) in p.discard.iter().enumerate() {
                                if matches!(cards[id].kind, Kind::Energy(_) | Kind::Pokemon(_))
                                    && !p.discard[..i].contains(&id)
                                {
                                    add(i, 0, 0)
                                }
                            }
                        }
                        Fennel if !self.healable(a) => {}
                        Ariana
                            if p.deck.is_empty() || p.hand.len() > p.rocket_hand_target(cards) => {}
                        Draw3 if p.deck.is_empty() => {}
                        Iono if p.hand.len() == 1 && q.hand.is_empty() => {}
                        Research | Carmine if p.deck.is_empty() && p.hand.len() == 1 => {}
                        _ => add(0, 0, 0),
                    }
                }
                _ => {}
            }
        }
        if self.phase == Phase::Setup {
            if !p.field.is_empty() {
                out.push(Ready)
            } else if !p.hand.iter().any(|&id| cards[id].basic()) {
                // Optional starters never prevent a no-Basic mulligan.
                out.push(Skip)
            }
            return out;
        }
        for (slot, u) in p.field.iter().enumerate() {
            if cards[u.top()].relic().is_some() {
                out.push(Dismiss { slot })
            }
        }
        self.power_actions(&mut out);
        if self.can_use_stadium() {
            out.push(UseStadium)
        }
        let u = &p.field[0];
        let s = cards[u.top()].stats();
        if !u.status.locked() {
            if cards[u.top()].relic().is_none()
                && !self.retreated
                && (!self.ability_target(a, 0)
                    || self.link(1 - a, 0) != Some(Link::AncientTentacles))
                && !(self.seats[1 - a].trainer.roxie && u.status.poisoned)
                && u.status.no_retreat_until < self.turn
                && p.field.len() > 1
            {
                for pay in special::payments(cards, &u.energy, self.retreat(a), self.holder(a, u)) {
                    for slot in 1..p.field.len() {
                        out.push(Retreat {
                            slot,
                            pay: pay.clone(),
                        })
                    }
                }
            }
            if !p.trainer.geeta
                && !self.attack_frozen(a, 0)
                && u.status.no_attack_until < self.turn
                && !self.attack_blocked_by_hp(a)
            {
                if self.turn != 1 && self.machine_available() {
                    out.push(Machine)
                }
                for (attack, m) in s.attacks.iter().enumerate() {
                    if u.status.spent_attack == Some(attack)
                        || [u.status.cooldown, u.status.disabled]
                            .into_iter()
                            .flatten()
                            .any(|(i, until)| i == attack && until >= self.turn)
                    {
                        continue;
                    }
                    if self.turn == 1
                        && m.effect != Effect::FirstCall
                        && self.link(a, 0) != Some(Link::Debut)
                        && !techniques::commands::first_turn(m.effect)
                    {
                        continue;
                    }
                    if !self.announced(a, m.effect)
                        || quotes
                            .get(attack)
                            .map_or_else(|| self.quote(attack, m).missing, |q| q.missing)
                            != 0
                    {
                        continue;
                    }
                    let mut emit = |attack: usize, effect: Effect, copy: bool| {
                        if !self.announced(a, effect)
                            || self.turn == 2 && matches!(effect, Effect::BenchScale(_))
                        {
                            return;
                        }
                        let total = special::total_units(cards, &u.energy, self.holder(a, u));
                        let n = match effect {
                            Effect::Discard(n) => total.min(n as usize),
                            Effect::DiscardAll => total,
                            Effect::Process(Technique::Return(n)) => total.min(n),
                            _ => 0,
                        };
                        for discard in special::payments(cards, &u.energy, n, self.holder(a, u)) {
                            out.push(if copy {
                                Copy { attack, discard }
                            } else {
                                Attack { attack, discard }
                            });
                        }
                    };
                    if m.effect == Effect::Copy {
                        for (i, other) in cards[q.field[0].top()].stats().attacks.iter().enumerate()
                        {
                            if !borrow::copies_attack(other.effect) {
                                emit(i, other.effect, true)
                            }
                        }
                    } else {
                        emit(attack, m.effect, false)
                    }
                }
            }
        }
        self.borrowed_attacks(&mut out);
        out.push(End);
        if let Some(index) = self.reactions.encore {
            out.retain(|act| {
                matches!(act, End) || matches!(act,Attack{attack,..} if *attack==index)
            })
        }
        out
    }
    /// A rejected index never advances the RNG or changes a zone.
    pub fn step(&mut self, index: usize) -> Result<(), String> {
        let action = self
            .legal()
            .into_iter()
            .nth(index)
            .ok_or("illegal action index")?;
        self.apply(action);
        Ok(())
    }
    pub(crate) fn apply(&mut self, action: Action) {
        self.declare(&action);
        self.remember_last_play(&action);
        let before = self.watch_hands(&action);
        self.apply_action(action);
        self.update_hands(before);
    }
    fn apply_action(&mut self, action: Action) {
        self.remember_suppression();
        self.refresh_venue();
        use Action::*;
        let a = self.actor;
        let cap = self.capacity(a);
        let slimy = matches!(action, Retreat { .. })
            && self.ability_target(a, 0)
            && self.has_link(1 - a, Link::SlimySliding);
        let p = &mut self.seats[a];
        self.steps += 1;
        self.coins.events.clear();
        self.coins.defensive.clear();
        self.coins.forced = self.turn > 0 && p.locks.tails == self.turn;
        if self.turn > 0 && p.locks.trainer_toss == self.turn {
            let card = match &action {
                Equip { hand, .. } | Stadium { hand } | Play { hand, .. } | Ultra { hand, .. } => {
                    Some(*hand)
                }
                PairStadium { left, .. } => Some(*left),
                Place { hand } if self.catalog.cards[p.hand[*hand]].relic().is_some() => {
                    Some(*hand)
                }
                _ => None,
            };
            if let Some(hand) = card {
                if !flip_coin(&mut self.rng, &mut self.coins, false) {
                    let id = if let PairStadium { left, right } = action {
                        let (left, right) = p.take_pair(left, right);
                        p.discard.extend([left, right]);
                        left
                    } else {
                        let id = p.hand.remove(hand);
                        p.discard.push(id);
                        id
                    };
                    if matches!(
                        self.catalog.cards[id].kind,
                        Kind::Trainer(Trainer::Extra(items::Item::Program(
                            items::program::Instruction::Tome
                        )))
                    ) {
                        p.play_second_tome(&self.catalog.cards, false);
                    }
                    if self.steps >= self.limit {
                        self.finish(None, Reason::StepLimit)
                    }
                    return;
                }
            }
        }
        if self.turn > 0 {
            match &action {
                Equip { hand, .. }
                | Play { hand, .. }
                | Ultra { hand, .. }
                | Attach { hand, .. }
                | Place { hand } => p.played.push(p.hand[*hand]),
                _ => {}
            }
        }
        match action {
            Dismiss { slot } => {
                self.discard_unit(a, slot);
                if slot == 0 {
                    self.seats[a].promote = true
                }
                self.settle_main()
            }
            Borrow {
                slot,
                source,
                attack,
                discard,
            } => {
                if slot == 0 {
                    self.copied_source = Some(source);
                    self.attack(attack, &discard, true);
                } else {
                    // Dimensional Hand is declared from this exact Bench slot.
                    // Swapping the Active would change passives, reveal a false
                    // board to the responder, and target the wrong Pokémon.
                    self.bench_attacker = Some(slot);
                    let u = &mut self.seats[a].field[slot];
                    u.previous_move = Some((self.turn, attack, source));
                    u.history.previous_attack = u.history.last_attack;
                    u.history.last_attack = self.turn;
                    self.strike_damage(
                        0,
                        self.catalog.cards[source].stats().attacks[attack].damage,
                        false,
                    );
                }
                if self.pending.is_none() && !self.attack_search {
                    self.finish_turn()
                }
            }
            Machine => self.machine(),
            Power {
                slot,
                source,
                target,
                index,
                count,
            } => self.activate_power(slot, source, target, index, count),
            Equip { hand, slot } => {
                p.field[slot].history.equipped = self.turn;
                p.field[slot].attach_tool(p.hand.remove(hand));
                self.settle_main()
            }
            Stadium { hand } => self.replace_stadium(hand, None),
            PairStadium { left, right } => self.replace_stadium(left, Some(right)),
            UseStadium => self.use_stadium(),
            Resolve { slot, index } => self.resolve_choice(Some((slot, index))),
            Skip if self.phase == Phase::Setup => {
                p.reject_opening();
                p.prepare(&self.catalog.cards, &mut self.rng, self.mulligan_judge);
                self.choose_setup_actor();
            }
            Skip => self.resolve_choice(None),
            First { go_first } => {
                self.first = if go_first { a } else { 1 - a };
                for p in &mut self.seats {
                    p.prepare(&self.catalog.cards, &mut self.rng, self.mulligan_judge)
                }
                self.choose_setup_actor();
                self.phase = Phase::Setup;
            }
            Ultra { hand, discard } => {
                let trainer = p.hand.remove(hand);
                for i in discard.into_iter().rev() {
                    p.discard.push(p.hand.remove(i - usize::from(i > hand)))
                }
                p.discard.push(trainer);
                self.search = Some((Trainer::UltraBall, 1));
                self.phase = Phase::Search;
            }
            Pick { card } => {
                let (t, n) = self.search.unwrap();
                let idx = p.deck.iter().position(|&x| x == card).unwrap();
                p.deck.remove(idx);
                if t.to_bench() {
                    p.field.push(Unit::new(card, self.turn))
                } else {
                    p.hand.push(card);
                    if t != Trainer::FindAny {
                        p.public_picks.push(card)
                    }
                }
                if n > 1 && (!t.to_bench() || p.field.len() < cap) && !p.deck.is_empty() {
                    self.search = Some((t, n - 1))
                } else {
                    self.stop_search()
                }
            }
            StopSearch => self.stop_search(),
            Place { hand } => {
                p.field.push(Unit::new(p.hand.remove(hand), self.turn));
                if self.phase == Phase::Main
                    && self.trigger_link(a, self.seats[a].field.len() - 1, false)
                {
                    // Optional on-play effect queued.
                } else if self.phase == Phase::Main
                    && self.power(a, self.seats[a].field.len() - 1)
                        == Some(crate::mechanics::Power::Hawk)
                    && self.seats[1 - a].field.len() >= 3
                {
                    self.defer(Pending::Hawk)
                } else if self.phase == Phase::Main
                    && self.power(a, self.seats[a].field.len() - 1)
                        == Some(crate::mechanics::Power::Intercept)
                {
                    self.defer(Pending::Follow(extra::Follow::SwitchIn(
                        self.seats[a].field.len() - 1,
                    )))
                }
            }
            Ready => {
                if self.seats[1 - a].field.is_empty() {
                    self.actor = 1 - a
                } else if let Some(i) = [a, 1 - a]
                    .into_iter()
                    .find(|&i| !self.bonus_taken[i] && self.bonus(i) > 0)
                {
                    self.actor = i;
                    self.phase = Phase::Bonus;
                } else {
                    self.begin()
                }
            }
            Bonus { draw } => {
                p.draw(draw);
                self.bonus_taken[a] = true;
                self.phase = Phase::Setup;
            }
            Promote { slot } => {
                p.field.swap(0, slot);
                p.field[0].moved_active = true;
                p.field[0].suppression_live = false;
                p.promote = false;
                self.after_replacement()
            }
            Evolve { hand, slot } => self.evolve(hand, slot),
            Attach { hand, slot } => {
                self.attached = true;
                self.attach_from_hand(hand, slot);
            }
            Play {
                hand,
                target,
                source,
                energy,
            } => self.play(hand, target, source, energy),
            Retreat { slot, pay } => {
                if !slimy || flip_coin(&mut self.rng, &mut self.coins, false) {
                    p.discard_energy(0, &pay);
                    p.switch(slot);
                }
                self.retreated = true
            }
            Attack { attack, discard } => {
                if self.reactions.encore.take().is_none()
                    && self.link(a, 0) == Some(Link::FestivalLead)
                    && self.venue() == Some(crate::mechanics::Stadium::Festival)
                {
                    self.reactions.festival = Some(attack)
                }
                self.attack(attack, &discard, false);
                if self.pending.is_none() && !self.attack_search {
                    self.finish_turn()
                }
            }
            Copy { attack, discard } => {
                self.attack(attack, &discard, true);
                if self.pending.is_none() && !self.attack_search {
                    self.finish_turn()
                }
            }
            End => {
                self.reactions.encore = None;
                self.finish_turn()
            }
        }
        // A copied Supporter may need several choices, searches, even a
        // promotion. Resume attack cleanup only after all of them finish.
        if self.mimicking && self.phase == Phase::Main {
            self.actor = self.current();
            self.finish_turn();
        }
        self.check_entries();
        // Transfers can detach a restricted energy even if the initial attachment was legal.
        self.enforce_energy();
        if self.phase == Phase::Main && !self.offer_attachment_order(false) {
            self.offer_switched(false);
            if self.phase == Phase::Main {
                self.trim_tools();
            }
        }
        // A hand attachment, switching or moving Energy can disable a continuous
        // HP bonus. Resolve resulting KOs before handing the next choice to a bot.
        if self.phase == Phase::Main
            && (0..2).any(|a| {
                self.seats[a].field.len() > self.capacity(a)
                    || self.seats[a]
                        .field
                        .iter()
                        .enumerate()
                        .any(|(i, u)| u.damage > 0 && u.damage >= self.hp(a, i))
            })
        {
            self.settle_main();
        }
        if self.turn > 0
            && self.seats[self.current()]
                .field
                .iter()
                .any(|u| u.status.daydream == self.turn && u.from_hand)
        {
            self.end_after_attachment = true;
        }
        if self.end_after_attachment && self.phase == Phase::Main {
            self.end_after_attachment = false;
            self.finish_turn()
        }
        if self.steps >= self.limit && self.outcome.is_none() {
            self.finish(None, Reason::StepLimit)
        }
    }
    fn attach_from_hand(&mut self, hand: usize, slot: usize) {
        let a = self.actor;
        let cap = self.capacity(a);
        let psychic = self.of_type(a, slot, Element::Psychic);
        let medical_heal = matches!(
            self.catalog.cards[self.seats[a].hand[hand]].kind,
            Kind::Special(Special::Medical)
        ) && self.can_heal(a, slot);
        self.end_after_attachment |= self.seats[a].field[slot].status.daydream == self.turn;
        let triggers = self.hand_attachment_effects(a, slot);
        let p = &mut self.seats[a];
        let id = p.hand.remove(hand);
        p.field[slot].energy.push(id);
        if medical_heal {
            p.field[slot].heal(30, self.turn);
        }
        p.field[slot].hand_attached(triggers, self.turn);
        match self.catalog.cards[id].kind {
            Kind::Special(Special::Jet) if slot > 0 => p.switch(slot),
            Kind::Special(Special::Enriching) => p.draw(4),
            Kind::Special(Special::Therapy | Special::Bubbly) => self.cleanse(),
            Kind::Special(Special::Telepathic)
                if psychic && p.field.len() < cap && !p.deck.is_empty() =>
            {
                self.defer(Pending::PsychicEnergy(2))
            }
            _ => {}
        }
    }

    fn begin(&mut self) {
        self.turn += 1;
        self.end_after_attachment = false;
        self.copied_source = None;
        self.actor = self.current();
        self.seats[self.actor].song_bonus = 0;
        self.seats[self.actor].trainer = Default::default();
        self.phase = Phase::Main;
        self.resume = Resume::Main;
        self.attached = false;
        self.retreated = false;
        self.briar = false;
        self.karate = false;
        self.supported = false;
        self.used_powers.clear();
        for p in &mut self.seats {
            p.switched = None;
            p.drawn.clear();
            p.played.clear();
            for u in &mut p.field {
                u.moved_active = false;
                u.from_hand = false;
            }
        }
        self.stadium_played = false;
        self.stadium_used = false;
        for u in &mut self.seats[self.actor].field {
            u.used = false
        }
        let p = &mut self.seats[self.actor];
        if p.deck.is_empty() {
            self.finish(Some(1 - self.actor), Reason::DeckOut)
        } else {
            p.draw(1)
        }
    }
    fn two(&mut self) -> (&mut Seat, &mut Seat, &mut ChaCha8Rng, &mut Coins) {
        let [x, y] = &mut self.seats;
        if self.actor == 0 {
            (x, y, &mut self.rng, &mut self.coins)
        } else {
            (y, x, &mut self.rng, &mut self.coins)
        }
    }
    fn search_for(&mut self, t: Trainer, n: usize) {
        self.phase = Phase::Search;
        self.search = Some((t, n));
    }
    fn stop_search(&mut self) {
        use Trainer::*;
        let next = match self.search {
            Some((FindItem, _)) if !self.attack_search => Some(FindTools),
            Some((FindTools, _)) if self.box_search => Some(FindSupporter),
            Some((FindSupporter, _)) if self.box_search => Some(FindStadium),
            _ => None,
        };
        if let Some(t) = next.filter(|_| !self.seats[self.actor].deck.is_empty()) {
            self.search_for(t, 1);
            return;
        }
        self.box_search = false;
        if matches!(self.search, Some((Trainer::FindEvolution, _)))
            && !self.seats[self.actor].deck.is_empty()
        {
            self.search_for(Trainer::FindEnergy, 1);
            return;
        }
        self.seats[self.actor].deck.shuffle(&mut self.rng);
        self.phase = Phase::Main;
        self.search = None;
        if self.attack_search {
            self.attack_search = false;
            self.finish_turn()
        }
    }
    fn play(&mut self, hand: usize, target: usize, source: usize, energy: usize) {
        let id = self.seats[self.actor].hand.remove(hand);
        self.resolve_trainer(id, target, source, energy);
    }
    fn resolve_trainer(&mut self, id: Id, target: usize, source: usize, energy: usize) {
        use Trainer::*;
        let copied = self.mimicking;
        let Kind::Trainer(t) = self.catalog.cards[id].kind else {
            unreachable!()
        };
        self.supported |= !copied && t.supporter();
        if t == Lantern {
            if !copied {
                self.seats[self.actor].discard.push(id)
            }
            return self.defer(Pending::Arena(arena::Decision::Fire));
        }
        if t.searches() {
            if !copied {
                self.seats[self.actor].discard.push(id);
            }
            if t != PokeBall || flip_coin(&mut self.rng, &mut self.coins, false) {
                self.search = Some((
                    t,
                    match t {
                        Poffin | Jacq => 2,
                        FindEx => 3,
                        _ => 1,
                    },
                ));
                self.phase = Phase::Search;
            }
            return;
        }

        let owner = self.actor;
        if let Trainer::Extra(items::Item::Program(card)) = t {
            return self.play_program(card, id);
        }
        if let Trainer::Extra(i) = t {
            self.play_item(i, target, source, energy);
            if !copied {
                self.seats[owner].discard.push(id);
            }
            return;
        }
        if self.play_extra(t, target, source, energy) {
            if !copied {
                self.seats[owner].discard.push(id);
            }
            return;
        }
        let can_heal = if matches!(t, Nurse | Fennel | Picnic | Potion) {
            std::array::from_fn(|side| {
                (0..self.seats[owner ^ side].field.len())
                    .map(|i| {
                        self.can_heal(owner ^ side, i)
                            && (side == 0
                                || !self.trainer_protected(owner ^ side, i, t.supporter()))
                    })
                    .collect::<Vec<_>>()
            })
        } else {
            [vec![], vec![]]
        };
        let cards = &self.catalog.cards;
        let heal_turn = self.turn;
        let (p, q, rng, coins) = self.two();
        match t {
            Switch => p.switch(target),
            Boss | CounterCatcher => q.switch(target),
            Catcher => {
                if flip_coin(rng, coins, false) {
                    q.switch(target)
                }
            }
            Hammer => {
                if flip_coin(rng, coins, false) {
                    q.discard_energy(target, &[energy])
                }
            }
            Stretcher => {
                let id = p.discard.remove(target);
                p.public_picks.push(id);
                p.hand.push(id)
            }
            UltraBall | PokeBall | EnergySearch | PokePad | Poffin | NestBall => unreachable!(),
            EnergySwitch => {
                let id = p.field[source].energy.remove(energy);
                p.field[target].energy.push(id)
            }
            Potion | Nurse => {
                let u = &mut p.field[target];
                if can_heal[0][target] {
                    u.heal(if t == Nurse { 60 } else { 30 }, heal_turn);
                }
                if t == Nurse {
                    u.status.special = None;
                    u.status.poisoned = false;
                    u.status.burned = false
                }
            }
            Fennel => {
                for (u, &ok) in p.field.iter_mut().zip(&can_heal[0]) {
                    if ok {
                        u.heal(40, heal_turn)
                    }
                }
            }
            Judge => {
                for seat in [&mut *p, q] {
                    seat.deck.append(&mut seat.hand);
                    seat.deck.shuffle(rng);
                    seat.draw(4)
                }
            }
            Iono => {
                for seat in [&mut *p, q] {
                    // The top of the deck is the last element. Keep its order intact.
                    seat.hand.shuffle(rng);
                    seat.deck.splice(..0, seat.hand.drain(..));
                    seat.draw(seat.prizes.len());
                }
            }
            Research | Carmine => {
                p.discard.append(&mut p.hand);
                p.draw(if t == Carmine { 5 } else { 7 })
            }
            Picnic => {
                for (units, allowed) in [&mut p.field, &mut q.field].into_iter().zip(can_heal) {
                    for (u, ok) in units.iter_mut().zip(allowed) {
                        if ok {
                            u.heal(30, heal_turn)
                        }
                    }
                }
            }
            Draw3 => p.draw(3),
            Ariana => p.draw(p.rocket_hand_target(cards).saturating_sub(p.hand.len())),
            _ => unreachable!(),
        }
        if !copied {
            p.discard.push(id);
        }
    }
    fn attacker_slot(&self) -> usize {
        self.bench_attacker.unwrap_or(0)
    }

    fn attack(&mut self, index: usize, discard: &[usize], copy: bool) {
        let a = self.actor;

        let u = &mut self.seats[a].field[0];
        if u.status.falters(self.turn, &mut self.rng, &mut self.coins) {
            return;
        }
        if u.status.special == Some(Condition::Confused)
            && !flip_coin(&mut self.rng, &mut self.coins, true)
        {
            u.damage += 30 + u.status.confusion_extra;
            return;
        }
        if !self.offer_retry(index, discard, copy) {
            self.use_move(index, discard, copy)
        }
    }
    fn use_move(&mut self, index: usize, discard: &[usize], copy: bool) {
        let a = self.actor;
        let source = self.source_for(copy);
        let m = &self.catalog.cards[source].stats().attacks[index];
        let u = &mut self.seats[a].field[0];
        u.previous_move = Some((self.turn, index, source));
        u.history.previous_attack = u.history.last_attack;
        u.history.last_attack = self.turn;
        match m.name.as_str() {
            "充斥瓦斯" | "Pervasive Gas" => u.history.gas = self.turn,
            "布阵" | "Form Ranks" => u.history.ranks = self.turn,
            _ => {}
        }
        if self.catalog.cards[u.top()].stats().ancient {
            self.seats[a].ancient_attack = self.turn
        }
        if m.effect == Effect::Copy {
            self.defer(Pending::Borrow(borrow::Selection::Source(
                borrow::Invocation::FlipActive,
            )))
        } else if let Effect::Calculated(rule) = m.effect {
            self.calculate(index, copy, rule)
        } else {
            self.strike(index, discard, copy, Default::default())
        }
    }
    fn strike(
        &mut self,
        index: usize,
        discard: &[usize],
        copy: bool,
        mut adjusted: calculation::Adjustment,
    ) {
        use Effect::*;
        let turn = self.turn;
        let a = self.actor;
        let printed = adjusted
            .original_source
            .unwrap_or_else(|| self.source_for(copy));
        let effect = self.catalog.cards[printed].stats().attacks[index].effect;
        if !self.adjust_international(effect, &mut adjusted) {
            return;
        }
        self.before_attack_damage(effect);
        let mist = self.protected(1 - a, 0);
        if effect == Strip && !mist && self.seats[1 - a].field[0].status.shield_until < turn {
            let p = &mut self.seats[1 - a];
            p.discard.extend(p.field[0].take_tools());
        }
        let stadium = self.stadium.is_some();
        let blocked = self.blocks_damage(a);
        let fairy = self.has_power(a, Power::Fairy);
        let crystal = self.has_tool(a, 0, Tool::Crystal);

        let foe_growth = self.has_link(1 - a, Link::WildGrowth);
        let lunar_partner = self.seats[a]
            .field
            .iter()
            .skip(1)
            .any(|u| matches!(self.catalog.cards[u.top()].name.as_str(), "Lunatone" | "月石"));
        let bonus = self.bonus_damage(a);
        let penalty = self.link_penalty(a);
        let weakness_factor = self.weakness_factor();
        let no_weakness = self.has_link(1 - a, Link::Garden)
            || self.has_tool(1 - a, 0, Tool::Goggles)
                && self.catalog.cards[self.seats[1 - a].field[0].top()].field_basic();
        let secondary = self.secondary_type(a, 0);
        let clear_wave = self.link(a, 0) == Some(Link::ClearWave);

        let defense = self.modifier(1 - a, Operation::Defense) + self.armor(1 - a, 0);
        let source = printed;
        let selected = &self.catalog.cards[source].stats().attacks[index];
        let no_return = self.return_locked(a);
        let defense = defense + self.field_defense(1 - a, 0);
        let gear = self.protection(1 - a, 0);
        let scale = if let Scale(f, n) = selected.effect {
            self.factor(a, f).saturating_mul(n)
        } else {
            0
        };
        let can_heal = matches!(selected.effect, Heal(_)) && self.can_heal(a, 0);
        let heal_bench = selected.effect == HealBench && self.can_heal(a, 1);
        let reduce = self.tool_count(1 - a, 0, Tool::Band) as u16;
        let revenge = self.seats[a].last_damage_ko > 0 && self.seats[a].last_damage_ko + 1 == turn;
        let cards = &self.catalog.cards;
        if let Mill(n) = selected.effect {
            self.mill_top(1 - a, n);
        }
        let own_holder = self.holder(a, &self.seats[a].field[0]);
        let foe_holder = self.holder(1 - a, &self.seats[1 - a].field[0]);
        let (p, q, rng, coins) = self.two();
        let u = &mut p.field[0];
        let v = &mut q.field[0];
        let us = cards[u.top()].stats();
        let vs = cards[v.top()].stats();
        let m = selected;
        let mut d = adjusted
            .damage
            .unwrap_or_else(|| m.damage.saturating_add(scale));
        let our_bench = p.field.len() - 1;
        let benches = our_bench + q.field.len() - 1;
        let all_energy = q
            .field
            .iter()
            .map(|b| {
                special::total_units(
                    cards,
                    &b.energy,
                    special::Holder::new(&cards[b.top()], q.prizes.len() > p.prizes.len())
                        .with_growth(foe_growth),
                )
            })
            .sum::<usize>();
        let u = &mut p.field[0];
        let v = &mut q.field[0];
        match m.effect {
            Process(Technique::Wounded(n)) => d = d.saturating_sub(n.saturating_mul(u.damage / 10)),
            Process(Technique::Switched(n)) if u.moved_active => d = d.saturating_add(n),
            Process(Technique::Inspect(n)) => {
                let trainers = q
                    .hand
                    .iter()
                    .filter(|&&id| Trainer::FindTrainer.accepts(&cards[id]))
                    .count() as u16;
                d = d.saturating_add(n.saturating_mul(trainers));
            }
            Lunar if !lunar_partner => return,
            Volley(n) => d = n,
            Chain(n) => {
                while flip_coin(rng, coins, false) {
                    d = d.saturating_add(n)
                }
            }
            BenchScale(n) => d = n * our_bench as u16,
            NeedsStadium if !stadium => return,
            Revenge | Avenge if revenge => d += 90,
            Moon => d += 20 * benches as u16,
            Ember => d += 30 * (6 - q.prizes.len()) as u16,
            Overcharge
                if special::total_units(cards, &u.energy, own_holder)
                    >= m.cost.len() + 2 - usize::from(crystal && us.tera) =>
            {
                d += 80
            }
            ExWave if vs.prizes > 1 => d = 50,
            Chill if vs.element == Element::Fighting => d += 30,
            EnergyField => d = 60 * all_energy as u16,
            HandPower => d = 10 * p.hand.len() as u16,
            RandomBottom if !q.hand.is_empty() => {
                let idx = rng.gen_range(0..q.hand.len());
                let id = q.hand.remove(idx);
                q.revealed_returns.push(id);
                q.deck.push(id);
                q.deck.shuffle(rng);
            }
            Storm => d += (6 - q.prizes.len()) as u16 * 50,
            EnergyBoth | EnergyFoe => {
                let theirs = special::total_units(cards, &v.energy, foe_holder) as u16;
                d += if m.effect == EnergyBoth {
                    30 * (theirs + special::total_units(cards, &u.energy, own_holder) as u16)
                } else {
                    20 * theirs
                }
            }
            CoinRequired if !flip_coin(rng, coins, false) => return,
            CoinBonus(x) if flip_coin(rng, coins, false) => d += x,
            Counters(x) => d += (u.damage / 10) * x,
            FlipDamage(n, x) => {
                for _ in 0..n {
                    if flip_coin(rng, coins, false) {
                        d += x
                    }
                }
            }
            _ => {}
        }
        let bypass = clear_wave || m.effect == Process(Technique::Bypass);
        d = u.status.boosted(index, turn, d);
        let ignore_type = techniques::commands::no_type_modifier(m.effect);
        if m.effect == Pierce || techniques::commands::swift(m.effect) {
            d = d.saturating_add(bonus).saturating_sub(penalty);
            d = gear.apply(q, 0, d, true, rng, coins);
        } else if v.status.shield_until < turn || bypass {
            if blocked && !bypass {
                d = 0;
            }
            if d > 0 {
                d = d.saturating_add(bonus).saturating_sub(penalty)
            }
            let damaging = d > 0;
            if !ignore_type
                && !adjusted.skip_weakness
                && m.effect != Lunar
                && !no_weakness
                && v.status
                    .attack_weakness(
                        if fairy && vs.element == Element::Dragon {
                            Some(Element::Psychic)
                        } else {
                            vs.weakness
                        },
                        turn,
                    )
                    .is_some_and(|e| e == us.element || secondary == Some(e))
            {
                d = d.saturating_mul(weakness_factor)
            }
            if !ignore_type
                && !adjusted.skip_resistance
                && vs
                    .resistance
                    .is_some_and(|e| e == us.element || secondary == Some(e))
                && !matches!(m.effect, IgnoreResistance | Lunar)
            {
                d = d.saturating_sub(vs.resistance_amount)
            }
            if !bypass {
                if damaging {
                    d = d.saturating_add(v.status.after_resistance_bonus(turn));
                }
                d = d.saturating_sub(defense);
                if v.status.reduce_until >= turn {
                    d = d.saturating_sub(v.status.reduction)
                }
                if vs.evolves_from.is_some() && !vs.stage2 {
                    d = d.saturating_sub(30 * reduce)
                }
                if v.status.evolved_wall_until >= turn && us.evolves_from.is_some() {
                    d = d.saturating_sub(100)
                }
            }
            d = gear.apply(q, 0, d, bypass, rng, coins);
            let v = &mut q.field[0];
            if !mist {
                if let Some(c) = adjusted.status {
                    v.status.apply(c)
                }
                if adjusted.poison {
                    v.status.apply(Condition::Poisoned)
                }
            }
            match m.effect {
                RecoilBurn(_) if !mist => v.status.burned = true,
                Inflict(c, coin) if !mist && (!coin || flip_coin(rng, coins, false)) => {
                    v.status.apply(c)
                }
                Revenge if revenge && !mist => v.status.apply(Condition::Paralyzed),
                NoRetreat if !mist => {
                    v.status.no_retreat_until = v.status.no_retreat_until.max(turn + 1)
                }
                FreezeEvolved if !mist && vs.evolves_from.is_some() => {
                    v.status.no_attack_until = turn + 1
                }
                _ => {}
            }
        } else {
            d = 0;
        }
        match m.effect {
            BasicShield => u.status.basic_shield_until = turn + 1,
            SelfConfuse => u.status.apply(Condition::Confused),
            RecoilBurn(n) => u.damage += n,
            Redraw(n) => {
                p.discard.append(&mut p.hand);
                p.draw(n)
            }
            Storm => u.damage += 30,
            Cleanse => {
                u.status.poisoned = false;
                u.status.burned = false;
                u.status.special = None
            }
            ItemLock => q.item_lock = turn + 1,
            Heal(n) if can_heal => u.heal(n, turn),
            Recoil(n) => u.damage += n,
            Draw(n) => p.draw(n as usize),
            NoAttack => u.status.no_attack_until = turn + 2,
            Reduce(n) => {
                u.status.reduction = n;
                u.status.reduce_until = turn + 1
            }
            ShieldCoin if flip_coin(rng, coins, false) => u.status.shield_until = turn + 1,
            Process(Technique::Return(_)) if !no_return => {
                for &i in discard.iter().rev() {
                    p.hand.push(u.energy.remove(i));
                }
            }
            Discard(_) | DiscardAll => {
                let fire = us.element == Element::Fire || secondary == Some(Element::Fire);
                for &i in discard.iter().rev() {
                    p.pay_attack_energy(cards, 0, i, fire)
                }
            }
            _ => {}
        }
        if heal_bench {
            for b in p.field.iter_mut().skip(1) {
                b.heal(100, turn)
            }
        }
        if let Volley(n) | Splash(n) = m.effect {
            for slot in 1..self.seats[1 - a].field.len() {
                self.hit_bench(1 - a, slot, n)
            }
        }
        if m.effect == ExWave {
            for slot in 1..self.seats[1 - a].field.len() {
                if cards[self.seats[1 - a].field[slot].top()].stats().prizes > 1 {
                    self.hit_bench(1 - a, slot, 50);
                }
            }
        }
        if d > 0 {
            self.seats[1 - a].field[0].record_hit(d, turn);
            self.mark_attack_damage(1 - a, 0);
            self.hit = Some((1 - a, 0, m.effect == ExtraPrize))
        }
        self.cleanse();
        match m.effect {
            Process(t) => self.technique(t, d, index, copy),
            HandFuel(n) => self.defer(Pending::Follow(extra::Follow::HandFuel(n, 0))),
            BoardFuel(n) => self.defer(Pending::Follow(extra::Follow::BoardFuel(n, 0))),
            Diverse(n) if !self.seats[a].deck.is_empty() => {
                self.defer(Pending::Follow(extra::Follow::Diverse(n, 0)))
            }
            HandCharge => self.defer(Pending::Follow(extra::Follow::HandCharge)),
            FireRecycle => self.defer(Pending::Follow(extra::Follow::FireRecycle(None))),
            Refill(n) if self.seats[a].hand.len() < n => {
                self.defer(Pending::Follow(extra::Follow::Refill(n)))
            }
            Recruit if !self.seats[a].deck.is_empty() => {
                self.attack_search = true;
                self.search_for(Trainer::PokeBall, 1)
            }
            Wave => self.defer(Pending::Follow(extra::Follow::Wave)),
            EnergySnipe(n) => self.defer(Pending::Snipe(
                n * special::total_units(cards, &self.seats[a].field[0].energy, own_holder) as u16,
            )),
            Aim(n) => self.defer(Pending::Snipe(n)),
            Arc(n) if self.seats[1 - a].field.len() > 1 => self.defer(Pending::Arc(n)),
            BreakEnergy
                if flip_coin(&mut self.rng, &mut self.coins, false)
                    && !mist
                    && self.seats[1 - a].field[0].status.shield_until < turn
                    && !self.seats[1 - a].field[0].energy.is_empty() =>
            {
                self.defer(Pending::BreakEnergy)
            }
            Snipe => self.defer(Pending::Snipe(100)),
            Tail => self.defer(Pending::Snipe(self.seats[a].field[0].damage * 2)),
            FirePump if !self.seats[a].deck.is_empty() => {
                self.defer(Pending::FirePump(2, usize::MAX))
            }
            Shadow if self.seats[1 - a].field.len() > 1 => self.defer(Pending::Shadow),
            SpreadTwo if self.seats[1 - a].field.len() > 1 => self.defer(Pending::Spread(2)),
            DiscardVenue => self.remove_stadium(),
            MayDiscardVenue if stadium => self.defer(Pending::BurnVenue),
            FirstCall
                if !self.seats[a].deck.is_empty()
                    && self.seats[a].field.len() < self.capacity(a) =>
            {
                self.attack_search = true;
                self.search_for(Trainer::FindBasic, 2)
            }
            BenchSearch(n)
                if !self.seats[a].deck.is_empty()
                    && self.seats[a].field.len() < self.capacity(a) =>
            {
                self.attack_search = true;
                self.search_for(Trainer::FindBasic, n)
            }
            EnergyPair if !self.seats[a].deck.is_empty() => {
                self.attack_search = true;
                self.search_for(Trainer::FindTwoEnergy, 2)
            }
            Charge => self.defer(Pending::Charge(2, 0)),
            Restore => self.defer(Pending::Restore(3)),
            Spread if self.seats[1 - a].field.len() > 1 => self.defer(Pending::Spread(6)),
            _ => {}
        }
    }
    fn finish(&mut self, winner: Option<usize>, reason: Reason) {
        self.phase = Phase::Finished;
        self.outcome = Some(Outcome { winner, reason });
    }
    fn check_score(&mut self) {
        let score = |i: usize| {
            self.seats[i].prizes.is_empty() as u8 + self.seats[1 - i].field.is_empty() as u8
        };
        let (x, y) = (score(0), score(1));
        if x + y > 0 {
            if x == y {
                self.simultaneous()
            } else {
                let w = usize::from(y > x);
                self.finish(
                    Some(w),
                    if self.seats[w].prizes.is_empty() {
                        Reason::Prizes
                    } else {
                        Reason::EmptyField
                    },
                )
            }
        } else if self.player.is_some() {
            self.adjudicate(false);
        }
    }
    fn finish_turn(&mut self) {
        self.mimicking = false;
        if self.outcome.is_some() || self.offer_attachment_order(true) {
            return;
        }
        let attacker = self.attacker_slot();
        let opponent = 1 - self.current();
        // Resolve survival replacements before other on-hit reactions, once
        // all attack choices and targets have been committed.
        if let Some(slot) = self.seats[opponent]
            .field
            .iter()
            .position(|u| u.survival_order.is_some())
        {
            self.actor = opponent;
            return self.defer(Pending::Equipment(equipment::Event::SurvivalOrder(slot)));
        }
        if self.hit.is_some() || self.bench_hits != 0 {
            self.react_to_damage(opponent);
        }
        if self
            .hit
            .is_some_and(|(owner, slot, _)| owner == opponent && slot == 0)
        {
            let affected = self.ability_counter_target(1 - opponent, attacker);
            let reflect = match self.power(opponent, 0) {
                Some(Power::Reflect(n)) if affected => n,
                _ => 0,
            };
            match self.link(opponent, 0) {
                Some(Link::PoisonHit) if affected && attacker == 0 => self.seats[1 - opponent]
                    .field[0]
                    .status
                    .apply(Condition::Poisoned),
                Some(Link::BurnHit) if affected && attacker == 0 => {
                    self.seats[1 - opponent].field[0].status.burned = true
                }
                _ => {}
            }
            self.cleanse();
            let spiky = self.seats[opponent].field[0]
                .energy
                .iter()
                .filter(|&&id| matches!(self.catalog.cards[id].kind, Kind::Special(Special::Spiky)))
                .count() as u16;
            let counters = self.seats[opponent].field[0]
                .status
                .counter_stance
                .filter(|&(_, end)| end >= self.turn)
                .map_or(0, |(n, _)| n);
            let n = self.modifier(opponent, Operation::CounterOnHit)
                + reflect
                + 2 * spiky
                + counters * u16::from(!self.cage_shields(1 - opponent, attacker))
                + self.tool_counters(opponent);
            let mirror = if self.seats[opponent].field[0].status.mirror_until == self.turn {
                self.seats[opponent].field[0].history.hit_damage
            } else {
                0
            };
            self.seats[1 - opponent].field[attacker].damage += 10 * n + mirror;
            self.cleanse();
        }
        self.reactive_tools(0)
    }
    fn after_reactions(&mut self) {
        self.copied_source = None;
        let opponent = 1 - self.current();
        if !self.after_hit_choices(opponent) {
            self.finish_hits()
        }
    }
    fn finish_hits(&mut self) {
        let opponent = 1 - self.current();
        if self
            .hit
            .is_some_and(|(owner, slot, _)| owner == opponent && slot == 0)
            && self.lethal_damage(opponent, 0)
        {
            let attacker = self.attacker_slot();
            if self.power(opponent, 0) == Some(Power::Thorns)
                && self.ability_counter_target(1 - opponent, attacker)
            {
                self.seats[1 - opponent].field[attacker].damage += 60
            }
            if !self.post_switch.is_some_and(|(a, _)| a == opponent)
                && self.share_available(opponent, 1)
            {
                self.actor = opponent;
                self.defer(Pending::Share(1));
                return;
            }
        }
        self.complete_turn()
    }
    fn complete_turn(&mut self) {
        let a = self.current();
        if let Some(attack) = self.reactions.festival.take() {
            if !self.seats[a].promote
                && self.seats[a].field[0].damage < self.hp(a, 0)
                && self.venue() == Some(Stadium::Festival)
                && self.link(a, 0) == Some(Link::FestivalLead)
            {
                self.reactions.encore = Some(attack);
                self.resume = Resume::Main;
                self.resolve_knockouts();
                return self.advance();
            }
        }
        // Resolve on-hit reactions on the original pair before moving them.
        let owner = self.current();
        if !self.seats[owner].promote {
            if let Some(i) = self.seats[owner].field[0].status.switch_to {
                self.seats[owner].switch(i);
                self.remember_suppression();
                self.cleanse();
            }
        }
        if let Some((owner, slot)) = self.post_switch {
            self.seats[owner].switch(slot);
            if let Some((target, i, _)) = &mut self.hit {
                if *target == owner && *i == 0 {
                    *i = slot;
                }
            }
            self.cleanse();
        }
        if !self.offer_switched(true) {
            self.end_effects()
        }
    }
    fn end_effects(&mut self) {
        // Finish attack knockouts, prizes and promotions before checking
        // end-of-turn conditions such as Amarys.
        self.resume = Resume::EndTurn;
        self.finish_attack_knockouts();
        self.bench_attacker = None;
        self.post_switch = None;
        self.advance()
    }
    fn resolve_end_turn(&mut self) {
        let owner = self.current();
        if self.has_tool(owner, 0, Tool::Leftovers) && self.can_heal(owner, 0) {
            let n = self.tool_count(owner, 0, Tool::Leftovers) as u16;
            self.seats[owner].field[0].heal(20 * n, self.turn);
        }
        if self.link(owner, 0) == Some(Link::QuakingDemolition) {
            self.mill_top(owner, 5);
        }
        let extra = self.modifier(owner, Operation::EndDraw);
        if extra > 0 {
            self.seats[owner].draw(extra as usize)
        }
        if let Some((amount, end)) = self.seats[owner].field[0].status.delayed {
            if end == self.turn {
                let damage = &mut self.seats[owner].field[0].damage;
                *damage = damage.saturating_add(amount);
            }
        }
        let glasses = self.tool_count(owner, 0, Tool::Glass);
        let p = &self.seats[owner];
        if glasses != 0 && p.field[0].damage < self.hp(owner, 0) {
            if p.trainer.amarys && p.hand.len() >= 5 {
                return self.defer(Pending::Equipment(equipment::Event::EndOrder(glasses)));
            }
            return self.offer_glass(glasses);
        }
        self.end_cleanup()
    }
    fn resolve_amarys(&mut self) {
        let p = &mut self.seats[self.current()];
        if std::mem::take(&mut p.trainer.amarys) && p.hand.len() >= 5 {
            p.discard.append(&mut p.hand);
        }
    }
    fn offer_glass(&mut self, n: usize) {
        let event = equipment::Event::Glass(n);
        if self.gear_choices(event) != [Action::Skip] {
            return self.defer(Pending::Equipment(event));
        }
        self.end_cleanup()
    }
    fn end_cleanup(&mut self) {
        let owner = self.current();
        self.resolve_amarys();
        self.delayed_exit(owner);
        self.expire_energy(owner);
        self.clear_machines();
        self.resume = Resume::Checkup;
        self.resolve_knockouts();
        self.coins.forced = false;
        self.advance()
    }
    // Promotion can interrupt both attack resolution and checkup.
    fn advance(&mut self) {
        if matches!(
            self.pending,
            Some(
                Pending::Ability(Link::LuckyPrize, _) | Pending::Claim { .. } | Pending::CheckOrder
            )
        ) || self.outcome.is_some()
        {
            return;
        }
        let current = self.current();
        if self.trim_tools() {
            return;
        }
        for i in [self.trim_first, 1 - self.trim_first] {
            if self.seats[i].field.len() > self.capacity(i) - usize::from(self.seats[i].promote) {
                self.actor = i;
                self.defer(Pending::Trim(i));
                return;
            }
        }
        let first = if self.seats[current].locks.promote_first == self.turn {
            current
        } else {
            1 - current
        };
        for i in [first, 1 - first] {
            if self.seats[i].promote {
                self.actor = i;
                self.phase = Phase::Promote;
                return;
            }
        }
        if self.resume == Resume::EndTurn {
            self.actor = current;
            return self.resolve_end_turn();
        }
        if self.resume == Resume::Main {
            self.actor = current;
            self.phase = Phase::Main;
            return;
        }
        if self.resume == Resume::NextTurn {
            self.begin();
            return;
        }
        if self.player.is_some() && self.adjudicate(true) {
            return;
        }
        self.resume = Resume::NextTurn;
        self.scenario_checkup();
        self.start_checkup();
    }
}
