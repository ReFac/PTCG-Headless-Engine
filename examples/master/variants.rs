//! Deck-level augmentation only. No deal, action or game outcome is consulted.
//! Novelty is relative to these variant splits. The earlier full-card
//! curriculum may have taught the same cards in other combinations.
use super::{data, pool};
use cardlab::{
    cards::{Card, Element, Kind, Trainer},
    library::{project_root, region_name},
    links::Link,
    mechanics::Power,
    Catalog, Deck,
};
use rand::{seq::SliceRandom, Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use std::collections::{BTreeMap, BTreeSet};

const TRAIN_SIZE: usize = 336;
const EVAL_SIZE: usize = 64;

// The family key follows the printed Basic's name across revisions and
// translations. Prefer a bilingual version even if the chosen print is local.
fn family<'a>(c: &'a Catalog, basic: &'a Card) -> &'a str {
    c.cards
        .iter()
        .filter(|p| p.basic() && p.name == basic.name)
        .find_map(|p| c.identity(&p.id)?["names"]["en"].as_str())
        .unwrap_or(&basic.name)
}

fn fuzhou_names(c: &Catalog) -> Result<BTreeSet<String>, String> {
    let mut names = BTreeSet::new();
    for rank in data::TRAIN {
        let file = project_root().join(format!("decks/fuzhou/{rank:02}.json"));
        let deck: Deck = serde_json::from_slice(&std::fs::read(file).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        for id in deck.keys() {
            let identity = c
                .identity(id)
                .ok_or_else(|| format!("missing identity for {id}"))?;
            for locale in ["en", "zh-CN"] {
                if let Some(name) = identity["names"][locale].as_str() {
                    names.insert(name.to_owned());
                }
            }
        }
    }
    Ok(names)
}

fn identity(c: &Catalog, d: &Deck) -> Deck {
    let mut key = Deck::new();
    for (id, &count) in d {
        *key.entry(c.canonical_id(id).unwrap().to_owned())
            .or_default() += count;
    }
    key
}

fn utility(card: &Card) -> bool {
    matches!(
        card.kind,
        Kind::Trainer(
            Trainer::Draw3
                | Trainer::Lillie
                | Trainer::Boss
                | Trainer::Switch
                | Trainer::Stretcher
                | Trainer::EnergySearch
                | Trainer::PokePad
                | Trainer::Poffin
                | Trainer::Judge
                | Trainer::Catcher
                | Trainer::PokeBall
                | Trainer::Potion
                | Trainer::Hammer
                | Trainer::EnergySwitch
                | Trainer::Carmine
                | Trainer::Nurse
                | Trainer::Fennel
        )
    )
}

// Introduce several different trainers in small sets, respecting the
// four-per-name limit even across local versions with the same effect.
fn fill(c: &Catalog, d: &mut Deck, rng: &mut ChaCha8Rng, avoid: &Deck) -> bool {
    let mut choices: Vec<_> = c
        .cards
        .iter()
        .filter(|x| utility(x) && !avoid.contains_key(&x.id))
        .collect();
    choices.shuffle(rng);
    let mut names: BTreeSet<_> = d
        .keys()
        .map(|k| c.lookup(k).unwrap().name.as_str())
        .collect();
    let Some(mut missing) = 60usize.checked_sub(d.values().sum()) else {
        return false;
    };
    for card in choices {
        if missing == 0 {
            break;
        }
        if names.insert(&card.name) {
            let n = missing.min(rng.gen_range(1..=3));
            d.insert(card.id.clone(), n);
            missing -= n;
        }
    }
    missing == 0
}

fn modify(c: &Catalog, base: &Deck, rng: &mut ChaCha8Rng) -> Option<Deck> {
    // Keep evolution paths, Energy, ACE SPEC, Rare Candy and the principal
    // search cards intact. Vary counts and the supporting trainer package.
    let mut replace = Vec::new();
    for (id, &n) in base {
        let x = c.lookup(id)?;
        if let Kind::Trainer(t) = x.kind {
            use Trainer::{Candy, NestBall, Poffin, Relic, UltraBall};
            if !x.ace() && !matches!(t, Relic(_) | Candy | UltraBall | NestBall | Poffin) {
                replace.extend(std::iter::repeat_n(id, n));
            }
        }
    }
    replace.shuffle(rng);
    let mut d = base.clone();
    for id in replace.into_iter().take(rng.gen_range(6..=10)) {
        *d.get_mut(id)? -= 1;
    }
    d.retain(|_, n| *n > 0);
    fill(c, &mut d, rng, base).then_some(d)
}

struct Line<'a> {
    path: Vec<&'a Card>,
    element: Element,
    strength: u16,
    seed: Deck,
}
fn fits(x: &Card, e: Element) -> bool {
    x.stats()
        .attacks
        .iter()
        .flat_map(|a| &a.cost)
        .all(|&cost| cost == e || cost == Element::Colorless)
}

// Group by Basic, selecting one high-damage evolution per family. Use the
// validated curriculum list to find its actual localized pre-evolutions.
fn lines<'a>(c: &'a Catalog, eligible: &BTreeSet<&str>) -> Result<Vec<Line<'a>>, String> {
    let mut best = BTreeMap::new();
    for (id, top) in c.cards.iter().enumerate() {
        let Kind::Pokemon(s) = &top.kind else {
            continue;
        };
        if s.printed_basic
            || matches!(s.element, Element::Colorless | Element::Dragon)
            || matches!(
                s.power,
                Some(Power::Link(Link::HeroSpirit | Link::ZeroToHero))
            )
            || !fits(top, s.element)
        {
            continue;
        }
        let strength = s.attacks.iter().map(|a| a.damage).max().unwrap_or(0);
        if strength < 60 {
            continue;
        }
        let seed = pool::focus(c, id)?;
        let mut path = vec![top];
        while let Some(prev) = &path.last().unwrap().stats().evolves_from {
            let Some(next) = seed
                .keys()
                .filter_map(|x| c.lookup(x))
                .find(|x| &x.name == prev && matches!(x.kind, Kind::Pokemon(_)))
            else {
                break;
            };
            path.push(next);
        }
        let root = *path.last().unwrap();
        if !root.basic()
            || !eligible.contains(root.name.as_str())
            || !path.iter().all(|p| fits(p, s.element))
        {
            continue;
        }
        if best
            .get(&root.name)
            .is_none_or(|l: &Line| l.strength < strength)
        {
            best.insert(
                &root.name,
                Line {
                    path,
                    element: s.element,
                    strength,
                    seed,
                },
            );
        }
    }
    Ok(best.into_values().collect())
}

fn combine(
    c: &Catalog,
    a: &Line,
    b: &Line,
    basics: &[&Card],
    rng: &mut ChaCha8Rng,
) -> Option<Deck> {
    // Keep setup, search and draw support from the anchor. Rebuild the
    // combatants around two complete families sharing the same energy.
    let mut d: Deck = a
        .seed
        .iter()
        .filter(|(id, _)| {
            matches!(
                c.lookup(id).unwrap().kind,
                Kind::Trainer(
                    Trainer::UltraBall | Trainer::Draw3 | Trainer::Switch | Trainer::Boss
                )
            )
        })
        .map(|(id, n)| (id.clone(), *n))
        .collect();
    for (line, n) in [(a, 4), (b, 3)] {
        for card in &line.path {
            d.insert(card.id.clone(), if card.basic() { n } else { n - 1 });
        }
    }
    if a.path.len() == 3 || b.path.len() == 3 {
        let candy = c
            .cards
            .iter()
            .find(|x| matches!(x.kind, Kind::Trainer(Trainer::Candy)))?;
        d.insert(candy.id.clone(), rng.gen_range(2..=4));
    }
    let mut backups: Vec<_> = basics
        .iter()
        .filter(|x| {
            (x.stats().element == a.element || x.stats().element == Element::Colorless)
                && fits(x, a.element)
                && x.stats().hp >= 90
                && !a.path.iter().chain(&b.path).any(|y| y.name == x.name)
        })
        .collect();
    backups.shuffle(rng);
    let mut names = BTreeSet::new();
    for x in backups {
        if names.insert(&x.name) {
            d.insert(x.id.clone(), rng.gen_range(2..=3));
        }
        if names.len() == 2 {
            break;
        }
    }
    if names.len() != 2 {
        return None;
    }
    let energy = c
        .cards
        .iter()
        .find(|x| matches!(x.kind,Kind::Energy(e) if e==a.element))?;
    d.insert(energy.id.clone(), rng.gen_range(12..=16));
    let ace = c
        .cards
        .iter()
        .filter(|x| matches!(x.kind, Kind::Trainer(Trainer::Prime | Trainer::BoxSearch)))
        .collect::<Vec<_>>();
    d.insert(ace.choose(rng)?.id.clone(), 1);
    fill(c, &mut d, rng, &Deck::new()).then_some(d)
}

/// Local IDs only. The eight Fuzhou holdouts are never opened here.
pub fn lists(c: &Catalog, region: &str, split: &str) -> Result<Vec<Deck>, String> {
    let region = region_name(region)?;
    if c.scope()["region"] != region {
        return Err("expected a standard catalog of the requested region".into());
    }
    let (tag, n) = match split {
        "train" => (1, TRAIN_SIZE),
        "dev" => (2, EVAL_SIZE),
        "novel" => (3, EVAL_SIZE),
        _ => return Err("expected train, dev or novel".into()),
    };
    let mut rng =
        ChaCha8Rng::seed_from_u64(0x73d5_013f_0b40_0000 | tag | (u64::from(region == "en") << 8));
    let mut seen = BTreeSet::new();
    let mut out = Vec::with_capacity(n);
    let mut append = |d: Deck, out: &mut Vec<Deck>| -> Result<(), String> {
        c.validate(&d)?;
        if seen.insert(identity(c, &d)) {
            out.push(d);
        }
        Ok(())
    };
    if region == "zh-CN" && split != "novel" {
        let decks = data::TRAIN
            .iter()
            .map(|&r| data::read(&project_root(), c, r).map_err(|e| e.to_string()))
            .collect::<Result<Vec<_>, _>>()?;
        for i in 0..n * 8 {
            if out.len() == n {
                break;
            }
            if let Some(d) = modify(c, &decks[i % decks.len()], &mut rng) {
                append(d, &mut out)?;
            }
        }
    } else {
        let mut blocked = fuzhou_names(c)?;
        // A Chinese-only printing in Fuzhou can share its name with a
        // bilingual revision. Do not reintroduce it as an English backup.
        if split == "novel" {
            for card in c.cards.iter().filter(|p| p.basic()) {
                let zh = c
                    .identity(&card.id)
                    .and_then(|v| v["names"]["zh-CN"].as_str());
                if zh.is_some_and(|name| blocked.contains(name)) {
                    blocked.insert(family(c, card).to_owned());
                }
            }
        }
        let basics: Vec<_> = c
            .cards
            .iter()
            .filter(|x| x.basic())
            .filter(|x| {
                let name = family(c, x);
                let hash = name.bytes().fold(0xcbf29ce484222325u64, |h, b| {
                    (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
                });
                let reserved =
                    hash % 5 < 2 && !blocked.contains(name) && !blocked.contains(&x.name);
                reserved == (split == "novel")
            })
            .collect();
        let mut anchors = lines(c, &basics.iter().map(|p| p.name.as_str()).collect())?;
        anchors.shuffle(&mut rng);
        if anchors.is_empty() {
            return Err("no compatible evolution lines".into());
        }
        for i in 0..n * 8 {
            if out.len() == n {
                break;
            }
            let a = &anchors[i % anchors.len()];
            let options: Vec<_> = anchors
                .iter()
                .filter(|b| {
                    b.element == a.element
                        && b.path.last().unwrap().name != a.path.last().unwrap().name
                })
                .collect();
            if let Some(b) = options.choose(&mut rng) {
                if let Some(d) = combine(c, a, b, &basics, &mut rng) {
                    append(d, &mut out)?;
                }
            }
        }
    }
    if out.len() != n {
        return Err(format!("insufficient distinct {region} {split} decks"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variants_keep_complete_novel_families_out_of_training_and_exclude_originals() {
        let zh = Catalog::standard("zh-CN", Default::default()).unwrap();
        let en = Catalog::standard("en", Default::default()).unwrap();
        // Only the test reads the held-out registrations.
        let mut seen: BTreeSet<_> = (1..=32)
            .map(|rank| identity(&zh, &data::read(&project_root(), &zh, rank).unwrap()))
            .collect();
        assert_eq!(seen.len(), 29);
        let mut focus_lists = Vec::new();
        for c in [&zh, &en] {
            for id in 0..c.cards.len() {
                let list = identity(c, &pool::focus(c, id).unwrap());
                seen.insert(list.clone());
                focus_lists.push(list);
            }
        }
        let mut familiar = BTreeSet::new();
        let mut novel = BTreeSet::new();
        for (region, c) in [("zh-CN", &zh), ("en", &en)] {
            for split in ["train", "dev", "novel"] {
                let ds = lists(c, region, split).unwrap();
                assert_eq!(
                    ds.len(),
                    if split == "train" {
                        TRAIN_SIZE
                    } else {
                        EVAL_SIZE
                    }
                );
                assert_eq!(ds, lists(c, region, split).unwrap());
                let mut anchors = BTreeSet::new();
                for d in ds {
                    let canonical = identity(c, &d);
                    if split == "novel" {
                        // At least a fifth of a deck must change even after
                        // all languages and cosmetic printings are folded.
                        for old in &focus_lists {
                            let overlap: usize = canonical
                                .iter()
                                .filter_map(|(id, n)| old.get(id).map(|m| m.min(n)))
                                .sum();
                            assert!(
                                overlap <= 48,
                                "near copy in {region}, {overlap} cards shared"
                            );
                        }
                    }
                    assert!(seen.insert(canonical), "overlap at {region}/{split}");
                    let cards: Vec<_> = d.keys().map(|k| c.lookup(k).unwrap()).collect();
                    let mut lines = 0;
                    for p in &cards {
                        if p.basic() {
                            if split == "novel" {
                                novel.insert(family(c, p));
                                if d[&p.id] == 4 {
                                    anchors.insert(family(c, p));
                                }
                            } else {
                                familiar.insert(family(c, p));
                            }
                        }
                        if split == "novel" {
                            if let Kind::Pokemon(s) = &p.kind {
                                if let Some(prev) = &s.evolves_from {
                                    let parent = cards.iter().find(|x| &x.name == prev).unwrap();
                                    lines += usize::from(parent.basic());
                                }
                            }
                        }
                    }
                    if split == "novel" {
                        assert_eq!(lines, 2);
                    }
                }
                if split == "novel" {
                    assert_eq!(anchors.len(), EVAL_SIZE);
                }
            }
        }
        assert!(
            familiar.is_disjoint(&novel),
            "{:?}",
            familiar.intersection(&novel).collect::<Vec<_>>()
        );
    }
}
