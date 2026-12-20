//! A single-step local controller. The player sees only their own table, while
//! the model inspector follows the acting policy without changing its inputs.
pub mod routes;

use super::{cues, Cue};
use crate::{
    cards::{Kind, Trainer},
    game::{
        arena::Decision,
        borrow,
        equipment::Event,
        items::{program::Stage, Item, Selection},
        CheckEffect, Observation, Pending, Phase,
    },
    links::Link as L,
    mechanics::Power,
    policy::{Policy, Watchdog},
    Action, Catalog, Deck, Game,
};
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use serde_json::{json, Value};

pub struct Battle<'a> {
    game: Game<'a>,
    catalog: &'a Catalog,
    policies: [Option<Policy>; 2],
    masters: [Option<std::sync::Arc<crate::neural::Master>>; 2],
    computers: [Option<super::computer::Search>; 2],
    rng: ChaCha8Rng,
    watchdog: Watchdog,
    log: Vec<String>,
    // Captured only for local spectators opting in to switching seats.
    seat_logs: Option<[Vec<String>; 2]>,
}

pub struct BattleSnapshot<'a> {
    game: Game<'a>,
    rng: ChaCha8Rng,
    computers: [Option<super::computer::Search>; 2],
    log: Vec<String>,
    seat_logs: Option<[Vec<String>; 2]>,
}

impl<'a> Battle<'a> {
    pub fn snapshot(&self) -> BattleSnapshot<'a> {
        BattleSnapshot {
            game: self.game.clone(),
            rng: self.rng.clone(),
            computers: self
                .computers
                .each_ref()
                .map(|opt| opt.as_ref().map(super::computer::Search::snapshot)),
            log: self.log.clone(),
            seat_logs: self.seat_logs.clone(),
        }
    }

    pub fn restore(&mut self, snap: BattleSnapshot<'a>) {
        self.game = snap.game;
        self.rng = snap.rng;
        self.computers = snap.computers;
        self.watchdog = Watchdog::new(self.catalog);
        self.log = snap.log;
        self.seat_logs = snap.seat_logs;
    }

    pub fn cheat_hand(&self, seat: usize) -> Option<&[usize]> {
        self.game.debug_hand(seat)
    }

    pub fn cheat_prizes(&self, seat: usize) -> Option<&[usize]> {
        self.game.debug_prizes(seat)
    }

    pub fn cheat_deck_top(&self, seat: usize, count: usize) -> Option<Vec<usize>> {
        self.game.debug_deck_top(seat, count)
    }

    pub fn cheat_draw(&mut self, seat: usize, count: usize) -> Result<usize, String> {
        let actual = self.game.debug_draw(seat, count)?;
        self.log
            .push(format!("第 {} 回合 · [调试] 0{} 摸 {actual} 张牌", self.game.turn(), seat + 1));
        Ok(actual)
    }

    pub fn cheat_heal(&mut self, seat: usize) -> Result<usize, String> {
        let healed = self.game.debug_heal_all(seat)?;
        self.log.push(format!(
            "第 {} 回合 · [调试] 0{} 全场满血 ({healed} 只)",
            self.game.turn(),
            seat + 1
        ));
        Ok(healed)
    }

    pub fn cheat_force_win(&mut self, winner: usize) -> Result<(), String> {
        self.game.debug_force_win(winner)?;
        self.log.push(format!(
            "第 {} 回合 · [调试] 直接判定 0{} 获胜",
            self.game.turn(),
            winner + 1
        ));
        Ok(())
    }

    /// Attach an audited, region-bound search model without changing human seats.
    pub fn with_search(
        mut self,
        seat: usize,
        model: std::sync::Arc<crate::neural::Master>,
    ) -> Result<Self, String> {
        if self.policies.get(seat).is_none_or(Option::is_none) {
            return Err("Expected a computer seat".into());
        }
        self.computers[seat] = None;
        self.masters[seat] = Some(model);
        Ok(self)
    }

    pub fn new(
        catalog: &'a Catalog,
        decks: [&Deck; 2],
        policies: [Option<Policy>; 2],
        seed: u64,
    ) -> Result<Self, String> {
        if policies[1].is_none() {
            return Err("对手必须使用本地策略".into());
        }
        let mut game = Game::new(catalog, decks, seed, 1024)?;
        // Match Arena::player and policy::play so the same seed and actions
        // produce the same result with or without a desktop client.
        let salt = if policies[0].is_none() {
            game.enable_player(0, None)?;
            0xa21e_17bb_8def_f738
        } else {
            0xda92_efc6_733e_435b
        };
        Ok(Self {
            game,
            catalog,
            policies,
            masters: [None, None],
            computers: [None, None],
            rng: ChaCha8Rng::seed_from_u64(seed ^ salt),
            watchdog: Watchdog::new(catalog),
            log: vec![],
            seat_logs: None,
        })
    }

    pub fn with_computer(
        mut self,
        seat: usize,
        model: std::sync::Arc<super::Computer>,
    ) -> Result<Self, String> {
        if self.policies.get(seat).is_none_or(Option::is_none)
            || self.game.steps() != 0
            || self.catalog.standard_region() != Some("zh-CN")
        {
            return Err("Expected a CN computer seat at setup".into());
        }
        self.masters[seat] = None;
        let mut stream = self.rng.clone();
        stream.set_stream(seat as u64 + 1);
        self.computers[seat] = Some(super::computer::Search::new(
            model,
            rand::Rng::gen(&mut stream),
        ));
        Ok(self)
    }

    pub fn search_task(&self) -> Option<Box<dyn FnOnce() + Send + 'a>> {
        if self.ended() {
            return None;
        }
        self.computers[self.actor()]
            .as_ref()
            .map(|s| s.task(&self.game))
    }

    pub fn with_opening_call(mut self, heads: bool) -> Result<Self, String> {
        if self.game.steps() != 0 {
            return Err("The opening toss is already over".into());
        }
        if !heads {
            self.game.call_tails();
        }
        Ok(self)
    }

    pub(super) fn enable_spectator(&mut self) {
        if self.policies.iter().all(Option::is_some) {
            self.seat_logs = Some(Default::default());
        }
    }

    pub(super) fn other_view(&self) -> Option<Value> {
        self.seat_logs.as_ref()?;
        let other = 1 - self.actor();
        let mut view = self.game.seat_view(other);
        view["viewer"] = json!(other);
        Some(view)
    }

    pub fn seat_log(&self, seat: usize) -> &[String] {
        self.seat_logs
            .as_ref()
            .and_then(|logs| logs.get(seat))
            .map_or(&self.log, Vec::as_slice)
    }

    pub fn actor(&self) -> usize {
        self.game.actor()
    }

    pub fn ended(&self) -> bool {
        self.game.outcome().is_some()
    }

    pub fn human_turn(&self) -> bool {
        !self.ended() && self.policies[self.actor()].is_none()
    }

    pub fn view(&self) -> Value {
        let mut view = if self.policies[0].is_none() {
            self.game.player_view().expect("player enabled on startup")
        } else {
            json!(self.game.observe())
        };
        view["viewer"] = json!(if self.policies[0].is_none() {
            0
        } else {
            self.actor()
        });
        if self.game.ai_timeouts() != [0, 0] {
            view["ai_timeouts"] = json!(self.game.ai_timeouts());
        }
        view
    }

    #[cfg(test)]
    fn labels(&self) -> Vec<String> {
        self.decisions().0
    }

    // Keep the labels and drop destinations indexed by the same observation.
    pub fn decisions(&self) -> (Vec<String>, Vec<routes::Route>) {
        if self.ended() || (self.policies[0].is_none() && self.actor() == 1) {
            return Default::default();
        }
        let view = self.game.observe();
        let labels = Display(self.catalog, &view).labels();
        let routes = if self.human_turn() {
            routes::routes(self.catalog, &view)
        } else {
            vec![]
        };
        (labels, routes)
    }

    pub fn log(&self) -> &[String] {
        &self.log
    }

    pub fn concede(&mut self) -> Result<(), String> {
        self.game.concede()?;
        self.log
            .push(format!("第 {} 回合 · 我方认输", self.game.turn()));
        Ok(())
    }

    /// The submitted index is available only to the observer of this decision.
    pub fn step(&mut self, choice: Option<usize>) -> Result<Option<usize>, String> {
        self.step_traced(choice, None)
    }

    pub(super) fn step_traced(
        &mut self,
        choice: Option<usize>,
        mut out: Option<&mut Vec<Cue>>,
    ) -> Result<Option<usize>, String> {
        if self.ended() {
            return Err("对局已经结束".into());
        }
        let before = self.game.observe();
        let phase = before.phase;
        let seat = before.actor;
        let index = match (self.policies[seat], choice) {
            (None, Some(i)) => i,
            (Some(policy), None) => {
                let choice = if let Some(search) = self.computers[seat].as_mut() {
                    Some(search.choose(&self.game))
                } else if let Some(master) = self.masters[seat].as_ref() {
                    Some(self.game.search_choice(master, &before, &mut self.rng))
                } else {
                    self.game
                        .bot_choice(&mut self.watchdog, policy, &before, &mut self.rng)
                };
                let Some(index) = choice else {
                    let turn = before.turn;
                    cues::apply(&mut self.game, None, phase, out)?;
                    let stage = if turn == 0 {
                        "开局准备".into()
                    } else {
                        format!("第 {turn} 回合")
                    };
                    let outcome = if self.game.turn() != turn || self.ended() {
                        "结束回合"
                    } else {
                        "已处理必要选择"
                    };
                    let line = format!("{stage} · 0{} AI 超时 · {outcome}", seat + 1);
                    if let Some(logs) = &mut self.seat_logs {
                        for log in logs {
                            log.push(line.clone());
                        }
                    }
                    self.log.push(line);
                    return Ok(None);
                };
                index
            }
            (None, None) => return Err("请选择一个合法动作".into()),
            (Some(_), Some(_)) => return Err("不能替模型执行动作".into()),
        };
        let action = before.actions.get(index).ok_or("这个动作已不可用")?;
        let display = Display(self.catalog, &before);
        let player = self.policies[0].is_none();
        let text = if player && seat != 0 {
            display.opponent_action(action)
        } else {
            display.describe(action)
        };
        let public = self
            .seat_logs
            .as_ref()
            .map(|_| display.opponent_action(action));
        let turn = before.turn;
        let prizes = before.boards.each_ref().map(|board| board.prize_count);
        if let Some(ref mut out) = out {
            cues::declare(out, self.catalog, &before, action, player && seat != 0);
        }
        cues::apply(&mut self.game, Some(index), phase, out)?;
        let after = self.game.observe();
        let names = if player {
            ["我方", "对手"]
        } else {
            ["01", "02"]
        };
        let line = action_line(&after, turn, prizes, names, seat, &text);
        if let (Some(logs), Some(public)) = (&mut self.seat_logs, public) {
            logs[seat].push(line.clone());
            logs[1 - seat].push(action_line(&after, turn, prizes, names, seat, &public));
        }
        self.log.push(line);
        Ok((!player || seat == 0).then_some(index))
    }
}

pub(super) fn action_line(
    after: &Observation<'_>,
    turn: u32,
    prizes: [usize; 2],
    names: [&str; 2],
    seat: usize,
    text: &str,
) -> String {
    let when = if turn == 0 {
        "准备".into()
    } else {
        format!("第 {turn} 回合")
    };
    let mut line = format!("{when} · {} · {text}", names[seat]);
    if !after.coins.is_empty() {
        let results: String = after
            .coins
            .iter()
            .map(|head| if *head { '正' } else { '反' })
            .collect();
        line.push_str(&format!(" · 抛币 {results}"));
    }
    for i in 0..2 {
        if turn > 0 && after.boards[i].prize_count < prizes[i] {
            line.push_str(&format!(
                " · {}领取 {} 张奖赏",
                names[i],
                prizes[i] - after.boards[i].prize_count
            ));
        }
    }
    line
}

pub(super) struct Display<'a>(pub(super) &'a Catalog, pub(super) &'a Observation<'a>);

impl Display<'_> {
    pub(super) fn labels(&self) -> Vec<String> {
        self.1
            .actions
            .iter()
            .map(|action| self.describe(action))
            .collect()
    }

    fn name(&self, id: usize) -> &str {
        self.0
            .cards
            .get(id)
            .map(|c| c.name.as_str())
            .unwrap_or("卡牌")
    }

    // Same-name cards can have different text. Only compare cards from
    // a zone the viewer can inspect, never the opponent's private hand.
    fn version<'i>(&self, id: usize, ids: impl IntoIterator<Item = &'i usize>) -> String {
        let name = self.name(id);
        if let Some(card) = self
            .0
            .cards
            .get(id)
            .filter(|_| ids.into_iter().any(|&i| i != id && self.name(i) == name))
        {
            let print = self
                .0
                .printing(id)
                .map(|p| p.official_id.as_str())
                .or_else(|| {
                    self.0
                        .source(&card.id)
                        .and_then(|raw| raw["printings"][0].as_str())
                })
                .unwrap_or(&card.id);
            format!("{name} [{print}]")
        } else {
            name.to_owned()
        }
    }

    fn at(&self, ids: &[usize], i: usize) -> String {
        ids.get(i)
            .map(|&id| self.version(id, ids))
            .unwrap_or_else(|| format!("第 {} 张", i + 1))
    }

    fn field(&self, seat: usize, slot: usize) -> String {
        let board = &self.1.boards[seat];
        let side = if seat == self.1.actor { "" } else { "对方" };
        let zone = if slot == 0 && !board.needs_promotion {
            "战斗位".to_string()
        } else {
            format!("备战 {}", slot + usize::from(board.needs_promotion))
        };
        let name = board
            .field
            .get(slot)
            .map(|u| self.name(u.top()))
            .unwrap_or("");
        format!("{side}{zone} {name}").trim_end().to_owned()
    }

    fn attack(&self, card: usize, i: usize) -> String {
        self.0
            .cards
            .get(card)
            .and_then(|c| self.0.source(&c.id))
            .and_then(|v| v["attacks"][i]["name"].as_str())
            .map(str::to_owned)
            .unwrap_or_else(|| format!("招式 {}", i + 1))
    }

    fn energy(&self, seat: usize, slot: usize, index: usize) -> String {
        self.1.boards[seat]
            .field
            .get(slot)
            .map(|u| {
                let name = self.at(&u.energy, index);
                if u.energy.len() > 1 {
                    format!("{name} #{}", index + 1)
                } else {
                    name
                }
            })
            .unwrap_or_else(|| format!("能量 {}", index + 1))
    }

    fn payment(&self, slot: usize, indices: &[usize]) -> String {
        if indices.is_empty() {
            return String::new();
        }
        let cost: Vec<_> = indices
            .iter()
            .map(|&i| self.energy(self.1.actor, slot, i))
            .collect();
        format!(" · 弃置 {}", cost.join("、"))
    }

    // Log only public declarations during the opponent's decisions. A model's
    // search and effect actions can contain private card indices, even on Skip.
    pub(super) fn opponent_action(&self, action: &Action) -> String {
        use Action::*;
        if self.1.turn == 0 && !matches!(action, First { .. }) {
            return "进行开局准备".into();
        }
        let shown = |i: usize| self.name(self.1.hand[i]);
        let field = |slot| self.field(self.1.actor, slot);
        match *action {
            Pick { .. } | StopSearch => "检索牌库".into(),
            Resolve { .. } | Skip => "处理效果".into(),
            Power { slot, .. } => format!("发动特性 · {}", self.field(self.1.actor, slot)),
            Play { hand, .. } | Ultra { hand, .. } => format!("使用 {}", shown(hand)),
            Stadium { hand } => format!("放置竞技场 · {}", shown(hand)),
            PairStadium { left, right } => {
                format!("组合竞技场 · {} + {}", shown(left), shown(right))
            }
            Place { hand } => format!("{} → 备战区", shown(hand)),
            Evolve { hand, slot } => format!("进化 · {} → {}", field(slot), shown(hand)),
            Attach { hand, slot } => format!("附着 {} → {}", shown(hand), field(slot)),
            Equip { hand, slot } => format!("装备 {} → {}", shown(hand), field(slot)),
            _ => self.describe(action),
        }
    }

    pub(super) fn describe(&self, action: &Action) -> String {
        use Action::*;
        let v = self.1;
        let a = v.actor;
        let hand = |i| self.at(v.hand, i);
        let own = |slot| self.field(a, slot);
        let attack = |seat: usize, i: usize| {
            v.boards[seat]
                .field
                .first()
                .map(|u| self.attack(u.top(), i))
                .unwrap_or_else(|| format!("招式 {}", i + 1))
        };
        match *action {
            First { go_first } => if go_first {
                "选择先攻"
            } else {
                "选择后攻"
            }
            .into(),
            Ready => "完成准备".into(),
            Place { hand: i } => {
                let dest = if v.boards[a].field.is_empty() {
                    "战斗位"
                } else {
                    "备战区"
                };
                format!("{} → {dest}", hand(i))
            }
            Bonus { draw: 0 } => "不额外抽牌".into(),
            Bonus { draw } => format!("额外抽 {draw} 张"),
            End => "结束回合".into(),
            Evolve { hand: i, slot } => format!("进化 · {} → {}", own(slot), hand(i)),
            Attach { hand: i, slot } => format!("附着 {} → {}", hand(i), own(slot)),
            Equip { hand: i, slot } => format!("装备 {} → {}", hand(i), own(slot)),
            Dismiss { slot } => format!("弃置 {}", own(slot)),
            Promote { slot } => format!("上场 · {}", own(slot)),
            Retreat { slot, ref pay } => format!("撤退 → {}{}", own(slot), self.payment(0, pay)),
            Attack {
                attack: i,
                ref discard,
            } => format!("攻击 · {}{}", attack(a, i), self.payment(0, discard)),
            Copy {
                attack: i,
                ref discard,
            } => format!("复制 · {}{}", attack(1 - a, i), self.payment(0, discard)),
            Borrow {
                slot,
                source,
                attack,
                ref discard,
            } => format!(
                "{} 借用 {} · {}{}",
                own(slot),
                self.name(source),
                self.attack(source, attack),
                self.payment(slot, discard)
            ),
            Machine => "使用招式学习器".into(),
            Stadium { hand: i } => format!("放置竞技场 · {}", hand(i)),
            PairStadium { left, right } => format!("组合竞技场 · {} + {}", hand(left), hand(right)),
            UseStadium => format!(
                "使用竞技场 · {}",
                v.stadium.map(|(_, i)| self.name(i)).unwrap_or("")
            ),
            Ultra {
                hand: i,
                discard: [x, y],
            } => format!("{} · 弃置 {}、{}", hand(i), hand(x), hand(y)),
            Play {
                hand,
                target,
                source,
                energy,
            } => self.trainer(hand, target, source, energy),
            Power {
                slot,
                source,
                target,
                index,
                count,
            } => self.power(slot, source, target, index, count),
            Pick { card } => format!("选择 {}", self.version(card, &v.searchable)),
            StopSearch => "结束检索".into(),
            Skip if v.phase == Phase::Setup => "没有基础宝可梦，重抽".into(),
            Skip if matches!(
                v.pending,
                Some(Pending::Item(Selection::Program(
                    Stage::AcknowledgePrizes | Stage::RevealGuess { .. }
                )))
            ) =>
            {
                "确认已查看".into()
            }
            Skip if v.actions.len() == 1 => "继续结算".into(),
            Skip => "跳过".into(),
            Resolve { slot, index } => self.resolve(slot, index),
        }
    }

    fn trainer(&self, hand: usize, target: usize, source: usize, energy: usize) -> String {
        use Trainer::*;
        let v = self.1;
        let a = v.actor;
        let card = &self.0.cards[v.hand[hand]];
        let mut s = format!("使用 {}", self.at(v.hand, hand));
        // These costs refer to the hand after the trainer leaves it.
        let remaining = |i: usize| self.at(v.hand, i + usize::from(i >= hand));
        let own = |i| self.field(a, i);
        let other = |i| self.field(1 - a, i);
        if let Kind::Trainer(t) = card.kind {
            let detail = match t {
                Boss | Catcher | CounterCatcher => other(target),
                Switch | Potion | Nurse | Turo => own(target),
                Prime if source != 0 => format!("{} ↔ {}", other(target), own(source)),
                Prime => other(target),
                Stretcher => self.at(v.boards[a].discard, target),
                Candy => format!("{} → {}", own(target), remaining(source)),
                Vessel => format!("弃置 {}", remaining(target)),
                BoxSearch => format!(
                    "弃置 {}、{}、{}",
                    remaining(target),
                    remaining(source),
                    remaining(energy)
                ),
                Extra(Item::Retrieval) => {
                    format!("弃置 {}、{}", remaining(target), remaining(source))
                }
                Hammer => format!("{} · {}", other(target), self.energy(1 - a, target, energy)),
                EnergySwitch => format!(
                    "{} 的 {} → {}",
                    own(source),
                    self.energy(a, source, energy),
                    own(target)
                ),
                _ => return s,
            };
            s.push_str(&format!(" · {detail}"));
        }
        s
    }

    fn power(
        &self,
        slot: usize,
        source: usize,
        target: usize,
        index: usize,
        count: usize,
    ) -> String {
        let v = self.1;
        let a = v.actor;
        let b = &v.boards[a];
        let owner = b.field.get(slot).map(|u| u.top());
        let name = owner
            .and_then(|id| self.0.source(&self.0.cards[id].id))
            .and_then(|raw| raw["abilities"][0]["name"].as_str())
            .unwrap_or("发动特性");
        let unit = self.field(a, slot);
        let own = |i| self.field(a, i);
        let detail = match b.active_powers.get(slot).copied().flatten() {
            Some(Power::Transfer | Power::Link(L::SolarTransfer)) => format!(
                "{} 的 {} → {}",
                own(source),
                self.energy(a, source, index),
                own(target)
            ),
            Some(Power::MoveDamage) => format!(
                "{} 移动 {count} 个指示物 → {}",
                own(source),
                self.field(1 - a, target)
            ),
            Some(
                Power::FirstAid(_)
                | Power::Link(
                    L::GrassHeal
                    | L::NightGate
                    | L::Torrent
                    | L::Freedom
                    | L::Chains
                    | L::Showtime
                    | L::SoothingFlower
                    | L::ExcitedHeal,
                ),
            ) => own(target),
            Some(
                Power::Bomb
                | Power::Link(
                    L::MysteriousComet | L::Bouquet | L::Teaser | L::PrimalWing | L::MortalShuriken,
                ),
            ) => self.field(1 - a, target),
            Some(
                Power::Embrace
                | Power::Link(
                    L::Dynamo
                    | L::Generator
                    | L::RockHeal
                    | L::Charge
                    | L::SeethingSpirit
                    | L::MagneticAbsorption,
                ),
            ) => {
                format!("{} → {}", self.at(b.discard, index), own(target))
            }
            Some(
                Power::Teal
                | Power::Link(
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
            ) => format!("{} → {}", self.at(v.hand, index), own(target)),
            // Motor offers a separate action for each physical energy, even
            // when two copies share a printing. Use the same order as the hand.
            Some(Power::Motor)
                if v.hand
                    .iter()
                    .filter(|&&id| id == v.hand[index])
                    .nth(1)
                    .is_some() =>
            {
                format!("弃置 {} · 手牌第 {} 张", self.at(v.hand, index), index + 1)
            }
            Some(
                Power::Motor
                | Power::Link(L::Cycle | L::BurnCost | L::Materials | L::Trade | L::FlaringMagic),
            ) => format!("弃置 {}", self.at(v.hand, index)),
            Some(Power::Link(L::DrawToFive | L::SwapTop)) => self.at(v.hand, index),
            Some(Power::Link(L::Reconstruction)) => format!(
                "弃置 {}、{}",
                self.at(v.hand, target),
                self.at(v.hand, index)
            ),
            Some(Power::Link(L::RecoverSmall)) => self.at(b.discard, index),
            Some(Power::Link(L::StrangeBehavior | L::RocketBrain)) => {
                format!("{} 移动 1 个指示物 → {}", own(index), own(target))
            }
            Some(Power::Link(L::GoldenFlame)) => format!("附着 {index} 张 → {}", own(target)),
            Some(Power::Link(L::LeftoverHunt)) => format!("回收 {index} 张"),
            Some(Power::Link(link @ (L::FireOff | L::BubbleGathering | L::WashOut))) => {
                let recipient = if link == L::BubbleGathering { slot } else { 0 };
                format!(
                    "{} 的 {} → {}",
                    own(target),
                    self.energy(a, target, index),
                    own(recipient)
                )
            }
            _ => {
                return self.distinct(
                    format!("{unit} · {name}"),
                    slot,
                    [source, target, index, count],
                );
            }
        };
        format!("{unit} · {name} → {detail}")
    }

    fn distinct(&self, label: String, slot: usize, numbers: [usize; 4]) -> String {
        let mut choices = self
            .1
            .actions
            .iter()
            .filter(|a| matches!(a,Action::Power{slot:s,..} if *s==slot));
        if choices.nth(1).is_none() {
            return label;
        }
        let [src, dst, i, n] = numbers;
        format!("{label} · 来源 {src} 目标 {dst} 索引 {i} 数量 {n}")
    }

    // Resolve is deliberately contextual. Its index can be a canonical card ID,
    // a position in a visible zone, or a branch in an effect.
    fn resolve(&self, slot: usize, index: usize) -> String {
        use crate::game::{
            extra::Follow as F,
            items::program::Instruction,
            techniques::{
                commands::{Command, Destination as D, Source},
                Technique as T,
            },
        };
        use Pending::*;
        let v = self.1;
        let a = v.actor;
        let b = &v.boards[a];
        let friendly = || self.field(a, slot);
        let enemy = || self.field(1 - a, slot);
        let card = || {
            self.version(
                index,
                v.actions.iter().filter_map(|action| match action {
                    Action::Resolve { index, .. } => Some(index),
                    _ => None,
                }),
            )
        };
        let discard = || self.at(b.discard, index);
        let top = || format!("{} · 第 {} 张", self.at(&v.visible_top, index), index + 1);
        let hand = || self.at(v.hand, index);
        let target = |name: String| format!("{name} → {}", friendly());
        let fallback = || {
            if let Some(indices) = v.energy_choices.get(index) {
                let picks = indices
                    .iter()
                    .map(|i| (i + 1).to_string())
                    .collect::<Vec<_>>();
                return format!("选择能量 · {}", picks.join("、"));
            }
            if v.searchable.contains(&index) || v.inspected_hand.contains(&index) {
                return card();
            }
            if slot == 0
                && index == 0
                && !v
                    .actions
                    .iter()
                    .any(|act| matches!(act,Action::Resolve{slot,index} if *index!=0 || *slot!=0))
            {
                return "确认效果".to_owned();
            }
            format!("处理效果 · 位置 {slot} · 选项 {}", index + 1)
        };
        match v.pending {
            Some(Claim { .. }) => {
                let name = b
                    .face_up_prizes
                    .iter()
                    .find(|(i, _)| *i == index)
                    .map(|(_, id)| self.name(*id))
                    .unwrap_or("背面");
                format!("领取奖赏 {} · {name}", index + 1)
            }
            Some(CheckOrder) => match v.check_effects.get(index) {
                Some(CheckEffect::Conditions) => "先结算特殊状态".into(),
                Some(CheckEffect::Frost { source, slot, .. }) => {
                    format!("先结算冰霜 · {}", self.field(*source, *slot))
                }
                Some(CheckEffect::SandStream { .. }) => "先结算扬沙".into(),
                Some(CheckEffect::ForestMiasma { .. }) => "先结算森林瘴气".into(),
                Some(CheckEffect::Blessing { target, slot }) => {
                    format!("先结算祝福 · {}", self.field(*target, *slot))
                }
                None => fallback(),
            },
            Some(KnockoutOrder) => v
                .knockout_effects
                .get(index)
                .map(|(seat, _, i)| format!("先结算昏厥 · {}", self.field(*seat, *i)))
                .unwrap_or_else(fallback),
            Some(AttachmentOrder { owner, .. }) => {
                let text = match index {
                    0 => "放置 2 个伤害指示物",
                    1 => "放置 8 个伤害指示物",
                    _ => "回复 90 HP",
                };
                format!("{} · 先{text}", self.field(owner, slot))
            }
            Some(Borrow(borrow::Selection::Source(_))) => {
                format!("{} · {}", self.name(slot), self.attack(slot, index))
            }
            Some(PsychicEnergy(_)) => card(),
            Some(Arena(d)) => match d {
                Decision::Retry | Decision::TargetRetry { .. } => "重新抛币".into(),
                Decision::Surf => friendly(),
                Decision::Prism(_) | Decision::Garden => format!("弃置 {}", hand()),
                Decision::Delta(_) => target(card()),
                _ => card(),
            },
            Some(Equipment(e)) => match e {
                Event::SurvivalOrder(_) => if index == 0 {
                    "先结算特性"
                } else {
                    "先结算护具"
                }
                .into(),
                Event::EndOrder(_) => if index == 0 {
                    "先结算 Amarys"
                } else {
                    "先结算力之沙漏"
                }
                .into(),
                Event::Fan(_) => format!("移动对方第 {} 张能量 → {}", index + 1, enemy()),
                Event::Baton(..) => target(self.energy(a, 0, index)),
                Event::Hope(..) => card(),
                Event::Glass(_) => discard(),
                Event::Ambush => enemy(),
            },
            Some(Follow(effect)) => match effect {
                F::HandFuel(..) => format!("弃置 {}", hand()),
                F::HandCharge => target(hand()),
                F::BoardFuel(..) | F::Gather => {
                    format!("{} 的 {}", friendly(), self.energy(a, slot, index))
                }
                F::Refill(n) => format!("将手牌补至 {n} 张"),
                F::FireRecycle(_) => target(discard()),
                F::Wave => format!("支付方案 {} → {}", index + 1, enemy()),
                F::Replace | F::Diverse(..) => card(),
                F::SwitchIn(i) => self.field(a, i),
            },
            Some(Ability(link, n)) => match link {
                L::EvolveSwitch | L::TemptingLure | L::Glitter | L::Bite | L::MaternalCall => {
                    enemy()
                }
                L::BitingSpree => format!("{}、{}", enemy(), self.field(1 - a, index)),
                L::EvolveHeal | L::Stance => friendly(),
                L::EvolveMove => format!("{} → {}", self.energy(1 - a, 0, index), enemy()),
                L::HaphazardHammer if n == 0 => "尝试发动特性".into(),
                L::DiscardSpecial
                | L::BoisterousWind
                | L::DestructiveHeadbutting
                | L::HaphazardHammer => self.energy(1 - a, 0, index),
                L::Dig
                | L::EvolveAttach
                | L::FullBloom
                | L::EnergizedSteps
                | L::Flock
                | L::CarryIn
                | L::CastOffShell
                | L::MultiplyingCocoon
                    if n == 0 =>
                {
                    "开始检索".into()
                }
                L::RulersRoar if n < 16 => "查看牌库顶".into(),
                L::MetalMaker
                | L::TopThree
                | L::TopDragon
                | L::EvolveAttach
                | L::FullBloom
                | L::EnergizedSteps
                | L::RulersRoar => target(top()),
                L::StarGazing | L::EnergizingPresent => top(),
                L::Dig
                | L::CastOffShell
                | L::MultiplyingCocoon
                | L::GatheringBlossoms
                | L::ScentCollection
                | L::NighttimeManeuvers => card(),
                L::DualEngine
                | L::ExplosiveEnergy
                | L::EmergencyEvolution
                | L::SinisterSurge
                | L::FrilledGenerator => target(card()),
                L::Electrogenesis
                | L::RisingSun
                | L::JourneyBond
                | L::RocketCall
                | L::ShiveryChill
                | L::Flock
                | L::CarryIn => format!("{} × {slot}", card()),
                L::Spiky | L::MoonLore | L::GreedyOrder => format!("选择 {index} 张"),
                L::FieryFighting | L::BuddyBoost => target(hand()),
                L::DeepSeaDraw => hand(),
                L::BugTurbo if n % 5 == 0 => self.energy(a, slot, index),
                L::BugTurbo | L::DinoCry | L::AlloyBuild => target(discard()),
                L::ReturnSupporter => self.at(v.boards[1 - a].discard, index),
                L::Messenger if slot == 1 => discard(),
                L::Messenger => "从牌库检索".into(),
                _ => fallback(),
            },
            Some(Item(s)) => match s {
                Selection::Trumpet(_) | Selection::Sada(_) => target(discard()),
                Selection::Retrieval { .. } => discard(),
                Selection::Pokegear => top(),
                Selection::Scrapper(_) => {
                    format!("{} · 道具 {}", self.field(index % 2, slot), index / 2 + 1)
                }
                Selection::CrispinAttach(_) => target(card()),
                Selection::Program(stage) => match stage {
                    Stage::GuessHp { name_key } => format!("{} · {index} HP", self.name(name_key)),
                    Stage::ChoosePrize => format!("查看对方奖赏 {}", index + 1),
                    Stage::SwapPrize { prize, shown } => {
                        format!("交换奖赏 {} · {}", prize + 1, self.name(shown))
                    }
                    Stage::Look(Instruction::Flute, ..) => {
                        self.at(&v.boards[1 - a].revealed_top, index)
                    }
                    Stage::Arrange(..) | Stage::Look(..) => top(),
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
                    ) => target(discard()),
                    Stage::Recover(..) => discard(),
                    Stage::Hand(Instruction::Ortega, _) => "抽 1 张牌".into(),
                    Stage::Hand(..) => hand(),
                    Stage::Find(
                        Instruction::Geeta
                        | Instruction::Coin
                        | Instruction::Janine
                        | Instruction::Misty
                        | Instruction::Salvatore,
                        ..,
                    ) => target(card()),
                    Stage::Find(..) | Stage::Inspect(..) | Stage::Mimic | Stage::MimicTop(_) => {
                        card()
                    }
                    _ => fallback(),
                },
                _ => card(),
            },
            Some(Process(t)) => match t {
                T::Pivot(_)
                | T::PoisonPivot
                | T::ForceSwitch
                | T::FriendlyArc(_)
                | T::Recover(..) => friendly(),
                T::Spread(_) | T::Pull(_) => enemy(),
                T::ChosenLoss => format!("弃置 {}", hand()),
                T::Salvage(..) => discard(),
                T::Grow | T::Charge(_) | T::ChargeActive(..) => target(card()),
                T::Bait(_) => card(),
                T::Disable => v.boards[1 - a]
                    .field
                    .first()
                    .map(|u| self.attack(u.top(), index))
                    .unwrap_or_else(fallback),
                T::Execute(Command::Take(src, _, to, ..)) => match to {
                    D::Hand | D::Secret | D::Deck | D::HandPivot | D::Bench | D::CallAndMove => {
                        card()
                    }
                    _ if src == Source::EnemyDiscard => format!("{} → {}", card(), enemy()),
                    _ => target(card()),
                },
                _ => fallback(),
            },
            Some(Snipe(_) | Shadow | Arc(_) | Spread(_)) => enemy(),
            Some(Hawk) => format!("{}、{}", enemy(), self.field(1 - a, index)),
            Some(Blower) => friendly(),
            Some(Trim(seat)) => format!("弃置 {}", self.field(seat, slot)),
            Some(BreakEnergy) => format!("弃置对方 {}", self.energy(1 - a, 0, index)),
            Some(Share(_)) => target(self.energy(a, 0, index)),
            Some(MachineEvo(_) | Turbo(_) | Pump(..) | FirePump(..)) => target(card()),
            Some(Ash(_) | City(_) | Rod(_) | Restore(_)) => discard(),
            Some(Charge(..) | Magnet(_)) => target(discard()),
            Some(Attract | Recon) => top(),
            Some(Generator(_)) => target(top()),
            _ => fallback(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::fixtures::fixture;
    use crate::{game::Reason, learned::PRIOR, policy::play};

    #[test]
    fn skipped_bot_turn_is_visible_to_the_local_client() {
        let (c, decks) = fixture("zh-CN");
        let mut battle = Battle::new(c, decks, [Some(Policy::Random); 2], 42).unwrap();
        battle.watchdog = Watchdog::with_budget(c, std::time::Duration::ZERO);
        for _ in 0..12 {
            let turn = battle.game.turn();
            let seat = battle.actor();
            let previous = battle.game.ai_timeouts()[seat];
            let mut events = vec![];
            assert_eq!(battle.step_traced(None, Some(&mut events)).unwrap(), None);
            assert_eq!(battle.view()["ai_timeouts"][seat], previous + 1);
            assert!(battle.log().last().unwrap().contains("AI 超时"));
            if turn > 0 && battle.game.turn() > turn {
                assert!(battle.log().last().unwrap().contains("结束回合"));
                assert!(events.contains(&Cue::Draw {
                    seat: 1 - seat,
                    count: 1
                }));
                return;
            }
        }
        panic!("bot timeout did not advance the first turn");
    }

    #[test]
    fn tracing_preserves_policy_decisions_and_reports_actual_draws_and_knockouts() {
        let mut seen = [false; 4];
        for region in ["zh-CN", "en"] {
            let (catalog, decks) = fixture(region);
            let open = || Battle::new(catalog, decks, [Some(Policy::Greedy); 2], 37).unwrap();
            let (mut plain, mut traced) = (open(), open());
            while !plain.ended() {
                let turn = traced.game.turn();
                let before = traced.game.audit_counts();
                let mut events = vec![];
                let selected = traced.step_traced(None, Some(&mut events)).unwrap();
                let mut delta = [(0, 0); 2];
                let view = plain.game.observe();
                for event in events {
                    match event {
                        Cue::Play { card, hand, .. } => {
                            assert_eq!(view.hand[hand.unwrap()], card);
                            seen[0] = true;
                        }
                        Cue::Attack { .. } => seen[1] = true,
                        Cue::Draw { seat, count } => {
                            seen[2] |= count > 1 && turn > 0;
                            delta[seat].0 += count as u32;
                        }
                        Cue::Knockout {
                            seat,
                            slot,
                            card,
                            amount,
                        } => {
                            if let Some(unit) = view.boards[seat].field.get(slot) {
                                assert_eq!(unit.top(), card);
                            }
                            assert!(amount < u16::MAX as usize);
                            seen[3] = true;
                            delta[seat].1 += 1;
                        }
                        Cue::Damage {
                            seat,
                            slot,
                            after_slot,
                            amount,
                        } => {
                            let old = view.boards[seat].field[slot].damage as usize;
                            let now = traced.game.observe().boards[seat].field[after_slot].damage;
                            assert!(amount > 0);
                            assert_eq!(old + amount, usize::from(now));
                        }
                    }
                }
                if turn > 0 {
                    for (i, (draws, kos)) in traced.game.audit_counts().into_iter().enumerate() {
                        assert_eq!(delta[i], (draws - before[i].0, kos - before[i].1));
                    }
                }
                assert_eq!(selected, plain.step(None).unwrap());
                assert_eq!(traced.view(), plain.view());
            }
        }
        assert_eq!(seen, [true; 4]);
    }

    #[test]
    fn inspector_matches_headless_policies_step_for_step() {
        let (catalog, decks) = fixture("en");
        let seed = 37;
        let policies = [Policy::Greedy, Policy::Random];
        let mut reference = Game::new(catalog, decks, seed, 1024).unwrap();
        let expected = play(catalog, &mut reference, policies, seed);
        let mut game = Battle::new(catalog, decks, policies.map(Some), seed).unwrap();
        assert!(game.step(Some(0)).is_err());
        assert!(game.concede().is_err());
        while !game.ended() {
            let view = game.view();
            assert!(!game.human_turn());
            assert_eq!(view["viewer"], view["actor"]);
            assert_eq!(
                game.labels().len(),
                view["actions"].as_array().unwrap().len()
            );
            game.step(None).unwrap();
        }
        assert_ne!(expected.reason, Reason::StepLimit);
        assert_eq!(game.game.outcome(), Some(expected));
        assert_eq!(game.log().len(), reference.steps() as usize);
        assert_eq!(game.view()["outcome"], json!(expected));
        assert!(game.step(None).is_err());
    }

    #[test]
    fn player_never_receives_model_choices_or_private_observations() {
        let (catalog, decks) = fixture("zh-CN");
        let mut game =
            Battle::new(catalog, decks, [None, Some(Policy::Trained(PRIOR))], 42).unwrap();
        let mut rng = ChaCha8Rng::seed_from_u64(123);
        let mut watched_setup = false;
        let mut watched_main = false;
        loop {
            let view = game.view();
            assert_eq!(view["viewer"], 0);
            assert_eq!(
                view["hand"].as_array().unwrap().len() as u64,
                view["boards"][0]["hand_count"].as_u64().unwrap()
            );
            if game.human_turn() {
                assert_eq!(view["hand"], json!(game.game.observe().hand));
                assert!(game.step(None).is_err());
                assert!(game.step(Some(usize::MAX)).is_err());
                let labels = game.labels();
                assert_eq!(labels.len(), view["actions"].as_array().unwrap().len());
                assert!(labels.iter().all(|s| !s.is_empty()));
                let choice = Policy::Greedy.choose(catalog, &game.game.observe(), &mut rng);
                game.step(Some(choice)).unwrap();
            } else {
                assert!(game.labels().is_empty());
                for key in ["actions", "searchable", "inspected_hand", "visible_top"] {
                    assert_eq!(view[key], json!([]));
                }
                for key in ["pending", "drawn_this_turn", "search", "energy_choices"] {
                    assert!(view[key].is_null());
                }
                if game.ended() {
                    break;
                }
                assert!(game.step(Some(0)).is_err());
                let setup = view["turn"] == 0;
                if setup {
                    watched_setup = true;
                    assert_eq!(view["boards"][1]["field"], json!([]));
                    assert_eq!(view["max_hp"][1], json!([]));
                } else {
                    watched_main = true;
                }
                let mut events = vec![];
                assert_eq!(game.step_traced(None, Some(&mut events)).unwrap(), None);
                for event in events {
                    if let Cue::Play { seat, hand, .. } = event {
                        assert!(!setup);
                        assert_eq!((seat, hand), (1, None));
                    }
                }
                if setup {
                    let line = game.log().last().unwrap();
                    assert!(
                        line.contains("开局准备")
                            || line.contains("选择先攻")
                            || line.contains("选择后攻")
                    );
                }
            }
        }
        assert!(watched_setup && watched_main);
        assert_ne!(game.game.outcome().unwrap().reason, Reason::StepLimit);
        assert!(game.concede().is_err());
    }

    #[test]
    fn single_local_player_can_concede() {
        let (catalog, decks) = fixture("zh-CN");
        assert!(Battle::new(catalog, decks, [None, None], 0).is_err());
        let mut game = Battle::new(catalog, decks, [None, Some(Policy::Greedy)], 0).unwrap();
        game.concede().unwrap();
        assert!(game.ended());
        assert!(game.labels().is_empty());
        assert_eq!(
            game.view()["outcome"],
            json!({"winner":1,"reason":"conceded"})
        );
        assert!(game.step(None).is_err());
    }

    #[test]
    fn private_search_disambiguates_same_name_cards_without_logging_them_for_opponent() {
        let (catalog, decks) = fixture("zh-CN");
        let game = Game::new(catalog, decks, 42, 1024).unwrap();
        let mut observation = game.observe();
        observation.turn = 1;
        observation.pending = Some(Pending::Item(Selection::Codebreaking { second: false }));
        observation.actions = catalog
            .cards
            .iter()
            .enumerate()
            .filter(|(_, card)| card.name == "索财灵")
            .take(2)
            .map(|(index, _)| Action::Resolve { slot: 0, index })
            .collect();
        let [first, second] = observation.actions.as_slice() else {
            panic!("fixture needs two printings")
        };
        let display = Display(catalog, &observation);
        assert_ne!(display.describe(first), display.describe(second));
        assert_eq!(display.opponent_action(first), "处理效果");
        assert_eq!(display.opponent_action(second), "处理效果");
        let mut events = vec![];
        cues::declare(&mut events, catalog, &observation, first, true);
        cues::declare(&mut events, catalog, &observation, second, true);
        assert!(events.is_empty());
    }
}
