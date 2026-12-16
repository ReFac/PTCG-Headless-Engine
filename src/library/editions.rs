//! Optional physical printing IDs for clients that display a table.
//! Validation and effect bindings always use the original local rules record.
use super::{compare_numbers, field};
use crate::{Catalog, Deck};
use serde::Serialize;
use std::{cmp::Ordering, collections::HashMap, path::PathBuf};

#[derive(Debug, Serialize)]
pub struct Printing {
    /// This is also the stable key in a saved deck. Numeric indices are transient.
    pub key: String,
    pub official_id: String,
    pub source_id: String,
    pub set_code: String,
    pub number: String,
    pub number_kind: String,
    pub regulation_mark: String,
    pub release_date: Option<String>,
    pub image: PathBuf,
    pub rules_index: usize,
}

impl Printing {
    pub fn compare(&self, other: &Self) -> Ordering {
        compare_numbers(&self.set_code, &other.set_code)
            .then_with(|| compare_numbers(&self.number, &other.number))
    }
}

#[derive(Default)]
pub(super) struct Editions {
    rows: Vec<Printing>,
    by_key: HashMap<String, usize>,
    versions: Vec<Vec<usize>>,
}

impl Catalog {
    /// Append a distinct physical card for each alternate local printing.
    /// The base pool and existing indices are preserved for policy consumers.
    pub fn with_printings(mut self) -> Result<Self, String> {
        let lib = self
            .library
            .as_mut()
            .ok_or("printing selection requires a regional catalog")?;
        if lib.editions.is_some() {
            return Ok(self);
        }
        let mut cards = self.cards.to_vec();
        let mut table = Editions::default();
        let mut alternatives = Vec::new();
        for (i, card) in self.cards.iter().enumerate() {
            let uid = lib.uid(&card.id).ok_or("missing card identity")?;
            let mut versions = lib.printings[uid].iter().filter(|p| p["eligible"] == true);
            let mut indices = Vec::new();
            for (n, p) in versions.by_ref().enumerate() {
                let pid = field(p, "id")?;
                let official = p["official_id"].as_str().unwrap_or(pid);
                let key = format!("{}:{official}", lib.region);
                let printing = Printing {
                    source_id: pid.into(),
                    official_id: official.into(),
                    key: key.clone(),
                    set_code: p["set_code"].as_str().unwrap_or(field(p, "set")?).into(),
                    number: field(p, "number")?.into(),
                    number_kind: p["number_kind"].as_str().unwrap_or("source").into(),
                    regulation_mark: p["regulation_mark"].as_str().unwrap_or("").into(),
                    release_date: p["release_date"].as_str().map(str::to_owned),
                    image: crate::card_art::image_path(lib.region, official)?,
                    rules_index: i,
                };
                let index = if n == 0 {
                    table.rows.push(printing);
                    i
                } else {
                    let index = cards.len();
                    cards.push(card.clone());
                    alternatives.push(printing);
                    index
                };
                for alias in [key, format!("{}:{pid}", lib.region), pid.to_owned()] {
                    if table
                        .by_key
                        .insert(alias.clone(), index)
                        .is_some_and(|old| old != index)
                    {
                        return Err(format!("ambiguous printing {alias}"));
                    }
                }
                if lib.uid(official) == Some(uid) {
                    table.by_key.entry(official.to_owned()).or_insert(index);
                }
                indices.push(index);
            }
            if indices.is_empty() {
                return Err(format!("no active printing for {}", card.id));
            }
            table.versions.push(indices);
        }
        table.rows.extend(alternatives);
        for ids in &mut table.versions {
            ids.sort_by(|&a, &b| table.rows[a].compare(&table.rows[b]));
        }
        lib.editions = Some(table);
        self.cards = cards.into();
        Ok(self)
    }

    fn editions(&self) -> Option<&Editions> {
        self.library.as_ref()?.editions.as_ref()
    }
    pub fn printing(&self, index: usize) -> Option<&Printing> {
        self.editions()?.rows.get(index)
    }
    pub fn versions(&self, index: usize) -> &[usize] {
        self.printing(index)
            .and_then(|p| self.editions()?.versions.get(p.rules_index))
            .map_or(&[], Vec::as_slice)
    }
    /// Compact clients still need the active collector numbers for each rule.
    pub(crate) fn official_ids(&self, id: &str) -> impl Iterator<Item = &str> {
        self.library
            .as_ref()
            .and_then(|lib| lib.printings.get(lib.uid(id)?))
            .into_iter()
            .flatten()
            .filter(|p| p["eligible"] == true)
            .filter_map(|p| p["official_id"].as_str())
    }
    pub fn deck_key(&self, index: usize) -> &str {
        self.printing(index)
            .map_or_else(|| self.cards[index].id.as_str(), |p| &p.key)
    }
    /// Resolve an explicit printing first. Legacy logical IDs use their
    /// eligible representative, even if their original print has rotated.
    pub fn deck_index(&self, key: &str) -> Option<usize> {
        let local = self.local_id(key)?;
        if self.unavailable_print(key)
            || self
                .library
                .as_ref()
                .is_some_and(|lib| lib.foreign_records.contains(key))
        {
            return None;
        }
        self.editions()
            .and_then(|table| table.by_key.get(key).copied())
            .or_else(|| self.rule_index(local))
    }

    /// Keep choices for display and persistence. Only normalize_deck folds them.
    pub fn printed_deck(&self, deck: &Deck) -> Result<Deck, String> {
        let normalized = self.normalize_deck(deck)?;
        if self.editions().is_none() {
            return Ok(normalized);
        }
        let mut result = Deck::new();
        for (key, &count) in deck {
            let index = self
                .deck_index(key)
                .ok_or_else(|| format!("unsupported printing {key}"))?;
            *result.entry(self.deck_key(index).to_owned()).or_default() += count;
        }
        Ok(result)
    }

    pub(crate) fn apply_print_choices(&self, deck: &Deck, out: &mut [usize]) -> Result<(), String> {
        let Some(editions) = self.editions() else {
            return Ok(());
        };
        // Replace validated copies in place. Selecting a finish never changes
        // the order of different rules records before the seeded shuffle.
        let mut copies: HashMap<usize, Vec<usize>> = HashMap::new();
        for (key, &count) in deck {
            let i = self
                .deck_index(key)
                .ok_or_else(|| format!("invalid deck printing {key}"))?;
            copies
                .entry(editions.rows[i].rules_index)
                .or_default()
                .extend(std::iter::repeat_n(i, count));
        }
        for id in out {
            *id = copies
                .get_mut(id)
                .and_then(Vec::pop)
                .ok_or("printing count mismatch")?;
        }
        Ok(())
    }
}
