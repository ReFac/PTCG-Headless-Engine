//! Exercise JSONL as a client would, including interactive requests that need
//! the previous reply. Saving is confined to a disposable deck library.
mod common;
use common::Jsonl;
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

struct TestRoot(PathBuf);

impl Drop for TestRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

// No symlink privileges required. The fixture only reads these files and
// writes custom decks into its own empty directory. Cross-volume temp
// folders may not support hard links.
fn stage(source: &Path, dest: &Path) {
    if source.is_file() {
        if fs::hard_link(source, dest).is_err() {
            fs::copy(source, dest).unwrap();
        }
        return;
    }
    fs::create_dir(dest).unwrap();
    for entry in fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        if entry.file_name() != "art" && !entry.file_type().unwrap().is_symlink() {
            stage(&entry.path(), &dest.join(entry.file_name()));
        }
    }
}

fn local_client(region: &str, timeout: u64) -> (TestRoot, Jsonl) {
    let project = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = std::env::temp_dir().join(format!("本地客户端 {:016x}", rand::random::<u64>()));
    fs::create_dir(&dir).unwrap();
    let root = TestRoot(dir);
    let dir = &root.0;
    fs::create_dir(dir.join("decks")).unwrap();
    fs::create_dir(dir.join("models")).unwrap();
    for name in [
        "data",
        "models/battle.json",
        "decks/fuzhou",
        "decks/en-event",
    ] {
        stage(&project.join(name), &dir.join(name));
    }
    for kind in ["fire", "water"] {
        let file = format!("decks/{region}-{kind}.json");
        fs::copy(project.join(&file), dir.join(&file)).unwrap();
    }
    let client = Jsonl::new(
        Command::new(env!("CARGO_BIN_EXE_local-client"))
            .arg(region)
            .env("PTCG_HEADLESS_ROOT", dir)
            .env("PTCG_AI_TIMEOUT_MS", timeout.to_string()),
    );
    (root, client)
}

impl Jsonl {
    fn reject(&mut self, req: Value) {
        let reply = self.request(req);
        assert!(reply["error"].is_string(), "{reply}");
    }
}

#[test]
fn stadium_filter_includes_both_halves_but_allows_selecting_one() {
    let (_root, mut cli) = local_client("en", 10000);
    let mut search = |subtype| {
        cli.ok(json!({
            "op":"search","group":"trainer","query":"Legendary Pyroduct","subtype":subtype
        }))
    };
    let all = search("竞技场");
    assert_eq!(all["total"], 2);
    for (index, subtype) in ["竞技场·左", "竞技场·右"].into_iter().enumerate() {
        let half = search(subtype);
        assert_eq!(half["total"], 1);
        assert_eq!(half["cards"][0]["subtype"], subtype);
        assert_eq!(half["cards"][0], all["cards"][index]);
    }
    assert_eq!(search("竞技")["total"], 0);
}

#[test]
fn localized_art_follows_the_copy_into_the_deck_hand_and_replay() {
    let (root, mut cli) = local_client("en", 10000);
    let initial = cli.ok(json!({"op":"decks"}));
    assert_eq!(initial["selected"], json!([2, 3]));
    assert_ne!(initial["lineups"][0], initial["lineups"][1]);
    cli.ok(json!({"op":"choose","seat":0,"index":0}));
    cli.reject(json!({"op":"observe"}));
    let found =
        cli.ok(json!({"op":"search","query":"JTG-30","group":"pokemon","element":"火","limit":1}));
    let first = &found["cards"][0];
    assert_eq!(first["key"], "en:JTG-30");
    assert_eq!(first["image"], "data/art/en/JTG/JTG-30.svg");
    let details = cli.ok(json!({"op":"card","id":first["index"]}));
    assert_eq!(details["rules"]["attacks"][0]["cost"], json!(["Fire"]));
    let cards = cli.ok(json!({"op":"versions","id":"SVE-2"}));
    let cards = cards["cards"].as_array().unwrap();
    assert_eq!(cards[0]["key"], "en:SVE-2");
    let new = cards.iter().find(|c| c["key"] == "en:SVE-10").unwrap();
    assert_ne!(cards[0]["image"], new["image"]);
    assert_eq!(cards[0]["rules_index"], new["rules_index"]);
    cli.reject(json!({"op":"choose","seat":2,"index":0}));
    let preset = cli.ok(json!({"op":"choose","seat":1,"index":0}));
    let changed =
        cli.ok(json!({"op":"replace_print","seat":0,"from":"en:SVE-2","to":new["key"],"count":20}));
    assert_eq!(changed["deck"]["en:SVE-10"], 20);
    assert!(changed["deck"].get("en:SVE-2").is_none());
    cli.reject(json!({"op":"replace_print","seat":0,"from":"en:SVE-10","to":"en:JTG-30"}));
    cli.reject(json!({"op":"replace_print","seat":0,"from":"en:SVE-10","to":"zh-CN:CSV9.5C-023"}));
    let decks = cli.ok(json!({"op":"decks"}));
    assert_eq!(decks["lineups"][0], changed["deck"]);
    assert_eq!(decks["lineups"][1], preset["deck"]);
    assert_eq!(decks["entries"][0]["deck"], preset["deck"]);
    cli.ok(json!({"op":"draft","seat":0}));
    cli.ok(json!({"op":"remove","id":"SVE-10"}));
    cli.reject(json!({"op":"validate"}));
    cli.reject(json!({"op":"save","name":"test"}));
    cli.ok(json!({"op":"add","id":"en:SVE-10"}));
    assert_eq!(cli.ok(json!({"op":"validate"})), changed);
    let saved = cli.ok(json!({"op":"save","name":"test"}));
    let disk: Value =
        serde_json::from_slice(&fs::read(root.0.join("decks/custom/en/test.json")).unwrap())
            .unwrap();
    assert_eq!(disk, changed["deck"]);
    cli.reject(json!({"op":"save","name":"test"}));
    let filtered = cli.ok(json!({"op":"decks","query":"TEST","custom":true}));
    assert_eq!(filtered["entries"].as_array().unwrap().len(), 1);
    assert_eq!(filtered["entries"][0]["index"], saved["index"]);
    assert_eq!(
        cli.ok(json!({"op":"choose","seat":0,"index":saved["index"]})),
        changed
    );
    cli.ok(json!({"op":"choose","seat":1,"index":1}));
    let start = json!({"op":"start","seed":42,"policies":[null,"greedy"]});
    let mut frame = cli.ok(start.clone());
    while frame["can_advance"] == true && frame["cursor"].as_u64().unwrap() < 8 {
        frame = cli.ok(json!({"op":"step"}));
    }
    let hand = cli.ok(json!({"op":"zone","zone":"hand"}));
    assert_eq!(hand["groups"][0][1], frame["view"]["hand"]);
    assert!(frame["view"]["hand"]
        .as_array()
        .unwrap()
        .contains(&new["index"]));
    assert!(frame["view"]["boards"][1].get("hand").is_none());
    cli.reject(json!({"op":"zone","zone":{"public":usize::MAX}}));
    let route = &frame["routes"][0];
    let mut drag = json!({"op":"drop","frame":9999,"source":route["source"],"target":route["target"],"index":route["action"]});
    cli.reject(drag.clone());
    drag["frame"] = frame["cursor"].clone();
    let after = cli.ok(drag);
    let review = cli.ok(json!({"op":"seek","index":frame["cursor"]}));
    assert_eq!(review["routes"], json!([]));
    assert_eq!(review["selected"], route["action"]);
    assert_eq!(review["log"], frame["log"]);
    assert_eq!(cli.ok(json!({"op":"zone","zone":"hand"})), hand);
    cli.reject(json!({"op":"step","index":0}));
    cli.reject(json!({"op":"concede"}));
    assert_eq!(cli.ok(json!({"op":"step"})), after);
    // The same action via the numbered list produces the same visible frame as dragging.
    cli.ok(start);
    for _ in 0..frame["cursor"].as_u64().unwrap() {
        cli.ok(json!({"op":"step"}));
    }
    cli.reject(json!({"op":"step","index":route["action"],"frame":9999}));
    let clicked = cli.ok(json!({"op":"step","index":route["action"],"frame":frame["cursor"]}));
    assert_eq!(clicked, after);
    assert_eq!(
        cli.ok(json!({"op":"concede"}))["view"]["outcome"]["reason"],
        "conceded"
    );

    cli.ok(json!({"op":"choose","seat":1,"index":saved["index"]}));
    cli.ok(json!({"op":"draft","index":1}));
    cli.reject(json!({"op":"save","name":"test"}));
    assert_eq!(
        cli.ok(json!({"op":"decks"}))["lineups"],
        json!([disk, disk])
    );
    let overwrite_name = if cfg!(windows) { " TEST " } else { " test " };
    let overwrite = cli.ok(json!({"op":"save","name":overwrite_name,"overwrite":true}));
    assert_eq!(overwrite["index"], saved["index"]);
    assert_ne!(overwrite["deck"], disk);
    let library = cli.ok(json!({"op":"decks"}));
    assert_eq!(library["entries"].as_array().unwrap().len(), 35);
    assert_eq!(
        library["lineups"],
        json!([overwrite["deck"], overwrite["deck"]])
    );
}

#[test]
fn all_english_event_finishes_are_selectable_in_english_only() {
    for region in ["en", "zh-CN"] {
        let (_root, mut cli) = local_client(region, 10000);
        let filtered = cli.ok(json!({"op":"decks", "query":"Las Vegas", "custom":false}));
        let entries = filtered["entries"].as_array().unwrap();
        assert_eq!(entries.len(), if region == "en" { 32 } else { 0 });
        for (i, entry) in entries.iter().enumerate() {
            assert!(entry["name"]
                .as_str()
                .unwrap()
                .starts_with(&format!("Las Vegas {:02} · ", i + 1)));
            let chosen = cli.ok(json!({"op":"choose","seat":0,"index":entry["index"]}));
            assert_eq!(chosen["deck"], entry["deck"]);
        }
    }
}

#[test]
fn chinese_pool_rejects_english_prints_and_spectator_input() {
    let (_root, mut cli) = local_client("zh-CN", 0);
    let decks = cli.ok(json!({"op":"decks"}));
    assert_eq!(decks["entries"].as_array().unwrap().len(), 34);
    cli.reject(json!({"op":"add","id":"en:JTG-30"}));
    let card = cli.ok(json!({"op":"card","id":"CSV9.5C-023"}));
    assert_eq!(card["key"], "zh-CN:CSV9.5C-023");
    assert_eq!(card["image"], "data/art/zh-CN/CSV9.5C/CSV9.5C-023.svg");
    for id in ["CSV10C-001", "PROMO22-SV-P-Y1148", "CSV9C-001", "CSV9C-001"] {
        cli.ok(json!({"op":"add","id":id}));
    }
    let by_set = cli.ok(json!({"op":"groups","order":"set"}));
    let sets = by_set["groups"].as_array().unwrap();
    assert_eq!(
        sets.iter()
            .map(|g| g["name"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["CSV9C", "CSV10C", "PROMO22-SV-P"]
    );
    assert_eq!(sets[0]["count"], 2);
    assert_eq!(sets[0]["cards"][0]["count"], 2);
    let categories = cli.ok(json!({"op":"groups","seat":0}));
    let groups = categories["groups"].as_array().unwrap();
    assert_eq!(
        groups
            .iter()
            .map(|g| g["name"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["宝可梦", "训练家", "能量"]
    );
    assert_eq!(
        groups
            .iter()
            .map(|g| g["count"].as_u64().unwrap())
            .sum::<u64>(),
        60
    );
    let elements = cli.ok(json!({"op":"groups","seat":0,"order":"element"}));
    for group in elements["groups"].as_array().unwrap() {
        for card in group["cards"].as_array().unwrap() {
            let kind = if card["element"] == "" {
                "subtype"
            } else {
                "element"
            };
            assert_eq!(group["name"], card[kind]);
        }
    }
    assert_eq!(cli.ok(json!({"op":"decks"})), decks);
    cli.reject(json!({"op":"start","policies":[null,null]}));
    let start = cli.ok(json!({"op":"start","policies":["greedy","trained"]}));
    assert_eq!(start["routes"], json!([]));
    cli.reject(json!({"op":"step","index":0}));
    cli.reject(json!({"op":"concede"}));
    assert_eq!(cli.ok(json!({"op":"observe"})), start);
    let mut next = cli.ok(json!({"op":"step"}));
    for _ in 0..8 {
        if next["view"]["turn"].as_u64().unwrap() > 2 {
            break;
        }
        next = cli.ok(json!({"op":"step"}));
    }
    assert!(next["view"]["turn"].as_u64().unwrap() > 2);
    assert!(next["view"]["ai_timeouts"]
        .as_array()
        .unwrap()
        .iter()
        .all(|n| n.as_u64().unwrap() > 0));
}
