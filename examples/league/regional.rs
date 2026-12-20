//! Resolve paired policy and hand weights from checkpoint metadata.
use super::Result;
use cardlab::{
    library::project_root,
    neural::{league::League, Master},
    Catalog,
};
use std::path::{Path, PathBuf};

fn hand_file(tag: Option<&str>, role: &str) -> Result<&'static str> {
    match (tag, role) {
        (None, "league" | "candidate") => Ok("hand.json"),
        (Some("en"), "regional" | "experts" | "candidate") => Ok("hand-en.json"),
        (Some("zh-CN"), "regional" | "experts" | "candidate") => Ok("hand-zh-CN.json"),
        _ => Err(format!("incompatible {role} policy scope {tag:?}").into()),
    }
}

/// Tournament actors carry component hashes. They cannot fall back to the
/// older shared model when a local file is missing or incompatible.
pub fn load(c: &Catalog, region: &str, path: &Path, role: &str) -> Result<(Master, [PathBuf; 2])> {
    let actor = League::load_for(path, region)?;
    if (role == "experts" && !actor.has_experts()) || (role == "regional" && actor.has_experts()) {
        return Err("expected a matching regional or expert checkpoint".into());
    }
    let filename = hand_file(actor.region(), role)?;
    let root = project_root().join("models");
    let registered = actor.registered.is_some();
    let transfer = if registered {
        path.with_file_name("transfer.bin")
    } else {
        root.join("transfer.bin")
    };
    let sibling = path.with_file_name(filename);
    let hand = if registered || (actor.region().is_some() && sibling.try_exists()?) {
        sibling
    } else {
        root.join(filename)
    };
    let model = Master::load_league(c, &transfer, path, &hand)?;
    Ok((model, [transfer, hand]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regional_weights_cannot_fall_back_to_shared_hand_predictions() {
        assert_eq!(hand_file(None, "league").unwrap(), "hand.json");
        assert_eq!(hand_file(None, "candidate").unwrap(), "hand.json");
        assert!(hand_file(None, "regional").is_err());
        for region in ["zh-CN", "en"] {
            assert!(hand_file(Some(region), "league").is_err());
            for role in ["regional", "candidate"] {
                assert_eq!(
                    hand_file(Some(region), role).unwrap(),
                    format!("hand-{region}.json")
                );
            }
        }
    }
}
