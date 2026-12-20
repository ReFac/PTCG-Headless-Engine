//! UI-independent local clients. CLI and desktop share rules, actions, deck
//! editing, visible zone inspection and playback.
pub mod battle;
mod computer;
pub use computer::Computer;
mod cues;
pub mod decks;
mod duel;
mod timeline;
pub use battle::routes::{Route, Source, Target};
pub use battle::Battle;
pub use cues::Cue;
pub use duel::{Duel, PeerFrame};
pub use timeline::{Frame, History, Inspection, Timeline, Zone};

#[cfg(test)]
mod fixtures {
    use super::decks::Library;
    use crate::{Catalog, Deck};
    use std::{path::Path, sync::OnceLock};

    pub(super) fn root() -> &'static Path {
        Path::new(env!("CARGO_MANIFEST_DIR"))
    }

    // Share immutable catalogs, indexes and presets. Each test owns its game.
    pub(super) fn library(region: &str) -> &'static Library<'static> {
        static CATALOGS: [OnceLock<Catalog>; 2] = [const { OnceLock::new() }; 2];
        static LIBRARIES: [OnceLock<Library<'static>>; 2] = [const { OnceLock::new() }; 2];
        let i = match region {
            "zh-CN" => 0,
            "en" => 1,
            _ => panic!("unknown test region {region}"),
        };
        LIBRARIES[i].get_or_init(|| {
            let catalog = CATALOGS[i].get_or_init(|| {
                Catalog::from_library(root().join("data"), region, Default::default()).unwrap()
            });
            Library::open(root(), region, catalog).unwrap()
        })
    }

    pub(super) fn fixture(region: &str) -> (&'static Catalog, [&'static Deck; 2]) {
        let lib = library(region);
        (lib.c, lib.lineups.each_ref())
    }
}
