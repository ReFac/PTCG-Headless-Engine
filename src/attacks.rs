//! Multi-target and resource effects. Templates consume the entire clause.
//! Check printed damage as well, so incomplete transcriptions stay out.
use crate::cards::Effect;

pub(super) fn pattern(text: &str, damage: &str) -> Option<Effect> {
    use Effect::*;
    let fixed = !damage.is_empty()
        && damage
            .parse::<u16>()
            .is_ok_and(|n| n > 0 && n <= 500 && n % 10 == 0);
    let full = damage.is_empty();
    match text {
        "Heal 50 damage from this Pokémon" if damage=="150" => return Some(Heal(50)),
        "If you don't have Lunatone on your Bench, this attack does nothing. This attack's damage isn't affected by Weakness or Resistance." if fixed =>return Some(Lunar),
        "If you go first, you can use this attack during your first turn. Search your deck for up to 2 Basic Pokémon and put them onto your Bench. Then, shuffle your deck." |
        "这个招式，即使是先攻玩家的最初回合也可以使用。选择自己牌库中最多2张【基础】宝可梦，放于备战区。并重洗牌库。" if full =>return Some(FirstCall),
        "Search your deck for a Basic Pokémon and put it onto your Bench. Then, shuffle your deck." if full||fixed=>return Some(BenchSearch(1)),
        "Search your deck for up to 2 Basic Pokémon and put them onto your Bench. Then, shuffle your deck." if full||fixed=>return Some(BenchSearch(2)),
        "Search your deck for up to 3 Basic Pokémon and put them onto your Bench. Then, shuffle your deck." if full||fixed=>return Some(BenchSearch(3)),
        "Search your deck for up to 2 Basic Energy cards, reveal them, and put them into your hand. Then, shuffle your deck." if full||fixed=>return Some(EnergyPair),
        "Attach up to 2 Basic Energy cards from your discard pile to 1 of your Benched Pokémon." if full||fixed=>return Some(Charge),
        "抛掷1次硬币如果为正面，则选择对手战斗宝可梦身上附着的1个能量，放于弃牌区。" |
        "抛掷1次硬币，如果为正面，则选择对手战斗宝可梦身上附着的1个能量，放于弃牌区。" |
        "Flip a coin. If heads, discard an Energy from your opponent's Active Pokémon." if full||fixed=>return Some(BreakEnergy),
        _=>{}
    }
    let value = |prefix: &str, suffix: &str| {
        let n = text
            .strip_prefix(prefix)?
            .strip_suffix(suffix)?
            .parse::<u16>()
            .ok()?;
        (n > 0 && n <= 500 && n % 10 == 0).then_some(n)
    };
    let zh = "伤害。[备战宝可梦不计算弱点、抗性。]";
    let en = " (Don't apply Weakness and Resistance for Benched Pokémon.)";
    if full {
        if let Some(n) = value("给对手所有备战宝可梦各造成", zh) {
            return Some(Splash(n));
        }
        if let Some(n) = value("给对手的1只宝可梦，造成", zh)
            .or_else(|| value("给对手的1只宝可梦造成", zh))
            .or_else(|| {
                value(
                    "This attack does ",
                    &format!(" damage to 1 of your opponent's Pokémon.{en}"),
                )
            })
        {
            return Some(Aim(n));
        }
        if let Some(n) = value("给对手所有宝可梦各造成", zh).or_else(|| {
            value(
                "This attack does ",
                &format!(" damage to each of your opponent's Pokémon.{en}"),
            )
        }) {
            return Some(Volley(n));
        }
    }
    if fixed {
        if let Some(n) = value("给对手的1只备战宝可梦，也造成", zh).or_else(|| {
            value(
                "This attack also does ",
                &format!(" damage to 1 of your opponent's Benched Pokémon.{en}"),
            )
        }) {
            return Some(Arc(n));
        }
        if let Some(n) = value("给对手所有的备战宝可梦，也各造成", zh).or_else(|| {
            value(
                "This attack also does ",
                &format!(" damage to each of your opponent's Benched Pokémon.{en}"),
            )
        }) {
            return Some(Splash(n));
        }
    }
    if damage.ends_with('+') {
        return value("抛掷硬币直到出现反面，追加造成正面次数×", "伤害。")
            .or_else(|| {
                value(
                    "Flip a coin until you get tails. This attack does ",
                    " more damage for each heads.",
                )
            })
            .map(Chain);
    }
    if damage.ends_with(['×', 'x']) {
        return value("抛掷硬币直到出现反面，造成正面次数×", "伤害。")
            .or_else(|| {
                value(
                    "Flip a coin until you get tails. This attack does ",
                    " damage for each heads.",
                )
            })
            .map(Chain);
    }
    None
}

/// These templates are full matches; the position of each printed number and
/// the operator on the face of the card are part of the grammar.
pub(crate) fn technique(name: &str, text: &str, damage: &str) -> Option<Effect> {
    use crate::cards::{Condition::*, Trainer};
    use crate::game::techniques::{Target, Technique::*};
    let effect = |t| Some(Effect::Process(t));
    let part = |prefix: &str, suffix: &str| text.strip_prefix(prefix)?.strip_suffix(suffix);
    let num = |prefix: &str, suffix: &str| {
        let raw = part(prefix, suffix)?;
        if raw.is_empty() || !raw.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        let n = raw.parse::<u16>().ok()?;
        (n > 0 && n <= 500 && n % 10 == 0).then_some(n)
    };
    let count = |prefix: &str, suffix: &str| {
        let raw = part(prefix, suffix)?;
        let n = raw.parse::<usize>().ok()?;
        (raw.len() == 1 && (1..=9).contains(&n)).then_some(n)
    };
    if damage.ends_with('+') {
        return num(
            "If this Pokémon moved from your Bench to the Active Spot this turn, this attack does ",
            " more damage.",
        )
        .or_else(|| {
            num(
                "如果这只宝可梦在这个回合，从备战区被放入战斗场的话，则追加造成",
                "伤害。",
            )
        })
        .or_else(|| {
            num(
                "在这个回合，如果这只宝可梦从备战区被放于战斗场上的话，则追加造成",
                "伤害。",
            )
        })
        .and_then(|n| effect(Switched(n)));
    }
    if damage.ends_with('-') {
        return num(
            "这个招式的伤害，会被减少相当于这只宝可梦身上放置的伤害指示物数量×",
            "的数值。",
        )
        .or_else(|| {
            num(
                "This attack does ",
                " less damage for each damage counter on this Pokémon.",
            )
        })
        .and_then(|n| effect(Wounded(n)));
    }
    if damage.ends_with(['×', 'x']) {
        return num("查看对手的手牌，造成其中训练家张数×", "伤害。")
            .or_else(|| {
                num(
                    "Your opponent reveals their hand. This attack does ",
                    " damage for each Trainer card you find there.",
                )
            })
            .and_then(|n| effect(Inspect(n)));
    }
    if !damage.is_empty()
        && !damage
            .parse::<u16>()
            .is_ok_and(|n| n <= 500 && n % 10 == 0 && n > 0)
    {
        return None;
    }
    let identity = name.replace('’', "'");
    if !identity.is_empty()
        && (part("During your next turn, this Pokémon can't use ", ".") == Some(identity.as_str())
            || part("During your next turn, this Pokémon can't use ", "")
                == Some(identity.as_str())
            || part("在下一个自己的回合，这只宝可梦无法使用「", "」。") == Some(identity.as_str()))
    {
        return effect(Cooldown);
    }
    match text {
        "在不看对手手牌正面的前提下，选择其中1张，放于弃牌区。"=>return effect(RandomLoss),
        "Your opponent's Active Pokémon is now Poisoned. During your opponent's next turn, the Defending Pokémon can't retreat."=>return effect(Trap(Poisoned)),
        "Your opponent's Active Pokémon is now Burned. During your opponent's next turn, that Pokémon can't retreat."=>return effect(Trap(Burned)),
        "If the Defending Pokémon is a Basic Pokémon, it can't attack during your opponent's next turn."=>return effect(Freeze(true)),
        "抛掷1次硬币如果为正面，则在下一个对手的回合，这只宝可梦不会受到招式的伤害。"=>return effect(Deflect),
        "选择对手战斗宝可梦所拥有的1个招式。在下一个对手的回合，受到这个招式影响的宝可梦将无法使用被选择的招式。"=>return effect(Disable),
        "选择自己牌库中1张从这只宝可梦进化而来的卡牌，放于这只宝可梦身上进行进化。并重洗牌库。"|
        "从自己牌库中选择1张从这只宝可梦进化而来的卡牌，放于这只宝可梦身上进行进化。并重洗牌库。"=>return effect(Grow),
        "将这只宝可梦与备战宝可梦互换。"|"Switch this Pokémon with 1 of your Benched Pokémon."=>return effect(Pivot(false)),
        "若希望，可将这只宝可梦与备战宝可梦互换。"|"You may switch this Pokémon with 1 of your Benched Pokémon."=>return effect(Pivot(true)),
        "将对手的战斗宝可梦与备战宝可梦互换。[放于战斗场的宝可梦由对手选择。]"|"Switch out your opponent's Active Pokémon to the Bench. (Your opponent chooses the new Active Pokémon.)"=>return effect(ForceSwitch),
        "Switch in 1 of your opponent's Benched Pokémon to the Active Spot."|"选择对手的1只备战宝可梦，将其与战斗宝可梦互换。" if damage.is_empty()=>return effect(Pull(0)),
        "Your opponent reveals their hand."|"查看对手的手牌。"=>return effect(Inspect(0)),
        "Heal from this Pokémon the same amount of damage you did to your opponent's Active Pokémon."|"回复这只宝可梦与给对手战斗宝可梦造成的伤害相同数值的HP。"=>return effect(Drain),
        "Discard a random card from your opponent's hand."|"在不看对手手牌正面的前提下，选择其中1张放于弃牌区。"=>return effect(RandomLoss),
        "对手选择对手自己的1张手牌，放于弃牌区。"|"Your opponent discards a card from their hand."=>return effect(ChosenLoss),
        "Your opponent's Active Pokémon is now Confused and Poisoned. Switch this Pokémon with 1 of your Benched Pokémon."|"令对手的战斗宝可梦陷入【中毒】和【混乱】状态。将这只宝可梦与备战宝可梦互换。"=>return effect(PoisonPivot),
        "Your opponent's Active Pokémon is now Poisoned. During your opponent's next turn, that Pokémon can't retreat."|"令对手的战斗宝可梦陷入【中毒】状态。在下一个对手的回合，受到这个招式影响的宝可梦，无法撤退。"=>return effect(Trap(Poisoned)),
        "令对手的战斗宝可梦陷入【灼伤】状态。在下一个对手的回合，受到这个招式影响的宝可梦，无法撤退。"=>return effect(Trap(Burned)),
        "在下一个对手的回合，受到这个招式影响的宝可梦，无法使用招式。"|"During your opponent's next turn, the Defending Pokémon can't attack."=>return effect(Freeze(false)),
        "在下一个对手的回合，受到这个招式影响的【基础】宝可梦，无法使用招式。"=>return effect(Freeze(true)),
        "在下一个对手的回合，受到这个招式影响的宝可梦在使用招式时，对手将抛掷1次硬币。如果为反面则那个招式失败。"|"During your opponent's next turn, if the Defending Pokémon tries to use an attack, your opponent flips a coin. If tails, that attack doesn't happen."=>return effect(Hesitate),
        "这个招式的伤害，不计算对手战斗宝可梦身上所附加的效果。"|"这个招式的伤害不计算对手战斗宝可梦身上所附加的效果。"|"This attack's damage isn't affected by any effects on your opponent's Active Pokémon."=>return effect(Bypass),
        "抛掷1次硬币如果为正面，则在下一个对手的回合，这只宝可梦不受到招式的伤害。"|"Flip a coin. If heads, during your opponent's next turn, prevent all damage done to this Pokémon by attacks."=>return effect(Deflect),
        "在下一个对手的回合，这只宝可梦不会受到【基础】宝可梦的招式的伤害。"|"During your opponent's next turn, prevent all damage done to this Pokémon by attacks from Basic Pokémon."=>return effect(BasicWall),
        "Search your deck for a card that evolves from this Pokémon and put it onto this Pokémon to evolve it. Then, shuffle your deck."|"选择自己牌库中的1张从这只宝可梦进化而来的卡牌，放于这只宝可梦身上进行进化。并重洗牌库。"=>return effect(Grow),
        "选择自己牌库中的1张物品，在给对手看过之后加入手牌。并重洗牌库。"|"Search your deck for an Item card, reveal it, and put it into your hand. Then, shuffle your deck."=>return effect(Fetch(Trainer::FindItem,1)),
        "选择自己牌库中的1张支援者，在给对手看过之后加入手牌。并重洗牌库。"|"Search your deck for a Supporter card, reveal it, and put it into your hand. Then, shuffle your deck."=>return effect(Fetch(Trainer::FindSupporter,1)),
        "Search your deck for a Pokémon Tool card, reveal it, and put it into your hand. Then, shuffle your deck."=>return effect(Fetch(Trainer::FindTools,1)),
        "Search your deck for a Pokémon, reveal it, and put it into your hand. Then, shuffle your deck."|"选择自己牌库中的1张宝可梦，在给对手看过之后加入手牌。并重洗牌库。"=>return effect(Fetch(Trainer::PokeBall,1)),
        "Search your deck for an Energy card, reveal it, and put it into your hand. Then, shuffle your deck."=>return effect(Fetch(Trainer::FindEnergy,1)),
        "Search your deck for a Basic Energy card, reveal it, and put it into your hand. Then, shuffle your deck."=>return effect(Fetch(Trainer::EnergySearch,1)),
        "Put a Pokémon from your discard pile into your hand."=>return effect(Salvage(Trainer::PokeBall,1,false)),
        "Put a Supporter card from your discard pile into your hand."=>return effect(Salvage(Trainer::FindSupporter,1,false)),
        "Put a Trainer card from your discard pile into your hand."=>return effect(Salvage(Trainer::FindTrainer,1,false)),
        "Discard the top card of your opponent's deck."=>return effect(Mill(false,1)),
        "Discard the top card of your deck."=>return effect(Mill(true,1)),
        "Put an Energy attached to this Pokémon into your hand."=>return effect(Return(1)),
        "Discard an Energy from your opponent's Active Pokémon."=>return effect(DrainEnergy(1)),
        "Choose 1 of your opponent's Active Pokémon's attacks. During your opponent's next turn, that Pokémon can't use that attack."=>return effect(Disable),
        "将这只宝可梦身上附着的能量，全部放于弃牌区。"=>return Some(Effect::DiscardAll),
        "抛掷1次硬币如果为正面，则在下一个对手的回合，这只宝可梦不会受到招式的伤害和效果影响。"=>return Some(Effect::ShieldCoin),
        "将场上的竞技场放于弃牌区。"|"Discard a Stadium in play."=>return Some(Effect::DiscardVenue),
        "令这只宝可梦陷入【混乱】状态。"|"This Pokémon is now Confused."=>return effect(SelfStatus(Confused)),
        "令这只宝可梦陷入【睡眠】状态。"|"This Pokémon is now Asleep."=>return effect(SelfStatus(Asleep)),
        _=>{}
    }
    for (en, zh, c) in [
        ("Poisoned", "中毒", Poisoned),
        ("Burned", "灼伤", Burned),
        ("Confused", "混乱", Confused),
        ("Paralyzed", "麻痹", Paralyzed),
        ("Asleep", "睡眠", Asleep),
    ] {
        for (en2, zh2, c2) in [
            ("Poisoned", "中毒", Poisoned),
            ("Burned", "灼伤", Burned),
            ("Confused", "混乱", Confused),
            ("Paralyzed", "麻痹", Paralyzed),
            ("Asleep", "睡眠", Asleep),
        ] {
            if c == c2 || (!matches!(c, Poisoned | Burned) && !matches!(c2, Poisoned | Burned)) {
                continue;
            }
            if text == format!("Your opponent's Active Pokémon is now {en} and {en2}.")
                || text == format!("令对手的战斗宝可梦陷入【{zh}】和【{zh2}】状态。")
            {
                return effect(DualStatus(c, c2));
            }
        }
    }
    if text.starts_with("选择自己牌库中") || text.starts_with("Search your deck for ") {
        for (zh, en) in [
            ("", ""),
            ("草", "Grass"),
            ("火", "Fire"),
            ("水", "Water"),
            ("雷", "Lightning"),
            ("超", "Psychic"),
            ("斗", "Fighting"),
            ("恶", "Darkness"),
            ("钢", "Metal"),
        ] {
            let ty = crate::cards::element(en);
            let zh = if zh.is_empty() {
                "基本能量".to_string()
            } else {
                format!("「基本【{zh}】能量」")
            };
            let en = if en.is_empty() {
                "Basic Energy".to_string()
            } else {
                format!("Basic {en} Energy")
            };
            let attach = format!("张{zh}，附着于这只宝可梦身上。并重洗牌库。");
            if text==format!("选择自己牌库中的1{attach}") || text==format!("Search your deck for a {en} card and attach it to this Pokémon. Then, shuffle your deck.") {
                return effect(ChargeActive(ty,1));
            }
            if let Some(n) = count("选择自己牌库中最多", &attach).or_else(|| {
                count(
                    "Search your deck for up to ",
                    &format!(
                        " {en} cards and attach them to this Pokémon. Then, shuffle your deck."
                    ),
                )
            }) {
                return effect(ChargeActive(ty, n));
            }
        }
    }
    // A deck search must reveal only its selected cards. The same noun
    // coming from the public discard pile uses a different decision flow.
    if text.starts_with("选择自己牌库中") || text.starts_with("选择自己弃牌区中") {
        for (kind, filter) in [
            ("基本能量", Trainer::EnergySearch),
            ("能量", Trainer::FindEnergy),
            ("物品", Trainer::FindItem),
            ("支援者", Trainer::FindSupporter),
            ("训练家", Trainer::FindTrainer),
            ("宝可梦", Trainer::PokeBall),
            ("「宝可梦道具」", Trainer::FindTools),
        ] {
            for sep in ["", "，"] {
                let pick = format!("张{kind}，在给对手看过之后{sep}加入手牌。");
                if text == format!("选择自己牌库中的1{pick}并重洗牌库。") {
                    return effect(Fetch(filter, 1));
                }
                if text == format!("选择自己弃牌区中的1{pick}") {
                    return effect(Salvage(filter, 1, false));
                }
                if let Some(n) = count("选择自己牌库中最多", &format!("{pick}并重洗牌库。"))
                {
                    return if filter == Trainer::EnergySearch && n == 2 {
                        Some(Effect::EnergyPair)
                    } else {
                        effect(Fetch(filter, n))
                    };
                }
                if let Some(n) = count("选择自己弃牌区中最多", &pick) {
                    return effect(Salvage(filter, n, true));
                }
            }
        }
    }
    type Count = (
        &'static str,
        &'static str,
        fn(usize) -> crate::game::techniques::Technique,
    );
    let counts:&[Count]=&[
        ("During your opponent's next turn, if this Pokémon is damaged by an attack (even if it is Knocked Out), put ", " damage counters on the Attacking Pokémon.",|n|Reflect(n as u16)),
        ("During your opponent's next turn, if this Pokémon is damaged by an attack (even if this Pokémon is Knocked Out), put ", " damage counters on the Attacking Pokémon.",|n|Reflect(n as u16)),
        ("Search your deck for up to "," Basic Energy cards, reveal them, and put them into your hand. Then, shuffle your deck.",|n|Fetch(Trainer::EnergySearch,n)),
        ("Your opponent reveals their hand. Put up to "," Basic Pokémon you find there onto your opponent's Bench.",Bait),
        ("查看对手的手牌，选择其中最多","张【基础】宝可梦，放于对手的备战区。",Bait),
        ("Search your deck for up to "," Energy cards, reveal them, and put them into your hand. Then, shuffle your deck.",|n|Fetch(Trainer::FindEnergy,n)),
        ("Put up to "," Basic Energy cards from your discard pile into your hand.",|n|Salvage(Trainer::EnergySearch,n,true)),
        ("将对手牌库上方","张卡牌放于弃牌区。",|n|Mill(false,n)),
        ("Discard the top "," cards of your opponent's deck.",|n|Mill(false,n)),
        ("将自己牌库上方","张卡牌放于弃牌区。",|n|Mill(true,n)),
        ("Discard the top "," cards of your deck.",|n|Mill(true,n)),
        ("选择这只宝可梦身上附着的","个能量，放回手牌。", Return),
        ("Put "," Energy attached to this Pokémon into your hand.",Return),
        ("选择对手战斗宝可梦身上附着的","个能量，放于弃牌区。",DrainEnergy),
        ("Discard "," Energy from your opponent's Active Pokémon.",DrainEnergy),
        ("选择自己牌库中最多","张宝可梦，在给对手看过之后，加入手牌。并重洗牌库。",|n|Fetch(Trainer::PokeBall,n)),
        ("Search your deck for up to "," Pokémon, reveal them, and put them into your hand. Then, shuffle your deck.",|n|Fetch(Trainer::PokeBall,n)),
        ("选择自己牌库中最多","张基本能量，以任意方式附着于自己的宝可梦身上。并重洗牌库。",Charge),
        ("Search your deck for up to "," Basic Energy cards and attach them to your Pokémon in any way you like. Then, shuffle your deck.",Charge),
        ("选择自己弃牌区中最多","张宝可梦，在给对手看过之后，加入手牌。",|n|Salvage(Trainer::PokeBall,n,true)),
        ("选择自己弃牌区中最多","张物品，在给对手看过之后，加入手牌。",|n|Salvage(Trainer::FindItem,n,true)),
        ("Put up to "," Pokémon from your discard pile into your hand.",|n|Salvage(Trainer::PokeBall,n,true)),
        ("Shuffle your hand into your deck. Then, draw "," cards.",ShuffleDraw),
        ("双方玩家，各从牌库上方抽取","张卡牌。",BothDraw),
        ("Each player draws "," cards.",BothDraw),
        ("从牌库上方抽取卡牌，直到自己的手牌变为","张为止。",DrawTo),
        ("Draw cards until you have "," cards in your hand.",DrawTo),
        ("将","个伤害指示物，以任意方式放置于对手的宝可梦身上。",Spread),
        ("Put "," damage counters on your opponent's Pokémon in any way you like.",Spread),
        ("Flip "," coins. For each heads, discard an Energy from your opponent's Active Pokémon.",CoinEnergy),
        ("抛掷","次硬币，选择对手战斗宝可梦身上附着的与出现正面次数相同数量的能量，放于弃牌区。",CoinEnergy),
    ];
    for &(p, s, f) in counts {
        if let Some(n) = count(p, s) {
            return effect(f(n));
        }
    }
    type Damage = (
        &'static str,
        &'static str,
        fn(u16) -> crate::game::techniques::Technique,
    );
    let points:&[Damage]=&[
        ("Heal "," damage from this Pokémon. During your next turn, this Pokémon can't retreat.",RecoverAndStay),
        ("回复这只宝可梦「","」HP。在下一个自己的回合，这只宝可梦无法撤退。",RecoverAndStay),
        ("During your next turn, the Defending Pokémon takes "," more damage from attacks (after applying Weakness and Resistance).",Vulnerable),
        ("在下一个自己的回合，受到这个招式影响的宝可梦所受到的招式的伤害「+","」。",Vulnerable),
        ("回复自己所有宝可梦的HP各「","」。",HealAll),
        ("在下一个对手的回合，受到这个招式影响的宝可梦所使用招式的伤害「-","」。",Weaken),
        ("给自己所有备战宝可梦，也各造成","伤害。[备战宝可梦不计算弱点、抗性。]", FriendlySplash),
        ("给自己所有备战宝可梦也各造成","伤害。[备战宝可梦不计算弱点、抗性。]", FriendlySplash),
        ("给自己的1只备战宝可梦也造成","伤害。[备战宝可梦不计算弱点、抗性。]",FriendlyArc),
        ("回复自己1只宝可梦「","」HP。",|n|Recover(Target::One,n)),
        ("回复自己1只备战宝可梦「","」HP。",|n|Recover(Target::Bench,n)),
        ("Heal "," damage from 1 of your Pokémon.",|n|Recover(Target::One,n)),
        ("Heal "," damage from 1 of your Benched Pokémon.",|n|Recover(Target::Bench,n)),
        ("将自己所有宝可梦的HP，各回复「","」。",HealAll),
        ("Heal "," damage from each of your Pokémon.",HealAll),
        ("令这只宝可梦陷入【睡眠】状态。回复这只宝可梦「","」HP。",Rest),
        ("This Pokémon is now Asleep. Heal "," damage from it.",Rest),
        ("回复这只宝可梦「","」HP，并恢复其所有特殊状态。",Cure),
        ("在下一个对手的回合，受到这个招式影响的宝可梦所使用的招式的伤害「-","」。",Weaken),
        ("During your opponent's next turn, attacks used by the Defending Pokémon do "," less damage (before applying Weakness and Resistance).", Weaken),
        ("给自己所有的备战宝可梦，也各造成","伤害。[备战宝可梦不计算弱点、抗性。]", FriendlySplash),
        ("This attack also does "," damage to each of your Benched Pokémon. (Don't apply Weakness and Resistance for Benched Pokémon.)",FriendlySplash),
        ("This attack also does "," damage to 1 of your Benched Pokémon. (Don't apply Weakness and Resistance for Benched Pokémon.)",FriendlyArc),
        ("给自己的1只备战宝可梦，也造成","伤害。[备战宝可梦不计算弱点、抗性。]",FriendlyArc),
    ];
    for &(p, s, f) in points {
        if let Some(n) = num(p, s) {
            return effect(f(n));
        }
    }
    if let Some(n) = count(
        "在下一个对手的回合，当这只宝可梦受到招式的伤害时，将",
        "个伤害指示物放置于使用了招式的宝可梦身上。",
    ) {
        return effect(Reflect(n as u16));
    }
    if damage.is_empty() {
        if let Some(n)=num("选择对手的1只备战宝可梦，将其与战斗宝可梦互换。然后，给新出场的宝可梦造成","伤害。")
            .or_else(||num("Switch in 1 of your opponent's Benched Pokémon to the Active Spot. This attack does "," damage to the new Active Pokémon.")){return effect(Pull(n))}
        if let Some(n)=num("This attack does "," damage to 1 of your opponent's Benched Pokémon. (Don't apply Weakness and Resistance for Benched Pokémon.)")
            .or_else(||num("给对手的1只备战宝可梦，造成","伤害。[备战宝可梦不计算弱点、抗性。]")){return Some(Effect::Arc(n))}
        if let Some(n)=num("This attack does "," damage to each of your opponent's Benched Pokémon. (Don't apply Weakness and Resistance for Benched Pokémon.)"){return Some(Effect::Splash(n))}
    }
    if let Some(n) = num(
        "给对手的1只备战宝可梦也造成",
        "伤害。[备战宝可梦不计算弱点、抗性。]",
    ) {
        return Some(Effect::Arc(n));
    }
    None
}

/// Each row pins a reviewed operation to one complete printed attack, including
/// its cost, damage, name and rules text. Neither an ID nor a translated name
/// alone may enable a rule on a different printing.
pub(super) fn registered(attack: &serde_json::Value) -> Option<Effect> {
    use crate::game::techniques::{commands::Command, Technique};
    use std::{collections::HashMap, sync::OnceLock};
    static TABLE: OnceLock<HashMap<u64, Command>> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let mut rules = HashMap::new();
        for line in include_str!("../data/effects/techniques.jsonl").lines() {
            let (_, _, _, key, command): (String, usize, String, String, Command) =
                serde_json::from_str(line).unwrap_or_else(|e| panic!("{line}: {e}"));
            let key = u64::from_str_radix(&key, 16).expect("attack signature");
            assert!(
                rules.insert(key, command).is_none(),
                "duplicate attack {key}"
            );
        }
        rules
    });
    let hash = serde_json::to_vec(attack)
        .ok()?
        .into_iter()
        .fold(0xcbf29ce484222325u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
        });
    Some(Effect::Process(Technique::Execute(*table.get(&hash)?)))
}
