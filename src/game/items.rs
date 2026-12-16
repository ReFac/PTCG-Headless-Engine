//! Trainer effects where a decision is made only after committing the card.
//! Full-deck searches address card IDs. Positions are used only in public zones
//! and for the part of the deck the actor has explicitly looked at.
use super::*;
pub mod program;
use program::{Instruction, Stage};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum Item {
    Program(Instruction),
    Crispin,
    Trumpet,
    Karate,
    Briar,
    Retrieval,
    Codebreaking,
    Pokegear,
    Pro,
    Scrapper,
    Trolley,
    Colress,
    Orb,
    Sada,
}

impl Item {
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "赤松" | "Crispin" => Self::Crispin,
            "玻璃喇叭" | "Glass Trumpet" => Self::Trumpet,
            "空手道王的修炼" | "Black Belt's Training" => Self::Karate,
            "白蕾雅" | "Briar" => Self::Briar,
            "超级能量回收" | "Superior Energy Retrieval" => Self::Retrieval,
            "暗码迷的解读" | "Ciphermaniac's Codebreaking" => Self::Codebreaking,
            "宝可装置3.0" | "Pokégear 3.0" => Self::Pokegear,
            "能量输送PRO" | "Energy Search Pro" => Self::Pro,
            "道具拆除器" | "Tool Scrapper" => Self::Scrapper,
            "贵重推车" | "Precious Trolley" => Self::Trolley,
            "阿克罗玛的执念" | "Colress's Tenacity" => Self::Colress,
            "太晶珠" | "Tera Orb" => Self::Orb,
            "奥琳博士的气魄" | "Professor Sada's Vitality" => Self::Sada,
            _ => Self::Program(Instruction::from_name(name)?),
        })
    }
    pub fn ace(self) -> bool {
        matches!(self, Self::Pro | Self::Trolley)
            || matches!(self,Self::Program(card) if card.is_ace())
    }
    pub fn supporter(self) -> bool {
        matches!(
            self,
            Self::Crispin
                | Self::Briar
                | Self::Karate
                | Self::Codebreaking
                | Self::Colress
                | Self::Sada
        ) || matches!(self,Self::Program(card) if card.is_supporter())
    }
}

/// The serialized state contains public progress only. In particular, the
/// privately chosen first card for Codebreaking stays in its owner's deck.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum Selection {
    Program(Stage),
    CrispinHand,
    CrispinAttach(Element),
    Trumpet(Option<usize>),
    Sada(Option<usize>),
    Retrieval { left: usize, eligible: usize },
    Codebreaking { second: bool },
    Pokegear,
    Pro(u16),
    Scrapper(usize),
    Trolley(usize),
    ColressStadium,
    ColressEnergy,
    Orb,
}

impl Selection {
    pub(super) fn full_search(self) -> bool {
        if let Self::Program(stage) = self {
            return matches!(
                stage,
                Stage::Find(..) | Stage::Venue(crate::mechanics::Stadium::GrandTree, _)
            );
        }
        !matches!(
            self,
            Self::Trumpet(_)
                | Self::Sada(_)
                | Self::Retrieval { .. }
                | Self::Scrapper(_)
                | Self::Pokegear
        )
    }
}

fn attach_target(item: Item, slot: usize, card: &Card) -> bool {
    match item {
        Item::Trumpet => slot > 0 && card.stats().element == Element::Colorless,
        Item::Sada => card.stats().ancient,
        _ => false,
    }
}

impl Game<'_> {
    pub(super) fn item_actions(&self, item: Item, hand: usize, out: &mut Vec<Action>) {
        let p = &self.seats[self.actor];
        let q = &self.seats[1 - self.actor];
        let cards = &self.catalog.cards;
        let has_basic = || {
            p.discard
                .iter()
                .any(|&id| matches!(cards[id].kind, Kind::Energy(_)))
        };
        let mut push = |target, source| {
            out.push(Action::Play {
                hand,
                target,
                source,
                energy: 0,
            })
        };
        let playable = match item {
            Item::Program(card) => self.can_play_program(card),
            Item::Briar => q.prizes.len() == 2,
            Item::Karate => true,
            Item::Scrapper => self.seats.iter().enumerate().any(|(owner, p)| {
                p.field.iter().enumerate().any(|(j, u)| {
                    u.tool.is_some()
                        && (owner == self.actor || !self.trainer_protected(owner, j, false))
                })
            }),
            Item::Trumpet | Item::Sada => {
                (item != Item::Trumpet || self.has_tera(self.actor))
                    && has_basic()
                    && p.field
                        .iter()
                        .enumerate()
                        .any(|(j, u)| attach_target(item, j, &cards[u.top()]))
            }
            Item::Retrieval => {
                if has_basic() && !self.recovery_locked(self.actor) {
                    // The trainer itself has already left the hand when play_item runs.
                    let mut seen = std::collections::HashSet::new();
                    for i in 0..p.hand.len() {
                        for j in i + 1..p.hand.len() {
                            if i == hand || j == hand {
                                continue;
                            }
                            let mut pair = [p.hand[i], p.hand[j]];
                            pair.sort_unstable();
                            if seen.insert(pair) {
                                push(i - usize::from(i > hand), j - usize::from(j > hand));
                            }
                        }
                    }
                }
                return;
            }
            Item::Trolley => !p.deck.is_empty() && p.field.len() < self.capacity(self.actor),
            // Matching cards in an unsearched deck cannot affect playability.
            _ => !p.deck.is_empty(),
        };
        if playable {
            push(0, 0)
        }
    }

    pub(super) fn play_item(&mut self, item: Item, target: usize, source: usize, _energy: usize) {
        let s = match item {
            Item::Program(_) => unreachable!("Handled before discarding the trainer"),
            Item::Briar => {
                self.briar = true;
                return;
            }
            Item::Karate => {
                self.karate = true;
                return;
            }
            Item::Retrieval => {
                let p = &mut self.seats[self.actor];
                let eligible = p.discard.len();
                p.discard.push(p.hand.remove(source));
                p.discard.push(p.hand.remove(target));
                Selection::Retrieval { left: 4, eligible }
            }
            Item::Trumpet => Selection::Trumpet(None),
            Item::Sada => Selection::Sada(None),
            Item::Crispin => Selection::CrispinHand,
            Item::Scrapper => Selection::Scrapper(2),
            Item::Pokegear => Selection::Pokegear,
            Item::Pro => Selection::Pro(0),
            Item::Colress => Selection::ColressStadium,
            Item::Codebreaking => Selection::Codebreaking { second: false },
            Item::Orb => Selection::Orb,
            // Simultaneous placement: a Tera found during this search cannot
            // extend the number of spaces available to this same effect.
            Item::Trolley => {
                Selection::Trolley(self.capacity(self.actor) - self.seats[self.actor].field.len())
            }
        };
        self.defer(Pending::Item(s));
    }

    pub(super) fn item_private(&self, s: Selection) -> Vec<usize> {
        if let Selection::Program(step) = s {
            return self.program_view(step);
        }
        let deck = &self.seats[self.actor].deck;
        if s == Selection::Pokegear {
            return deck.iter().rev().take(7).copied().collect();
        }
        if !s.full_search() {
            return vec![];
        }
        let reserved = usize::from(s == Selection::Codebreaking { second: true });
        let mut ids = deck[..deck.len() - reserved].to_vec();
        ids.sort_unstable();
        ids
    }

    pub(super) fn item_choices(&self, s: Selection) -> Vec<Action> {
        if let Selection::Program(step) = s {
            return self.program_options(step);
        }
        use Selection::*;
        let p = &self.seats[self.actor];
        let cards = &self.catalog.cards;
        let mut out = vec![];
        let mut add = |slot, index| out.push(Action::Resolve { slot, index });
        match s {
            Scrapper(_) => {
                for (owner, seat) in self.seats.iter().enumerate() {
                    for (j, u) in seat.field.iter().enumerate() {
                        if owner != self.actor && self.trainer_protected(owner, j, false) {
                            continue;
                        }
                        // Preserve the old single-tool action IDs 0 and 1.
                        for (tool, _) in u.tools().enumerate() {
                            add(j, owner + 2 * tool)
                        }
                    }
                }
            }
            Trumpet(previous) | Sada(previous) => {
                let item = if matches!(s, Sada(_)) {
                    Item::Sada
                } else {
                    Item::Trumpet
                };
                for (j, u) in p.field.iter().enumerate() {
                    if previous == Some(j) || !attach_target(item, j, &cards[u.top()]) {
                        continue;
                    }
                    for (i, &id) in p.discard.iter().enumerate() {
                        if matches!(cards[id].kind, Kind::Energy(_))
                            && !p.discard[..i].contains(&id)
                        {
                            add(j, i);
                        }
                    }
                }
            }
            Retrieval { eligible, .. } => {
                // The eligible prefix shrinks with each recovery. Energy cards
                // just discarded to pay for Retrieval stay beyond that prefix.
                for (i, &id) in p.discard[..eligible].iter().enumerate() {
                    if matches!(cards[id].kind, Kind::Energy(_)) && !p.discard[..i].contains(&id) {
                        add(0, i);
                    }
                }
            }
            Pokegear => {
                for (i, id) in self.item_private(s).into_iter().enumerate() {
                    if Trainer::FindSupporter.accepts(&cards[id]) {
                        add(0, i);
                    }
                }
            }
            _ => {
                let mut ids = self.item_private(s);
                ids.dedup();
                for id in ids {
                    let c = &cards[id];
                    let accepts = match s {
                        CrispinHand => matches!(c.kind, Kind::Energy(_)),
                        CrispinAttach(first) => {
                            if matches!(c.kind,Kind::Energy(e) if e!=first) {
                                for j in 0..p.field.len() {
                                    add(j, id);
                                }
                            }
                            continue;
                        }
                        Pro(mask) => matches!(c.kind,Kind::Energy(e) if mask & (1 << (e as u8))==0),
                        ColressStadium => Trainer::FindStadium.accepts(c),
                        ColressEnergy => Trainer::FindEnergy.accepts(c),
                        Trolley(_) => c.basic(),
                        Orb => matches!(&c.kind,Kind::Pokemon(stats) if stats.tera),
                        Codebreaking { .. } => true,
                        _ => unreachable!(),
                    };
                    if accepts {
                        add(0, id);
                    }
                }
            }
        }
        // A public "up to" selection needs at least one valid target. Searches
        // for a particular trait may fail, but Codebreaking has no such trait.
        if out.is_empty()
            || !matches!(
                s,
                Scrapper(2)
                    | Trumpet(None)
                    | Sada(None)
                    | Retrieval { left: 4, .. }
                    | Codebreaking { .. }
            )
        {
            out.push(Action::Skip);
        }
        out
    }

    pub(super) fn item_select(&mut self, s: Selection, choice: Option<(usize, usize)>) {
        if let Selection::Program(step) = s {
            return self.program_pick(step, choice);
        }
        use Selection::*;
        let p = &mut self.seats[self.actor];
        let cards = &self.catalog.cards;
        let mut next = None;
        if let Some((slot, index)) = choice {
            match s {
                Scrapper(left) => {
                    let owner = &mut self.seats[index % 2];
                    owner.discard.push(owner.field[slot].remove_tool(index / 2));
                    if left > 1 {
                        next = Some(Scrapper(left - 1));
                    }
                }
                Trumpet(previous) | Sada(previous) => {
                    p.field[slot].energy.push(p.discard.remove(index));
                    if previous.is_none() {
                        next = Some(if matches!(s, Sada(_)) {
                            Sada(Some(slot))
                        } else {
                            Trumpet(Some(slot))
                        });
                    }
                }
                Retrieval { left, eligible } => {
                    let id = p.discard.remove(index);
                    p.hand.push(id);
                    p.public_picks.push(id);
                    if left > 1 {
                        next = Some(Retrieval {
                            left: left - 1,
                            eligible: eligible - 1,
                        });
                    }
                }
                Pokegear => {
                    let id = p.deck.remove(p.deck.len() - 1 - index);
                    p.hand.push(id);
                    p.public_picks.push(id);
                }
                Codebreaking { second } => {
                    // Select in draw order. Park the first choice in the last
                    // deck slot, outside the eligible prefix for the next pick.
                    let i = p.deck.iter().position(|&id| id == index).unwrap();
                    let selected = p.deck.remove(i);
                    if second {
                        let first = p.deck.pop().unwrap();
                        p.deck.shuffle(&mut self.rng);
                        p.deck.extend([selected, first]);
                    } else {
                        p.deck.push(selected);
                        if p.deck.len() > 1 {
                            next = Some(Codebreaking { second: true });
                        }
                    }
                }
                _ => {
                    let i = p.deck.iter().position(|&id| id == index).unwrap();
                    let id = p.deck.remove(i);
                    match s {
                        Trolley(left) => {
                            p.field.push(Unit::new(id, self.turn));
                            if left > 1 {
                                next = Some(Trolley(left - 1));
                            }
                        }
                        CrispinAttach(_) => p.field[slot].energy.push(id),
                        _ => {
                            p.hand.push(id);
                            p.public_picks.push(id);
                            next = match s {
                                CrispinHand => Some(CrispinAttach(cards[id].energy())),
                                Pro(mask) => Some(Pro(mask | 1 << (cards[id].energy() as u8))),
                                _ => None,
                            };
                        }
                    }
                    if p.deck.is_empty() {
                        next = None;
                    }
                }
            }
        }
        if s == ColressStadium && !self.seats[self.actor].deck.is_empty() {
            next = Some(ColressEnergy);
        }
        if let Some(stage) = next {
            self.defer(Pending::Item(stage));
            return;
        }
        let p = &mut self.seats[self.actor];
        if matches!(s, Sada(Some(_))) {
            p.draw(3);
        }
        if (s.full_search() && !matches!(s, Codebreaking { .. })) || s == Pokegear {
            p.deck.shuffle(&mut self.rng);
        }
        // In particular, loss of an HP-boosting Tool is assessed after all
        // selected Tools have left play, including simultaneous Knock Outs.
        self.settle_main();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) use crate::game::tests::{act as step, resolve as pick, zh_catalog as catalog};
    use crate::game::tests::{active_game, choose, zh_fire};

    pub(super) fn id(name: &str) -> Id {
        catalog()
            .cards
            .iter()
            .position(|c| c.name == name)
            .unwrap_or_else(|| panic!("missing card: {name}"))
    }
    pub(super) fn setup(name: &str) -> Game<'static> {
        let mut g = active_game(catalog(), &zh_fire(), 77, [id("梦幻ex"); 2]);
        g.seats[0].hand.push(id(name));
        g
    }
    pub(super) fn play(g: &mut Game<'_>) {
        choose(g, |a| matches!(a, Action::Play { .. }));
    }
    pub(super) fn no_play(g: &Game<'_>) {
        assert!(!g.legal().iter().any(|a| matches!(a, Action::Play { .. })));
    }

    #[test]
    fn crispin_takes_one_first_then_attaches_a_different_type() {
        let mut g = setup("赤松");
        let fire = id("基本火能量");
        let water = id("基本水能量");
        g.seats[0].deck = vec![fire, water, fire, id("薄雾能量")];
        play(&mut g);
        assert!(g.supported);
        pick(&mut g, 0, fire);
        assert_eq!(g.seats[0].hand, [fire]);
        assert_eq!(
            g.legal(),
            [
                Action::Resolve {
                    slot: 0,
                    index: water
                },
                Action::Skip
            ]
        );
        let mut one = g.clone();
        step(&mut one, Action::Skip);
        assert!(one.seats[0].field[0].energy.is_empty());
        pick(&mut g, 0, water);
        assert_eq!(g.seats[0].field[0].energy, [water]);
        assert!(!g.attached);
        assert_eq!(g.seats[0].public_picks, [fire]);
    }

    #[test]
    fn pro_searches_by_type_and_has_ace_limit() {
        let mut g = setup("能量输送PRO");
        let fire = id("基本火能量");
        let water = id("基本水能量");
        assert!(catalog().cards[g.seats[0].hand[0]].ace());
        g.seats[0].deck = vec![fire, water, fire, id("薄雾能量")];
        play(&mut g);
        pick(&mut g, 0, fire);
        assert_eq!(
            g.legal(),
            [
                Action::Resolve {
                    slot: 0,
                    index: water
                },
                Action::Skip
            ]
        );
        pick(&mut g, 0, water);
        assert_eq!(g.legal(), [Action::Skip]);
        step(&mut g, Action::Skip);
        assert_eq!(g.seats[0].public_picks, [fire, water]);
    }

    #[test]
    fn retrieval_excludes_payment_even_with_matching_copies() {
        let mut g = setup("超级能量回收");
        let fire = id("基本火能量");
        let water = id("基本水能量");
        g.seats[0].hand.insert(0, fire);
        g.seats[0].hand.push(water);
        no_play(&g);
        g.seats[0].discard = vec![id("薄雾能量"), fire, fire];
        play(&mut g);
        assert!(g.seats[0].hand.is_empty());
        assert_eq!(g.legal(), [Action::Resolve { slot: 0, index: 1 }]);
        pick(&mut g, 0, 1);
        pick(&mut g, 0, 1);
        assert_eq!(g.legal(), [Action::Skip]);
        step(&mut g, Action::Skip);
        assert_eq!(g.seats[0].hand, [fire, fire]);
        assert_eq!(
            g.seats[0].discard,
            [id("薄雾能量"), water, fire, id("超级能量回收")]
        );
    }

    #[test]
    fn codebreaking_keeps_both_private_and_orders_the_next_two_draws() {
        let mut g = setup("暗码迷的解读");
        let a = id("基本草能量");
        let b = id("基本火能量");
        g.seats[0].deck = vec![a, id("伤药"), b, id("薄雾能量")];
        let mut reversed = g.clone();
        reversed.seats[0].deck.reverse();
        play(&mut reversed);
        play(&mut g);
        assert_eq!(reversed.observe().visible_top, g.observe().visible_top);
        assert_eq!(reversed.legal(), g.legal());
        assert!(!g.legal().contains(&Action::Skip));
        pick(&mut g, 0, b);
        assert!(!g.observe().visible_top.contains(&b));
        pick(&mut g, 0, a);
        assert!(g.observe().visible_top.is_empty());
        assert!(g.seats[0].public_picks.is_empty());
        g.seats[0].draw(2);
        assert_eq!(g.seats[0].hand, [b, a]);
    }

    #[test]
    fn pokegear_can_only_take_a_supporter_from_the_top_seven() {
        let mut g = setup("宝可装置3.0");
        let fire = id("基本火能量");
        let found = id("赤松");
        g.seats[0].deck = vec![id("派帕"), fire, fire, fire, fire, fire, found, id("伤药")];
        play(&mut g);
        assert_eq!(
            g.observe().visible_top,
            [id("伤药"), found, fire, fire, fire, fire, fire]
        );
        assert_eq!(
            g.legal(),
            [Action::Resolve { slot: 0, index: 1 }, Action::Skip]
        );
        pick(&mut g, 0, 1);
        assert_eq!(g.seats[0].public_picks, [found]);
        assert_eq!(g.seats[0].deck.len(), 7);
        assert!(!g.supported);
    }

    #[test]
    fn sada_needs_ancient_and_discard_then_draws_after_last_attachment() {
        let mut g = setup("奥琳博士的气魄");
        let fire = id("基本火能量");
        g.seats[0].discard = vec![fire, fire];
        no_play(&g);
        g.seats[0].field = vec![Unit::new(id("猛恶菇"), 0); 2];
        let mut empty = g.clone();
        empty.seats[0].discard = vec![id("薄雾能量")];
        no_play(&empty);
        play(&mut g);
        assert!(!g.legal().contains(&Action::Skip));
        pick(&mut g, 0, 0);
        assert_eq!(g.seats[0].hand.len(), 0);
        assert_eq!(
            g.legal(),
            [Action::Resolve { slot: 1, index: 0 }, Action::Skip]
        );
        let mut one = g.clone();
        step(&mut one, Action::Skip);
        assert_eq!(one.seats[0].hand.len(), 3);
        pick(&mut g, 1, 0);
        assert_eq!(g.seats[0].hand.len(), 3);
        assert!(!g.attached);
    }

    #[test]
    fn trumpet_requires_tera_and_distinct_colorless_bench_targets() {
        let mut g = setup("玻璃喇叭");
        let basic = catalog()
            .cards
            .iter()
            .position(|c| c.basic() && c.stats().element == Element::Colorless && !c.stats().tera)
            .unwrap();
        g.seats[0].field = vec![Unit::new(basic, 0); 3];
        g.seats[0].discard = vec![id("基本水能量"); 2];
        no_play(&g);
        g.seats[0].field.push(Unit::new(id("厄诡椪 碧草面具ex"), 0));
        play(&mut g);
        assert_eq!(
            g.legal(),
            [
                Action::Resolve { slot: 1, index: 0 },
                Action::Resolve { slot: 2, index: 0 }
            ]
        );
        pick(&mut g, 2, 0);
        pick(&mut g, 1, 0);
        for u in &g.seats[0].field[1..3] {
            assert_eq!(u.energy, [id("基本水能量")]);
        }
    }

    #[test]
    fn scrapper_does_not_resolve_knockout_until_both_tools_removed() {
        let mut g = setup("道具拆除器");
        no_play(&g);
        g.seats[0].field[0].tool = Some(id("气球"));
        g.seats[1].field[0].damage = g.hp(1, 0);
        g.seats[1].field[0].tool = Some(id("勇气护符"));
        play(&mut g);
        pick(&mut g, 0, 1);
        assert!(g.outcome().is_none());
        pick(&mut g, 0, 0);
        assert!(g.seats[0].discard.contains(&id("气球")));
        assert!(g.seats[1].discard.contains(&id("勇气护符")));
        assert_eq!(g.outcome().unwrap().winner, Some(0));
    }

    #[test]
    fn trolley_uses_original_capacity_and_orb_only_finds_tera() {
        let mut g = setup("贵重推车");
        let tera = id("厄诡椪 碧草面具ex");
        let other = id("梦幻ex");
        g.stadium = Some((0, id("零之大空洞")));
        g.seats[0].field = vec![Unit::new(other, 0); 5];
        g.seats[0].deck = vec![tera, other, tera];
        assert!(catalog().cards[g.seats[0].hand[0]].ace());
        play(&mut g);
        pick(&mut g, 0, tera);
        assert_eq!(g.phase, Phase::Main);
        assert_eq!(g.capacity(0), 9);
        assert_eq!(g.seats[0].field.len(), 6);
        g.seats[0].hand.push(id("太晶珠"));
        play(&mut g);
        assert_eq!(
            g.legal(),
            [
                Action::Resolve {
                    slot: 0,
                    index: tera
                },
                Action::Skip
            ]
        );
        pick(&mut g, 0, tera);
        assert_eq!(g.seats[0].public_picks, [tera]);
    }

    #[test]
    fn colress_allows_special_energy_even_when_stadium_is_skipped() {
        let mut g = setup("阿克罗玛的执念");
        let stadium = id("零之大空洞");
        let energy = id("薄雾能量");
        g.seats[0].deck = vec![stadium, energy];
        play(&mut g);
        let mut both = g.clone();
        pick(&mut both, 0, stadium);
        pick(&mut both, 0, energy);
        assert_eq!(both.seats[0].public_picks, [stadium, energy]);
        step(&mut g, Action::Skip);
        pick(&mut g, 0, energy);
        assert_eq!(g.seats[0].public_picks, [energy]);
    }

    #[test]
    fn briar_checks_opponents_prizes_and_an_active_tera_damage_knockout() {
        let mut g = setup("白蕾雅");
        no_play(&g);
        g.seats[1].prizes.truncate(2);
        g.seats[0].field[0] = Unit::new(id("厄诡椪 碧草面具ex"), 0);
        g.seats[0].field[0].energy = vec![id("基本草能量"); 3];
        g.seats[1].field[0].damage = 80;
        play(&mut g);
        assert!(g.briar && g.supported);
        let attack = Action::Attack {
            attack: 0,
            discard: vec![],
        };
        let mut non_tera = g.clone();
        non_tera.seats[0].field[0].stack[0] = id("吉雉鸡ex");
        step(&mut non_tera, attack.clone());
        pick(&mut non_tera, 0, 0);
        assert_eq!(non_tera.seats[0].prizes.len(), 4);
        step(&mut g, attack);
        assert_eq!(g.seats[0].prizes.len(), 3);
    }

    #[test]
    fn karate_bonuses_only_active_ex_damage_and_expires_next_turn() {
        let mut g = setup("空手道王的修炼");
        g.seats[0].field[0] = Unit::new(id("吉雉鸡ex"), 0);
        g.seats[0].field[0].energy = vec![id("基本草能量"); 3];
        g.seats[1].field[0] = Unit::new(id("吉雉鸡ex"), 0);
        g.seats[1].field.push(Unit::new(id("梦幻ex"), 0));
        play(&mut g);
        assert!(g.karate && g.supported);
        step(
            &mut g,
            Action::Attack {
                attack: 0,
                discard: vec![],
            },
        );
        let mut bench = g.clone();
        pick(&mut bench, 1, 0);
        assert_eq!(bench.seats[1].field[1].damage, 100);
        pick(&mut g, 0, 0);
        assert_eq!(g.seats[1].field[0].damage, 140);
        assert!(!g.karate);
    }
}
