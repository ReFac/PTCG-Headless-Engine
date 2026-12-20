//! Deterministic teaching decks for the local active card pool. These are
//! ordinary legal lists, with no hand conditioning or changes to the rules.
//! A partner being available does not guarantee its effect fires in a game.
use cardlab::{
    cards::{Card, Condition, Effect, Element, Kind, Stats, Trainer},
    game::{
        borrow::Invocation,
        calculation::{Gate, Metric, Rule},
        items::{program::Instruction, Item},
    },
    links::Link,
    mechanics::{Power, Stadium, Tool},
    special::{Holder, Special},
    Catalog, Deck,
};

/// Focus is a local Catalog::cards index. Do not transfer indices across regions.
pub fn focus(c: &Catalog, id: usize) -> Result<Deck, String> {
    let card = c
        .cards
        .get(id)
        .ok_or_else(|| format!("unknown card index {id}"))?;
    let mut plan = Plan {
        cards: &c.cards,
        start: id,
        entries: Vec::new(),
        colors: Vec::new(),
        count: 0,
    };
    plan.line(id, 4)?;
    plan.partners(card);
    plan.complete();
    let deck = plan.finish()?;
    c.validate(&deck).map_err(|e| format!("{}: {e}", card.id))?;
    Ok(deck)
}

struct Plan<'a> {
    cards: &'a [Card],
    start: usize,
    entries: Vec<(usize, usize)>,
    colors: Vec<Element>,
    count: usize,
}
fn has_power(c: &Card, power: Power) -> bool {
    matches!(&c.kind,Kind::Pokemon(s) if s.power==Some(power))
}
fn rocket(c: &Card) -> bool {
    c.name.contains("火箭队") || c.name.contains("Team Rocket")
}
impl Plan<'_> {
    fn color(&mut self, e: Element) {
        if !matches!(e, Element::Colorless | Element::Dragon) && !self.colors.contains(&e) {
            self.colors.push(e);
        }
    }
    fn used(&self, c: &Card) -> bool {
        self.entries
            .iter()
            .any(|&(id, _)| self.cards[id].name == c.name)
    }
    fn push(&mut self, id: usize, n: usize) {
        self.entries.push((id, n));
        self.count += n;
    }
    // Focus is inserted first. Subsequent lines reuse existing pre-evolutions
    // by printed name without substituting another version for the focus.
    fn line(&mut self, id: usize, n: usize) -> Result<(), String> {
        let cards = self.cards;
        let card = &cards[id];
        if self.used(card) {
            return Ok(());
        }
        if card.stadium_half.is_some() {
            let partner = cards
                .iter()
                .position(|x| card.pairs_with(x) || x.pairs_with(card))
                .ok_or_else(|| format!("missing stadium half for {}", card.id))?;
            self.push(id, 2);
            self.push(partner, 2);
            return Ok(());
        }
        let mut line = vec![id];
        let mut current = card;
        while let Kind::Pokemon(s) = &current.kind {
            let Some(parent) = &s.evolves_from else { break };
            let prev = cards
                .iter()
                .position(|x| {
                    &x.name == parent && (x.field_basic() || matches!(x.kind, Kind::Pokemon(_)))
                })
                .ok_or_else(|| format!("{} requires {parent}", current.id))?;
            if line.contains(&prev) {
                return Err(format!("evolution cycle at {parent}"));
            }
            current = &cards[prev];
            if self.used(current) {
                break;
            }
            line.push(prev);
        }
        // Keep space for basic Energy and avoid orphaned partial lines.
        let n = if card.ace() {
            1
        } else {
            n.min((46 - self.count) / line.len())
        };
        if n == 0 {
            return Ok(());
        }
        for i in line {
            self.push(i, n);
            if let Kind::Pokemon(s) = &cards[i].kind {
                for e in s.attacks.iter().flat_map(|a| &a.cost) {
                    self.color(*e)
                }
                if self.colors.is_empty() {
                    self.color(s.element)
                }
            }
        }
        Ok(())
    }
    // A rotating start avoids using the very same supporting Basics in every
    // deck. Only the focus can be an ACE SPEC.
    fn add(&mut self, n: usize, test: impl Fn(&Card) -> bool) {
        if self.count >= 44 {
            return;
        }
        let start = (self.start * 97 + self.entries.len() * 53) % self.cards.len();
        let id = (start..self.cards.len()).chain(0..start).find(|&i| {
            let c = &self.cards[i];
            test(c) && !c.ace() && !self.used(c)
        });
        if let Some(i) = id {
            // Remaining partners are optional when absent from a locale.
            let _ = self.line(i, n);
        }
    }
    fn named(&mut self, names: &[&str]) {
        self.add(3, |c| names.contains(&c.name.as_str()));
    }
    fn pokemon(&mut self, pred: impl Fn(&Stats) -> bool) {
        self.add(3,|c|matches!(&c.kind,Kind::Pokemon(s) if pred(s) && s.power!=Some(Power::Link(Link::HeroSpirit))));
    }
    fn basic(&mut self, e: Element) {
        self.color(e);
        self.pokemon(|s| s.printed_basic && s.element == e);
    }
    fn team(&mut self, zh: &str, en: &str) {
        self.add(4, |c| {
            c.basic()
                && (c.name.starts_with(zh)
                    || c.name
                        .strip_prefix(en)
                        .is_some_and(|rest| rest.starts_with("'s ") || rest.starts_with("’s ")))
        });
    }
    fn trainer(&mut self, t: Trainer, n: usize) {
        self.add(n, |c| matches!(c.kind,Kind::Trainer(x) if x==t))
    }
    fn rocket_support(&mut self) {
        self.add(3, |c| rocket(c) && Trainer::FindSupporter.accepts(c));
    }
    fn partners(&mut self, c: &Card) {
        use Element::*;
        use Kind::{Special as S, Stadium as V, Tool as Gear, Trainer as T};
        match &c.kind {
            Kind::Pokemon(s) => {
                self.ability(s.power);
                for attack in &s.attacks {
                    self.attack(attack.effect)
                }
            }
            T(Trainer::Relic(_)) => self.add(
                4,
                |p| matches!(&p.kind,Kind::Pokemon(s) if s.evolves_from.as_ref()==Some(&c.name)),
            ),
            T(Trainer::Extra(Item::Program(i))) => self.program(*i),
            T(Trainer::Extra(Item::Trumpet)) => {
                self.basic(Colorless);
                self.pokemon(|s| s.tera);
            }
            T(Trainer::Extra(Item::Sada)) | Gear(Tool::Ancient) => self.pokemon(|s| s.ancient),
            Gear(Tool::Future) => self.pokemon(|s| s.future),
            T(Trainer::Extra(Item::Orb | Item::Briar))
            | Gear(Tool::Crystal)
            | V(Stadium::Cavern) => self.pokemon(|s| s.tera),
            T(Trainer::Extra(Item::Crispin)) => {
                self.color(Grass);
                self.color(Fire)
            }
            T(Trainer::Extra(Item::Pro)) => self.colors.extend([
                Grass, Fire, Water, Lightning, Psychic, Fighting, Darkness, Metal,
            ]),
            T(Trainer::Ariana | Trainer::Petrel)
            | Gear(Tool::Hypnotizer)
            | V(Stadium::Factory | Stadium::Watch)
            | S(Special::Rocket) => {
                self.add(4, |x| {
                    x.basic() && rocket(x) && Holder::new(x, false).allows(c)
                });
                self.rocket_support();
            }
            T(Trainer::Hilda) => self.add(3, |x| {
                matches!(x.kind, S(_)) && !matches!(x.kind, S(Special::Rocket))
            }),
            T(t @ (Trainer::FindEx | Trainer::Poffin | Trainer::PokePad)) => {
                self.add(4, |c| t.accepts(c))
            }
            Gear(Tool::HopBand) | V(Stadium::Postwick) => self.team("赫普的", "Hop"),
            Gear(Tool::CynthiaWeight) => self.team("竹兰的", "Cynthia"),
            Gear(Tool::Pearl) => self.team("莉莉艾的", "Lillie"),
            Gear(Tool::LightBall) => self.named(&["皮卡丘ex", "Pikachu ex"]),
            Gear(Tool::CoreMemory) => self.named(&["Mega Zygarde ex"]),
            Gear(Tool::RayCap) => self.named(&["Mega Rayquaza ex"]),
            Gear(Tool::Fluorite) => self.colors.extend([Grass, Water, Psychic]),
            Gear(Tool::Mochi) | V(Stadium::Jungle) => {
                self.pokemon(|s| s.power == Some(Power::Poison))
            }
            V(Stadium::Gym) => self.team("玛俐的", "Marnie"),
            V(Stadium::Granite) => self.team("大吾的", "Steven"),
            V(Stadium::Castle) => self.team("N的", "N"),
            V(Stadium::Ange) => {
                self.add(4, |x| matches!(x.kind, V(Stadium::Prism)));
                self.named(&["Mega Floette ex"]);
            }
            V(Stadium::Paradise) => self.named(&["可达鸭", "Psyduck"]),
            V(Stadium::Festival) => {
                self.pokemon(|s| s.power == Some(Power::Link(Link::FestivalLead)))
            }
            V(Stadium::Quarry) => self.add(4, |x| x.relic().is_some()),
            V(Stadium::VitalForest) => self.pokemon(|s| s.element == Grass && !s.printed_basic),
            S(Special::Reversal) => self.pokemon(|s| !s.printed_basic && !s.has_rule_box),
            S(Special::Growing) => self.basic(Grass),
            S(Special::Rocky) => self.basic(Fighting),
            S(Special::Telepathic) | V(Stadium::MoonlitHill) => self.basic(Psychic),
            S(Special::Bubbly) | V(Stadium::Surfing) => self.basic(Water),
            S(Special::Magnetic) | V(Stadium::Metal) => self.basic(Metal),
            S(Special::Nitro) => self.basic(Fire),
            S(Special::Shadowy) => self.basic(Darkness),
            S(Special::Voltaic) | V(Stadium::City) | T(Trainer::Generator) => self.basic(Lightning),
            Kind::Energy(e) => self.basic(*e),
            _ => {}
        }
    }
    fn ability(&mut self, power: Option<Power>) {
        use Element::*;
        use Link::*;
        match power {
            Some(Power::Link(HeroSpirit | ZeroToHero)) => {
                self.add(4, |c| has_power(c, Power::Link(ZeroToHero)));
                self.add(4, |c| has_power(c, Power::Link(HeroSpirit)));
                self.trainer(Trainer::Switch, 4);
                self.trainer(Trainer::Judge, 3);
                self.pokemon(|s| {
                    s.printed_basic
                        && s.element == Water
                        && s.retreat <= 1
                        && s.attacks.iter().any(|a| a.damage > 0 && a.cost.len() == 1)
                });
            }
            Some(Power::Link(Trio)) => {
                for pair in [
                    ["火焰鸟", "Moltres"],
                    ["闪电鸟", "Zapdos"],
                    ["急冻鸟", "Articuno"],
                ] {
                    self.named(&pair)
                }
            }
            Some(Power::Link(IncarnateSolidarity)) => {
                for pair in [
                    ["龙卷云", "Tornadus"],
                    ["雷电云", "Thundurus"],
                    ["土地云", "Landorus"],
                    ["眷恋云", "Enamorus"],
                ] {
                    self.named(&pair)
                }
            }
            Some(Power::Link(MonkeyTrio)) => {
                for pair in [
                    ["花椰猿", "Simisage"],
                    ["爆香猿", "Simisear"],
                    ["冷水猿", "Simipour"],
                ] {
                    self.named(&pair)
                }
            }
            Some(Power::Link(PartnerEvolution)) => {
                self.named(&["盖盖虫", "Karrablast"]);
                self.named(&["小嘴蜗", "Shelmet"]);
            }
            Some(Power::Link(TripleWeakness)) => self.named(&["电萤虫", "Volbeat"]),
            Some(Power::Link(Cycle | NewMoon)) => {
                self.named(&["太阳岩", "Solrock"]);
                self.color(Fighting)
            }
            Some(Power::Link(PrepWork)) => self.named(&["海岱", "Kofu"]),
            Some(Power::Link(FestivalLead)) => {
                self.add(4, |c| matches!(c.kind, Kind::Stadium(Stadium::Festival)))
            }
            Some(Power::Link(DualCore)) => {
                self.add(4, |c| matches!(c.kind, Kind::Tool(Tool::Future)))
            }
            Some(Power::Link(CynthiaBoost | FindCynthia)) => self.team("竹兰的", "Cynthia"),
            Some(Power::Link(HopBoost)) => self.team("赫普的", "Hop"),
            Some(Power::Link(StevenArmor)) => self.team("大吾的", "Steven"),
            Some(Power::Marnie) => self.team("玛俐的", "Marnie"),
            Some(Power::MoveDamage | Power::Link(DarkPower)) => self.color(Darkness),
            Some(Power::Embrace | Power::Link(PsychicRetreat | PsyDraw)) => self.color(Psychic),
            Some(Power::Link(RockHeal | StoneArms)) => self.color(Fighting),
            Some(Power::Link(MetalArmor | MetalMaker)) => self.color(Metal),
            Some(Power::Link(WaterRetreat | WaterFlow)) => self.color(Water),
            Some(Power::Motor | Power::Magnet | Power::Link(ElectricFlow | Dynamo)) => {
                self.color(Lightning)
            }
            Some(Power::Infernal | Power::Link(FireFlow)) => self.color(Fire),
            _ => {}
        }
    }
    fn attack(&mut self, effect: Effect) {
        use Metric as M;
        let Effect::Calculated(rule) = effect else {
            return;
        };
        match rule {
            Rule::Require(Gate::Lake) => {
                self.named(&["由克希", "Uxie"]);
                self.named(&["亚克诺姆", "Azelf"]);
            }
            Rule::Invoke(Invocation::TeamN) => self.team("N的", "N"),
            Rule::Invoke(Invocation::Tera) => self.pokemon(|s| s.tera),
            Rule::Bonus(m, _) => match m {
                M::Rosa | M::Emma | M::Giovanni | M::Erika | M::Tulip | M::EthanDiscard => {
                    let partner = match m {
                        M::Rosa => Instruction::Rosa,
                        M::Emma => Instruction::Emma,
                        M::Giovanni => Instruction::Boss,
                        M::Erika => Instruction::Erika,
                        M::Tulip => Instruction::Tulip,
                        _ => Instruction::Ethan,
                    };
                    self.trainer(Trainer::Extra(Item::Program(partner)), 4);
                }
                M::Sushi => self.named(&["米立龙", "Tatsugiri"]),
                M::Family => self.named(&["一家鼠", "Maushold"]),
                M::RocketPlayed | M::RocketDiscard => self.rocket_support(),
                M::RocketAttached => {
                    self.add(4, |c| matches!(c.kind, Kind::Special(Special::Rocket)))
                }
                M::Legendary => self.add(4, |c| c.stadium_half.is_some()),
                M::Shadowy => self.add(4, |c| matches!(c.kind, Kind::Special(Special::Shadowy))),
                M::DarkEvolution => self.pokemon(|s| s.stage2 && s.element == Element::Darkness),
                M::Fossils => self.add(4, |c| c.relic().is_some()),
                M::Sneak => self.add(4, |c| has_power(c, Power::Link(Link::HideSneak))),
                M::King => self.add(3, |c| {
                    c.name.contains("Nidoking") || c.name.contains("尼多王")
                }),
                M::LostHop => self.team("赫普的", "Hop"),
                M::EthanLost => self.team("阿响的", "Ethan"),
                M::Cynthia => self.team("竹兰的", "Cynthia"),
                M::AncientAlly => self.pokemon(|s| s.ancient),
                M::ElectricBench => self.basic(Element::Lightning),
                M::LeafBench => self.basic(Element::Grass),
                M::HotBench => self.basic(Element::Fire),
                M::StormEmerald => {
                    self.color(Element::Lightning);
                    self.color(Element::Fire)
                }
                M::Balloon => self.add(4, |c| matches!(c.kind, Kind::Tool(Tool::Balloon))),
                _ => {}
            },
            _ => {}
        }
    }
    fn program(&mut self, i: Instruction) {
        use Element::*;
        use Instruction::*;
        match i {
            Anthea => {
                for pair in [
                    ["N的达摩狒狒", "N's Darmanitan"],
                    ["N的索罗亚克ex", "N's Zoroark ex"],
                    ["N的双倍多多冰", "N's Vanilluxe"],
                    ["N的齿轮怪", "N's Klinklang"],
                    ["N的莱希拉姆", "N's Reshiram"],
                    ["N的捷克罗姆", "N's Zekrom"],
                ] {
                    self.named(&pair)
                }
            }
            Mask => {
                for _ in 0..2 {
                    self.add(4, |c| {
                        c.basic()
                            && c.stats().prizes == 2
                            && (c.name.contains("厄诡椪") || c.name.contains("Ogerpon"))
                    });
                }
            }
            Timepiece => self.pokemon(|s| s.element == Psychic && !s.printed_basic),
            Wally | MegaSignal => self.pokemon(|s| s.prizes == 3),
            Jacinthe | Patch | Tulip => self.basic(Psychic),
            Philippe => self.basic(Metal),
            Reboot | Radar => self.pokemon(|s| s.future),
            Drum => self.pokemon(|s| s.ancient),
            Janine | Grimsley => self.basic(Darkness),
            Elixir => self.basic(Dragon),
            Canari | Clemont => self.basic(Lightning),
            Haul | Misty => self.basic(Water),
            Gong | Tarragon => self.basic(Fighting),
            Blowtorch | Firebreather | Mela => self.basic(Fire),
            Archer | Giovanni | Proton | RocketBall | Receiver => {
                for _ in 0..2 {
                    self.add(4, |c| c.basic() && rocket(c))
                }
                self.rocket_support()
            }
            Enhanced | Giacomo => {
                for special in [Special::Prism, Special::Mist, Special::Spiky] {
                    self.add(4, |x| matches!(x.kind, Kind::Special(s) if s==special));
                }
            }
            Nemona => self.add(4, |x| matches!(x.name.as_str(), "妮莫" | "Nemona")),
            Atticus => {
                self.add(4, |x| has_power(x, Power::Poison));
                self.add(3, |x| matches!(x.kind, Kind::Tool(Tool::Ancient)));
                self.pokemon(|s| {
                    s.printed_basic
                        && s.element == Darkness
                        && s.attacks.iter().any(|a| {
                            a.cost.len() == 1
                                && a.effect == Effect::Inflict(Condition::Poisoned, false)
                        })
                });
            }
            NBoost | PlanEnergy => self.team("N的", "N"),
            Ethan => {
                self.team("阿响的", "Ethan");
                self.color(Fire)
            }
            Hop => self.team("赫普的", "Hop"),
            Machine => self.add(4, |x| {
                x.name.contains("招式学习器") || x.name.contains("Technical Machine")
            }),
            Acerola | RedCard | Clavell | Stamp | Letter | Hassel => {
                self.pokemon(|s| s.printed_basic && s.hp <= 60)
            }
            _ => {}
        }
    }
    fn complete(&mut self) {
        let cards = self.cards;
        let target = &cards[self.start];
        // Supply the continuation of a Basic or a middle evolution when present.
        let mut top = target;
        for _ in 0..2 {
            if !matches!(top.kind, Kind::Pokemon(_)) {
                break;
            }
            let Some(next)=cards.iter().position(|c| matches!(&c.kind,Kind::Pokemon(s)
                if s.evolves_from.as_ref()==Some(&top.name)&&s.power!=Some(Power::Link(Link::HeroSpirit)))) else {break};
            let _ = self.line(next, 3);
            top = &cards[next];
        }
        if !self
            .entries
            .iter()
            .any(|&(i, _)| matches!(cards[i].kind, Kind::Pokemon(_)))
            || matches!(
                target.kind,
                Kind::Trainer(
                    Trainer::Candy
                        | Trainer::Jacq
                        | Trainer::Hilda
                        | Trainer::Extra(Item::Program(
                            Instruction::Dawn | Instruction::Rosa | Instruction::Aroma
                        ))
                ) | Kind::Special(Special::Ignition | Special::NeoUpper)
                    | Kind::Tool(Tool::Evolution | Tool::BigBalloon)
                    | Kind::Stadium(Stadium::GrandTree)
            )
        {
            self.pokemon(|s| s.stage2 && s.prizes == 2)
        }
        let color = self.colors.first().copied().unwrap_or(Element::Lightning);
        for _ in 0..3 {
            if self
                .entries
                .iter()
                .filter(|&&(i, _)| cards[i].basic())
                .map(|&(_, n)| n)
                .sum::<usize>()
                >= 10
            {
                break;
            }
            let before = self.count;
            self.add(4, |c| {
                c.basic() && c.stats().element == color && c.stats().hp >= 80
            });
            if self.count == before {
                self.add(4, Card::basic)
            }
        }
        self.trainer(Trainer::UltraBall, 4);
        self.trainer(Trainer::Draw3, 4);
        if self
            .entries
            .iter()
            .any(|&(i, _)| matches!(&cards[i].kind,Kind::Pokemon(s) if s.stage2))
        {
            self.trainer(Trainer::Candy, 3)
        }
        self.add(2, |c| matches!(c.kind, Kind::Tool(_)));
        self.add(2, |c| {
            matches!(c.kind, Kind::Stadium(_)) && c.stadium_half.is_none()
        });
        for (t, n) in [
            (Trainer::Switch, 3),
            (Trainer::Boss, 2),
            (Trainer::Lillie, 3),
            (Trainer::EnergySearch, 2),
            (Trainer::Stretcher, 2),
            (Trainer::Judge, 2),
            (Trainer::PokeBall, 3),
            (Trainer::Potion, 2),
        ] {
            self.trainer(t, n);
        }
    }
    fn finish(mut self) -> Result<Deck, String> {
        if self.colors.is_empty() {
            self.color(Element::Lightning)
        }
        let mut deck = Deck::new();
        for (id, n) in self.entries {
            deck.insert(self.cards[id].id.clone(), n);
        }
        let mut left = 60 - self.count;
        for (i, &color) in self.colors.iter().enumerate() {
            let e = self
                .cards
                .iter()
                .find(|c| matches!(c.kind,Kind::Energy(x) if x==color))
                .ok_or_else(|| format!("no basic Energy for {color:?}"))?;
            let n = left.div_ceil(self.colors.len() - i);
            *deck.entry(e.id.clone()).or_default() += n;
            left -= n;
        }
        Ok(deck)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_active_card_has_a_legal_focus_deck() {
        let mut total = 0;
        for region in ["zh-CN", "en"] {
            let c = Catalog::standard(region, Default::default()).unwrap();
            assert!(focus(&c, c.cards.len()).is_err());
            for (i, target) in c.cards.iter().enumerate() {
                let deck = focus(&c, i)
                    .unwrap_or_else(|e| panic!("{region} {} {}: {e}", target.id, target.name));
                c.validate(&deck).unwrap();
                total += 1;
                let count = deck[&target.id];
                if target.stadium_half.is_some() {
                    let other = c
                        .cards
                        .iter()
                        .find(|x| x.pairs_with(target) || target.pairs_with(x))
                        .unwrap();
                    assert_eq!((count, deck[&other.id]), (2, 2));
                } else if matches!(target.kind, Kind::Energy(_)) {
                    assert!(count >= 4);
                } else {
                    assert_eq!(count, if target.ace() { 1 } else { 4 });
                }
                let present: Vec<_> = deck.keys().map(|id| c.lookup(id).unwrap()).collect();
                if let Kind::Pokemon(s) = &target.kind {
                    for attack in &s.attacks {
                        for &e in &attack.cost {
                            if matches!(e, Element::Colorless | Element::Dragon) {
                                continue;
                            }
                            let available: usize = present
                                .iter()
                                .filter(|x| matches!(x.kind, Kind::Energy(t) if t == e))
                                .map(|x| deck[&x.id])
                                .sum();
                            let need = attack.cost.iter().filter(|&&t| t == e).count();
                            assert!(
                                available >= need,
                                "{region} {} {} needs {need} {e:?}, has {available}",
                                target.id,
                                attack.name
                            );
                        }
                    }
                }
                if has_power(target, Power::Link(Link::HeroSpirit)) {
                    assert!(present
                        .iter()
                        .any(|x| has_power(x, Power::Link(Link::ZeroToHero))));
                    assert!(present
                        .iter()
                        .any(|x| matches!(x.kind, Kind::Trainer(Trainer::Switch))));
                }
                if matches!(target.kind, Kind::Special(Special::Rocket)) {
                    assert!(present
                        .iter()
                        .any(|x| x.basic() && Holder::new(x, false).allows(target)));
                }
                if matches!(target.kind, Kind::Stadium(Stadium::Ange)) {
                    assert!(present
                        .iter()
                        .any(|x| matches!(x.kind, Kind::Stadium(Stadium::Prism))));
                }
                if let Kind::Trainer(Trainer::Extra(Item::Program(program))) = target.kind {
                    match program {
                        Instruction::Enhanced | Instruction::Giacomo => {
                            assert!(present.iter().any(|x| matches!(x.kind, Kind::Special(_))));
                        }
                        Instruction::Nemona => {
                            assert!(present
                                .iter()
                                .any(|x| matches!(x.name.as_str(), "妮莫" | "Nemona")));
                        }
                        Instruction::Atticus => {
                            assert!(present.iter().any(|x| has_power(x, Power::Poison)));
                            assert!(present
                                .iter()
                                .any(|x| matches!(x.kind, Kind::Tool(Tool::Ancient))));
                        }
                        _ => {}
                    }
                }
                if matches!(
                    target.kind,
                    Kind::Trainer(Trainer::Extra(Item::Program(Instruction::Anthea)))
                ) {
                    for name in [
                        "N's Darmanitan",
                        "N's Zoroark ex",
                        "N's Vanilluxe",
                        "N's Klinklang",
                        "N's Reshiram",
                        "N's Zekrom",
                    ] {
                        assert!(present.iter().any(|c| c.name == name), "missing {name}");
                    }
                }
                for card in &present {
                    if let Kind::Pokemon(s) = &card.kind {
                        if let Some(name) = &s.evolves_from {
                            assert!(
                                present.iter().any(|c| &c.name == name),
                                "{region} {} requires {name}",
                                card.id
                            );
                        }
                    }
                }
            }
        }
        assert_eq!(total, 4659);
    }
}
