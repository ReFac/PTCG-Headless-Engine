//! Reviewed, parameterized attack plans. Only the public, bounded state of
//! unfinished selections is stored in Pending. All deck access happens after
//! the player has used the move, including "up to" searches which find zero.
use super::*;
use serde::Deserialize;
mod international;
pub use international::*;
mod ongoing;
mod resources;
mod strikes;
mod timing;
pub use ongoing::*;
mod relocate;
mod zones;
pub use relocate::*;
mod planning;
pub use planning::*;
pub use zones::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Source {
    Deck,
    Hand,
    Discard,
    EnemyDiscard,
    Top(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Filter {
    Any,
    // Continuation of an unrestricted search after one card was taken.
    Additional,
    Energy,
    BasicEnergy,
    Special,
    Typed(Element),
    Printed(Element),
    Distinct(u16),
    Rainbow(u16),
    Paired(u8, u8),
    FireFamily,
    BasicOrPokemon,
    Stadium,
    ItemOrTool,
    Pokemon,
    Basic,
    BasicGrass,
    BasicPsychic,
    GrassOrStadium,
    Rotom,
    FightingResist,
    Tome,
    Lampent,
    Surskit,
    BasicSteven,
    BasicLillie,
    Misty,
    OfType(Element),
    Froakie,
    Grubbin,
    Charjabug,
    Clefairy,
    Maushold,
    MunnaTrainer,
}
impl Filter {
    fn accepts(self, card: &Card) -> bool {
        use Filter::*;
        match self {
            Any | Additional => true,
            Energy => matches!(card.kind, Kind::Energy(_) | Kind::Special(_)),
            BasicEnergy => matches!(card.kind, Kind::Energy(_)),
            Special => matches!(card.kind, Kind::Special(_)),
            Printed(e) => matches!(card.kind, Kind::Energy(t) if e == t),
            Distinct(mask) => matches!(card.kind, Kind::Energy(t) if mask & (1 << t as u16) == 0),
            Rainbow(mask) => matches!(&card.kind,Kind::Pokemon(s) if mask&(1<<s.element as u16)!=0),
            Paired(g, l) => {
                (g > 0 && Printed(Element::Grass).accepts(card))
                    || (l > 0 && Printed(Element::Lightning).accepts(card))
            }
            FireFamily => {
                Printed(Element::Fire).accepts(card) || OfType(Element::Fire).accepts(card)
            }
            BasicOrPokemon => BasicEnergy.accepts(card) || Pokemon.accepts(card),
            Stadium => matches!(card.kind, Kind::Stadium(_)),
            ItemOrTool => {
                matches!(card.kind, Kind::Tool(_))
                    || matches!(card.kind, Kind::Trainer(t) if !t.supporter())
            }
            Pokemon => matches!(card.kind, Kind::Pokemon(_)),
            Basic => card.basic(),
            BasicGrass => card.basic() && card.stats().element == Element::Grass,
            BasicPsychic => card.basic() && card.stats().element == Element::Psychic,
            GrassOrStadium => OfType(Element::Grass).accepts(card) || Stadium.accepts(card),
            Rotom => {
                Pokemon.accepts(card)
                    && (card.name.contains("Rotom") || card.name.contains("洛托姆"))
            }
            FightingResist => {
                Pokemon.accepts(card) && card.stats().resistance == Some(Element::Fighting)
            }
            Tome => card.name == "Transformation Tome",
            Lampent => matches!(card.name.as_str(), "Lampent" | "灯火幽灵"),
            Surskit => matches!(card.name.as_str(), "Surskit" | "溜溜糖球"),
            BasicSteven => card.basic() && card.affiliation("大吾的", "Steven"),
            BasicLillie => card.basic() && card.affiliation("莉莉艾的", "Lillie"),
            Misty => Pokemon.accepts(card) && card.affiliation("小霞的", "Misty"),
            OfType(e) => matches!(&card.kind,Kind::Pokemon(s) if s.element==e),
            Froakie => matches!(card.name.as_str(), "呱呱泡蛙" | "Froakie"),
            Grubbin => matches!(card.name.as_str(), "强颚鸡母虫" | "Grubbin"),
            Charjabug => matches!(card.name.as_str(), "虫电宝" | "Charjabug"),
            Clefairy => matches!(card.name.as_str(), "皮皮" | "Clefairy"),
            Maushold => matches!(
                card.name.as_str(),
                "一家鼠" | "一家鼠ex" | "Maushold" | "Maushold ex"
            ),
            MunnaTrainer => matches!(card.name.as_str(), "真菰" | "Fennel"),
            Typed(_) => unreachable!("typed supply requires a holder"),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Destination {
    Hand,
    Secret,
    HandPivot,
    Deck,
    Bench,
    CallAndMove,
    Evolve(u16),
    EvolveBench(u16),
    EvolveDark(u16),
    Active,
    Field,
    Rear,
    One,
    OneBasic,
    OneRear,
    Lightning,
    GrassRear,
    Fixed(usize),
    Future,
    Tera,
    Dragon,
    Different(u16),
    Houndour(u16),
    HealRear,
    HealActive,
    PoisonSelf,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Follow {
    Discard,
    Back,
    Shuffle,
    Move,
    MoveOne,
    MoveTo(usize),
    Reduce,
    Paralyze,
    Pivot,
    Freeze,
    Lock,
    Heal,
    Aim(u16, usize),
    Arc(u16),
    ArcEx,
    Doom,
    ShuffleFoe,
    Prize,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Area {
    Active,
    Any,
    Bench,
    Damaged,
    DamagedBench,
    AnyEx,
    BenchEx,
    ExOrV,
    BenchExOrV,
    Ability,
    Six,
    BasicBench,
    BasicActive,
    LowHp,
    SpecialAttached,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Hit {
    Pierce(u16),
    Damage(u16),
    Counters(u16),
    Leave(u16),
    Defeat,
    Scale(u16),
    Multiply(u16),
    Tauros,
    NoWeakness(u16),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Trigger {
    Always,
    Heads,
    Tails,
    DoubleHeads,
    TripleHeads,
    Conditioned,
    SixCounters,
    DoubleTails,
    Asleep,
    Four,
    Basic,
    Special,
    Dragon,
    Second,
    Last,
    EmptyDeck,
    Stadium,
    Flamigo,
    Knockout,
    Stage2,
    Ex,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum State {
    SevereConfusion(u16),
    Harden(u16),
    Surcharge(usize, usize),
    Toxic(u16),
    Paralyze,
    DeepSleep,
    Both(Condition),
    Venom(Condition),
    VenomConfuse,
    Triple,
    SleepDraw,
    BurnSelf,
    PoisonCooldown,
    ConfuseTrap,
    Block,
    BlockSelf,
    Trap,
    Stun,
    Spent,
    ItemLock,
    ConfuseLock,
    Immunity,
    Reflect(u16),
    Shield,
    Delay(u16),
    Disable,
    Riposte,
    AncientWall,
    EvoWall,
    FlashingBarrier,
    LavaWall,
    PouncingTrap,
    Electrified,
    CursedRoots,
    Exposed,
    NoWeakness,
    StealWeakness(Element),
    Weakness,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Command {
    International(Intl),
    /// Decide whether to search before inspecting the deck.
    MaySearch(Filter, Destination, usize),
    PsychicAttachment(usize),
    Plan(InspectDeck),
    Relocate(Shift),
    BenchCounters(usize),
    FullRecovery,
    FreeSwitch,
    Salandit,
    MouseMill,
    AncientMill,
    Wings,
    Abilities,
    RainbowSearch,
    PunishEx,
    PunishStage,
    OngoingRule(Ongoing),
    ChooseLock,
    Exchange(Zone),
    // Resource transfers: source, filter, destination, cards left, may stop.
    Take(Source, Filter, Destination, usize, bool),
    // Simplified Chinese D-05 requires a first choice for a public
    // discard-pile "up to" when one exists. Later choices are optional.
    FirstDiscardPick(Source, Filter, Destination, usize),
    FirstCall,
    FirstGrow,
    TakeByBench,
    TakeByPrizes,
    SalvageRoll,
    RechargeRoll,
    ChainCharge,
    WaterCharge,
    GrassCall,
    Gamble(bool),
    OpponentMove,
    // Attached energy is paid in units, but moves in whole physical cards.
    Pay(bool, Filter, usize, Follow, bool),
    FlipDiscard,
    DiscardChain(bool),
    TailsLoss,
    LoseSpecial,
    DamageParalyze,
    HandFuel(usize),
    // Choose distinct targets before applying the entire strike.
    Strike(Area, Hit, usize, u16),
    All(Area, Hit),
    When(Trigger, Area, Hit, usize),
    HurtSelf(u16, Trigger),
    Knockout(Trigger, u16),
    BothKnockedOut,
    LastTen,
    Split,
    Transfer(bool, bool, bool),
    TransferEnemy,
    HealAncient,
    HealAllBasic,
    CoinHeal,
    BothBench(u16, bool),
    PrizeSplash,
    PrizeArc,
    FieldScale,
    PowerMill,
    EnergyMill,
    StadiumSplash,
    GrassCounters,
    HeadsOrTails,
    FieldCounters,
    Recoil,
    WoundedAll,
    RecoilAll,
    PivotAll,
    InflictState(Trigger, State),
    ChooseCondition,
    ChooseWeakness,
    PullSleep(bool),
    CoinPull,
    MayPush,
    PushHit,
    DoubleSwitch,
    LightningSwitch,
    ConfusionRoll,
    Shuffle(usize, usize),
    PickShuffle,
    MillDeck(bool, usize),
    MillHeads(usize, usize),
    DrawBottom,
    MayDraw,
    DrawUntilMatch,
    ChainDraw,
    HandLoss(usize, bool),
    PayHand(usize),
    Cycle,
    Trade,
    BlindLoss(usize, bool),
    BlindMill,
    BlindRoll(usize),
    PeekLoss(usize),
    StripTools(usize),
    CoinPivot,
}
use Command::*;
pub(in crate::game) fn first_turn(effect: Effect) -> bool {
    matches!(
        effect,
        Effect::Process(Execute(
            Command::FirstCall
                | FirstGrow
                | International(Intl::QuickGift | Intl::FastFlight | Intl::ThunderClad)
        ))
    )
}

impl Game<'_> {
    fn choose_command(&mut self, command: Command) {
        self.defer(Pending::Process(Execute(command)));
    }
    fn heads(&mut self, n: usize) -> usize {
        (0..n)
            .filter(|_| flip_coin(&mut self.rng, &mut self.coins, false))
            .count()
    }
    fn chain_heads(&mut self) -> usize {
        let mut n = 0;
        while flip_coin(&mut self.rng, &mut self.coins, false) {
            n += 1
        }
        n
    }
    fn stopped(&self, b: usize, i: usize) -> bool {
        self.protected(b, i) || self.seats[b].field[i].status.shield_until >= self.turn
    }
    pub(super) fn start_command(&mut self, cmd: Command, index: usize, copy: bool) {
        match cmd {
            International(rule) => self.international_start(rule, index, copy),
            MaySearch(_, to, _) => {
                let a = self.current();
                let p = &self.seats[a];
                if !p.deck.is_empty()
                    && (to != Destination::Bench || p.field.len() < self.capacity(a))
                {
                    self.choose_command(cmd);
                }
            }
            Take(..) | FirstCall | FirstGrow | TakeByBench | TakeByPrizes | SalvageRoll
            | RechargeRoll | ChainCharge | WaterCharge | GrassCall | Gamble(_) | OpponentMove
            | Pay(..) | FlipDiscard | DiscardChain(_) | TailsLoss | LoseSpecial
            | DamageParalyze | HandFuel(_) => self.resource_start(cmd),
            Strike(..) | All(..) | When(..) | HurtSelf(..) | Knockout(..) | BothKnockedOut
            | LastTen | Split | Transfer(..) | TransferEnemy | HealAncient | HealAllBasic
            | CoinHeal | BothBench(..) | PrizeSplash | PrizeArc | FieldScale | PowerMill
            | EnergyMill | StadiumSplash | GrassCounters | HeadsOrTails | FieldCounters
            | Recoil | WoundedAll | RecoilAll | PivotAll => self.strike_start(cmd),
            Plan(plan) => self.plan_start(plan),
            Relocate(s) => self.shift_start(s),
            BenchCounters(_) => self.choose_command(cmd),
            FullRecovery => self.technique(Recover(Target::Bench, u16::MAX), 0, 0, false),
            FreeSwitch => self.technique(Pivot(true), 0, 0, false),
            RainbowSearch => {
                let mut mask = 0;
                for &id in &self.seats[self.current()].field[0].energy {
                    if let Kind::Energy(e) = self.catalog.cards[id].kind {
                        mask |= 1 << e as u16
                    }
                }
                self.choose_command(Take(
                    Source::Deck,
                    Filter::Rainbow(mask),
                    Destination::Hand,
                    5,
                    true,
                ))
            }
            PunishEx => {
                if self.check_trigger(Trigger::Ex) {
                    self.resource_start(Pay(true, Filter::Energy, 1, Follow::Discard, false))
                }
            }
            PunishStage => {
                if self.check_trigger(Trigger::Stage2) {
                    self.resource_start(Pay(true, Filter::Energy, 2, Follow::Back, true))
                }
            }
            OngoingRule(e) => self.ongoing_effect(e, index, copy),
            Exchange(z) => self.zone_start(z),
            _ => self.timing_start(cmd, index, copy),
        }
    }
    pub(super) fn command_choices(&self, cmd: Command) -> Vec<Action> {
        let mut out = Vec::new();
        let mut add = |slot, index| out.push(Action::Resolve { slot, index });
        let optional = match cmd {
            International(rule) => self.international_choices(rule, &mut add),
            MaySearch(..) => {
                add(0, 0);
                true
            }
            FirstDiscardPick(src, f, to, n) => {
                self.resource_choices(Take(src, f, to, n, false), &mut add)
            }
            Take(..) | Pay(..) | HandFuel(_) => self.resource_choices(cmd, &mut add),
            Strike(..) | Transfer(..) | TransferEnemy | HealAncient => {
                self.strike_choices(cmd, &mut add)
            }
            BenchCounters(_) => {
                let b = 1 - self.current();
                for i in 1..self.seats[b].field.len() {
                    if !self.stopped(b, i) && !self.counter_protected(b, i) {
                        add(i, 0)
                    }
                }
                false
            }
            PsychicAttachment(_) => return self.psychic_choices(),
            Plan(plan) => self.plan_choices(plan, &mut add),
            Relocate(s) => self.shift_choices(s, &mut add),
            ChooseLock => {
                add(0, 0);
                add(0, 1);
                false
            }
            Exchange(z) => self.zone_choices(z, &mut add),
            _ => self.timing_choices(cmd, &mut add),
        };
        if optional || out.is_empty() {
            out.push(Action::Skip)
        }
        out
    }
    pub(super) fn finish_command(&mut self, cmd: Command, choice: Option<(usize, usize)>) {
        match cmd {
            International(rule) => self.international_finish(rule, choice),
            MaySearch(filter, to, count) => {
                if choice.is_some() {
                    self.choose_command(Take(Source::Deck, filter, to, count, true));
                }
            }
            FirstDiscardPick(src, f, to, n) => {
                self.resource_finish(Take(src, f, to, n, true), choice)
            }
            Take(..) | Pay(..) | HandFuel(_) => self.resource_finish(cmd, choice),
            Strike(..) | Transfer(..) | TransferEnemy | HealAncient => {
                self.strike_finish(cmd, choice)
            }
            BenchCounters(n) => {
                if let Some((slot, _)) = choice {
                    let b = 1 - self.current();
                    self.seats[b].field[slot].damage += 10;
                    if n > 1 {
                        return self.choose_command(BenchCounters(n - 1));
                    }
                }
            }
            PsychicAttachment(n) => {
                self.psychic_pick(n, choice);
                if let Some(Pending::PsychicEnergy(left)) = self.pending {
                    self.pending = Some(Pending::Process(Execute(PsychicAttachment(left))))
                }
            }
            Plan(plan) => self.plan_finish(plan, choice),
            Relocate(s) => self.shift_finish(s, choice),
            ChooseLock => {
                let b = 1 - self.current();
                if choice.unwrap().1 == 0 {
                    self.seats[b].item_lock = self.turn + 1
                } else {
                    self.seats[b].locks.supporter = self.turn + 1
                }
            }
            Exchange(z) => self.zone_finish(z, choice),
            _ => self.timing_finish(cmd, choice),
        }
        if self.pending.is_some() {
            return;
        }
        self.actor = self.current();
        self.cleanse();
        self.finish_turn();
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod international_tests;
