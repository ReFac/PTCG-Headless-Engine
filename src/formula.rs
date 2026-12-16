//! Generic arithmetic templates. A match consumes the whole clause, never
//! just the words "counter" or "bench" in a more complicated effect.
use crate::{
    cards::{element, Effect, Element},
    mechanics::Power,
};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Factor {
    TheirCounters,
    TheirActiveEnergy,
    TheirTotalEnergy,
    TheirBench,
    TheirHand,
    TheirRetreat,
    TheirConditions,
    OurEnergy,
    OurField,
    OurBench,
    BothBenches,
    BothActivesEnergy,
    OurTools,
    OurPrizesTaken,
    OurActiveDamaged,
    TheirActiveDamaged,
    OurBenchDamaged,
    OurTool,
    OurSpecial,
    OurHand,
    OurEnergyCardsInDiscard,
    TheirEnergyCardsInDiscard,
    TheirBasicEnergyInDiscard,
    TheirItemsInDiscard,
    OurDiscardType(Element),
    OurDiscardWithAttack(&'static str),
    OurFieldWithAttack(&'static str),
    OurFieldType(Element),
    OurBenchName(&'static str),
    OurBenchCounters(Element),
    OurBasicCount,
    OurEvolutionCount,
    OurStageOneCount,
    OurStageTwoBench,
    OurBenchDiversity,
    OurAncient,
    OurAffiliation(&'static str, &'static str),
    OurAffiliatedEnergy(&'static str, &'static str, Element),
    OurAncientDiscard,
    OurBenchHp(u16),
    OurNamedDamage(&'static str),
    OurExactPair(&'static str, &'static str),
    TheirExCount,
    TheirPowerCount,
    TheirAllCounters,
    TheirSpecialCards,
    OurDamagedCount,
    OurDamagedBenchCount,
    OurBasicCards,
    OurSpecialCards,
    OurBasicEnergyTypes,
    OurColored(Element),
    OurAllColored(Element),
    TheirAllColored(Element),
    BothTotalEnergy,
    TheirPrizesTaken,

    // Boolean tests produce a single damage bonus, never a per-match bonus.
    OurBenchHas(Element),
    OurBenchHasTera,
    TheirFieldHas(Element),
    SharedType,
    TheirFuture,
    PlayedFutureSupporter,
    DiscardedBasicAtLeast(Element, u8),
    BenchPartner(&'static str),
    BenchPair(&'static str, &'static str),
    BenchDamagedPartner(&'static str),
    OurUndamaged,
    OurBenchAllDamaged,
    OurConditioned,
    OurPoisoned,
    OurColoredAtLeast(Element, u8),
    OurAllColoredAtLeast(Element, u8),
    TheirEx,
    TheirTera,
    TheirEvolution,
    TheirStage(u8),
    TheirType(Element),
    TheirResist(Element),
    TheirTool,
    TheirPoisoned,
    TheirBurned,
    TheirConfused,
    TheirConditioned,
    PriorDamageKnockout,
    BehindOnPrizes,
    TheirPrizesAtMost(u8),
    TheirPrizesEqual(u8),
    OurPrizesEqual(u8),
    TheirHandAtMost(u8),
    OurDeckAtMost(u8),
    TheirBenchAtLeast(u8),
    TheirRetreatAtLeast(u8),
    TheirFreeRetreat,
    OurHpAtMost(u16),
    SameHand,
    EmptyHand,
    SameEnergy,
    MoreEnergy,
    PlayedSupporter,
    StadiumPresent,
    OurStadium,
}

fn parts<'a>(s: &'a str, left: &str, right: &str) -> Option<&'a str> {
    s.strip_prefix(left)?.strip_suffix(right)
}
fn magnitude(value: &str) -> Option<u16> {
    let n = value.parse::<u16>().ok()?;
    (n > 0 && n <= 500 && n % 10 == 0).then_some(n)
}

pub(crate) fn scalar(text: &str, printed: &str) -> Option<Effect> {
    use Factor::*;
    let add = printed.ends_with('+');
    if !add && !printed.ends_with(['x', '×']) {
        return None;
    }
    let (target, n) = if let Some(body) =
        parts(text, if add { "追加造成" } else { "造成" }, "伤害。")
    {
        let (subject, scale) = body.split_once('×')?;
        let metric = match subject {
            "对手战斗宝可梦身上放置的伤害指示物数量" => TheirCounters,
            "对手战斗宝可梦身上附着的能量数量" => TheirActiveEnergy,
            "对手所有宝可梦身上附着的能量数量" => TheirTotalEnergy,
            "对手备战宝可梦数量" => TheirBench,
            "对手战斗宝可梦【撤退】所需能量数量" => TheirRetreat,
            "对手战斗宝可梦所处于的特殊状态数量" => TheirConditions,
            "这只宝可梦身上附着的能量数量" => OurEnergy,
            "自己场上的宝可梦数量" => OurField,
            "自己备战宝可梦数量" => OurBench,
            "双方备战宝可梦数量" => BothBenches,
            "双方战斗宝可梦身上附着的能量数量" => BothActivesEnergy,
            "自己所有宝可梦身上放有的「宝可梦道具」数量" => OurTools,
            _ => per_card(subject)?,
        };
        (metric, magnitude(scale)?)
    } else if let Some(body) = parts(text, "This attack does ", ".") {
        let separator = if add {
            " more damage for each "
        } else {
            " damage for each "
        };
        let (scale, subject) = body.split_once(separator)?;
        let metric = match subject {
            "damage counter on your opponent's Active Pokémon" => TheirCounters,
            "damage counter on all of your Benched Fighting Pokémon" => {
                OurBenchCounters(Element::Fighting)
            }
            "Energy attached to your opponent's Active Pokémon" => TheirActiveEnergy,
            "Energy attached to all of your opponent's Pokémon" => TheirTotalEnergy,
            "of your opponent's Benched Pokémon" => TheirBench,
            "card in your opponent's hand" => TheirHand,
            "Colorless in your opponent's Active Pokémon's Retreat Cost" => TheirRetreat,
            "Energy attached to this Pokémon" => OurEnergy,
            "of your Pokémon in play" => OurField,
            "of your Benched Pokémon" => OurBench,
            "Benched Pokémon (both yours and your opponent's)" => BothBenches,
            "Pokémon Tool attached to all of your Pokémon" => OurTools,
            "Prize card you have taken" => OurPrizesTaken,
            _ => per_card(subject)?,
        };
        (metric, magnitude(scale)?)
    } else if add {
        for (prefix, trigger) in [
                ("在上一个对手的回合，如果自己的宝可梦受到招式的伤害而【昏厥】的话，则追加造成", PriorDamageKnockout),
                ("在上一个对手的回合，如果因为招式的伤害，而导致自己的宝可梦【昏厥】的话，则追加造成", PriorDamageKnockout),
                ("在这个回合，如果从手牌使出了支援者的话，则追加造成", PlayedSupporter),
                ("在这个回合，如果从手牌使出了「未来」支援者的话，则追加造成",PlayedFutureSupporter),
            ] {
                if let Some(n) = parts(text, prefix, "伤害。") {
                    return Some(Effect::Scale(trigger, magnitude(n)?));
                }
            }
        let (subject, num) = if let Some(body) = parts(text, "如果", "伤害。") {
            body.split_once("的话，则追加造成")?
        } else {
            parts(text, "If ", " more damage.")?.split_once(", this attack does ")?
        };
        let metric = match subject {
            "这只宝可梦身上放置有伤害指示物" | "this Pokémon has any damage counters on it" => {
                OurActiveDamaged
            }
            "对手的战斗宝可梦身上放置有伤害指示物"
            | "your opponent's Active Pokémon already has any damage counters on it" => {
                TheirActiveDamaged
            }
            "自己的备战宝可梦身上放置有伤害指示物"
            | "your Benched Pokémon have any damage counters on them" => OurBenchDamaged,
            "这只宝可梦身上放有「宝可梦道具」" | "this Pokémon has a Pokémon Tool attached" => {
                OurTool
            }
            "这只宝可梦身上附着了特殊能量" | "this Pokémon has any Special Energy attached" => {
                OurSpecial
            }
            _ => condition(subject)?,
        };
        (metric, magnitude(num)?)
    } else {
        return None;
    };
    Some(Effect::Scale(target, n))
}

pub(crate) fn passive(text: &str) -> Option<Power> {
    if let Some(n) = parts(text, "这只宝可梦所受到的招式的伤害「-", "」。").or_else(|| {
        parts(
            text,
            "This Pokémon takes ",
            " less damage from attacks (after applying Weakness and Resistance).",
        )
    }) {
        return Some(Power::Armor(magnitude(n)?));
    }
    if let Some(n) = parts(
        text,
        "在自己的回合可以使用1次。回复自己1只宝可梦「",
        "」HP。",
    )
    .or_else(|| {
        parts(
            text,
            "Once during your turn, you may heal ",
            " damage from 1 of your Pokémon.",
        )
    })
    .or_else(|| {
        parts(
            text,
            "Once during your turn, you may use this Ability. Heal ",
            " damage from 1 of your Pokémon.",
        )
    }) {
        return Some(Power::FirstAid(magnitude(n)?));
    }
    let n=parts(text,"当这只宝可梦，在战斗场上受到对手宝可梦的招式的伤害时，将","个伤害指示物放置于使用了招式的宝可梦身上。")
        .or_else(||parts(text,"当这只宝可梦在战斗场上受到对手宝可梦的招式的伤害时，给使用了招式的宝可梦身上放置","个伤害指示物。"))
        .or_else(||{
            let rest=text.strip_prefix("If this Pokémon is in the Active Spot and is damaged by an attack from your opponent's Pokémon (even if this Pokémon is Knocked Out), ")?;
            (rest.strip_prefix("put ").or_else(||rest.strip_prefix("place "))?).strip_suffix(" damage counters on the Attacking Pokémon.")
        })?.parse::<u16>().ok()?;
    (1..=20).contains(&n).then_some(Power::Reflect(n))
}

// The only variable tokens are bounded numbers and known elements. Named
// partners and move names are fixed, so a new clause cannot become a name.
fn per_card(s: &str) -> Option<Factor> {
    use Factor::*;
    Some(match s {
        "自己场上的「火箭队的宝可梦」数量" | "of your Team Rocket's Pokémon in play" => {
            OurAffiliation("火箭队的", "Team Rocket")
        }
        "of your Erika's Pokémon in play" => OurAffiliation("莉佳的", "Erika"),
        "自己所有「奇树的宝可梦」身上附着的【雷】能量数量"
        | "Lightning Energy attached to all of your Iono's Pokémon" => {
            OurAffiliatedEnergy("奇树的", "Iono", Element::Lightning)
        }
        "自己弃牌区中「古代」卡牌张数" | "Ancient card in your discard pile" => {
            OurAncientDiscard
        }
        "自己最大HP为「30」的备战宝可梦数量"
        | "of your Benched Pokémon that has a maximum HP of 30" => OurBenchHp(30),
        "自己场上所有的「铁蚁」身上放置的伤害指示物数量" => {
            OurNamedDamage("铁蚁")
        }
        "自己场上的「皮卡丘（包含『宝可梦【ex】』）」数量" => {
            OurExactPair("皮卡丘", "皮卡丘ex")
        }
        "of your Pikachu and Pikachu ex in play" => OurExactPair("Pikachu", "Pikachu ex"),
        "of your Beedrill and Beedrill ex in play" => OurExactPair("Beedrill", "Beedrill ex"),
        "自己手牌张数" | "card in your hand" => OurHand,
        "对手手牌张数" => TheirHand,
        "自己已经获得的奖赏卡张数" => OurPrizesTaken,
        "对手已经获得的奖赏卡张数" | "Prize card your opponent has taken" => {
            TheirPrizesTaken
        }
        "自己弃牌区中能量张数" | "Energy card in your discard pile" => {
            OurEnergyCardsInDiscard
        }
        "对手弃牌区中的能量张数" => TheirEnergyCardsInDiscard,
        "对手弃牌区中基本能量张数" | "Basic Energy card in your opponent's discard pile" => {
            TheirBasicEnergyInDiscard
        }
        "对手弃牌区中的物品张数" | "Item card in your opponent's discard pile" => {
            TheirItemsInDiscard
        }
        "自己弃牌区中，拥有招式「团结之翼」的宝可梦的张数" => {
            OurDiscardWithAttack("团结之翼")
        }
        "Pokémon in your discard pile that has the United Wings attack" => {
            OurDiscardWithAttack("United Wings")
        }
        "自己场上的拥有招式「轮唱」的宝可梦数量" => OurFieldWithAttack("轮唱"),
        "of your Pokémon in play that has the Round attack" => OurFieldWithAttack("Round"),
        "自己备战区中「虫电宝」数量" => OurBenchName("虫电宝"),
        "of your Benched Charjabug" => OurBenchName("Charjabug"),
        "自己场上【基础】宝可梦数量" | "of your Basic Pokémon in play" => {
            OurBasicCount
        }
        "自己场上的进化宝可梦数量" | "of your Evolution Pokémon in play" => {
            OurEvolutionCount
        }
        "自己场上【1阶进化】宝可梦数量" | "of your Stage 1 Pokémon in play" => {
            OurStageOneCount
        }
        "Stage 2 Pokémon on your Bench" => OurStageTwoBench,
        "自己备战宝可梦的属性种类数量" => OurBenchDiversity,
        "自己场上「古代」宝可梦数量" | "of your Ancient Pokémon in play" => {
            OurAncient
        }
        "对手场上的「宝可梦【ex】」数量"
        | "of your opponent's Pokémon ex in play"
        | "对手场上「宝可梦【ex】・V」的数量"
        | "of your opponent's Pokémon ex and Pokémon V in play" => TheirExCount,
        "对手场上拥有特性的宝可梦数量"
        | "of your opponent's Pokémon in play that has an Ability" => TheirPowerCount,
        "对手所有宝可梦身上放置的伤害指示物数量"
        | "damage counter on all of your opponent's Pokémon" => TheirAllCounters,
        "Special Condition affecting your opponent's Active Pokémon" => TheirConditions,
        "对手所有宝可梦身上附着的特殊能量张数"
        | "Special Energy attached to all of your opponent's Pokémon" => TheirSpecialCards,
        "自己场上身上放置有伤害指示物的宝可梦数量"
        | "of your Pokémon that has any damage counters on it" => OurDamagedCount,
        "of your Benched Pokémon that has any damage counters on it" => OurDamagedBenchCount,
        "这只宝可梦身上附着的基本能量数量" | "Basic Energy attached to this Pokémon" => {
            OurBasicCards
        }
        "这只宝可梦身上附着的特殊能量张数" | "Special Energy card attached to this Pokémon" => {
            OurSpecialCards
        }
        "自己所有宝可梦身上附着的基本能量的属性种类数量"
        | "type of Basic Energy attached to all of your Pokémon" => OurBasicEnergyTypes,
        "Energy attached to both Active Pokémon" => BothActivesEnergy,
        "Energy attached to all Pokémon" => BothTotalEnergy,
        _ => {
            type Pattern = (&'static str, &'static str, fn(Element) -> Factor);
            let patterns: &[Pattern] = &[
                ("这只宝可梦身上附着的【", "】能量数量", OurColored),
                ("", " Energy attached to this Pokémon", OurColored),
                ("自己所有宝可梦身上附着的【", "】能量数量", OurAllColored),
                ("", " Energy attached to all of your Pokémon", OurAllColored),
                ("对手所有宝可梦身上附着的【", "】能量数量", TheirAllColored),
                (
                    "",
                    " Energy attached to all of your opponent's Pokémon",
                    TheirAllColored,
                ),
                ("自己场上【", "】宝可梦数量", OurFieldType),
                ("of your ", " Pokémon in play", OurFieldType),
                ("自己弃牌区中【", "】宝可梦的张数", OurDiscardType),
                (
                    "自己备战区中所有【",
                    "】宝可梦身上放置的伤害指示物数量",
                    OurBenchCounters,
                ),
            ];
            patterns
                .iter()
                .find_map(|&(l, r, make)| parts(s, l, r).and_then(element).map(make))?
        }
    })
}

fn condition(s: &str) -> Option<Factor> {
    use Factor::*;
    Some(match s {
        "you played a Future Supporter card from your hand during this turn" => PlayedFutureSupporter,
        "对手场上有「未来」宝可梦" | "your opponent has any Future Pokémon in play" => TheirFuture,
        "自己的弃牌区中有10张及以上「基本【火】能量」" | "you have 10 or more Basic Fire Energy cards in your discard pile" => DiscardedBasicAtLeast(Element::Fire,10),
        "对手的战斗宝可梦是「宝可梦【ex】」" | "your opponent's Active Pokémon is a Pokémon ex"
        | "对手的战斗宝可梦是「宝可梦【ex】・V」" | "your opponent's Active Pokémon is a Pokémon ex or Pokémon V" => TheirEx,
        "对手的战斗宝可梦是「太晶」宝可梦" | "your opponent's Active Pokémon is a Tera Pokémon" => TheirTera,
        "对手的战斗宝可梦为进化宝可梦" | "your opponent's Active Pokémon is an Evolution Pokémon" => TheirEvolution,
        "对手的战斗宝可梦为【1阶进化】宝可梦" | "your opponent's Active Pokémon is a Stage 1 Pokémon" => TheirStage(1),
        "对手的战斗宝可梦为【2阶进化】宝可梦" | "your opponent's Active Pokémon is a Stage 2 Pokémon" => TheirStage(2),
        "对手的战斗宝可梦身上放有「宝可梦道具」" | "your opponent's Active Pokémon has a Pokémon Tool attached" => TheirTool,
        "对手战斗宝可梦的抗性为【斗】属性" | "your opponent's Active Pokémon has Fighting Resistance" => TheirResist(Element::Fighting),
        "自己的剩余奖赏卡张数，比对手的剩余奖赏卡张数多" | "you have more Prize cards remaining than your opponent" => BehindOnPrizes,
        "对手的战斗宝可梦处于特殊状态" | "your opponent's Active Pokémon is affected by a Special Condition" => TheirConditioned,
        "对手的战斗宝可梦处于【中毒】状态" | "your opponent's Active Pokémon is Poisoned" => TheirPoisoned,
        "对手的战斗宝可梦处于【灼伤】状态" | "your opponent's Active Pokémon is Burned" => TheirBurned,
        "对手的战斗宝可梦处于【混乱】状态" | "your opponent's Active Pokémon is Confused" => TheirConfused,
        "这只宝可梦处于特殊状态" => OurConditioned,
        "这只宝可梦处于【中毒】状态" | "this Pokémon is Poisoned" => OurPoisoned,
        "这只宝可梦身上没有放置伤害指示物" | "this Pokémon has no damage counters on it" => OurUndamaged,
        "自己所有的备战宝可梦身上都放置有伤害指示物" | "all of your Benched Pokémon have at least 1 damage counter on them" => OurBenchAllDamaged,
        "any of your Pokémon were Knocked Out by damage from an attack during your opponent's last turn" => PriorDamageKnockout,
        "自己的手牌张数与对手的手牌张数相同" | "you have the same number of cards in your hand as your opponent" => SameHand,
        "you have no cards in your hand" => EmptyHand,
        "这只宝可梦身上附着的能量数量与对手战斗宝可梦身上附着的能量数量相同" | "this Pokémon and your opponent's Active Pokémon have the same amount of Energy attached" => SameEnergy,
        "这只宝可梦身上附着的能量数量比对手战斗宝可梦身上附着的能量数量多" | "this Pokémon has more Energy attached than your opponent's Active Pokémon" => MoreEnergy,
        "场上有竞技场" | "a Stadium is in play" => StadiumPresent,
        "场上有自己的竞技场" | "you have a Stadium in play" => OurStadium,
        "自己场上，有与对手场上宝可梦相同属性的宝可梦" | "any of your Pokémon in play are the same type as any of your opponent's Pokémon in play" => SharedType,
        "自己的备战区中有「太晶」宝可梦" | "you have any Tera Pokémon on your Bench" => OurBenchHasTera,
        "自己的备战区中有「铁哑铃」「金属怪」" => BenchPair("铁哑铃", "金属怪"),
        "Beldum and Metang are on your Bench" => BenchPair("Beldum", "Metang"),
        "自己的备战区中有「大狼犬」" => BenchPartner("大狼犬"),
        "Mightyena is on your Bench" => BenchPartner("Mightyena"),
        "自己的备战区中有「铁蚁」" => BenchPartner("铁蚁"),
        "Durant is on your Bench" => BenchPartner("Durant"),
        "自己的备战区中有「甜甜萤」" => BenchPartner("甜甜萤"),
        "Illumise is on your Bench" => BenchPartner("Illumise"),
        "自己的备战区有「电击兽」" => BenchPartner("电击兽"),
        "自己的备战区有「列阵兵」" => BenchPartner("列阵兵"),
        "自己的备战区有「鸭嘴火兽」" => BenchPartner("鸭嘴火兽"),
        "自己备战区的「卡拉卡拉」身上放置有伤害指示物" => BenchDamagedPartner("卡拉卡拉"),
        "any of your Benched Cubone have any damage counters on them" => BenchDamagedPartner("Cubone"),
        "any of your Benched Pancham have any damage counters on them" => BenchDamagedPartner("Pancham"),
        "the Retreat Cost of your opponent's Active Pokémon is ColorlessColorless or more" => TheirRetreatAtLeast(2),
        "your opponent's Active Pokémon has no Retreat Cost" => TheirFreeRetreat,
        _ => thresholds(s)?,
    })
}

fn thresholds(s: &str) -> Option<Factor> {
    use Factor::*;
    type Threshold = (&'static str, &'static str, fn(u8) -> Factor);
    let thresholds: &[Threshold] = &[
        ("对手的剩余奖赏卡张数在", "张及以下", TheirPrizesAtMost),
        (
            "your opponent has ",
            " or fewer Prize cards remaining",
            TheirPrizesAtMost,
        ),
        ("对手的剩余奖赏卡张数为", "张", TheirPrizesEqual),
        (
            "your opponent has exactly ",
            " Prize card remaining",
            TheirPrizesEqual,
        ),
        (
            "you have exactly ",
            " Prize cards remaining",
            OurPrizesEqual,
        ),
        ("对手的手牌在", "张及以下", TheirHandAtMost),
        (
            "your opponent has ",
            " or fewer cards in their hand",
            TheirHandAtMost,
        ),
        ("自己牌库的剩余张数在", "张及以下", OurDeckAtMost),
        ("there are ", " or fewer cards in your deck", OurDeckAtMost),
        ("对手的备战宝可梦的数量在", "只及以上", TheirBenchAtLeast),
        (
            "your opponent has ",
            " or more Benched Pokémon",
            TheirBenchAtLeast,
        ),
        (
            "对手战斗宝可梦【撤退】所需能量在",
            "个及以上",
            TheirRetreatAtLeast,
        ),
    ];
    let number = |s: &str| {
        if s.is_empty() || !s.bytes().all(|x| x.is_ascii_digit()) {
            return None;
        }
        s.parse::<u8>().ok().filter(|&n| n <= 60)
    };
    for &(left, right, make) in thresholds {
        if let Some(n) = parts(s, left, right).and_then(number) {
            return Some(make(n));
        }
    }
    if let Some(n) = parts(s, "this Pokémon's remaining HP is ", " or less") {
        return Some(OurHpAtMost(magnitude(n)?));
    }
    type Typed = (&'static str, &'static str, fn(Element) -> Factor);
    let patterns: &[Typed] = &[
        ("自己的备战区中有【", "】宝可梦", OurBenchHas),
        ("you have any ", " Pokémon on your Bench", OurBenchHas),
        ("对手场上有【", "】宝可梦", TheirFieldHas),
        ("your opponent has any ", " Pokémon in play", TheirFieldHas),
        ("对手的战斗宝可梦为【", "】宝可梦", TheirType),
        ("对手的战斗宝可梦是【", "】宝可梦", TheirType),
        (
            "your opponent's Active Pokémon is a ",
            " Pokémon",
            TheirType,
        ),
        ("这只宝可梦身上附着了【", "】能量", |e| {
            OurColoredAtLeast(e, 1)
        }),
        ("this Pokémon has any ", " Energy attached", |e| {
            OurColoredAtLeast(e, 1)
        }),
    ];
    if let Some(f) = patterns
        .iter()
        .find_map(|&(l, r, make)| parts(s, l, r).and_then(element).map(make))
    {
        return Some(f);
    }
    for (left, middle, right, team) in [
        ("自己场上有", "个及以上【", "】能量", true),
        ("you have at least ", " ", " Energy in play", true),
        ("这只宝可梦身上附着了", "个及以上【", "】能量", false),
        ("this Pokémon has ", " or more ", " Energy attached", false),
    ] {
        if let Some((n, ty)) = parts(s, left, right).and_then(|t| t.split_once(middle)) {
            let (e, n) = (element(ty)?, number(n)?);
            return Some(if team {
                OurAllColoredAtLeast(e, n)
            } else {
                OurColoredAtLeast(e, n)
            });
        }
    }
    None
}
