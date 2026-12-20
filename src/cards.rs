use crate::{
    mechanics::{Power, Stadium, Tool},
    special::Special,
};
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashMap},
    path::Path,
};

pub type Deck = BTreeMap<String, usize>;
pub(crate) type Id = usize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
pub enum Element {
    Grass,
    Fire,
    Water,
    Lightning,
    Psychic,
    Fighting,
    Darkness,
    Metal,
    Dragon,
    Colorless,
}
pub(crate) fn element(s: &str) -> Option<Element> {
    use Element::*;
    Some(match s {
        "Grass" | "草" => Grass,
        "Fire" | "火" => Fire,
        "Water" | "水" => Water,
        "Lightning" | "雷" | "电" => Lightning,
        "Psychic" | "超" => Psychic,
        "Fighting" | "斗" => Fighting,
        "Darkness" | "恶" => Darkness,
        "Metal" | "钢" => Metal,
        "Dragon" | "龙" => Dragon,
        "Colorless" | "无" | "无色" => Colorless,
        _ => return None,
    })
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
pub enum Condition {
    Poisoned,
    Burned,
    Paralyzed,
    Asleep,
    Confused,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Effect {
    Calculated(crate::game::calculation::Rule),
    Process(crate::game::techniques::Technique),
    Scale(crate::formula::Factor, u16),
    Chain(u16),
    Arc(u16),
    Splash(u16),
    Volley(u16),
    Aim(u16),
    FirstCall,
    BreakEnergy,
    Lunar,
    HandFuel(u16),
    BoardFuel(u16),
    BenchScale(u16),
    Mill(usize),
    Refill(usize),
    Redraw(usize),
    RecoilBurn(u16),
    SelfConfuse,
    StatusDiscount,
    Pierce,
    BasicShield,
    Strip,
    Diverse(usize),
    Recruit,
    EnergySnipe(u16),
    HandCharge,
    FireRecycle,
    Wave,

    Tail,
    Moon,
    ExWave,
    Overcharge,
    Chill,
    SpreadTwo,
    DiscardVenue,
    MayDiscardVenue,
    RandomBottom,
    BenchSearch(usize),
    EnergyPair,
    HandPower,
    Avenge,
    Shadow,
    FirePump,
    Ember,
    EnergyField,
    HealBench,
    Snipe,
    Copy,
    Revenge,
    ExtraPrize,
    Storm,
    Charge,
    FreezeEvolved,
    Spread,
    Restore,
    EnergyBoth,
    EnergyFoe,
    Cleanse,
    ItemLock,
    NeedsStadium,
    Plain,
    Draw(u16),
    Heal(u16),
    Recoil(u16),
    CoinBonus(u16),
    FlipDamage(u16, u16),
    CoinRequired,
    Inflict(Condition, bool),
    Discard(u16),
    DiscardAll,
    NoRetreat,
    NoAttack,
    Reduce(u16),
    ShieldCoin,
    Counters(u16),
    IgnoreResistance,
}
#[derive(Debug, Clone, Serialize)]
pub struct Attack {
    pub name: String,
    pub cost: Vec<Element>,
    pub damage: u16,
    pub effect: Effect,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Trainer {
    Lantern,
    Relic(crate::game::equipment::Relic),
    Extra(crate::game::items::Item),
    Arven,
    BoxSearch,
    Vessel,
    Turo,
    Ash,
    FindItem,
    FindSupporter,
    FindStadium,
    FindEx,
    FindMetal,
    FindBasic,
    FindTwoEnergy,
    Picnic,
    Jacq,
    Prime,
    Generator,
    Rod,
    Candy,
    Lillie,
    Hilda,
    // These are deferred search filters, never cards put into a deck.
    FindCynthia,
    FindLightning,
    FindTools,
    FindMarnie,
    FindPlain,
    FindSmall,
    FindTrainer,
    FindAny,
    FindEvolution,
    FindEnergy,
    EnergySearch,
    PokePad,
    Poffin,
    NestBall,
    PokeBall,
    UltraBall,
    Switch,
    Potion,
    Boss,
    Judge,
    Iono,
    Research,
    Draw3,
    Ariana,
    Petrel,
    Catcher,
    CounterCatcher,
    Hammer,
    Stretcher,
    EnergySwitch,
    Nurse,
    Fennel,
    Carmine,
}
impl Trainer {
    pub fn searches(self) -> bool {
        matches!(
            self,
            Self::Poffin
                | Self::Petrel
                | Self::FindEx
                | Self::Jacq
                | Self::NestBall
                | Self::PokePad
                | Self::EnergySearch
                | Self::PokeBall
                | Self::UltraBall
        )
    }
    pub fn to_bench(self) -> bool {
        matches!(
            self,
            Self::Poffin | Self::NestBall | Self::FindLightning | Self::FindPlain | Self::FindBasic
        )
    }
    pub fn accepts(self, c: &Card) -> bool {
        match self {
            Self::FindCynthia => {
                matches!(c.kind, Kind::Pokemon(_)) && c.affiliation("竹兰的", "Cynthia")
            }
            Self::FindLightning => c.basic() && c.stats().element == Element::Lightning,
            Self::FindPlain => c.basic() && c.stats().prizes == 1,
            Self::FindItem => matches!(c.kind,Kind::Trainer(t) if !t.supporter()),
            Self::FindSupporter => matches!(c.kind,Kind::Trainer(t) if t.supporter()),
            Self::FindStadium => matches!(c.kind, Kind::Stadium(_)),
            Self::FindEx => matches!(&c.kind,Kind::Pokemon(s) if s.prizes>=2),
            Self::FindMetal => {
                matches!(&c.kind,Kind::Pokemon(s) if s.element==Element::Metal&&s.evolves_from.is_some())
            }
            Self::FindBasic => c.basic(),
            Self::FindTwoEnergy => matches!(c.kind, Kind::Energy(_)),
            Self::Jacq => matches!(c.kind, Kind::Pokemon(_)) && !c.basic(),
            Self::FindTools => matches!(c.kind, Kind::Tool(_)),
            Self::FindMarnie => matches!(c.kind, Kind::Pokemon(_)) && c.marnie(),
            Self::FindSmall => {
                matches!(&c.kind,Kind::Pokemon(s) if s.element==Element::Colorless&&s.hp<=100)
            }
            Self::FindTrainer | Self::Petrel => {
                matches!(c.kind, Kind::Trainer(_) | Kind::Stadium(_) | Kind::Tool(_))
            }
            Self::FindAny => true,
            Self::FindEvolution => matches!(c.kind, Kind::Pokemon(_)) && !c.basic(),
            Self::FindEnergy => matches!(c.kind, Kind::Energy(_) | Kind::Special(_)),
            Self::EnergySearch => matches!(c.kind, Kind::Energy(_)),
            Self::PokePad => matches!(&c.kind,Kind::Pokemon(s) if s.prizes==1),
            Self::Poffin => c.basic() && c.stats().hp <= 70,
            Self::NestBall => c.basic(),
            Self::PokeBall | Self::UltraBall => matches!(c.kind, Kind::Pokemon(_)),
            _ => false,
        }
    }

    pub fn supporter(self) -> bool {
        if let Self::Extra(i) = self {
            return i.supporter();
        }
        matches!(
            self,
            Self::Boss
                | Self::Arven
                | Self::Turo
                | Self::FindEx
                | Self::Jacq
                | Self::Lillie
                | Self::Hilda
                | Self::Judge
                | Self::Iono
                | Self::Research
                | Self::Ariana
                | Self::Petrel
                | Self::Draw3
                | Self::Nurse
                | Self::Fennel
                | Self::Carmine
        )
    }
}
#[derive(Debug, Clone, Serialize)]
pub struct Stats {
    /// Printed stage. An Item acting as a Basic in play never has this flag.
    pub printed_basic: bool,
    pub stage2: bool,
    pub ancient: bool,
    pub future: bool,
    pub has_rule_box: bool,
    pub tera: bool,
    pub power: Option<Power>,
    pub hp: u16,
    pub element: Element,
    pub weakness: Option<Element>,
    pub resistance: Option<Element>,
    pub resistance_amount: u16,
    pub retreat: usize,
    pub evolves_from: Option<String>,
    pub prizes: usize,
    pub attacks: Vec<Attack>,
}
#[derive(Debug, Clone, Serialize)]
pub enum Kind {
    Special(Special),
    Stadium(Stadium),
    Tool(Tool),
    Energy(Element),
    Trainer(Trainer),
    Pokemon(Stats),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StadiumHalf {
    Left,
    Right,
}
#[derive(Debug, Clone, Serialize)]
pub struct Card {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stadium_half: Option<StadiumHalf>,
}
impl Card {
    /// Physical halves must have the same name and effect, in left/right order.
    pub fn pairs_with(&self, right: &Self) -> bool {
        self.stadium_half == Some(StadiumHalf::Left)
            && right.stadium_half == Some(StadiumHalf::Right)
            && self.name == right.name
            && matches!((&self.kind, &right.kind), (Kind::Stadium(a), Kind::Stadium(b)) if a == b)
    }
    pub(crate) fn affiliation(&self, zh: &str, en: &str) -> bool {
        self.name.starts_with(zh)
            || self
                .name
                .strip_prefix(en)
                .is_some_and(|rest| rest.starts_with("'s ") || rest.starts_with("’s "))
    }
    pub(crate) fn marnie(&self) -> bool {
        self.name.starts_with("玛俐的")
            || self.name.starts_with("Marnie's ")
            || self.name.starts_with("Marnie’s ")
    }
    pub fn ace(&self) -> bool {
        if let Kind::Trainer(Trainer::Extra(i)) = self.kind {
            return i.ace();
        }
        matches!(
            self.kind,
            Kind::Tool(
                Tool::Crystal | Tool::Belt | Tool::Cape | Tool::Survival | Tool::Bomb | Tool::Hope
            ) | Kind::Stadium(Stadium::Neutral | Stadium::GrandTree)
                | Kind::Trainer(Trainer::Prime | Trainer::BoxSearch)
        ) || matches!(self.kind,Kind::Special(s) if s.ace_spec())
    }
    pub fn basic(&self) -> bool {
        matches!(&self.kind, Kind::Pokemon(s) if s.printed_basic)
    }
    pub fn stats(&self) -> &Stats {
        match &self.kind {
            Kind::Pokemon(s) => s,
            Kind::Trainer(Trainer::Relic(k)) => k.stats(),
            _ => panic!("not a combatant"),
        }
    }
    pub fn energy(&self) -> Element {
        match self.kind {
            Kind::Energy(e) => e,
            _ => panic!("not energy"),
        }
    }
}

fn number(t: &str, left: &str, right: &str) -> Option<u16> {
    t.strip_prefix(left)?.strip_suffix(right)?.parse().ok()
}
fn effect(t: &str) -> Option<Effect> {
    use Condition::*;
    use Effect::*;
    let fixed=match t{
        ""=>Plain,
        "选择自己牌库中最多3张【基础】宝可梦，放于备战区。并重洗牌库。"=>BenchSearch(3),
        "在造成伤害前，将放于对手战斗宝可梦身上的「宝可梦道具」放于弃牌区。"=>Strip,
        "选择自己牌库中的1张宝可梦，在给对手看过之后，加入手牌。并重洗牌库。"=>Recruit,
        "若希望，可从牌库上方抽取卡牌，直到自己的手牌变为6张为止。"|
        "若希望，可以从牌库上方抽取卡牌，直到自己的手牌变为6张为止。"=>Refill(6),
        "将自己的手牌全部放于弃牌区，从牌库上方抽取6张卡牌。"=>Redraw(6),
        "This Pokémon recovers from all Special Conditions."=>Cleanse,
        "恢复这只宝可梦的全部特殊状态。"=>Cleanse,
        "如果对手的宝可梦受到这个招式的伤害而【昏厥】的话，则多拿取1张奖赏卡。"=>ExtraPrize,
        "选择自己牌库中最多2张基本能量，在给对手看过之后加入手牌。并重洗牌库。"=>EnergyPair,
        "Choose 1 of your opponent's Active Pokémon's attacks and use it as this attack."=>Copy,
        "Flip a coin. If heads, your opponent's Active Pokémon is now paralyzed."=>Inflict(Paralyzed,true),
        "给对手的1只宝可梦，造成这只宝可梦身上放置的伤害指示物数量×20伤害。[备战宝可梦不计算弱点、抗性。]"=>Tail,
        "追加造成双方备战宝可梦数量×20伤害。"=>Moon,
        "给对手所有「宝可梦【ex】」各造成50伤害。[备战宝可梦不计算弱点、抗性。]"=>ExWave,
        "如果身上附着的能量比使用这个招式所需能量多2个的话，则追加造成80伤害。"=>Overcharge,
        "如果对手的战斗宝可梦为【斗】宝可梦的话，则追加造成30伤害。"=>Chill,
        "将2个伤害指示物，以任意方式放置于对手的备战宝可梦身上。"=>SpreadTwo,
        "将场上的竞技场放于弃牌区。"=>DiscardVenue,
        "若希望，可将场上的竞技场放于弃牌区。"=>MayDiscardVenue,
        "在下一个对手的回合，受到这个招式影响的宝可梦无法撤退。"=>NoRetreat,
        "在不看正面的前提下选择对手1张手牌，查看该卡牌的正面后，放回对手牌库并重洗牌库。"=>RandomBottom,
        "选择自己牌库中最多2张【基础】宝可梦，放于备战区。并重洗牌库。"=>BenchSearch(2),
        "选择自己牌库中的1张【基础】宝可梦，放于备战区。并重洗牌库。"=>BenchSearch(1),
        "选择自己牌库中最多2张基本能量，在给对手看过之后，加入手牌。并重洗牌库。"=>EnergyPair,
        "造成自己手牌张数×10伤害。"=>HandPower,
        "在上一个对手的回合，如果因为招式的伤害，而导致自己的宝可梦【昏厥】的话，则追加造成90伤害。"=>Avenge,
        "给对手的1只备战宝可梦也造成30伤害。[备战宝可梦不计算弱点、抗性。]"=>Shadow,
        "选择自己牌库中最多2张基本能量，附着于自己的1只宝可梦身上。并重洗牌库。"=>FirePump,
        "追加造成对手已经获得的奖赏卡张数×30伤害。"=>Ember,
        "造成对手所有宝可梦身上附着的能量数量×60伤害。"=>EnergyField,
        "将自己所有备战宝可梦的HP，各回复「100」。"=>HealBench,
        "给对手的1只宝可梦，造成100伤害。[备战宝可梦不计算弱点、抗性。]"=>Snipe,
        "选择对手战斗宝可梦所拥有的1个招式，作为这个招式使用。"=>Copy,
        "在上一个对手的回合，如果因为招式的伤害，而导致自己的宝可梦【昏厥】的话，则追加造成90伤害，令对手的战斗宝可梦陷入【麻痹】状态。"=>Revenge,
        "如果因为这个招式的伤害，对手的宝可梦【昏厥】的话，则多拿取1张奖赏卡。"=>ExtraPrize,
        "追加造成对手已经获得的奖赏卡张数×50伤害。给这只宝可梦也造成30伤害。"=>Storm,
        "选择自己弃牌区中最多2张基本能量，附着于1只备战宝可梦身上。"=>Charge,
        "在下一个对手的回合，受到这个招式影响的进化宝可梦，无法使用招式。"=>FreezeEvolved,
        "将6个伤害指示物，以任意方式放置于对手的备战宝可梦身上。"=>Spread,
        "选择自己弃牌区中最多3张「夜巡灵」，放于备战区。"=>Restore,
        "追加造成双方战斗宝可梦身上附着的能量数量×30伤害。"=>EnergyBoth,
        "追加造成对手战斗宝可梦身上附着的能量数量×20伤害。"=>EnergyFoe,
        "将这只宝可梦的特殊状态，全部恢复。"=>Cleanse,
        "在下一个对手的回合，对手无法从手牌使出物品。"=>ItemLock,
        "如果场上没有竞技场的话，则这个招式失败。"=>NeedsStadium,
        "Draw a card."=>Draw(1),
        "Discard an Energy from this Pokémon."=>Discard(1),
        "Discard all Energy from this Pokémon."|"将这只宝可梦身上附着的能量全部放于弃牌区。"=>DiscardAll,
        "Flip a coin. If tails, this attack does nothing."|"抛掷1次硬币如果为反面，则这个招式失败。"=>CoinRequired,
        "During your opponent's next turn, the Defending Pokémon can't retreat."|"在下一个对手的回合，受到这个招式影响的宝可梦，无法撤退。"=>NoRetreat,
        "During your next turn, this Pokémon can't attack."|"During your next turn, this Pokémon can't use attacks."|"在下一个自己的回合，这只宝可梦无法使用招式。"=>NoAttack,
        "Flip a coin. If heads, during your opponent's next turn, prevent all damage from and effects of attacks done to this Pokémon."|"抛掷1次硬币如果为正面，则在下一个对手的回合，这只宝可梦不受到招式的伤害和效果影响。"=>ShieldCoin,
        "This attack's damage isn't affected by Resistance."|"这个招式的伤害不计算抗性。"=>IgnoreResistance,
        _=>{
            for (en,cn,c) in [("Poisoned","中毒",Poisoned),("Burned","灼伤",Burned),("Paralyzed","麻痹",Paralyzed),("Asleep","睡眠",Asleep),("Confused","混乱",Confused)]{
                for (a,b,coin) in [("Your","",false),("Flip a coin. If heads, your","抛掷1次硬币如果为正面，则",true)]{
                    if t==format!("{a} opponent's Active Pokémon is now {en}.")||t==format!("{b}令对手的战斗宝可梦陷入【{cn}】状态。"){return Some(Inflict(c,coin))}
                }
            }
            type Pattern = (&'static str,&'static str,fn(u16)->Effect);
            let patterns:[Pattern;16]=[
                ("Draw "," cards.",Draw),("从自己牌库上方抽取","张卡牌。",Draw),
                ("Heal "," damage from this Pokémon.",Heal),("回复这只宝可梦「","」HP。",Heal),
                ("This Pokémon also does "," damage to itself.",Recoil),("给这只宝可梦也造成","伤害。",Recoil),
                ("Flip a coin. If heads, this attack does "," more damage.",CoinBonus),("抛掷1次硬币如果为正面，则追加造成","伤害。",CoinBonus),
                ("Discard "," Energy from this Pokémon.",Discard),("选择这只宝可梦身上附着的","个能量，放于弃牌区。",Discard),
                ("During your opponent's next turn, this Pokémon takes "," less damage from attacks (after applying Weakness and Resistance).",Reduce),
                ("在下一个对手的回合，这只宝可梦所受到的招式的伤害「-","」。",Reduce),
                ("This attack does "," more damage for each damage counter on this Pokémon.",Counters),
                ("This attack does "," damage for each damage counter on this Pokémon.",Counters),
                ("追加造成这只宝可梦身上放置的伤害指示物数量×","伤害。",Counters),
                ("造成这只宝可梦身上放置的伤害指示物数量×","伤害。",Counters),
            ];
            for (a,b,f) in patterns{if let Some(n)=number(t,a,b){return Some(f(n))}}
            for (a,b,c) in [("Flip "," coins. This attack does "," damage for each heads."),("抛掷","次硬币，造成正面次数×","伤害。")]{
                if let Some((n,d))=t.strip_prefix(a).and_then(|s|s.strip_suffix(c)).and_then(|s|s.split_once(b)){
                    return Some(FlipDamage(n.parse().ok()?,d.parse().ok()?))
                }
            }
            return None
        }
    };
    Some(fixed)
}
fn attack(v: &Value, translated: bool) -> Option<Attack> {
    let name = v["name"].as_str()?.to_owned();
    let cost = v["cost"]
        .as_array()?
        .iter()
        .map(|x| element(x.as_str()?))
        .collect::<Option<Vec<_>>>()?;
    let t = v["text"].as_str()?.replace('’', "'");
    // These two punctuation variants occur on otherwise identical printings.
    let t = t
        .replacen("抛掷1次硬币，如果", "抛掷1次硬币如果", 1)
        .replacen("个能量放于弃牌区。", "个能量，放于弃牌区。", 1);
    use crate::game::techniques::Technique;
    // Data-specific bindings are only enabled on known rules revisions.
    let effect = match name.as_str() {
        "淘金潮" => Effect::HandFuel(50),
        "极雷轰" => Effect::BoardFuel(70),
        "同盟打击" => Effect::BenchScale(30),
        "臂锤" | "踏平" if t.contains("对手牌库上方1张") => Effect::Mill(1),
        "报恩" if t.contains("手牌数量变为6张") => Effect::Refill(6),
        "飞溅咆哮" => Effect::Redraw(6),
        "烫伤怒涛" => Effect::RecoilBurn(90),
        // Only the old 80-damage printing uses the named binding. Other
        // printings must satisfy the complete self-condition grammar below.
        "暴走" if v["damage"] == "80" && t == "令这只宝可梦陷入【混乱】状态。" => {
            Effect::SelfConfuse
        }
        "坚毅挥打" => Effect::StatusDiscount,
        "打爆" if t.contains("不计算弱点、抗性") => Effect::Pierce,
        "皇冠蛋白石" => Effect::BasicShield,
        "狙落" if t.contains("宝可梦道具") => Effect::Strip,
        "多彩亲友" => Effect::Diverse(3),
        "找朋友" if t.contains("牌库中的1张宝可梦") => Effect::Recruit,
        "落雷风暴" if t.contains("数量×30") => Effect::EnergySnipe(30),
        "幸运附着" => Effect::HandCharge,
        "闪焰生成" => Effect::FireRecycle,
        "激流水泵" => Effect::Wave,
        _ => (if translated {
            crate::english::attack(&name, t.trim())
        } else {
            None
        })
        .or_else(|| effect(t.trim()))
        .or_else(|| crate::attacks::pattern(t.trim(), v["damage"].as_str()?.trim()))
        .or_else(|| crate::formula::scalar(t.trim(), v["damage"].as_str()?.trim()))
        .or_else(|| crate::attacks::technique(&name, t.trim(), v["damage"].as_str()?.trim()))
        .or_else(|| crate::game::calculation::registered(v))
        .or_else(|| crate::attacks::registered(v))?,
    };
    let d = v["damage"].as_str()?.trim();
    let damage = if d.ends_with(['×', 'x']) {
        let n: u16 = d.trim_end_matches(['×', 'x']).parse().ok()?;
        if !matches!(effect,Effect::Chain(x)|Effect::FlipDamage(_,x)|Effect::Counters(x)|Effect::Scale(_,x)|Effect::Process(Technique::Inspect(x)) if x==n && n > 0)
            && !matches!(
                (effect, n),
                (Effect::Calculated(_), _)
                    | (Effect::HandPower, 10)
                    | (Effect::EnergyField, 60)
                    | (Effect::HandFuel(50), 50)
                    | (Effect::BoardFuel(70), 70)
                    | (Effect::BenchScale(30), 30)
            )
        {
            return None;
        }
        0
    } else if let Some(base) = d.strip_suffix('-') {
        if !matches!(
            effect,
            Effect::Calculated(_) | Effect::Process(Technique::Wounded(_))
        ) {
            return None;
        }
        base.parse().ok()?
    } else if let Some(base) = d.strip_suffix('+') {
        if !matches!(
            effect,
            Effect::Chain(_)
                | Effect::Calculated(_)
                | Effect::Process(Technique::Switched(_))
                | Effect::CoinBonus(_)
                | Effect::Scale(..)
                | Effect::Counters(_)
                | Effect::Moon
                | Effect::Overcharge
                | Effect::Chill
                | Effect::Avenge
                | Effect::Ember
                | Effect::Revenge
                | Effect::Storm
                | Effect::EnergyBoth
                | Effect::EnergyFoe
        ) {
            return None;
        }
        base.parse().ok()?
    } else if d.is_empty() && effect != Effect::Plain {
        0
    } else {
        d.parse().ok()?
    };
    Some(Attack {
        name,
        cost,
        damage,
        effect,
    })
}
fn trainer(name: &str, text: &str) -> Option<Trainer> {
    use Trainer::*;
    if let Some(i) = crate::game::items::Item::from_name(name) {
        return Some(Extra(i));
    }
    Some(match name {
        "派帕" => Arven,
        "火箭队的雅典娜" | "Team Rocket's Ariana" => Ariana,
        "火箭队的拉姆达" | "Team Rocket's Petrel" => Petrel,
        "秘密箱" => BoxSearch,
        "大地容器" => Vessel,
        "弗图博士的剧本" => Turo,
        "圣灰" => Ash,
        "席蓝" => FindEx,
        "吉尼亚" => Jacq,
        "野餐篮" => Picnic,
        "顶尖捕捉器" => Prime,
        "电气发生器" => Generator,
        "厉害钓竿" => Rod,
        "神奇糖果" => Candy,
        "莉莉艾的决心" => Lillie,
        "斗子" => Hilda,
        "Energy Search" | "能量输送" => EnergySearch,
        "Poké Pad" | "宝可平板" => PokePad,
        "Buddy-Buddy Poffin" | "友好宝芬" => Poffin,
        "Nest Ball" | "巢穴球" => NestBall,
        "Poké Ball" | "精灵球" => PokeBall,
        "Ultra Ball" | "高级球" => UltraBall,
        "Switch" | "宝可梦交替" => Switch,
        "Potion" | "伤药" => Potion,
        "Boss's Orders" | "老大的指令" => Boss,
        "Judge" | "裁判" => Judge,
        "Iono" | "奇树" => Iono,
        "Professor's Research" | "博士的研究" => Research,
        "Pokémon Catcher" | "宝可梦捕捉器" => Catcher,
        "Counter Catcher" | "反击捕捉器" => CounterCatcher,
        "Crushing Hammer" | "粉碎之锤" => Hammer,
        "Night Stretcher" | "夜间担架" => Stretcher,
        "Energy Switch" | "能量转移" => EnergySwitch,
        "Pokémon Center Lady" | "宝可梦中心的姐姐" => Nurse,
        "Fennel" | "真菰" => Fennel,
        "Carmine" | "丹瑜" => Carmine,
        _ if matches!(
            text.split(['\n', '|']).next()?,
            "Draw 3 cards." | "从自己牌库上方抽取3张卡牌。"
        ) =>
        {
            Draw3
        }
        _ => return None,
    })
}
fn modifier(v: &Value, expected: &str) -> Option<Option<Element>> {
    if v.as_array()?.is_empty() {
        return Some(None);
    }
    let m = &v[0];
    if v.as_array()?.len() != 1 || m["value"].as_str()?.replace('−', "-") != expected {
        return None;
    }
    Some(Some(element(m["type"].as_str()?)?))
}
fn pokemon_power(v: &Value, translated: bool) -> Option<Option<Power>> {
    let abilities = v["abilities"].as_array()?;
    Some(match abilities.as_slice() {
        [] => None,
        [a] => Some(
            crate::bindings::ability(v)
                .or_else(|| Power::from_name(a["name"].as_str()?))
                .or_else(|| {
                    if translated {
                        crate::english::power(a["name"].as_str()?)
                    } else {
                        None
                    }
                })
                .or_else(|| crate::formula::passive(a["text"].as_str()?))?,
        ),
        _ => return None,
    })
}

// Keep blocked moves visible even when a different part of a card fails first.
fn blockers(v: &Value, reason: &str) -> Vec<String> {
    if reason == "review_fields" {
        return v["review_fields"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
    }
    if reason == "unreachable_evolution" {
        return vec![format!(
            "evolves_from/{}",
            v["evolves_from"].as_str().unwrap_or("?")
        )];
    }
    if reason != "unsupported_effect_or_shape" {
        return vec![reason.into()];
    }
    if v["category"] != "pokemon" {
        return vec!["rules".into()];
    }
    let translated = crate::bindings::translated(v);
    let mut missing = vec![];
    if pokemon_power(v, translated).is_none() {
        missing.push("abilities".to_owned())
    }
    for (i, m) in v["attacks"].as_array().into_iter().flatten().enumerate() {
        if attack(m, translated).is_none() {
            missing.push(format!("attacks/{i}"))
        }
    }
    if missing.is_empty() {
        missing.push("other_fields".to_owned())
    }
    missing
}

fn compile(v: &Value) -> Option<Kind> {
    if v.get("review_fields").is_some() && !crate::bindings::regionally_checked(v) {
        return None;
    }
    let name = v["name"].as_str()?;
    let translated = crate::bindings::translated(v);
    Some(match v["category"].as_str()? {
        "energy" => {
            if let Some(e) = Special::from_name(name) {
                return Some(Kind::Special(e));
            }
            let ty = name
                .strip_prefix("Basic ")
                .and_then(|x| x.strip_suffix(" Energy"))
                .or_else(|| name.strip_prefix("基本")?.strip_suffix("能量"))?;
            let e = element(ty)?;
            if matches!(e, Element::Dragon | Element::Colorless) {
                return None;
            }
            Kind::Energy(e)
        }
        "trainer" => {
            if let Some(k) = crate::game::equipment::Relic::parse(name) {
                return Some(Kind::Trainer(Trainer::Relic(k)));
            }
            if translated {
                if let Some(kind) = crate::english::trainer(name) {
                    return Some(kind);
                }
            }
            if let Some(t) = Tool::from_name(name) {
                Kind::Tool(t)
            } else if let Some(s) = Stadium::from_name(name) {
                Kind::Stadium(s)
            } else {
                Kind::Trainer(trainer(&name.replace('’', "'"), v["text"].as_str()?)?)
            }
        }
        "pokemon" => {
            let power = pokemon_power(v, translated)?;
            if v["types"].as_array()?.len() != 1 {
                return None;
            }
            let tags = v["subtypes"].as_array()?;
            let tera = tags.iter().any(|t| t == "太晶" || t == "Tera");
            let ancient = tags.iter().any(|t| t == "古代" || t == "Ancient");
            let stage = v["stage"].as_str()?;
            // Reject contradictory imports rather than treating missing parents
            // or a "Basic" tag on some other card type as a legal starter.
            let mut stages = tags.iter().filter_map(Value::as_str).filter(|s| {
                matches!(
                    *s,
                    "Basic" | "基础" | "Stage 1" | "Stage 2" | "1阶进化" | "2阶进化"
                )
            });
            if stages.next() != Some(stage) || stages.next().is_some() {
                return None;
            }
            let stage2 = matches!(stage, "2阶进化" | "Stage 2");
            let evolves_from = match stage {
                "Basic" | "基础" if v["evolves_from"].is_null() => None,
                "Stage 1" | "Stage 2" | "1阶进化" | "2阶进化" => Some(
                    v["evolves_from"]
                        .as_str()
                        .filter(|s| !s.trim().is_empty())?
                        .to_owned(),
                ),
                _ => return None,
            };
            let attacks = v["attacks"]
                .as_array()?
                .iter()
                .map(|m| attack(m, translated))
                .collect::<Option<Vec<_>>>()?;
            if attacks.is_empty() {
                return None;
            }
            let prizes = if name.ends_with(" ex") || (!name.is_ascii() && name.ends_with("ex")) {
                if name.starts_with("Mega ") || name.starts_with("超级") {
                    3
                } else {
                    2
                }
            } else {
                1
            };
            let resistance_amount = if v["resistances"].as_array()?.is_empty() {
                0
            } else if v["resistances"][0]["value"] == "-20"
                && crate::bindings::regionally_checked(v)
            {
                20
            } else {
                30
            };
            Kind::Pokemon(Stats {
                printed_basic: matches!(stage, "Basic" | "基础"),
                stage2,
                tera,
                ancient,
                future: tags.iter().any(|t| t == "未来" || t == "Future"),
                has_rule_box: prizes > 1
                    || tera
                    || v["rules"].as_array().is_some_and(|r| !r.is_empty()),
                power,
                hp: v["hp"].as_u64()?.try_into().ok()?,
                element: element(v["types"][0].as_str()?)?,
                weakness: modifier(&v["weaknesses"], "×2")?,
                resistance: modifier(
                    &v["resistances"],
                    if resistance_amount == 20 {
                        "-20"
                    } else {
                        "-30"
                    },
                )?,
                resistance_amount,
                retreat: v["retreat"].as_u64()? as usize,
                evolves_from,
                prizes,
                attacks,
            })
        }
        _ => return None,
    })
}

pub struct Catalog {
    pub cards: std::sync::Arc<[Card]>,
    index: HashMap<String, Id>,
    pub records: usize,
    source: HashMap<String, Value>,
    blocked: HashMap<String, &'static str>,
    pub(crate) env: crate::Environment,
    pub(crate) library: Option<Box<crate::library::Library>>,
}
impl Catalog {
    /// Load raw cards from one set or a custom JSONL file. Legacy regional paths
    /// such as `data/en.jsonl` combine the region's sets in snapshot order.
    /// Use [`Self::standard`] for bilingual identities and release filtering.
    pub fn load(path: impl AsRef<Path>) -> Result<Self, String> {
        Self::load_with_environment(path, crate::Environment::default())
    }
    /// Apply raw-mode scenario settings to the source selected by [`Self::load`].
    pub fn load_with_environment(
        path: impl AsRef<Path>,
        env: crate::Environment,
    ) -> Result<Self, String> {
        let path = path.as_ref();
        if let Some(rows) = crate::library::regional_rows(path)? {
            return Self::assemble(rows, env, None);
        }
        let lines =
            std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::with_environment(&lines, env)
    }
    pub fn parse(lines: &str) -> Result<Self, String> {
        Self::with_environment(lines, crate::Environment::default())
    }
    pub fn environment(&self) -> &crate::Environment {
        &self.env
    }
    pub fn source(&self, id: &str) -> Option<&Value> {
        self.source.get(self.local_id(id)?)
    }
    pub fn exclusion(&self, id: &str) -> Option<&'static str> {
        if self.unavailable_print(id) {
            return Some("printing_outside_environment");
        }
        let Some(id) = self.local_id(id) else {
            return Some(if self.identity(id).is_some() {
                "outside_region"
            } else {
                "unknown_id"
            });
        };
        if !self.source.contains_key(id) {
            Some("unknown_id")
        } else {
            self.blocked.get(id).copied()
        }
    }
    pub fn verify_snapshot_region(&self, region: &str) -> Result<(), String> {
        if self
            .source
            .keys()
            .any(|id| id.starts_with("cn-") != (region == "zh-CN"))
        {
            return Err("snapshot region mismatch".into());
        }
        Ok(())
    }
    pub fn with_environment(lines: &str, env: crate::Environment) -> Result<Self, String> {
        let rows = lines
            .lines()
            .enumerate()
            .map(|(line, row)| {
                serde_json::from_str(row).map_err(|e| format!("row {}: {e}", line + 1))
            })
            .collect::<Result<Vec<Value>, _>>()?;
        Self::assemble(crate::library::unpack(rows)?, env, None)
    }
    pub(crate) fn assemble(
        rows: Vec<Value>,
        env: crate::Environment,
        mut library: Option<Box<crate::library::Library>>,
    ) -> Result<Self, String> {
        if library.is_none() && env.preview.is_some() {
            return Err("preview requires the bilingual release catalog".into());
        }
        if library.is_none() && env.as_of.is_some() {
            return Err("as_of requires the bilingual release catalog".into());
        }
        let mut cards = Vec::new();
        let mut source = HashMap::new();
        let mut blocked = HashMap::new();
        for mut v in rows {
            // Revision hashes use sorted object keys even when a downstream
            // crate enables serde_json's preserve_order feature.
            v.sort_all_objects();
            let id = v["id"].as_str().ok_or("missing id")?.to_owned();
            if id.is_empty() || source.contains_key(&id) {
                return Err(format!("empty or duplicate id {id}"));
            }
            if library.is_some()
                && (v["printings"].as_array().is_none_or(Vec::is_empty)
                    || env.banned_ids.contains(&id))
            {
                blocked.insert(id.clone(), "outside_environment");
                source.insert(id, v);
                continue;
            }
            // Only the built-in profile can provide a transferred rule. Its
            // source was already compiled and revision-checked in its own catalog.
            let imported = library.as_mut().and_then(|l| l.preview_rules.remove(&id));
            let preview = imported.is_some();
            match imported.or_else(|| compile(&v)) {
                None => {
                    blocked.insert(
                        id.clone(),
                        if v.get("review_fields").is_some() {
                            "review_fields"
                        } else {
                            "unsupported_effect_or_shape"
                        },
                    );
                }
                Some(kind) if !preview && !crate::bindings::matches_revision(&v, &kind) => {
                    blocked.insert(id.clone(), "revision_mismatch");
                }
                Some(kind) if !env.allows(&id, &kind, &v) => {
                    blocked.insert(id.clone(), "outside_environment");
                }
                Some(kind) => cards.push(Card {
                    id: id.clone(),
                    name: v["name"].as_str().unwrap().to_owned(),
                    stadium_half: serde_json::from_value(v["stadium_half"].clone())
                        .map_err(|_| format!("invalid Stadium half on {id}"))?,
                    kind,
                }),
            }
            source.insert(id, v);
        }
        // Remove evolutions with no supported path back to a Basic.
        let mut reachable: std::collections::HashSet<_> = cards
            .iter()
            .filter(|c| c.field_basic())
            .map(|c| c.name.clone())
            .collect();
        loop {
            let old = reachable.len();
            for c in &cards {
                if let Kind::Pokemon(s) = &c.kind {
                    if s.evolves_from
                        .as_ref()
                        .is_some_and(|n| reachable.contains(n))
                    {
                        reachable.insert(c.name.clone());
                    }
                }
            }
            if old == reachable.len() {
                break;
            }
        }
        cards.retain(|c|{
            let exclude=matches!(&c.kind,Kind::Pokemon(s) if s.evolves_from.as_ref().is_some_and(|n|!reachable.contains(n)));
            if exclude{blocked.insert(c.id.clone(),"unreachable_evolution");}
            !exclude
        });
        env.check(&source, &cards)?;
        let index = cards
            .iter()
            .enumerate()
            .map(|(i, c)| (c.id.clone(), i))
            .collect();
        Ok(Self {
            cards: cards.into(),
            index,
            records: source.len(),
            source,
            blocked,
            library,
            env,
        })
    }
    pub(crate) fn rule_index(&self, id: &str) -> Option<usize> {
        self.index.get(id).copied()
    }
    pub fn lookup(&self, id: &str) -> Option<&Card> {
        if self.unavailable_print(id) {
            return None;
        }
        self.index.get(self.local_id(id)?).map(|&i| &self.cards[i])
    }
    pub(crate) fn expand(&self, deck: &Deck) -> Result<Vec<Id>, String> {
        let input = deck;
        let mut names = HashMap::with_capacity(deck.len());
        let mut ace = 0;
        let mut out = Vec::with_capacity(60);
        let normalized;
        let deck = if self.library.is_some() {
            normalized = self.normalize_deck(deck)?;
            &normalized
        } else {
            deck
        };
        for (id, &count) in deck {
            let i = *self.index.get(id).ok_or_else(|| {
                format!(
                    "unknown or unsupported card: {id} ({})",
                    self.exclusion(id).unwrap_or("unknown_id")
                )
            })?;
            let card = &self.cards[i];
            if self.env.limits.get(id).is_some_and(|&max| count > max) {
                return Err(format!("environment copy limit exceeded for {id}"));
            }
            if count == 0 || count > 60 {
                return Err(format!("invalid count for {id}"));
            }
            if card.ace() {
                ace += count;
                if ace > 1 {
                    return Err("at most one ACE SPEC".into());
                }
            }
            let n = names.entry(&card.name).or_insert(0);
            *n += count;
            if *n > 4 && !matches!(card.kind, Kind::Energy(_)) {
                return Err(format!("more than four copies of {}", card.name));
            }
            out.extend(std::iter::repeat_n(i, count));
        }
        if out.len() != 60 {
            return Err(format!("expected 60 cards, got {}", out.len()));
        }
        if !out.iter().any(|&i| self.cards[i].basic()) {
            return Err("missing Basic Pokémon".into());
        }
        self.apply_print_choices(input, &mut out)?;
        Ok(out)
    }
    pub fn coverage(&self) -> Value {
        use serde_json::json;
        let mut reasons = BTreeMap::new();
        let mut missing = BTreeMap::new();
        let mut eligible = 0;
        let mut categories = BTreeMap::<_, [usize; 2]>::new();
        for (id, raw) in &self.source {
            let reason = self.blocked.get(id).copied();
            if reason == Some("outside_environment") {
                continue;
            }
            eligible += 1;
            let category = raw["category"].as_str().unwrap_or("unknown");
            let totals = categories.entry(category).or_default();
            totals[1] += 1;
            if let Some(reason) = reason {
                *reasons.entry(reason).or_insert(0usize) += 1;
                missing.insert(
                    id,
                    json!({"name":raw["name"],"category":category,"reason":reason,"fields":blockers(raw,reason),
                    "canonical_id":self.canonical_id(id)}),
                );
            } else {
                totals[0] += 1;
            }
        }
        let breakdown: BTreeMap<_, _> = categories
            .into_iter()
            .map(|(k, [playable, total])| (k, json!({"playable":playable,"eligible":total})))
            .collect();
        json!({"scope":self.scope(),"records":self.records,"eligible":eligible,
               "outside_environment":self.records-eligible,"playable":eligible-missing.len(),
               "complete":eligible>0 && missing.is_empty(),"categories":breakdown,
               "missing":missing,"reasons":reasons})
    }
    pub fn validate(&self, deck: &Deck) -> Result<(), String> {
        self.expand(deck).map(drop)
    }
}
