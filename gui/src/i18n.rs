//! The card database and the network protocol have their own stable language.
//! Translate UI labels and the controller's action grammar at presentation time,
//! so changing languages also updates the replay without mutating any frames.
mod en;
use std::cell::Cell;
thread_local! {static EN:Cell<bool>= const {Cell::new(false)};}
pub fn set(english: bool) {
    EN.set(english);
}
pub fn english() -> bool {
    EN.get()
}
pub fn tr(text: &str) -> &str {
    if english() { en::lookup(text) } else { text }
}

pub fn event(text: &str) -> String {
    if !english() || text.is_ascii() {
        return text.to_owned();
    }
    let direct = en::lookup(text);
    if direct != text {
        return direct.into();
    }
    text.split(" · ")
        .map(|s| {
            s.trim()
                .split(" → ")
                .map(segment)
                .collect::<Vec<_>>()
                .join(" → ")
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

fn segment(s: &str) -> String {
    let s = s.trim();
    let direct = en::lookup(s);
    if direct != s {
        return direct.into();
    }
    if let Some(results) = s.strip_prefix("抛币 ") {
        return format!("Flips {}", results.replace('正', "H").replace('反', "T"));
    }
    for (prefix, suffix, en) in [
        ("第 ", " 回合", "Turn "),
        ("第 ", " 张奖赏卡", "Prize "),
        ("第 ", " 次重抽前的手牌", "Hand before mulligan "),
        ("第 ", " 张", "Card "),
        ("手牌第 ", " 张", "Hand slot "),
        ("额外抽 ", " 张", "Draw extra · "),
        ("回收 ", " 张", "Recover "),
        ("将手牌补至 ", " 张", "Draw up to "),
        ("附着 ", " 张", "Attach "),
        ("选择 ", " 张", "Choose "),
        (
            "套牌需要 60 张卡，当前有 ",
            " 张",
            "Deck size · 60 required, current ",
        ),
        ("套牌不符合当前赛制（", "）", "Not legal in this format · "),
        ("「", "」同名卡最多 4 张", "Limit of 4 copies · "),
    ] {
        if let Some(n) = s.strip_prefix(prefix).and_then(|t| t.strip_suffix(suffix)) {
            return format!("{en}{n}");
        }
    }
    if let Some((who, rest)) = s.split_once("领取 ") {
        return format!(
            "{} took {} Prize(s)",
            en::lookup(who),
            rest.trim_end_matches(" 张奖赏")
        );
    }
    if let Some((name, count)) = s
        .strip_prefix("当前环境限用「")
        .and_then(|s| s.split_once("」"))
    {
        return format!("Limit · {} × {name}", count.trim().trim_end_matches(" 张"));
    }
    if let Some(side) = s.strip_suffix(" AI 超时") {
        return format!("{side} AI timeout");
    }
    let mut out = s.to_owned();
    // Match instruction prefixes, never replace bare words inside card names.
    for (key, en) in [
        ("领取奖赏 ", "Take Prize "),
        ("查看对方奖赏 ", "Inspect opponent’s Prize "),
        ("交换奖赏 ", "Swap Prize "),
        ("移动对方第 ", "Move opposing Energy #"),
        ("弃置对方 ", "Discard opponent’s "),
        ("弃置 ", "Discard "),
        ("使用 ", "Play "),
        ("选择 ", "Choose "),
        ("附着 ", "Attach "),
        ("装备 ", "Equip "),
        ("招式 ", "Attack "),
        ("能量 ", "Energy "),
        ("道具 ", "Tool "),
        ("位置 ", "Slot "),
        ("选项 ", "Option "),
        ("支付方案 ", "Payment "),
        ("来源 ", "Source "),
        ("无法加载 ", "Unable to load "),
        ("跳过自定义套牌 ", "Skipped deck "),
        ("先结算", "Resolve first · "),
        ("无法开启联机端口：", "Unable to listen · "),
    ] {
        if let Some(rest) = s.strip_prefix(key) {
            out = format!("{en}{rest}");
            break;
        }
    }
    for (key, en) in [
        ("对方战斗位", "Opposing Active"),
        ("对方备战 ", "Opposing Bench "),
        ("战斗位 ", "Active "),
        ("备战 ", "Bench "),
        (" 移动 ", " · Move "),
        (" 个指示物", " counters"),
        (" 的 ", " · "),
        (" 张能量", ""),
        (" 借用 ", " · Borrow "),
        (" 目标 ", " · Target "),
        (" 索引 ", " · Index "),
        (" 数量 ", " · Count "),
        ("、", ", "),
        (" · 道具 ", " · Tool "),
    ] {
        if out.contains(key) {
            out = out.replace(key, en);
        }
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn switching_translates_history_but_keeps_printed_names() {
        set(true);
        assert_eq!(
            event("第 4 回合 · 我方 · 附着 基本火能量 → 战斗位 火伊布ex · 抛币 正反"),
            "Turn 4 · You · Attach 基本火能量 → Active 火伊布ex · Flips HT"
        );
        assert_eq!(event("01  ·  手牌"), "01 · Hand");
        assert_eq!(event("领取奖赏 2 · 背面"), "Take Prize 2 · Face down");
        assert_eq!(tr("CN 标准"), "CN Standard");
        set(false);
        assert_eq!(event("选择先攻"), "选择先攻");
    }
}
