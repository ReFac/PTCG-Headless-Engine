//! Conditioned attacks. A printing binds by the complete structured move,
//! including costs and printed damage, never by its (often shared) name.
use super::*;
use serde::Deserialize;
use std::{collections::HashMap, sync::OnceLock};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum Rule {
    Invoke(borrow::Invocation),
    Require(Gate),
    Bonus(Metric, u16),
    Minus(u16),
    MinusEnergy(u16),
    Recycle(Element, u16),
    InspectEnergy(u16),
    Flip(Trials, u16),
    Ladder(u16, u16, u16),
    BothHeads(u16),
    CoinGuard,
    CoinRecoil,
    CoinHeal,
    CoinLock,
    Mill(MillKind, u16),
    All(Element, u16),
    EvolvedRoar,
    LoseTool,
    LoseVenue,
    Spend(Resource, usize, u16),
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum Gate {
    NotEvolved,
    Damaged,
    Prizes34,
    Confused,
    ThreeCards,
    UnderFour,
    Burn,
    Switched,
    Ex,
    Lake,
    FiveBench,
    HandsEqual,
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum Metric {
    Magneton,
    Wattrel,
    WoundedTauros,
    DarkEvolution,
    BothTools,
    LastPrizes,
    Rolling,
    PoisonOrBurn,
    LostHop,
    WaterPivot,
    Rosa,
    Rats,
    Emma,
    HotBench,
    Fossils,
    Sneak,
    Shadowy,
    TwoCounters,
    Legendary,
    StormEmerald,
    Sushi,
    Family,
    RocketPlayed,
    Prizes24,
    RocketDiscard,
    GasTeam,
    Tool,
    Healed,
    Star,
    CoinChest,
    Hopper,
    Giovanni,
    Erika,
    ThreeEnergy,
    King,
    Tulip,
    RocketAttached,
    Hurt,
    ElectricBench,
    HighStage,
    LeafBench,
    EthanDiscard,
    Cynthia,
    FightingLost,
    EthanLost,
    AncientAlly,
    Gas,
    Ranks,
    ExtraEnergy,
    Balloon,
    Taken,
    Evolved,
    Empty,
    Stadium,
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum Trials {
    Water,
    Twice,
    Energy,
    Fire,
    Metal,
    Both,
    DarknessTeam,
    BenchTails,
    ParalyzeOne,
    ParalyzeTwo,
    ConfuseNone,
    UntilTails,
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum MillKind {
    BasicWater,
    BugOut,
    Both,
    Energy,
    Heavy,
    Misty,
    Future,
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum Resource {
    AllDiscard,
    ShuffleEnergy,
    FieldFire,
    Attached,
    RocketHand,
    HandEnergy,
    Blades,
    ReturnWater,
    TripleMetal,
    HandMetal,
    AttachedBasic,
    ShownTypes,
    Hand,
    GrassHand,
    WaterHand,
    ToolsHand,
    Types,
    Water,
    Grass,
    Field,
    Metal,
    Fire,
    Bolt,
    Fist,
    BasicBench,
    Bench,
    Attach,
    Tool,
    Wound,
    Combee,
    Two,
    ReturnAll,
    Stadium,
    EntireHand,
    Recoil,
    Lock,
    ReturnSelf,
    Pull,
    BothReturn,
    FaceUp,
    Taken,
}
pub(crate) fn registered(m: &serde_json::Value) -> Option<Effect> {
    static TABLE: OnceLock<HashMap<u64, Rule>> = OnceLock::new();
    let rules = TABLE.get_or_init(|| {
        let mut map = HashMap::new();
        for line in include_str!("../../data/effects/calculations.tsv").lines() {
            let mut cols = line.split('\t');
            let key = u64::from_str_radix(cols.nth(2).unwrap(), 16).unwrap();
            let rule = serde_json::from_str(cols.next().unwrap())
                .unwrap_or_else(|e| panic!("{line}: {e}"));
            assert!(map.insert(key, rule).is_none());
        }
        map
    });
    let key = serde_json::to_vec(m)
        .ok()?
        .into_iter()
        .fold(0xcbf29ce484222325u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
        });
    rules.get(&key).copied().map(Effect::Calculated)
}

#[derive(Clone, Copy, Default, Debug, Serialize)]
pub struct History {
    pub equipped: u32,
    pub healed: u32,
    pub hit_turn: u32,
    pub hit_damage: u16,
    pub last_attack: u32,
    pub previous_attack: u32,
    pub rolling: u32,
    pub gas: u32,
    pub ranks: u32,
    pub(super) return_after_attack: bool,
}
impl Unit {
    fn evolved_from(&self, cards: &[Card], turn: u32, names: &[&str]) -> bool {
        self.entered == turn
            && self.stack.len() > 1
            && names.contains(&cards[self.stack[self.stack.len() - 2]].name.as_str())
    }
    pub(super) fn heal(&mut self, n: u16, turn: u32) {
        if self.damage > 0 && n > 0 {
            self.history.healed = turn;
            self.damage = self.damage.saturating_sub(if self.double_heal {
                n.saturating_mul(2)
            } else {
                n
            })
        }
    }
    pub(super) fn record_hit(&mut self, n: u16, turn: u32) {
        if n > 0 {
            if self.history.hit_turn != turn {
                self.history.hit_damage = 0;
            }
            self.history.hit_turn = turn;
            self.history.hit_damage = self.history.hit_damage.saturating_add(n);
        }
    }
}
#[derive(Default)]
pub(super) struct Adjustment {
    pub original_source: Option<Id>,
    pub damage: Option<u16>,
    pub skip_weakness: bool,
    pub skip_resistance: bool,
    pub status: Option<Condition>,
    pub poison: bool,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct Choice {
    attack: usize,
    copy: bool,
    resource: Resource,
    limit: usize,
    rate: u16,
    count: usize,
    types: u16,
    // A 60-card deck fits in one mask per slot. Preserve the initial supply
    // until all choices have been made (Luminous and Boomerang in particular).
    selected: [u64; 9],
}
fn balloon(name: &str) -> bool {
    matches!(name, "飘飘球" | "随风球" | "Drifloon" | "Drifblim")
}
fn is_energy(c: &Card) -> bool {
    matches!(c.kind, Kind::Energy(_) | Kind::Special(_))
}
impl Game<'_> {
    pub(super) fn shuffle_unit(&mut self, a: usize, i: usize) {
        let p = &mut self.seats[a];
        let mut u = p.field.remove(i);
        p.deck.append(&mut u.stack);
        p.deck.append(&mut u.energy);
        p.deck.extend(u.take_tools());
        p.deck.shuffle(&mut self.rng);
        if i == 0 {
            p.promote = true
        }
    }
    fn gate(&self, gate: Gate) -> bool {
        use Gate::*;
        let a = self.actor;
        let p = &self.seats[a];
        let q = &self.seats[1 - a];
        let u = &p.field[0];
        let v = &q.field[0];
        let cards = &self.catalog.cards;
        let ally = |names: &[&str]| {
            p.field[1..]
                .iter()
                .any(|b| names.contains(&cards[b.top()].name.as_str()))
        };
        match gate {
            NotEvolved => u.stack.len() == 1 || u.entered != self.turn,
            Damaged => v.damage > 0,
            Prizes34 => matches!(q.prizes.len(), 3 | 4),
            Confused => u.status.special == Some(Condition::Confused),
            ThreeCards => p.hand.len() == 3,
            UnderFour => u.damage < 40,
            Burn => v.status.burned,
            Switched => u.moved_active,
            Ex => cards[v.top()].stats().prizes > 1,
            Lake => ally(&["由克希", "Uxie"]) && ally(&["亚克诺姆", "Azelf"]),
            FiveBench => p.field.len() > 5,
            HandsEqual => p.hand.len() == q.hand.len(),
        }
    }
    pub(super) fn metric(&self, m: Metric) -> u16 {
        use Metric::*;
        let a = self.actor;
        let p = &self.seats[a];
        let q = &self.seats[1 - a];
        let u = &p.field[0];
        let cards = &self.catalog.cards;
        let last = |turn: u32| turn != 0 && turn + 1 == self.turn;
        let prior = |turn: u32| turn != 0 && turn + 2 == self.turn;
        let has = |pool: &[Id], names: &[&str]| {
            pool.iter()
                .any(|&i| names.contains(&cards[i].name.as_str()))
        };
        let past = |names: &[&str]| u.evolved_from(cards, self.turn, names);
        let ally = &p.field[1..];
        let val = match m {
            Magneton=>usize::from(past(&["Magneton"])),
            Wattrel=>usize::from(past(&["Wattrel"])),
            WoundedTauros=>p.field.iter().filter(|v| v.damage>0&&cards[v.top()].name.contains("Tauros")).count(),
            DarkEvolution=>usize::from(p.field.iter().enumerate().skip(1).any(|(i,v)|cards[v.top()].stats().stage2&&self.of_type(a,i,Element::Darkness))),
            BothTools=>p.field.iter().chain(&q.field).map(|v|v.tools().count()).sum(),
            LastPrizes=>if last(q.prize_turn){q.taken_in_turn}else{0},
            Rolling=>usize::from(prior(u.history.rolling)),
            PoisonOrBurn=>usize::from(u.status.poisoned||u.status.burned),
            LostHop=>usize::from(last(p.hop_lost)),
            WaterPivot=>special::typed_units(cards,&u.energy,self.holder(a,u),Element::Water),
            Rosa=>usize::from(has(&p.discard,&["Rosa's Encouragement","Rosa’s Encouragement"])),
            Rats=>ally.iter().filter(|v|cards[v.top()].name=="Rattata").map(|v|usize::from(v.damage/10)).sum(),
            Emma=>usize::from(has(&p.played,&["Emma"])),
            HotBench=>ally.iter().filter(|v|special::typed_units(cards,&v.energy,self.holder(a,v),Element::Fire)>0).count(),
            Fossils=>ally.iter().filter(|v|cards[v.top()].name.contains("Antique")).count(),
            Sneak=>usize::from(p.discard.iter().filter(|&&id| matches!(&cards[id].kind,Kind::Pokemon(s) if s.power==Some(Power::Link(Link::HideSneak)))).take(4).count()==4),
            Shadowy=>usize::from(ally.iter().any(|v|v.energy.iter().any(|&id|matches!(cards[id].kind,Kind::Special(Special::Shadowy))))),
            TwoCounters=>usize::from(u.damage>=20),
            Legendary=>usize::from(self.legendary_stadium()),
            StormEmerald=>p.field.iter().map(|v|{
                let h=self.holder(a,v);
                // A wild unit can satisfy either type but is still one unit.
                v.energy.iter().map(|&id|special::typed_card_units(cards,&v.energy,id,h,Element::Fire).max(special::typed_card_units(cards,&v.energy,id,h,Element::Lightning))).sum::<usize>()
            }).sum(),
            Sushi => p
                .discard
                .iter()
                .filter(|&&i| matches!(cards[i].name.as_str(), "米立龙" | "Tatsugiri"))
                .count(),
            Family => p
                .field
                .iter()
                .filter(|b| matches!(cards[b.top()].name.as_str(), "一家鼠" | "Maushold"))
                .count(),
            RocketPlayed => usize::from(self.rocket_supporter_played()),
            Prizes24 => usize::from(matches!(q.prizes.len(), 2 | 4)),
            RocketDiscard => p
                .discard
                .iter()
                .filter(|&&i| {
                    matches!(cards[i].kind,Kind::Trainer(t) if t.supporter())
                        && (cards[i].name.contains("火箭队")
                            || cards[i].name.contains("Team Rocket"))
                })
                .count(),
            GasTeam => p
                .field
                .iter()
                .chain(&q.field)
                .filter(|b| {
                    ["瓦斯弹", "双弹瓦斯", "Koffing", "Weezing"]
                        .iter()
                        .any(|s| cards[b.top()].name.contains(s))
                })
                .count(),
            Tool => usize::from(u.history.equipped == self.turn),
            Healed => usize::from(u.history.healed == self.turn),
            Star => usize::from(past(&["小霞的海星星", "Misty's Staryu", "Misty’s Staryu"])),
            CoinChest => usize::from(past(&["索财灵", "Gimmighoul"])),
            Hopper => usize::from(past(&["豆蟋蟀", "Nymble"])),
            Giovanni => usize::from(has(
                &p.played,
                &["坂木的领导力", "Giovanni's Charisma", "Giovanni’s Charisma"],
            )),
            Erika => usize::from(has(
                &p.played,
                &["莉佳的邀请", "Erika's Invitation", "Erika’s Invitation"],
            )),
            ThreeEnergy => usize::from(
                p.field
                    .iter()
                    .map(|b| special::total_units(cards, &b.energy, self.holder(a, b)))
                    .sum::<usize>()
                    >= 3,
            ),
            King => usize::from(ally.iter().any(|b| {
                cards[b.top()].name.contains("尼多王") || cards[b.top()].name.contains("Nidoking")
            })),
            Tulip => usize::from(has(&p.discard, &["莉普", "Tulip"])),
            RocketAttached => usize::from(
                u.energy
                    .iter()
                    .any(|&i| matches!(cards[i].kind, Kind::Special(Special::Rocket))),
            ),
            Hurt => {
                return if last(u.history.hit_turn) {
                    u.history.hit_damage
                } else {
                    0
                }
            }
            ElectricBench => ally
                .iter()
                .filter(|b| cards[b.top()].stats().element == Element::Lightning)
                .count(),
            HighStage => ally
                .iter()
                .filter(|b| cards[b.top()].stats().stage2)
                .count(),
            LeafBench => ally
                .iter()
                .filter(|b| {
                    special::typed_units(cards, &b.energy, self.holder(a, b), Element::Grass) > 0
                })
                .count(),
            EthanDiscard => p
                .discard
                .iter()
                .filter(|&&i| {
                    matches!(
                        cards[i].name.as_str(),
                        "阿响的冒险" | "Ethan's Adventure" | "Ethan’s Adventure"
                    )
                })
                .count(),
            Cynthia => {
                return ally
                    .iter()
                    .filter(|b| cards[b.top()].affiliation("竹兰的", "Cynthia"))
                    .map(|b| b.damage / 10)
                    .sum()
            }
            FightingLost => usize::from(last(p.fighting_lost)),
            EthanLost => usize::from(last(p.ethan_lost)),
            AncientAlly => usize::from(
                prior(p.ancient_attack)
                    && !prior(if u.history.last_attack == self.turn {
                        u.history.previous_attack
                    } else {
                        u.history.last_attack
                    }),
            ),
            Gas => usize::from(prior(u.history.gas)),
            Ranks => usize::from(prior(u.history.ranks)),
            ExtraEnergy => unreachable!("depends on the effective attack cost"),
            Balloon => p
                .field
                .iter()
                .filter(|b| balloon(&cards[b.top()].name))
                .count(),
            Taken => 6usize.saturating_sub(q.prizes.len()),
            Evolved => usize::from(cards[q.field[0].top()].stats().evolves_from.is_some()),
            Empty => usize::from(p.hand.is_empty()),
            Stadium => usize::from(self.stadium.is_some()),
        };
        val as u16
    }
    fn roll(&mut self) -> bool {
        flip_coin(&mut self.rng, &mut self.coins, false)
    }
    fn toss(&mut self, n: usize) -> u16 {
        (0..n).filter(|_| self.roll()).count() as u16
    }
    fn calculated_mill(&mut self, kind: MillKind) -> u16 {
        use MillKind::*;
        let a = self.actor;
        let n = match kind {
            Both => 1,
            Energy => 3,
            Heavy | Future => 5,
            Misty | BugOut => 7,
            BasicWater => 6,
        };
        let mut count = 0;
        for owner in [a, 1 - a] {
            if owner != a && self.has_tool(owner, 0, Tool::Patrol) {
                continue;
            }
            let p = &mut self.seats[owner];
            let start = p.discard.len();
            let mut back = Vec::new();
            for _ in 0..n {
                if p.deck.is_empty() {
                    break;
                }
                let id = if kind == BugOut {
                    p.deck.remove(0)
                } else {
                    p.deck.pop().unwrap()
                };
                let c = &self.catalog.cards[id];
                let hit = match kind {
                    Both | Energy => is_energy(c),
                    BasicWater => matches!(c.kind, Kind::Energy(Element::Water)),
                    BugOut => {
                        matches!(&c.kind,Kind::Pokemon(s) if s.attacks.iter().any(|m|m.name=="Bug Out"))
                    }
                    Heavy => matches!(&c.kind,Kind::Pokemon(s) if s.retreat==4),
                    Misty => matches!(c.kind, Kind::Pokemon(_)) && c.affiliation("小霞的", "Misty"),
                    Future => self.catalog.source(&c.id).is_some_and(|v| {
                        v["subtypes"]
                            .as_array()
                            .is_some_and(|xs| xs.iter().any(|x| x == "未来" || x == "Future"))
                    }),
                };
                count += u16::from(hit);
                if kind == Future && !hit || kind == BugOut && matches!(c.kind, Kind::Pokemon(_)) {
                    back.push(id)
                } else {
                    p.discard.push(id)
                }
            }
            if matches!(kind, Future | BugOut) {
                p.revealed_returns.extend(&back);
                p.deck.append(&mut back);
                p.deck.shuffle(&mut self.rng)
            }
            self.after_mill(owner, start);
            if kind != Both {
                break;
            }
        }
        count
    }
    fn trials(&mut self, t: Trials, adj: &mut Adjustment) -> u16 {
        use Trials::*;
        let a = self.actor;
        let p = &self.seats[a];
        let q = &self.seats[1 - a];
        let cards = &self.catalog.cards;
        let units = |owner: usize, e| {
            let b = &self.seats[owner].field[0];
            special::typed_units(cards, &b.energy, self.holder(owner, b), e)
        };
        let n = match t {
            Twice | ParalyzeOne | ConfuseNone => 2,
            ParalyzeTwo => 4,
            Energy => units(a, Element::Colorless),
            Fire => units(a, Element::Fire),
            Metal => units(a, Element::Metal),
            Water => units(a, Element::Water),
            Both => units(a, Element::Colorless) + units(1 - a, Element::Colorless),
            DarknessTeam => p
                .field
                .iter()
                .filter(|b| cards[b.top()].stats().element == Element::Darkness)
                .count(),
            BenchTails => q.field.len() - 1,
            UntilTails => {
                let mut h = 0;
                while self.roll() {
                    h += 1
                }
                if h == 0 {
                    adj.status = Some(Condition::Confused)
                }
                return h;
            }
        };
        let h = self.toss(n);
        match t {
            ParalyzeOne if h > 0 => adj.status = Some(Condition::Paralyzed),
            ParalyzeTwo if h >= 2 => adj.status = Some(Condition::Paralyzed),
            ConfuseNone if h == 0 => adj.status = Some(Condition::Confused),
            BenchTails => {
                adj.skip_weakness = true;
                adj.skip_resistance = true;
                return n as u16 - h;
            }
            _ => {}
        }
        h
    }
    fn begin_payment(
        &mut self,
        index: usize,
        copy: bool,
        resource: Resource,
        limit: usize,
        rate: u16,
    ) {
        let s = Choice {
            attack: index,
            copy,
            resource,
            limit,
            rate,
            count: 0,
            types: 0,
            selected: [0; 9],
        };
        let a = self.actor;
        let p = &self.seats[a];
        if resource == Resource::GrassHand
            && p.hand
                .iter()
                .filter(|&&id| matches!(self.catalog.cards[id].kind, Kind::Energy(Element::Grass)))
                .count()
                < limit
        {
            return;
        }
        if resource == Resource::Pull
            && !p.played.iter().any(|&i| {
                matches!(
                    self.catalog.cards[i].name.as_str(),
                    "库瑟洛斯奇的企图" | "Xerosic's Machinations" | "Xerosic’s Machinations"
                )
            })
        {
            return;
        }
        let choices = self.calc_options(s);
        if choices.is_empty() {
            if resource == Resource::Taken {
                self.finish_payment(s)
            }
            return;
        }
        if choices == [Action::Skip] {
            self.finish_payment(s)
        } else {
            self.defer(Pending::Calculate(s))
        }
    }
    pub(super) fn discarded_basic_count(&self, e: Element) -> u16 {
        self.seats[self.actor]
            .discard
            .iter()
            .filter(|&&i| matches!(self.catalog.cards[i].kind,Kind::Energy(x) if x==e))
            .count() as u16
    }
    pub(super) fn calculate(&mut self, index: usize, copy: bool, rule: Rule) {
        use Rule::*;
        let a = self.actor;
        let b = 1 - a;
        let cards = &self.catalog.cards;
        let u = &self.seats[a].field[0];
        let id = self.source_for(copy);
        let m = &cards[id].stats().attacks[index];
        let mut adj = Adjustment::default();
        let mut damage = m.damage;
        let mut pay = Vec::new();
        match rule {
            Invoke(k) => return self.invoke(index, copy, k),
            Require(g) => {
                if !self.gate(g) {
                    return;
                }
                adj.skip_resistance = g == Gate::Ex;
                adj.skip_weakness = g == Gate::Ex;
            }
            Bonus(Metric::Taken, n) => {
                return self.begin_payment(index, copy, Resource::Taken, 1, n)
            }
            Bonus(k, n) => {
                let x = if k == Metric::ExtraEnergy {
                    let quote = self.quote(index, m);
                    u16::from(quote.attached_units + quote.any_discount >= quote.cost.len() + 2)
                } else {
                    self.metric(k)
                };
                adj.skip_weakness = matches!(
                    k,
                    Metric::Cynthia
                        | Metric::ThreeEnergy
                        | Metric::ElectricBench
                        | Metric::TwoCounters
                );
                if x > 0 && k == Metric::Empty {
                    adj.poison = true;
                    adj.status = Some(Condition::Paralyzed)
                }
                if x > 0 && k == Metric::Evolved {
                    pay.extend(0..u.energy.len())
                }
                damage = damage.saturating_add(n.saturating_mul(x))
            }
            InspectEnergy(n) => {
                damage = n * self.seats[b]
                    .hand
                    .iter()
                    .filter(|&&i| is_energy(&cards[i]))
                    .count() as u16
            }
            Recycle(e, n) => damage = n * self.discarded_basic_count(e),
            MinusEnergy(n) => {
                let v = &self.seats[b].field[0];
                damage = damage.saturating_sub(n.saturating_mul(special::total_units(
                    cards,
                    &v.energy,
                    self.holder(b, v),
                ) as u16))
            }
            Minus(n) => damage = damage.saturating_sub(n.saturating_mul(self.retreat(b) as u16)),
            Flip(t, n) => {
                damage = damage.saturating_add(n.saturating_mul(self.trials(t, &mut adj)))
            }
            Ladder(x, y, z) => damage += [0, x, y, z][self.toss(3) as usize],
            BothHeads(x) => {
                if self.toss(2) == 2 {
                    damage += x
                }
            }
            CoinGuard => {
                if !self.roll() {
                    return;
                }
                self.seats[a].field[0].status.shield_until = self.turn + 1
            }
            CoinRecoil => {
                if self.roll() {
                    damage += 20
                } else {
                    self.friendly_damage(a, 0, 20)
                }
            }
            CoinHeal => {
                if self.roll() {
                    damage += 30;
                    if self.can_heal(a, 0) {
                        self.seats[a].field[0].heal(30, self.turn)
                    }
                }
            }
            CoinLock => {
                if self.roll() {
                    damage += 140
                } else {
                    self.seats[a].field[0].status.no_attack_until = self.turn + 2
                }
            }
            Mill(k, n) => damage += n * self.calculated_mill(k),
            All(e, n) => {
                let h = self.holder(a, u);
                pay.extend(u.energy.iter().enumerate().filter_map(|(i, &id)| {
                    (special::typed_card_units(cards, &u.energy, id, h, e) > 0).then_some(i)
                }));
                damage += n * pay.len() as u16
            }
            LoseTool => {
                let p = &mut self.seats[a];
                if p.field[0].tool.is_none() {
                    return;
                }
                p.discard.push(p.field[0].remove_tool(0));
            }
            LoseVenue => {
                if self.stadium.is_none() {
                    return;
                }
            }
            EvolvedRoar => {
                if u.evolved_from(cards, self.turn, &["吼爆弹", "Loudred"])
                    && !self.protected(b, 0)
                    && self.seats[b].field[0].status.shield_until < self.turn
                {
                    self.discard_unit(b, 0);
                    self.seats[b].promote = true;
                }
                return;
            }
            Spend(r, n, x) => return self.begin_payment(index, copy, r, n, x),
        }
        adj.damage = Some(damage);
        self.strike(index, &[], copy, adj);
        match rule {
            Recycle(e, _) => {
                let p = &mut self.seats[a];
                p.discard.retain(|&i| {
                    if matches!(cards[i].kind,Kind::Energy(x) if x==e) {
                        p.deck.push(i);
                        false
                    } else {
                        true
                    }
                });
                p.deck.shuffle(&mut self.rng);
            }
            Bonus(Metric::WaterPivot, _) if self.seats[a].field.len() > 1 => {
                self.defer(Pending::Process(Technique::Pivot(false)))
            }
            Bonus(Metric::Rolling, _) => self.seats[a].field[0].history.rolling = self.turn,
            InspectEnergy(n) => self.defer(Pending::Process(Technique::Inspect(n))),
            _ => {}
        }
        if matches!(rule, Bonus(Metric::Stadium, _) | LoseVenue) {
            self.remove_stadium()
        }
        if let Bonus(Metric::Balloon, _) = rule {
            for i in 0..self.seats[a].field.len() {
                if balloon(&cards[self.seats[a].field[i].top()].name) {
                    self.friendly_damage(a, i, 30)
                }
            }
        }
        for i in pay.into_iter().rev() {
            self.discard_for_attack(0, i)
        }
    }
    pub(super) fn discard_for_attack(&mut self, slot: usize, i: usize) {
        let fire = self.of_type(self.actor, 0, Element::Fire);
        self.seats[self.actor].pay_attack_energy(&self.catalog.cards, slot, i, fire);
    }
    pub(super) fn payment_options(&self, s: Choice) -> Vec<Vec<usize>> {
        if !matches!(
            s.resource,
            Resource::Two | Resource::Taken | Resource::TripleMetal
        ) {
            return vec![];
        }
        let u = &self.seats[self.actor].field[0];
        let cards = &self.catalog.cards;
        let h = self.holder(self.actor, u);
        let mut options = special::payments(cards, &u.energy, s.limit, h);
        if s.resource == Resource::TripleMetal {
            options.retain(|pay| {
                pay.iter().all(|&i| {
                    special::typed_card_units(cards, &u.energy, u.energy[i], h, Element::Metal) > 0
                })
            })
        }
        options
    }
    pub(super) fn calc_options(&self, s: Choice) -> Vec<Action> {
        use Resource::*;
        let a = self.actor;
        let p = &self.seats[a];
        let q = &self.seats[1 - a];
        let cards = &self.catalog.cards;
        let u = &p.field[0];
        let mut out = Vec::new();
        let mut add = |slot, index| out.push(Action::Resolve { slot, index });
        let r = s.resource;
        match r {
            // Only the optional bonus needs a successful return to hand.
            ReturnWater | ReturnAll if self.return_locked(a) => {}
            Hand | GrassHand | WaterHand | ToolsHand | Types | Attach | HandEnergy | HandMetal
            | RocketHand | Blades | ShownTypes => {
                for (i, &id) in p.hand.iter().enumerate() {
                    let ok = match r {
                        Hand => true,
                        HandEnergy => is_energy(&cards[id]),
                        HandMetal => matches!(cards[id].kind, Kind::Energy(Element::Metal)),
                        RocketHand => {
                            matches!(cards[id].kind,Kind::Trainer(t) if t.supporter())
                                && cards[id].name.contains("Team Rocket")
                        }
                        Blades => {
                            s.selected[0] & (1 << i) == 0
                                && matches!(
                                    cards[id].name.as_str(),
                                    "Honedge" | "Doublade" | "Aegislash"
                                )
                        }
                        ShownTypes => {
                            s.selected[0] & (1 << i) == 0
                                && matches!(cards[id].kind, Kind::Pokemon(_))
                        }
                        GrassHand => matches!(cards[id].kind, Kind::Energy(Element::Grass)),
                        WaterHand | Attach => {
                            matches!(cards[id].kind, Kind::Energy(Element::Water))
                        }
                        ToolsHand => matches!(cards[id].kind, Kind::Tool(_)),
                        Types => matches!(cards[id].kind, Kind::Energy(_)),
                        _ => unreachable!(),
                    };
                    if ok {
                        add(0, i)
                    }
                }
            }
            Tool => {
                for (i, b) in p.field.iter().enumerate() {
                    for (j, _) in b.tools().enumerate() {
                        add(i, j)
                    }
                }
            }
            Combee => {
                for (i, b) in p.field.iter().enumerate().skip(1) {
                    if matches!(cards[b.top()].name.as_str(), "三蜜蜂" | "Combee") {
                        add(i, 0)
                    }
                }
            }
            Pull | BothReturn => {
                for i in 1..q.field.len() {
                    add(i, 0)
                }
            }
            Wound => {
                for i in 0..=s.limit {
                    add(0, i)
                }
            }
            Two | Taken | TripleMetal => {
                for i in 0..self.payment_options(s).len() {
                    add(0, i)
                }
            }
            FaceUp => {
                for i in 0..p.prizes.len() {
                    if p.face_up & (1 << i) == 0 {
                        add(0, i)
                    }
                }
            }
            ReturnAll | AllDiscard | ShuffleEnergy => {
                if !u.energy.is_empty() {
                    add(0, 0)
                }
            }
            Stadium => {
                if self.stadium.is_some() {
                    add(0, 0)
                }
            }
            EntireHand => {
                if !p.hand.is_empty() {
                    add(0, 0)
                }
            }
            Recoil | Lock | ReturnSelf => add(0, 0),
            Water | Grass | Field | Metal | Fire | Bolt | Fist | BasicBench | Bench | FieldFire
            | Attached | AttachedBasic | ReturnWater => {
                for (slot, b) in p.field.iter().enumerate() {
                    if slot == 0 && matches!(r, BasicBench | Bench)
                        || slot != 0
                            && matches!(
                                r,
                                Metal | Fire | Bolt | Fist | Attached | AttachedBasic | ReturnWater
                            )
                    {
                        continue;
                    }
                    let h = self.holder(a, b);
                    for (i, &id) in b.energy.iter().enumerate() {
                        if s.selected[slot] & (1 << i) != 0 {
                            continue;
                        }
                        let ok = match r {
                            BasicBench | AttachedBasic => matches!(cards[id].kind, Kind::Energy(_)),
                            Field | Bench | Attached => true,
                            _ => {
                                let e = match r {
                                    Water | ReturnWater => Element::Water,
                                    Grass => Element::Grass,
                                    Metal => Element::Metal,
                                    Fire | FieldFire => Element::Fire,
                                    Bolt => Element::Lightning,
                                    Fist => Element::Fighting,
                                    _ => unreachable!(),
                                };
                                special::typed_card_units(cards, &b.energy, id, h, e) > 0
                            }
                        };
                        if ok {
                            add(slot, i)
                        }
                    }
                }
            }
        }
        if !matches!(
            r,
            Hand | GrassHand | Combee | Pull | BothReturn | Wound | Taken
        ) {
            out.push(Action::Skip)
        }
        out
    }
    pub(super) fn resolve_calculation(&mut self, mut s: Choice, choice: Option<(usize, usize)>) {
        use Resource::*;
        let a = self.actor;
        let b = 1 - a;
        let cards = &self.catalog.cards;
        if let Some((slot, index)) = choice {
            s.count += 1;
            let p = &mut self.seats[a];
            match s.resource {
                Blades | ShownTypes => {
                    let id = p.hand[index];
                    s.selected[0] |= 1 << index;
                    p.public_picks.push(id);
                    if s.resource == ShownTypes {
                        s.types |= 1 << (cards[id].stats().element as u16)
                    }
                }
                Hand | GrassHand | WaterHand | ToolsHand | Types | Attach | HandMetal
                | HandEnergy | RocketHand => {
                    let id = p.hand.remove(index);
                    if s.resource == Attach {
                        p.field[0].energy.push(id)
                    } else {
                        if let Kind::Energy(e) = cards[id].kind {
                            s.types |= 1 << (e as u16)
                        }
                        p.discard.push(id)
                    }
                }
                Tool => p.discard.push(p.field[slot].remove_tool(index)),
                Wound => {
                    s.count = index;
                    p.field[0].damage += 10 * index as u16
                }
                Combee => self.shuffle_unit(a, slot),
                AllDiscard => s.selected[0] = (1 << p.field[0].energy.len()) - 1,
                ShuffleEnergy => {
                    p.deck.append(&mut p.field[0].energy);
                    p.deck.shuffle(&mut self.rng)
                }
                ReturnWater => p.hand.push(p.field[0].energy.remove(index)),
                Two | Taken | TripleMetal => {
                    for i in &self.payment_options(s)[index] {
                        s.selected[0] |= 1 << i
                    }
                }
                ReturnAll => p.hand.append(&mut p.field[0].energy),
                // The decision increases base damage. The Stadium remains
                // in play for damage calculation, including HP and Tools.
                Stadium => {}
                EntireHand => p.discard.append(&mut p.hand),
                Recoil => self.friendly_damage(a, 0, if s.rate == 120 { 50 } else { 30 }),
                Lock => p.field[0].status.no_attack_until = self.turn + 2,
                ReturnSelf => p.field[0].history.return_after_attack = true,
                FaceUp => p.face_up |= 1 << index,
                Pull => {
                    let src = self.source_for(s.copy);
                    if !self.protected(b, slot) {
                        self.seats[b].switch(slot);
                        self.cleanse();
                        self.strike(
                            s.attack,
                            &[],
                            s.copy,
                            Adjustment {
                                damage: Some(s.rate),
                                original_source: Some(src),
                                ..Default::default()
                            },
                        );
                    }
                    return self.finish_turn();
                }
                BothReturn => {
                    if !self.protected(b, slot) {
                        self.shuffle_unit(b, slot)
                    }
                    self.seats[a].field[0].history.return_after_attack = true;
                    return self.finish_turn();
                }
                Water | Grass | Field | Metal | Fire | Bolt | Fist | BasicBench | Bench
                | FieldFire | Attached | AttachedBasic => s.selected[slot] |= 1 << index,
            }
            if s.count < s.limit && !matches!(s.resource, Wound | Two | TripleMetal) {
                let opts = self.calc_options(s);
                if opts.iter().any(|x| matches!(x, Action::Resolve { .. })) {
                    self.defer(Pending::Calculate(s));
                    return;
                }
            }
        }
        self.finish_payment(s);
        self.finish_turn()
    }
    fn finish_payment(&mut self, s: Choice) {
        use Resource::*;
        let a = self.actor;
        let b = 1 - a;
        let p = &self.seats[a];
        let u = &p.field[0];
        let cards = &self.catalog.cards;
        let id = self.source_for(s.copy);
        let m = &cards[id].stats().attacks[s.attack];
        let n = match s.resource {
            GrassHand if s.limit == 6 => {
                if s.count == 6
                    && !self.protected(b, 0)
                    && self.seats[b].field[0].status.shield_until < self.turn
                {
                    self.seats[b].field[0].damage = self.hp(b, 0)
                }
                return;
            }
            Attach => {
                special::typed_units(cards, &u.energy, self.holder(a, u), Element::Water) as u16
            }
            Types | ShownTypes => s.types.count_ones() as u16,
            Taken => self.metric(Metric::Taken),
            _ => s.count as u16,
        };
        let damage = m.damage.saturating_add(n.saturating_mul(s.rate));
        self.strike(
            s.attack,
            &[],
            s.copy,
            Adjustment {
                damage: Some(damage),
                ..Default::default()
            },
        );
        if s.resource == Stadium && s.count > 0 {
            self.remove_stadium();
        }
        if matches!(s.resource, Blades | ShownTypes) {
            return;
        }
        for (slot, &mask) in s.selected.iter().enumerate() {
            if mask != 0 {
                for i in (0..self.seats[a].field[slot].energy.len()).rev() {
                    if mask & (1 << i) != 0 {
                        self.discard_for_attack(slot, i)
                    }
                }
            }
        }
    }
}

impl Seat {
    // The attacker's own Energy can return. Paying for a teammate's attack
    // never triggers either Special Energy. A borrowed attacker is in slot 0
    // until after all attack costs and reactions have finished.
    pub(super) fn pay_attack_energy(&mut self, cards: &[Card], slot: usize, i: usize, fire: bool) {
        let u = &mut self.field[slot];
        let id = u.energy.remove(i);
        match cards[id].kind {
            Kind::Special(Special::Boomerang) if slot == 0 => u.energy.push(id),
            Kind::Special(Special::Nitro) if slot == 0 && fire => self.hand.push(id),
            _ => self.discard.push(id),
        }
    }
    pub(super) fn award_record(&mut self, turn: u32, n: usize) {
        if n > 0 {
            if self.prize_turn != turn {
                self.taken_in_turn = 0;
                self.prize_turn = turn
            }
            self.taken_in_turn += n
        }
    }
}
