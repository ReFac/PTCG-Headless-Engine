//! Additional trainer instructions from the local snapshots. Only cards with a
//! reviewed ID and a matching rule-text fingerprint reach a match.
use super::*;
use Instruction::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum Instruction {
    Tyme,
    BotherBot,
    Morty,
    Amarys,
    Skill,
    Lisia,
    Drum,
    Norman,
    Bell,
    Drone,
    Saguaro,
    Ethan,
    Memo,
    Enhanced,
    Headset,
    Grusha,
    Brock,
    Arm,
    Tracker,
    Janine,
    Machine,
    Student,
    Kieran,
    Bill,
    Hop,
    Grunt,
    Youngster,
    Rika,
    Mask,
    Potion,
    Order,
    Lacey,
    Stick,
    Erika,
    Proton,
    Emcee,
    Lucian,
    GiacomoDraw,
    Tulip,
    Caretaker,
    Explorer,
    PlanEnergy,
    Ryme,
    Blender,
    Boss,
    Roark,
    Perrin,
    Stamp,
    Cyclone,
    Vital,
    Scramble,
    Cook,
    Sticker,
    Katy,
    Shauntal,
    Xerosic,
    Penny,
    Elixir,
    Radar,
    Hassel,
    Love,
    Great,
    Trimmer,
    Aroma,
    Kofu,
    Pad,
    Surfer,
    Mela,
    Archer,
    Miriam,
    Ruffian,
    Receiver,
    Daisy,
    Giovanni,
    Ortega,
    Milk,
    Billy,
    Waitress,
    Bianca,
    Bugs,
    Flute,
    Master,
    MaxRod,
    Retrieval,
    Recycler,
    Poppy,
    Cassiopeia,
    Laser,
    Drayton,
    Drasna,
    Iris,
    Larry,
    Eri,
    Geeta,
    Harlequin,
    Ticket,
    Jasmine,
    Atticus,
    Dusk,
    Dendra,
    Emblem,
    RocketBall,
    Clavell,
    Picnicker,
    Salvatore,
    Blower,
    Sandwich,
    Falkner,
    Reboot,
    Reorder,
    Brassius,
    NBoost,
    Nemona,
    Coin,
    Lana,
    Giacomo,
    Parasol,
    Clemont,
    Letter,
    Bomb,
    Teaser,
    Deduction,
    Acerola,
    Gong,
    IronDefender,
    Surge,
    MegaSignal,
    Premium,
    Repel,
    Timepiece,
    Wally,
    Blowtorch,
    Dawn,
    Firebreather,
    Grimsley,
    Jumbo,
    Patch,
    Anthea,
    Canari,
    Swatter,
    Shovel,
    Jacinthe,
    Galette,
    Naveen,
    Rosa,
    Tarragon,
    Az,
    Emma,
    Haul,
    Philippe,
    Roxie,
    RedCard,
    Tome,
    DarkBell,
    Gladion,
    Gwynn,
    Jett,
    Misty,
    RustGrunt,
    Aarune,
    Grisham,
    RiceBall,
    Tate,
    Zinnia,
    BallGuy,
    Arezu,
}
impl Instruction {
    pub(super) fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "泰姆" | "Tyme" => Tyme,
            "火箭队的妨碍机器人" | "Team Rocket's Bother-Bot" => BotherBot,
            "松叶的信心" | "Morty's Conviction" => Morty,
            "纳莉" | "Amarys" => Amarys,
            "青木的本领" | "Larry's Skill" => Skill,
            "琉琪亚的展现" | "Lisia's Appeal" => Lisia,
            "觉醒战鼓" | "Awakening Drum" => Drum,
            "千里" => Norman,
            "支援按铃" | "Call Bell" => Bell,
            "送货无人机" => Drone,
            "萨瓦罗" => Saguaro,
            "阿响的冒险" | "Ethan's Adventure" => Ethan,
            "妨碍书信" | "Meddling Memo" => Memo,
            "改造之锤" | "Enhanced Hammer" => Enhanced,
            "奇迹耳机" | "Miracle Headset" => Headset,
            "古鲁夏" => Grusha,
            "小刚的发掘" | "Brock's Scouting" => Brock,
            "强夺机械臂" => Arm,
            "寻宝装置" | "Treasure Tracker" => Tracker,
            "阿杏的秘招" | "Janine's Secret Art" => Janine,
            "招式学习器机" | "TM Machine" => Machine,
            "帕底亚的学生" => Student,
            "乌栗" | "Kieran" => Kieran,
            "正辉的传输" => Bill,
            "赫普的包包" | "Hop's Bag" => Hop,
            "天星队手下" => Grunt,
            "短裤小子" => Youngster,
            "辛俐" => Rika,
            "鬼之假面" | "Ogre's Mask" => Mask,
            "好伤药" | "Super Potion" => Potion,
            "订购箱" | "Boxed Order" => Order,
            "紫竽" | "Lacey" => Lacey,
            "洛拍棒" | "Roto-Stick" => Stick,
            "莉佳的邀请" => Erika,
            "火箭队的兰斯" | "Team Rocket's Proton" => Proton,
            "MC的热场" | "Emcee's Hype" => Emcee,
            "悟松" | "Lucian" => Lucian,
            "聂凯" => GiacomoDraw,
            "莉普" => Tulip,
            "管理员" | "Caretaker" => Caretaker,
            "探险家的向导" | "Explorer's Guidance" => Explorer,
            "N的构想" | "N's Plan" => PlanEnergy,
            "莱姆" => Ryme,
            "完美搅拌器" | "Brilliant Blender" => Blender,
            "坂木的领导力" => Boss,
            "瓢太" => Roark,
            "沙俪" | "Perrin" => Perrin,
            "不公印章" | "Unfair Stamp" => Stamp,
            "宝可梦旋风回收机" | "Scoop Up Cyclone" => Cyclone,
            "宝可生机剂A" | "Poké Vital A" => Vital,
            "紧急切换" | "Scramble Switch" => Scramble,
            "西餐厨师" | "Cook" => Cook,
            "能量贴纸" => Sticker,
            "阿枫" => Katy,
            "婉龙" => Shauntal,
            "库瑟洛斯奇的企图" | "Xerosic's Machinations" => Xerosic,
            "牡丹" => Penny,
            "龙之秘药" | "Dragon Elixir" => Elixir,
            "高科技雷达" => Radar,
            "八朔" | "Hassel" => Hassel,
            "甜蜜球" | "Love Ball" => Love,
            "超级球" => Great,
            "手持修剪器" | "Hand Trimmer" => Trimmer,
            "高级香氛" | "Hyper Aroma" => Aroma,
            "海岱" | "Kofu" => Kofu,
            "朋友手册" => Pad,
            "冲浪手" | "Surfer" => Surfer,
            "梅洛可" => Mela,
            "火箭队的阿波罗" | "Team Rocket's Archer" => Archer,
            "米莫莎" => Miriam,
            "可怕的哥哥" | "Ruffian" => Ruffian,
            "火箭队的接收器" | "Team Rocket's Transceiver" => Receiver,
            "奈奈美的协助" => Daisy,
            "火箭队的坂木" | "Team Rocket's Giovanni" => Giovanni,
            "奥尔迪加" => Ortega,
            "加油牛奶" => Milk,
            "毅万与馥好" | "Billy & O'Nare" => Billy,
            "女服务生" | "Waitress" => Waitress,
            "白露的真心" | "Bianca's Devotion" => Bianca,
            "捕虫套装" | "Bug Catching Set" => Bugs,
            "配乐之笛" | "Accompanying Flute" => Flute,
            "大师球" | "Master Ball" => Master,
            "钓竿MAX" | "Max Rod" => MaxRod,
            "能量回收" | "Energy Retrieval" => Retrieval,
            "能量再利用" | "Energy Recycler" => Recycler,
            "波琵" => Poppy,
            "仙后" | "Cassiopeia" => Cassiopeia,
            "危险光线" | "Dangerous Laser" => Laser,
            "杜若" | "Drayton" => Drayton,
            "朵拉塞娜" | "Drasna" => Drasna,
            "艾莉丝的斗志" | "Iris's Fighting Spirit" => Iris,
            "青木" => Larry,
            "枇琶" | "Eri" => Eri,
            "也慈" => Geeta,
            "滑稽演员" | "Harlequin" => Harlequin,
            "调换票" | "Redeemable Ticket" => Ticket,
            "阿蜜的目光" | "Jasmine's Gaze" => Jasmine,
            "秋明" => Atticus,
            "黑暗球" | "Dusk Ball" => Dusk,
            "凰檗" => Dendra,
            "胜利之印" => Emblem,
            "火箭队的超级球" | "Team Rocket's Great Ball" => RocketBall,
            "克拉韦尔" => Clavell,
            "野餐女孩" | "Picnicker" => Picnicker,
            "赛吉" | "Salvatore" => Salvatore,
            "百万吨吹风机" | "Megaton Blower" => Blower,
            "派帕的三明治" | "Arven's Sandwich" => Sandwich,
            "阿速" => Falkner,
            "重启舱" | "Reboot Pod" => Reboot,
            "蕾荷" => Reorder,
            "寇沙" => Brassius,
            "N的PP提升剂" | "N's PP Up" => NBoost,
            "妮莫的背包" => Nemona,
            "能量硬币" | "Energy Coin" => Coin,
            "水莲的照顾" | "Lana's Aid" => Lana,
            "皮拿" => Giacomo,
            "阳伞姐姐" => Parasol,
            "希特隆的机智" | "Clemont's Quick Wit" => Clemont,
            "鼓励信" => Letter,
            "火箭队的惊吓炸弹" | "Team Rocket's Venture Bomb" => Bomb,
            "悠闲尾草" | "Chill Teaser Toy" => Teaser,
            "推理套装" | "Deduction Kit" => Deduction,
            "Acerola's Mischief" => Acerola,
            "Fighting Gong" => Gong,
            "Iron Defender" => IronDefender,
            "Lt. Surge's Bargain" => Surge,
            "Mega Signal" => MegaSignal,
            "Premium Power Pro" => Premium,
            "Repel" => Repel,
            "Strange Timepiece" => Timepiece,
            "Wally's Compassion" => Wally,
            "Blowtorch" => Blowtorch,
            "Dawn" => Dawn,
            "Firebreather" => Firebreather,
            "Grimsley's Move" => Grimsley,
            "Jumbo Ice Cream" => Jumbo,
            "Wondrous Patch" => Patch,
            "Anthea & Concordia" => Anthea,
            "Canari" => Canari,
            "Energy Swatter" => Swatter,
            "Hole-Digging Shovel" => Shovel,
            "Jacinthe" => Jacinthe,
            "Lumiose Galette" => Galette,
            "Naveen" => Naveen,
            "Rosa's Encouragement" => Rosa,
            "Tarragon" => Tarragon,
            "AZ's Tranquility" => Az,
            "Emma" => Emma,
            "Great Haul Net" => Haul,
            "Philippe" => Philippe,
            "Roxie's Performance" => Roxie,
            "Special Red Card" => RedCard,
            "Transformation Tome" => Tome,
            "Dark Bell" => DarkBell,
            "Gladion's Final Battle" => Gladion,
            "Gwynn" => Gwynn,
            "Jett" => Jett,
            "Misty's Vitality" => Misty,
            "Rust Syndicate Grunt" => RustGrunt,
            "Aarune" => Aarune,
            "Grisham" => Grisham,
            "Tasty Rice Ball" => RiceBall,
            "Tate & Liza's Training" => Tate,
            "Zinnia's Trust" => Zinnia,
            _ => return None,
        })
    }
    pub(super) fn is_supporter(self) -> bool {
        matches!(
            self,
            Tyme | Morty
                | Acerola
                | Surge
                | Wally
                | Dawn
                | Firebreather
                | Grimsley
                | Anthea
                | Canari
                | Jacinthe
                | Naveen
                | Rosa
                | Tarragon
                | Az
                | Emma
                | Philippe
                | Roxie
                | Gladion
                | Gwynn
                | Jett
                | Misty
                | RustGrunt
                | Aarune
                | Grisham
                | Tate
                | Zinnia
                | Amarys
                | Skill
                | Lisia
                | Norman
                | Saguaro
                | Ethan
                | Grusha
                | Brock
                | Janine
                | Student
                | Kieran
                | Bill
                | Grunt
                | Youngster
                | Rika
                | Lacey
                | Erika
                | Proton
                | Emcee
                | Lucian
                | GiacomoDraw
                | Tulip
                | Caretaker
                | Explorer
                | PlanEnergy
                | Ryme
                | Boss
                | Roark
                | Perrin
                | Cook
                | Katy
                | Shauntal
                | Xerosic
                | Penny
                | Hassel
                | Kofu
                | Surfer
                | Mela
                | Archer
                | Miriam
                | Ruffian
                | Daisy
                | Giovanni
                | Ortega
                | Billy
                | Waitress
                | Bianca
                | Poppy
                | Cassiopeia
                | Drayton
                | Drasna
                | Iris
                | Larry
                | Eri
                | Geeta
                | Harlequin
                | Jasmine
                | Atticus
                | Dendra
                | Clavell
                | BallGuy
                | Arezu
                | Picnicker
                | Salvatore
                | Falkner
                | Reorder
                | Brassius
                | Lana
                | Giacomo
                | Parasol
                | Clemont
        )
    }
    pub(super) fn is_ace(self) -> bool {
        matches!(
            self,
            Drum | Headset
                | Tracker
                | Blender
                | Stamp
                | Cyclone
                | Vital
                | Scramble
                | Aroma
                | Master
                | MaxRod
                | Laser
                | Blower
                | Reboot
        )
    }
}

mod deck;
mod expanded;
mod field;
mod hand;
mod recovery;
mod venue;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum Stage {
    /// Instruction, picks left, and any slot mask or branch already chosen.
    Find(Instruction, usize, usize),
    /// Visible window shrinks as cards are taken; no new cards enter it.
    Look(Instruction, usize, usize, usize),
    /// Unordered cards left and number already placed at the top.
    Arrange(usize, usize),
    Recover(Instruction, usize, usize),
    Field(Instruction, usize, usize),
    Hand(Instruction, usize),
    Inspect(Instruction, usize),
    Mimic,
    MimicTop(Id),
    AcknowledgePrizes,
    Venue(Stadium, Option<usize>),
    /// The key is canonical for a *name*, independent of the printing selected.
    GuessHp {
        name_key: Id,
    },
    RevealGuess {
        actual: Id,
        correct: bool,
    },
    ChoosePrize,
    SwapPrize {
        prize: usize,
        shown: Id,
    },
}
impl Stage {
    pub(in crate::game) fn inspects_hand(self) -> bool {
        matches!(self, Self::Inspect(..) | Self::Mimic)
    }
}

fn is_mon(c: &Card) -> bool {
    matches!(c.kind, Kind::Pokemon(_))
}
fn basic_energy(c: &Card) -> bool {
    matches!(c.kind, Kind::Energy(_))
}
fn rocket(c: &Card) -> bool {
    is_mon(c) && c.affiliation("火箭队的", "Team Rocket")
}
fn ex(c: &Card) -> bool {
    is_mon(c) && c.stats().prizes > 1
}
fn ally(c: &Card, zh: &str, en: &str) -> bool {
    is_mon(c) && c.affiliation(zh, en)
}
fn qualifies(c: &Card, element: Element) -> bool {
    matches!(c.kind,Kind::Energy(ty) if ty==element) || is_mon(c) && c.stats().element == element
}
fn roll(rng: &mut ChaCha8Rng, coins: &mut Coins) -> bool {
    flip_coin(rng, coins, false)
}
fn both_heads(rng: &mut ChaCha8Rng, coins: &mut Coins) -> bool {
    // Both coins must be flipped, even on a first tails.
    roll(rng, coins) & roll(rng, coins)
}
fn shuffle_hand(p: &mut Seat, rng: &mut ChaCha8Rng) {
    p.deck.append(&mut p.hand);
    p.deck.shuffle(rng);
}
fn bottom_hand(p: &mut Seat, rng: &mut ChaCha8Rng) {
    p.hand.shuffle(rng);
    p.deck.splice(..0, p.hand.drain(..));
}
fn draw_to(p: &mut Seat, n: usize) {
    p.draw(n.saturating_sub(p.hand.len()))
}
fn unique(ids: &[Id]) -> impl Iterator<Item = (usize, Id)> + '_ {
    ids.iter()
        .copied()
        .enumerate()
        .filter(|&(i, id)| !ids[..i].contains(&id))
}
fn resolve(slot: usize, index: usize) -> Action {
    Action::Resolve { slot, index }
}

impl Game<'_> {
    fn trainer_step(&mut self, s: Stage) {
        self.defer(Pending::Item(Selection::Program(s)))
    }
    fn trainer_done(&mut self) {
        self.actor = self.current();
        self.enforce_energy();
        self.settle_main()
    }
    pub(super) fn program_view(&self, s: Stage) -> Vec<Id> {
        let p = &self.seats[self.actor];
        let sorted = |ids: &[Id]| {
            let mut v = ids.to_vec();
            v.sort_unstable();
            v
        };
        match s {
            Stage::Find(..) | Stage::Venue(Stadium::GrandTree, _) => sorted(&p.deck),
            Stage::Look(Flute, ..) => vec![],
            Stage::Look(Dusk, size, ..) => p.deck.iter().take(size).copied().collect(),
            Stage::Look(_, size, ..) => p.deck.iter().rev().take(size).copied().collect(),
            Stage::Arrange(left, reserved) => p
                .deck
                .iter()
                .rev()
                .skip(reserved)
                .take(left)
                .copied()
                .collect(),
            Stage::AcknowledgePrizes if self.is_player(self.actor) => p.prizes.clone(),
            Stage::AcknowledgePrizes => sorted(&p.prizes),
            _ => vec![],
        }
    }
    pub(super) fn program_options(&self, s: Stage) -> Vec<Action> {
        let mut out = vec![];
        let may_skip = match s {
            Stage::Mimic => {
                self.mimic_choices(&mut out, None);
                true
            }
            Stage::MimicTop(id) => {
                self.mimic_choices(&mut out, Some(id));
                false
            }
            Stage::Venue(v, j) => self.venue_options(v, j, &mut out),
            Stage::Find(card, left, state) => self.find_options(card, left, state, &mut out),
            Stage::Look(card, size, left, state) => {
                self.look_options(card, size, left, state, &mut out)
            }
            Stage::Arrange(left, _) => {
                out.extend((0..left).map(|i| resolve(0, i)));
                false
            }
            Stage::Recover(card, left, mask) => self.recovery_options(card, left, mask, &mut out),
            Stage::Field(card, state, other) => self.field_options(card, state, other, &mut out),
            Stage::Hand(card, step) => self.hand_options(card, step, &mut out),
            Stage::Inspect(card, left) => self.inspect_options(card, left, &mut out),
            Stage::AcknowledgePrizes | Stage::RevealGuess { .. } => true,
            Stage::GuessHp { name_key } => {
                let cards = &self.catalog.cards;
                // All guesses outside the printed HP set have the same result.
                let mut guesses = vec![0];
                guesses.extend(
                    cards
                        .iter()
                        .filter(|c| is_mon(c) && c.name == cards[name_key].name)
                        .map(|c| c.stats().hp as usize),
                );
                guesses.sort_unstable();
                guesses.dedup();
                out.extend(guesses.into_iter().map(|hp| resolve(0, hp)));
                false
            }
            Stage::ChoosePrize => {
                let q = &self.seats[1 - self.actor];
                out.extend(
                    (0..q.prizes.len())
                        .filter(|i| q.face_up & (1 << i) == 0)
                        .map(|i| resolve(0, i)),
                );
                false
            }
            Stage::SwapPrize { .. } => {
                out.push(resolve(0, 0));
                true
            }
        };
        if may_skip || out.is_empty() {
            out.push(Action::Skip)
        }
        out
    }
    pub(super) fn program_pick(&mut self, s: Stage, choice: Option<(usize, usize)>) {
        match s {
            Stage::Mimic | Stage::MimicTop(_) => {
                if let Some((target, id)) = choice {
                    self.resolve_trainer(id, target, 0, 0);
                }
            }
            Stage::Venue(v, j) => self.resolve_venue(v, j, choice),
            Stage::Find(card, left, state) => self.resolve_find(card, left, state, choice),
            Stage::Look(card, size, left, state) => {
                self.resolve_look(card, size, left, state, choice)
            }
            Stage::Arrange(left, reserved) => {
                let p = &mut self.seats[self.actor];
                let end = p.deck.len() - 1 - reserved;
                let (_, i) = choice.unwrap();
                let chosen = p.deck.remove(end - i);
                p.deck.insert(end, chosen);
                if left > 1 {
                    self.trainer_step(Stage::Arrange(left - 1, reserved + 1))
                } else {
                    self.trainer_done()
                }
            }
            Stage::Recover(card, left, mask) => self.resolve_recovery(card, left, mask, choice),
            Stage::Field(card, state, other) => self.resolve_field(card, state, other, choice),
            Stage::Hand(card, step) => self.resolve_hand(card, step, choice),
            Stage::Inspect(card, left) => self.resolve_inspect(card, left, choice),
            Stage::AcknowledgePrizes => self.trainer_done(),
            Stage::GuessHp { .. } => {
                let actual = self.seats[self.current()].tyme.unwrap();
                let correct = choice.unwrap().1 == self.catalog.cards[actual].stats().hp as usize;
                self.trainer_step(Stage::RevealGuess { actual, correct })
            }
            Stage::RevealGuess { correct, .. } => {
                let owner = self.current();
                self.seats[if correct { 1 - owner } else { owner }].draw(4);
                let p = &mut self.seats[owner];
                p.hand.push(p.tyme.take().unwrap());
                self.trainer_done()
            }
            Stage::ChoosePrize => {
                let prize = choice.unwrap().1;
                let q = &mut self.seats[1 - self.actor];
                q.face_up |= 1 << prize;
                let shown = *q.hand.choose(&mut self.rng).unwrap();
                self.trainer_step(Stage::SwapPrize { prize, shown })
            }
            Stage::SwapPrize { prize, shown } => {
                let q = &mut self.seats[1 - self.actor];
                // Both identities were revealed. The hand size is unchanged,
                // so the usual draw/discard accounting cannot detect this move.
                if choice.is_some() {
                    let incoming = q.prizes[prize];
                    // Both sides see the exchange, so it cannot invalidate
                    // the owner's previous knowledge of the other slots.
                    q.revise_prize(incoming, Some(shown));
                    let chosen = q.hand.iter_mut().find(|id| **id == shown).unwrap();
                    std::mem::swap(chosen, &mut q.prizes[prize]);
                    if let Some(pin) = q.known_hand.iter_mut().find(|id| **id == shown) {
                        *pin = incoming;
                    } else {
                        q.known_hand.push(incoming);
                    }
                } else if !q.known_hand.contains(&shown) {
                    // A random reveal can be a previously confirmed copy.
                    q.known_hand.push(shown);
                }
                self.trainer_done()
            }
        }
    }
    /// Legality uses only public zones and the acting player's own hand.
    pub(super) fn can_play_program(&self, card: Instruction) -> bool {
        let a = self.actor;
        let [p, q] = [&self.seats[a], &self.seats[1 - a]];
        let cards = &self.catalog.cards;
        let was_ko = p.last_ko != 0 && p.last_ko + 1 == self.turn;
        let draw = !p.deck.is_empty();
        let redraw = draw || p.hand.len() > 1;
        let discardable = p.hand.len() > 1;
        let has_mon = p.hand.iter().any(|&i| is_mon(&cards[i]));
        let behind = p.prizes.len() > q.prizes.len();
        match card {
            Gong | MegaSignal | Dawn | Firebreather | Shovel | Naveen | Misty | Aarune | Tate => {
                draw
            }
            IronDefender | Premium | Roxie | Surge => true,
            Acerola => q.prizes.len() <= 2,
            Anthea => self.n_team(a),
            Grimsley => draw && self.turn > 2 && p.field.len() < self.capacity(a),
            Canari => draw && discardable,
            Swatter => !q.hand.is_empty(),
            Emma => draw && !q.hand.is_empty(),
            RedCard => !q.hand.is_empty() && q.prizes.len() <= 3,
            Gladion => p.hand.len() == 1,
            Gwynn => {
                draw && p
                    .hand
                    .iter()
                    .any(|&id| is_mon(&cards[id]) && !cards[id].stats().has_rule_box)
            }
            Jett => draw && q.field.iter().any(|u| cards[u.top()].stats().prizes == 3),
            Repel => (1..q.field.len()).any(|j| self.can_repel(1 - a, j)),
            Az | Zinnia => p.field.len() > 1,
            DarkBell => (0..2).any(|b| self.bell_target(b)),
            Grisham => {
                (0..2).any(|b| (0..self.seats[b].field.len()).any(|j| self.grisham_target(b, j)))
            }
            Blowtorch
                if !p
                    .hand
                    .iter()
                    .any(|&i| matches!(cards[i].kind, Kind::Energy(Element::Fire))) =>
            {
                false
            }
            RustGrunt if !was_ko => false,
            Rosa if !behind => false,
            Tome if p
                .hand
                .iter()
                .filter(|&&id| expanded::is_tome(&cards[id]))
                .count()
                < 2 =>
            {
                false
            }
            Morty => draw && discardable && q.field.len() > 1,
            Skill => redraw,
            Drum => draw && p.field.iter().any(|u| cards[u.top()].stats().ancient),
            Bell => self.turn == 2 && draw,
            Grusha => {
                draw && p.hand.len()
                    <= if p.field.iter().all(|u| u.energy.is_empty()) {
                        7
                    } else {
                        5
                    }
            }
            Student | Ethan | Drone | Tracker | Machine | Brock | Order | Proton | Blender
            | Love | Aroma | Receiver | Master | Larry | Geeta | Emblem | RocketBall | Clavell
            | BallGuy | Arezu | Salvatore | Coin => draw,
            Janine => {
                draw && p
                    .field
                    .iter()
                    .any(|u| cards[u.top()].stats().element == Element::Darkness)
            }
            Hop => draw && p.field.len() < self.capacity(a),
            Memo | Arm | GiacomoDraw | Ortega | Eri => !q.hand.is_empty(),
            Youngster | Lacey | Katy | Drasna | Brassius | Parasol => redraw,
            Lucian | Harlequin => discardable || !q.hand.is_empty(),
            Atticus => redraw && q.field[0].status.poisoned,
            Stamp => was_ko && (discardable || !q.hand.is_empty()),
            Archer => {
                p.rocket_ko != 0
                    && p.rocket_ko + 1 == self.turn
                    && (discardable || !q.hand.is_empty())
            }
            Hassel | Letter => was_ko && draw,
            Erika => !q.hand.is_empty() && q.field.len() < self.capacity(1 - a),
            Ryme => draw || q.field.len() > 1,
            Roark => {
                draw || !self.recovery_locked(a)
                    && p.discard.iter().any(|&i| basic_energy(&cards[i]))
            }
            Perrin | Tyme => has_mon,
            BotherBot => {
                !q.hand.is_empty() && (0..q.prizes.len()).any(|i| q.face_up & (1 << i) == 0)
            }
            Xerosic => q.hand.len() > 3,
            Trimmer => p.hand.len() > 6 || q.hand.len() > 5,
            Radar => discardable && draw,
            Kofu => p.hand.len() >= 3,
            Dendra => discardable,
            Iris => draw && discardable && p.hand.len() <= 7,
            Cassiopeia => draw && p.hand.len() == 1,
            Ticket => !p.prizes.is_empty() && draw,
            Flute => !q.deck.is_empty() && q.field.len() < self.capacity(1 - a),
            Daisy => draw || !p.prizes.is_empty(),
            Bill | Rika | Stick | Explorer | Great | Waitress | Bugs | Drayton | Dusk | Reorder
            | Deduction => draw,
            Headset | Tulip | Pad | Miriam | MaxRod | Retrieval | Recycler | Reboot | NBoost
            | Nemona | Lana | Sticker | Mela | Patch | Rosa | Philippe | Tarragon | Haul | Tome => {
                if card == Mela && !was_ko {
                    return false;
                }
                if card == Mela && draw && p.hand.len() <= 6 {
                    return true;
                }
                let mut moves = vec![];
                self.recovery_options(card, card.recover_count(), 0, &mut moves);
                !moves.is_empty()
            }
            Penny | Cyclone | Timepiece if self.return_locked(a) => false,
            Milk if !behind => false,
            Teaser if self.turn != 2 => false,
            Amarys | Norman | Emcee | Caretaker | Billy | Picnicker | Falkner => draw,
            Kieran | Jasmine | Bomb => true,
            Laser => self.laser_possible(),
            Blower => {
                self.stadium.is_some()
                    || q.field.iter().enumerate().any(|(j, u)| {
                        if self.trainer_protected(1 - a, j, false) {
                            return false;
                        }
                        u.tool.is_some()
                            || u.energy
                                .iter()
                                .any(|&i| matches!(cards[i].kind, Kind::Special(_)))
                    })
            }
            Surfer | Scramble => p.field.len() > 1,
            Shauntal => p.field.len() > 1 || q.field.len() > 1,
            Lisia | Saguaro | Enhanced | Grunt | Mask | Potion | PlanEnergy | Boss | Cyclone
            | Vital | Cook | Penny | Elixir | Ruffian | Giovanni | Milk | Bianca | Poppy
            | Sandwich | Giacomo | Clemont | Teaser | Timepiece | Wally | Jacinthe | Galette
            | RiceBall | Jumbo | Blowtorch | RustGrunt => {
                let mut moves = vec![];
                self.field_options(card, 0, 0, &mut moves);
                !moves.is_empty()
            }
        }
    }
    pub(in crate::game) fn play_program(&mut self, card: Instruction, id: Id) {
        let a = self.actor;
        let cards = &self.catalog.cards;
        let copied = self.mimicking;
        if card == Tate && !copied && !self.seats[a].deck.is_empty() && self.legendary_stadium() {
            self.seats[a].draw(2);
            self.seats[a].hand.push(id);
            return;
        }
        let center = self.venue() == Some(Stadium::Center);
        let owned = self.stadium.is_some_and(|(owner, _)| owner == a);
        let capacity = self.capacity(a) - self.seats[a].field.len();
        let second = self.turn == 2;
        let protected = if card == Blower {
            (0..self.seats[1 - a].field.len()).fold(0usize, |mask, j| {
                mask | (usize::from(self.trainer_protected(1 - a, j, false)) << j)
            })
        } else {
            0
        };
        let (p, q, rng, coins) = self.two();
        if card == Caretaker && center && !copied {
            p.draw(2);
            p.deck.push(id);
            p.deck.shuffle(rng);
            return;
        }
        if !copied {
            p.discard.push(id);
        }
        match card {
            IronDefender => p.trainer.iron_defender += 1,
            Premium => p.trainer.premium += 1,
            Gladion => p.trainer.gladion = true,
            Roxie => p.trainer.roxie = true,
            Anthea => p.trainer.anthea = true,
            Surge | Repel => {
                self.actor = 1 - a;
                self.trainer_step(Stage::Field(card, 0, 0));
            }
            Blowtorch => {
                let cost = p
                    .hand
                    .iter()
                    .position(|&i| matches!(cards[i].kind, Kind::Energy(Element::Fire)))
                    .unwrap();
                p.discard.push(p.hand.remove(cost));
                self.trainer_step(Stage::Field(card, 0, 0));
            }
            Shovel => self.mill_top(a, 2),
            RedCard => {
                bottom_hand(q, rng);
                q.draw(3)
            }
            DarkBell | Grisham => {
                for b in 0..2 {
                    if card == DarkBell {
                        if self.bell_target(b) {
                            self.seats[b].field[0].status.apply(Condition::Confused)
                        }
                    } else {
                        for j in 0..self.seats[b].field.len() {
                            if self.grisham_target(b, j) {
                                self.seats[b].field[j].heal(50, self.turn)
                            }
                        }
                    }
                }
                self.trainer_done()
            }
            Jett => p.draw(
                q.field
                    .iter()
                    .filter(|u| cards[u.top()].stats().prizes == 3)
                    .count(),
            ),
            Tate => p.draw(2),
            Amarys => {
                p.draw(4);
                p.trainer.amarys = true;
            }
            Drum => p.draw(
                p.field
                    .iter()
                    .filter(|u| cards[u.top()].stats().ancient)
                    .count(),
            ),
            Norman => p.draw(if ex(&cards[q.field[0].top()]) { 4 } else { 2 }),
            Emcee => p.draw(if q.prizes.len() <= 3 { 4 } else { 2 }),
            Caretaker => p.draw(2),
            Billy => {
                p.draw(2);
                if p.hand.len() >= 10 {
                    p.draw(2)
                }
            }
            Picnicker => p.draw(if roll(rng, coins) { 4 } else { 2 }),
            Falkner => p.draw(if owned { 4 } else { 2 }),
            Grusha => draw_to(
                p,
                if p.field.iter().all(|u| u.energy.is_empty()) {
                    7
                } else {
                    5
                },
            ),
            Youngster | Lacey | Drasna | Atticus | Brassius | Parasol | Katy => {
                let n = match card {
                    Youngster => 5,
                    Lacey => {
                        if q.prizes.len() <= 3 {
                            8
                        } else {
                            4
                        }
                    }
                    Drasna => {
                        if roll(rng, coins) {
                            8
                        } else {
                            3
                        }
                    }
                    Atticus => 7,
                    Brassius => p.hand.len() + 1,
                    Parasol => {
                        if second {
                            8
                        } else {
                            4
                        }
                    }
                    Katy => 8,
                    _ => unreachable!(),
                };
                shuffle_hand(p, rng);
                p.draw(n);
                if card == Katy {
                    self.finish_turn()
                }
            }
            Memo => {
                let n = q.hand.len();
                bottom_hand(q, rng);
                q.draw(n)
            }
            Lucian => {
                bottom_hand(p, rng);
                bottom_hand(q, rng);
                for player in [p, q] {
                    player.draw(if roll(rng, coins) { 6 } else { 3 })
                }
            }
            Stamp | Archer | Harlequin => {
                shuffle_hand(p, rng);
                shuffle_hand(q, rng);
                let (left, right) = match card {
                    Stamp => (5, 2),
                    Archer => (5, 3),
                    _ => {
                        if roll(rng, coins) {
                            (5, 3)
                        } else {
                            (3, 5)
                        }
                    }
                };
                p.draw(left);
                q.draw(right)
            }
            Ticket => {
                let count = p.prizes.len();
                p.face_up = 0;
                p.known_prizes.clear();
                p.prizes.shuffle(rng);
                p.deck.splice(..0, p.prizes.drain(..));
                p.prizes = p.deck.split_off(p.deck.len() - count)
            }
            Jasmine => p.trainer.jasmine = true,
            Daisy => {
                p.draw(2);
                self.trainer_step(Stage::AcknowledgePrizes)
            }
            BotherBot => self.trainer_step(Stage::ChoosePrize),
            Morty | Iris | Radar | Kofu | Dendra | Perrin | Tyme | Canari | Gwynn | Naveen => {
                self.trainer_step(Stage::Hand(card, 0))
            }
            Xerosic | Trimmer => {
                if q.hand.len() > if card == Trimmer { 5 } else { 3 } {
                    self.actor = 1 - a;
                }
                self.trainer_step(Stage::Hand(card, 0))
            }
            Arm | Erika | GiacomoDraw | Ortega | Eri | Swatter | Emma => {
                self.trainer_step(Stage::Inspect(card, if card == Eri { 2 } else { 1 }))
            }
            Bill | Rika | Stick | Explorer | Great | Hassel | Waitress | Bugs | Drayton | Dusk
            | Reorder | Deduction | Flute | Grimsley => self.start_look(card),
            Headset | Tulip | Pad | Miriam | MaxRod | Retrieval | Recycler | Reboot | NBoost
            | Nemona | Lana | Sticker | Mela | Roark | Patch | Rosa | Philippe | Tarragon
            | Haul | Tome => {
                if card == Tome {
                    p.play_second_tome(cards, true);
                }
                if card == Roark {
                    p.draw(2)
                }
                if card != Sticker || roll(rng, coins) {
                    self.trainer_step(Stage::Recover(card, card.recover_count(), 0))
                }
            }
            Skill => {
                p.discard.append(&mut p.hand);
                self.trainer_step(Stage::Find(card, 3, 0))
            }
            Drone | Coin => {
                if both_heads(rng, coins) {
                    self.trainer_step(Stage::Find(card, 1, 0))
                }
            }
            Emblem => {
                if roll(rng, coins) {
                    self.trainer_step(Stage::Find(card, 1, 0))
                }
            }
            RocketBall | Larry => {
                let heads = roll(rng, coins);
                self.trainer_step(Stage::Find(
                    card,
                    if card == Larry && heads { 2 } else { 1 },
                    usize::from(heads),
                ))
            }
            Hop => self.trainer_step(Stage::Find(card, capacity.min(2), 0)),
            Student => {
                // A played copy is already in the discard. A copied effect
                // supplies the initial search without discarding a Student.
                let n = usize::from(copied)
                    + p.discard
                        .iter()
                        .filter(|&&i| cards[i].name == cards[id].name)
                        .count();
                self.trainer_step(Stage::Find(card, n, 0))
            }
            Bell | Ethan | Brock | Tracker | Machine | Order | Proton | Blender | Love | Aroma
            | Receiver | Master | Cassiopeia | Geeta | Clavell | BallGuy | Arezu | Salvatore
            | Letter | MegaSignal | Gong | Dawn | Firebreather | Aarune | Misty => {
                if card == Geeta {
                    p.trainer.geeta = true;
                }
                let n = match card {
                    Brock | Order | Cassiopeia | Geeta => 2,
                    Ethan | Machine | Proton | Aroma | Clavell | BallGuy | Arezu | Letter
                    | Dawn | Aarune => 3,
                    Firebreather => 7,
                    Misty => 4,
                    Tracker | Blender => 5,
                    _ => 1,
                };
                self.trainer_step(Stage::Find(card, n, 0))
            }
            Laser => {
                q.field[0].status.burned = true;
                q.field[0].status.apply(Condition::Confused);
                self.trainer_done()
            }
            Blower => {
                for (j, u) in q.field.iter_mut().enumerate() {
                    if protected & (1 << j) != 0 {
                        continue;
                    }
                    q.discard.extend(u.take_tools());
                    u.energy.retain(|&i| {
                        if matches!(cards[i].kind, Kind::Special(_)) {
                            q.discard.push(i);
                            false
                        } else {
                            true
                        }
                    })
                }
                self.remove_stadium();
                self.trainer_done()
            }
            Ryme => {
                p.draw(3);
                if q.field.len() > 1 {
                    self.actor = 1 - a;
                    self.trainer_step(Stage::Field(card, 0, 0));
                }
            }
            Shauntal => {
                let heads = roll(rng, coins);
                if (if heads { q } else { p }).field.len() > 1 {
                    self.trainer_step(Stage::Field(card, usize::from(heads), 0))
                }
            }
            Bomb if !roll(rng, coins) => {
                p.field[0].damage += 20;
                self.trainer_done()
            }
            Clemont => {
                for i in 0..self.seats[a].field.len() {
                    if cards[self.seats[a].field[i].top()].stats().element == Element::Lightning
                        && self.can_heal(a, i)
                    {
                        let u = &mut self.seats[a].field[i];
                        u.heal(60, self.turn)
                    }
                }
            }
            // Giovanni's Charisma is spent even if Mentally Calm prevents
            // the return. Its subsequent attachment requires that return.
            Boss if self.return_locked(1 - a) => self.trainer_done(),
            _ => self.trainer_step(Stage::Field(card, 0, 0)),
        }
    }
}

#[derive(Default, Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct TurnTrainer {
    pub amarys: bool,
    pub geeta: bool,
    pub jasmine: bool,
    pub kieran: bool,
    pub premium: u16,
    pub iron_defender: u16,
    pub anthea: bool,
    pub roxie: bool,
    pub gladion: bool,
}
impl TurnTrainer {
    pub(in crate::game) fn empty(&self) -> bool {
        self == &Self::default()
    }
}
impl Game<'_> {
    pub(in crate::game) fn trainer_reveal(&self, owner: usize) -> Vec<Id> {
        match self.pending {
            Some(Pending::Item(Selection::Program(Stage::Look(Flute, n, ..))))
                if self.actor != owner && self.phase == Phase::Resolve =>
            {
                self.seats[owner]
                    .deck
                    .iter()
                    .rev()
                    .take(n)
                    .copied()
                    .collect()
            }
            _ => vec![],
        }
    }
}

impl Game<'_> {
    pub(in crate::game) fn mimic_discarded(&mut self, id: Id) {
        self.mimicking = true;
        self.trainer_step(Stage::MimicTop(id))
    }
    pub(in crate::game) fn mimic_show(&mut self) {
        self.mimicking = true;
        self.trainer_step(Stage::Mimic)
    }

    /// Probe the same costs, targets and prerequisites as play from hand.
    /// Only the probe has a virtual hand card. No physical card changes owner
    /// and the user's once-per-turn Supporter allowance is untouched.
    fn mimic_choices(&self, out: &mut Vec<Action>, top: Option<Id>) {
        let a = self.actor;
        let mut ids = top.map_or_else(|| self.seats[1 - a].hand.clone(), |id| vec![id]);
        ids.sort_unstable();
        ids.dedup();
        for id in ids {
            if !Trainer::FindSupporter.accepts(&self.catalog.cards[id]) {
                continue;
            }
            let mut probe = self.clone();
            probe.pending = None;
            probe.phase = Phase::Main;
            probe.supported = false;
            probe.seats[a].locks.supporter = 0;
            probe.seats[a].hand.insert(0, id);
            for action in probe.legal() {
                if let Action::Play {
                    hand: 0,
                    target,
                    source: 0,
                    energy: 0,
                } = action
                {
                    out.push(resolve(target, id));
                }
            }
        }
    }
}

#[cfg(test)]
mod expanded_tests;
#[cfg(test)]
mod tests;
