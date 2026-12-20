//! Shared inputs for training and evaluation. Never open the held-out decks in training.
use super::Result;
use cardlab::{Catalog, Deck};
use std::{fs, path::Path};

pub const FORMAT: &str = "zero-v1";
pub const TRAIN: [usize; 21] = [
    1, 4, 5, 6, 7, 8, 10, 11, 12, 13, 14, 15, 17, 18, 22, 25, 26, 27, 29, 30, 31,
];
pub const HOLDOUT: [usize; 8] = [2, 3, 9, 19, 20, 21, 23, 32];
pub const PAIRS: usize = 2500;
pub const PERIOD: usize = 100;
pub const LIMIT: u32 = 1024;

pub fn read(root: &Path, c: &Catalog, rank: usize) -> Result<Deck> {
    let deck = serde_json::from_slice(&fs::read(
        root.join(format!("decks/fuzhou/{rank:02}.json")),
    )?)?;
    let deck = c.normalize_deck(&deck)?;
    c.validate(&deck)?;
    Ok(deck)
}

pub fn training(root: &Path, c: &Catalog) -> Result<(Vec<Deck>, String)> {
    let mut decks = Vec::new();
    for rank in TRAIN {
        let deck = read(root, c, rank)?;
        if HOLDOUT.contains(&rank) || decks.contains(&deck) {
            return Err("repeated or reserved deck".into());
        }
        decks.push(deck);
    }
    let input = serde_json::to_vec(&(
        FORMAT, TRAIN, HOLDOUT, PAIRS, LIMIT, PERIOD, &decks, &*c.cards,
    ))?;
    let signature = format!(
        "{:016x}",
        input
            .iter()
            .fold(0xcbf29ce484222325u64, |h, b| (h ^ *b as u64)
                .wrapping_mul(0x100000001b3))
    );
    Ok((decks, signature))
}
