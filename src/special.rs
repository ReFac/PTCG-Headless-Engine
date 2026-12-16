//! Continuous Energy values are evaluated on the current board. Moving, discarding
//! or evolving can change how many colored costs the remaining cards satisfy.
use crate::cards::{Card, Element, Kind};
use serde::Serialize;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum Special {
    Jet,
    Luminous,
    Enriching,
    Mist,
    NeoUpper,
    Spiky,
    Boomerang,
    Legacy,
    Medical,
    Therapy,
    Prism,
    Reversal,
    Rocket,
    Ignition,
    Growing,
    Rocky,
    Telepathic,
    Bubbly,
    Magnetic,
    Nitro,
    Shadowy,
    Voltaic,
}

impl Special {
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "棱镜能量" | "Prism Energy" => Self::Prism,
            "点火能量" | "Ignition Energy" => Self::Ignition,
            "逆转能量" | "Reversal Energy" => Self::Reversal,
            "火箭队能量" | "Team Rocket's Energy" | "Team Rocket’s Energy" => Self::Rocket,
            "Growing Grass Energy" => Self::Growing,
            "Rocky Fighting Energy" => Self::Rocky,
            "Telepathic Psychic Energy" => Self::Telepathic,
            "Bubbly Water Energy" => Self::Bubbly,
            "Magnetic Metal Energy" => Self::Magnetic,
            "Nitro Fire Energy" => Self::Nitro,
            "Shadowy Darkness Energy" => Self::Shadowy,
            "Voltaic Lightning Energy" => Self::Voltaic,
            "尖钉能量" | "Spiky Energy" => Self::Spiky,
            "回力镖能量" | "Boomerang Energy" => Self::Boomerang,
            "遗赠能量" | "Legacy Energy" => Self::Legacy,
            "医疗能量" => Self::Medical,
            "治疗能量" => Self::Therapy,
            "喷射能量" | "Jet Energy" => Self::Jet,
            "夜光能量" | "Luminous Energy" => Self::Luminous,
            "富裕能量" | "Enriching Energy" => Self::Enriching,
            "薄雾能量" | "Mist Energy" => Self::Mist,
            "新冲天能量" | "Neo Upper Energy" => Self::NeoUpper,
            _ => return None,
        })
    }

    pub fn ace_spec(self) -> bool {
        matches!(self, Self::Enriching | Self::NeoUpper | Self::Legacy)
    }
}

/// Recompute this snapshot whenever the holder changes or prizes are taken.
/// Recompute supply from the current holder and public prize counts.
#[derive(Debug, Clone, Copy)]
pub struct Holder {
    basic: bool,
    stage2: bool,
    reversal: bool,
    rocket: bool,
    wild_growth: bool,
}
impl Holder {
    pub fn new(card: &Card, behind: bool) -> Self {
        let s = card.stats();
        let basic = s.evolves_from.is_none();
        Self {
            basic,
            stage2: s.stage2,
            reversal: !basic && !s.has_rule_box && behind,
            wild_growth: false,
            rocket: card.affiliation("火箭队的", "Team Rocket"),
        }
    }
    pub fn with_growth(mut self, enabled: bool) -> Self {
        self.wild_growth = enabled;
        self
    }
    pub fn allows(self, card: &Card) -> bool {
        self.rocket || !matches!(card.kind, Kind::Special(Special::Rocket))
    }
}
// Keep the original cost helper usable by clients with only a stage-2 flag.
// Full game calls always supply a Holder, including for Stage 1.
impl From<bool> for Holder {
    fn from(stage2: bool) -> Self {
        Self {
            basic: !stage2,
            stage2,
            reversal: false,
            rocket: false,
            wild_growth: false,
        }
    }
}

#[derive(Clone, Copy)]
enum Supply {
    Fixed(Element),
    Any,
    PsychicDarkness,
    Generic,
}

fn supply(card: &Card, h: Holder, lone_special: bool) -> (Supply, usize) {
    use Special::*;
    use Supply::*;
    match card.kind {
        Kind::Energy(Element::Grass) if h.wild_growth => (Fixed(Element::Grass), 2),
        Kind::Energy(e) => (Fixed(e), 1),
        Kind::Special(s) => match s {
            Legacy => (Any, 1),
            Luminous if lone_special => (Any, 1),
            Prism if h.basic => (Any, 1),
            NeoUpper if h.stage2 => (Any, 2),
            Reversal if h.reversal => (Any, 3),
            Ignition if !h.basic => (Generic, 3),
            Rocket => (PsychicDarkness, if h.rocket { 2 } else { 0 }),
            Growing => (Fixed(Element::Grass), 1),
            Rocky => (Fixed(Element::Fighting), 1),
            Telepathic => (Fixed(Element::Psychic), 1),
            Bubbly => (Fixed(Element::Water), 1),
            Magnetic => (Fixed(Element::Metal), 1),
            Nitro => (Fixed(Element::Fire), 1),
            Shadowy => (Fixed(Element::Darkness), 1),
            Voltaic => (Fixed(Element::Lightning), 1),
            _ => (Generic, 1),
        },
        _ => (Generic, 0),
    }
}

pub fn units(cards: &[Card], id: usize, holder: impl Into<Holder>) -> usize {
    supply(&cards[id], holder.into(), false).1
}
pub fn total_units(cards: &[Card], attached: &[usize], holder: impl Into<Holder>) -> usize {
    let holder = holder.into();
    attached.iter().map(|&id| units(cards, id, holder)).sum()
}
fn lone_special(cards: &[Card], attached: &[usize]) -> bool {
    attached
        .iter()
        .filter(|&&id| matches!(cards[id].kind, Kind::Special(_)))
        .take(2)
        .count()
        == 1
}

/// Contribution of one physical card in its full attachment context. In
/// particular, filtering by type must not activate a second Luminous Energy.
pub(crate) fn typed_card_units(
    cards: &[Card],
    attached: &[usize],
    id: usize,
    holder: Holder,
    element: Element,
) -> usize {
    let (kind, n) = supply(&cards[id], holder, lone_special(cards, attached));
    match kind {
        _ if element == Element::Colorless => n,
        Supply::Any => n,
        Supply::Fixed(e) if e == element => n,
        Supply::PsychicDarkness if matches!(element, Element::Psychic | Element::Darkness) => n,
        _ => 0,
    }
}

pub fn typed_units(
    cards: &[Card],
    attached: &[usize],
    holder: impl Into<Holder>,
    element: Element,
) -> usize {
    let h = holder.into();
    if element == Element::Colorless {
        return total_units(cards, attached, h);
    }
    let lone = lone_special(cards, attached);
    attached
        .iter()
        .map(|&id| {
            let (kind, n) = supply(&cards[id], h, lone);
            match kind {
                Supply::Any => n,
                Supply::Fixed(e) if e == element => n,
                Supply::PsychicDarkness
                    if matches!(element, Element::Psychic | Element::Darkness) =>
                {
                    n
                }
                _ => 0,
            }
        })
        .sum()
}
pub fn missing(cards: &[Card], attached: &[usize], cost: &[Element]) -> usize {
    missing_for(cards, attached, cost, false)
}

/// Allocate fixed types first, the Rocket pair second and unrestricted wilds
/// last. This preserves flexibility without ever spending the same unit twice.
pub fn missing_for(
    cards: &[Card],
    attached: &[usize],
    cost: &[Element],
    holder: impl Into<Holder>,
) -> usize {
    let h = holder.into();
    let mut need = [0usize; Element::Colorless as usize + 1];
    let mut colored = 0;
    for &e in cost {
        if e != Element::Colorless {
            need[e as usize] += 1;
            colored += 1usize;
        }
    }
    let lone = lone_special(cards, attached);
    let (mut total, mut wild, mut pair) = (0, 0, 0);
    for &id in attached {
        let (kind, n) = supply(&cards[id], h, lone);
        total += n;
        match kind {
            Supply::Fixed(e) => {
                let used = n.min(need[e as usize]);
                need[e as usize] -= used;
                colored -= used;
            }
            Supply::Any => wild += n,
            Supply::PsychicDarkness => pair += n,
            Supply::Generic => {}
        }
    }
    colored -= pair.min(need[Element::Psychic as usize] + need[Element::Darkness as usize]);
    colored
        .saturating_sub(wild)
        .max(cost.len().saturating_sub(total))
}

/// Return distinct payments as indices into `attached`, in ascending index order.
/// Multiple identical copies of one card produce one choice per quantity.
pub fn payments(
    cards: &[Card],
    attached: &[usize],
    n: usize,
    holder: impl Into<Holder>,
) -> Vec<Vec<usize>> {
    let holder = holder.into();
    if n == 0 {
        return vec![vec![]];
    }
    let available = total_units(cards, attached, holder);
    if available < n {
        return vec![];
    }
    if available == n {
        return vec![(0..attached.len()).collect()];
    }
    // Try the smaller contributions before the larger ones. Only the last card
    // may cross the cost threshold, so this order covers every payable subset.
    let mut choices: Vec<_> = attached
        .iter()
        .enumerate()
        .map(|(i, &id)| (units(cards, id, holder), id, i))
        .collect();
    choices.sort_unstable();

    fn visit(
        choices: &[(usize, usize, usize)],
        remaining: usize,
        chosen: &mut Vec<usize>,
        out: &mut Vec<Vec<usize>>,
    ) {
        if remaining == 0 {
            let mut indices = chosen.clone();
            indices.sort_unstable();
            out.push(indices);
            return;
        }
        for (i, &(value, id, index)) in choices.iter().enumerate() {
            if value == 0 || (i > 0 && choices[i - 1].1 == id) {
                continue;
            }
            chosen.push(index);
            visit(
                &choices[i + 1..],
                remaining.saturating_sub(value),
                chosen,
                out,
            );
            chosen.pop();
        }
    }

    let mut out = Vec::new();
    visit(&choices, n, &mut Vec::new(), &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use Element::{Colorless, Fire, Water};

    fn cards() -> Vec<Card> {
        [
            Kind::Energy(Fire),
            Kind::Energy(Water),
            Kind::Special(Special::Luminous),
            Kind::Special(Special::NeoUpper),
            Kind::Special(Special::Mist),
            Kind::Special(Special::Jet),
            Kind::Special(Special::Enriching),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, kind)| Card {
            id: i.to_string(),
            name: String::new(),
            stadium_half: None,
            kind,
        })
        .collect()
    }

    #[test]
    fn special_names_and_deck_limits() {
        for (cn, en, ace) in [
            ("遗赠能量", "Legacy Energy", true),
            ("回力镖能量", "Boomerang Energy", false),
            ("尖钉能量", "Spiky Energy", false),
            ("喷射能量", "Jet Energy", false),
            ("夜光能量", "Luminous Energy", false),
            ("富裕能量", "Enriching Energy", true),
            ("薄雾能量", "Mist Energy", false),
            ("新冲天能量", "Neo Upper Energy", true),
        ] {
            let special = Special::from_name(cn).unwrap();
            assert_eq!(Special::from_name(en), Some(special));
            assert_eq!(special.ace_spec(), ace);
        }
        assert_eq!(Special::from_name("未登记能量"), None);
    }

    #[test]
    fn luminous_is_wild_only_without_other_special_energy() {
        let c = cards();
        assert_eq!(missing(&c, &[2, 0], &[Fire, Water]), 0);
        assert_eq!(missing(&c, &[2, 0], &[Water, Water]), 1);
        for other in 2..=6 {
            assert_eq!(missing(&c, &[2, other], &[Water, Colorless]), 1);
            assert_eq!(missing(&c, &[other, 2], &[Colorless, Colorless]), 0);
        }
    }

    #[test]
    fn neo_upper_depends_on_current_stage_and_supplies_two_units_max() {
        let c = cards();
        assert_eq!(missing(&c, &[3], &[Fire, Water]), 2);
        assert_eq!(missing(&c, &[3], &[Colorless]), 0);
        assert_eq!(missing_for(&c, &[3], &[Fire, Water], true), 0);
        assert_eq!(missing_for(&c, &[3], &[Fire, Water, Colorless], true), 1);
        assert_eq!(missing_for(&c, &[3, 2], &[Fire, Water, Water], true), 1);
        assert_eq!(missing_for(&c, &[3, 2], &[Fire, Water, Colorless], true), 0);
    }

    #[test]
    fn retreat_returns_physical_indices_and_only_last_card_can_overpay() {
        let c = cards();
        let ids = [3, 1, 1];
        assert_eq!(payments(&c, &ids, 0, true), vec![Vec::<usize>::new()]);
        assert!(payments(&c, &ids, 5, true).is_empty());
        assert_eq!(payments(&c, &ids, 1, true), vec![vec![1], vec![0]]);
        assert_eq!(
            payments(&c, &ids, 2, true),
            vec![vec![1, 2], vec![0, 1], vec![0]]
        );
        assert_eq!(payments(&c, &ids, 3, false), vec![vec![0, 1, 2]]);
        assert!(payments(&c, &ids, 4, false).is_empty());
    }
}
