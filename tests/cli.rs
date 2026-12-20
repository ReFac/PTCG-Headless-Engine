mod common;
use common::Jsonl;
use serde_json::{json, Value};
use std::process::Command;

const PRIMARY: &str = env!("CARGO_BIN_EXE_ptcg-headless");
const LEGACY: &str = env!("CARGO_BIN_EXE_cardlab");

fn serve(args: &[&str]) -> Jsonl {
    Jsonl::new(Command::new(LEGACY).arg("serve").args(args))
}

fn output(cmd: &mut Command) -> String {
    let result = cmd.output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    String::from_utf8(result.stdout).unwrap()
}

#[test]
fn two_seeded_runs_identical_and_invalid_requests_recover() {
    let d: Value = serde_json::from_str(include_str!("../decks/en-fire.json")).unwrap();
    let mut server = serve(&["en"]);
    let batch = json!({"op":"batch","decks":[d,d],"seed":84,"games":30});
    let rows = [
        json!({"op":"observe"}),
        batch.clone(),
        json!({"op":"reset","decks":[d,d],"seed":4}),
        json!({"op":"step","index":10}),
        json!({"op":"observe"}),
        batch,
    ]
    .map(|req| server.request(req));
    assert_eq!(rows.len(), 6);
    assert!(rows[0]["error"].is_string());
    assert!(rows[3]["error"].is_string());
    assert_eq!(rows[1]["games"], 30);
    assert_eq!(rows[1], rows[5]);
    assert_eq!(rows[2], rows[4]);

    // Cross the u64 boundary within a batch and compare every aggregate to
    // an independent game at each explicit seed, including 0 and 1.
    let mut run = |seed: u64, games: u32| {
        server.ok(json!({"op":"batch","decks":[d,d],"seed":seed,"games":games}))
    };
    let combined = run(u64::MAX - 1, 4);
    let single = [u64::MAX - 1, u64::MAX, 0, 1].map(|seed| run(seed, 1));
    for key in [
        "/games",
        "/steps",
        "/turns",
        "/draws",
        "/truncated",
        "/wins/0",
        "/wins/1",
    ] {
        let count = |r: &Value| r.pointer(key).unwrap().as_u64().unwrap();
        assert_eq!(
            count(&combined),
            single.iter().map(count).sum::<u64>(),
            "{key}"
        );
    }
}

#[test]
fn zero_policy_loads_only_the_requested_checkpoint_and_matches_seeded_runs() {
    let path = std::env::temp_dir().join(format!("ptcg-zero-{}.json", rand::random::<u64>()));
    let mut server = Jsonl::new(
        Command::new(PRIMARY)
            .args(["serve", "zh-CN"])
            .env("PTCG_ZERO_MODEL", &path),
    );
    let a: Value = serde_json::from_str(include_str!("../decks/fuzhou/05.json")).unwrap();
    let b: Value = serde_json::from_str(include_str!("../decks/fuzhou/08.json")).unwrap();
    let request =
        json!({"op":"batch","decks":[a,b],"seed":84,"games":2,"policies":["zero","trained"]});
    assert!(server.request(request.clone())["error"]
        .as_str()
        .unwrap()
        .contains(&path.display().to_string()));

    let checkpoint = json!({"weights":cardlab::zero::Weights::default()});
    std::fs::write(&path, checkpoint.to_string()).unwrap();
    let summary = server.ok(request.clone());
    assert_eq!(summary["games"], 2);
    assert_eq!(server.ok(request), summary);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn learner_controls_one_seat_with_its_own_observations_and_can_read_local_card_data() {
    let d: Value = serde_json::from_str(include_str!("../decks/fuzhou/05.json")).unwrap();
    let other: Value = serde_json::from_str(include_str!("../decks/fuzhou/08.json")).unwrap();
    let mut server = serve(&["zh-CN", "--env", "configs/baseline.json"]);
    let rows = [
        json!({"op":"card","id":"cn-0c021ace735cf0fd"}),
        json!({"op":"card","id":"cn-297fdf265acad143"}),
        json!({"op":"validate","deck":other}),
        json!({"op":"learner_reset","decks":[d,other],"learner":1,"opponent":"trained","seed":17}),
        json!({"op":"learner_reset","decks":[d,other],"learner":2,"opponent":"trained","seed":17}),
        json!({"op":"observe"}),
        json!({"op":"step","index":0}),
    ]
    .map(|req| server.request(req));
    assert_eq!(rows.len(), 7);
    let card = &rows[0]["compiled"]["kind"]["Pokemon"];
    assert_eq!(card["attacks"][0]["cost"], json!(["Psychic", "Colorless"]));
    assert_eq!(card["weakness"], "Darkness");
    assert!(card["retreat"].is_number());
    assert_eq!(rows[0]["source"]["attacks"][0]["damage"], "20+");
    assert_eq!(
        rows[1]["source"]["review_fields"],
        json!(["attacks[0].cost"])
    );
    assert_eq!(
        rows[1]["compiled"]["kind"]["Pokemon"]["attacks"][0]["cost"],
        json!(["Colorless"])
    );
    assert_eq!(rows[2]["valid"], true);
    assert_eq!(rows[3]["actor"], 1);
    assert!(rows[4]["error"].is_string());
    assert_eq!(rows[3], rows[5]);
    assert_eq!(rows[6]["actor"], 1);
    assert!(rows[6]["boards"][0].get("hand").is_none());
}

#[test]
fn clock_and_concession_are_local_player_controls_only() {
    let d: Value = serde_json::from_str(include_str!("../decks/en-fire.json")).unwrap();
    let mut server = serve(&["en"]);
    let elapsed = json!({"op":"clock","elapsed_ms":1800000});
    let concede = json!({"op":"concede"});
    let rows = [
        json!({"op":"reset","decks":[d,d],"seed":3}),
        elapsed.clone(),
        concede.clone(),
        json!({"op":"observe"}),
        json!({"op":"learner_reset","decks":[d,d],"seed":4,"learner":0,"opponent":"trained"}),
        elapsed.clone(),
        concede.clone(),
        json!({"op":"observe"}),
        json!({"op":"player_reset","decks":[d,d],"seed":4,"player":1,"opponent":"greedy",
            "options":{"clock":{"format":"international_swiss","round_minutes":30},"mulligan_judge":"international"}}),
        elapsed,
        json!({"op":"clock","elapsed_ms":0}),
        json!({"op":"observe"}),
        concede.clone(),
        concede,
        json!({"op":"reset","decks":[d,d],"seed":3}),
    ].map(|req| server.request(req));
    for r in [0, 4] {
        assert_eq!(rows[r], rows[r + 3]);
        assert!(rows[r].get("can_concede").is_none() && rows[r].get("clock").is_none());
        assert!(rows[r + 1]["error"].is_string() && rows[r + 2]["error"].is_string());
    }
    assert_eq!(rows[8]["player"], 1);
    assert_eq!(rows[8]["can_concede"], true);
    assert_eq!(
        rows[9]["clock"]["last_turn"],
        rows[9]["turn"].as_u64().unwrap() + 3
    );
    assert!(rows[10]["error"].is_string());
    assert_eq!(rows[9], rows[11]);
    assert_eq!(rows[12]["outcome"], json!({"winner":0,"reason":"conceded"}));
    assert_eq!(rows[12]["can_concede"], false);
    assert!(rows[12].get("hand").is_none() && rows[13]["error"].is_string());
    assert_eq!(rows[0], rows[14]);
}

#[test]
fn run_from_another_directory_with_local_deck_paths_and_both_languages() {
    let project = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    for (region, alias) in [("en", "English"), ("zh-CN", "简中")] {
        let run = |lang: &str, explicit_root: bool| {
            let mut cmd = Command::new(PRIMARY);
            cmd.current_dir(project.join("decks"))
                .env_remove("PTCG_HEADLESS_ROOT");
            if explicit_root {
                cmd.env("PTCG_HEADLESS_ROOT", project);
            }
            serde_json::from_str::<Value>(&output(cmd.args([
                "run",
                lang,
                &format!("{region}-fire.json"),
                &format!("{region}-water.json"),
                "1",
                "42",
                "trained",
                "greedy",
            ])))
            .unwrap()
        };
        let summary = run(region, false);
        assert_eq!(summary["games"], 1);
        assert_eq!(summary["truncated"], 0);
        assert_eq!(summary, run(alias, true));
    }
}

#[test]
fn primary_and_legacy_binaries_report_their_own_names() {
    for (binary, name) in [(PRIMARY, "ptcg-headless"), (LEGACY, "cardlab")] {
        let help = output(Command::new(binary).arg("--help"));
        assert!(help.contains(&format!("{name} run ")));
    }
}

#[test]
fn regional_paths_use_the_catalog_but_single_sets_and_custom_files_are_raw() {
    let query = |region: &str, id: &str, file: &std::path::Path| {
        let text = output(
            Command::new(PRIMARY)
                .args(["card", region, id, "--cards"])
                .arg(file),
        );
        serde_json::from_str::<Value>(&text).unwrap()
    };
    for (region, id, printing, reprint) in [
        ("en", "sv5-14", "sv5-14", "sv8pt5-7"),
        ("zh-CN", "cn-001381e4696d1629", "CSV1C-008", "CSVH4pC-001"),
    ] {
        let regional = query(region, id, format!("data/{region}.jsonl").as_ref());
        assert_eq!(regional["scope"]["mode"], "standard");
        let merged = regional["source"]["printings"].as_array().unwrap();
        assert!(merged.contains(&json!(printing)) && merged.contains(&json!(reprint)));
        let set_path = |pid: &str| {
            let row = regional["catalog"]["printings"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["region"] == region && row["id"] == pid)
                .unwrap();
            let set_code = row["set_code"].as_str().unwrap();
            format!("data/sets/{region}/{set_code}.jsonl")
        };
        let path = set_path(printing);
        let local = query(region, id, path.as_ref());
        assert_eq!(local["scope"]["mode"], "raw");
        assert_eq!(local["source"]["printings"], json!([printing]));
        let later = cardlab::Catalog::load(set_path(reprint)).unwrap();
        assert_eq!(later.source(id).unwrap()["printings"], json!([reprint]));

        let dir = std::env::temp_dir().join(format!("ptcg-cli-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let external = dir.join(format!("{region}.jsonl"));
        std::fs::copy(path, &external).unwrap();
        let custom = query(region, id, &external);
        std::fs::remove_file(external).unwrap();
        std::fs::remove_dir(dir).unwrap();
        assert_eq!(custom, local);
    }
}

#[test]
fn raw_sources_cannot_apply_release_dates_without_the_catalog() {
    let env = cardlab::Environment {
        as_of: Some("2026-11-20".into()),
        ..Default::default()
    };
    for file in ["data/en.jsonl", "data/sets/en/TEF.jsonl"] {
        let error = cardlab::Catalog::load_with_environment(file, env.clone())
            .err()
            .unwrap();
        assert!(error.contains("as_of requires the bilingual release catalog"));
    }
}
