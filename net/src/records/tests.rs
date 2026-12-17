use super::*;
use std::sync::OnceLock;

struct Temp(PathBuf);

impl Temp {
    fn new() -> Self {
        Self(std::env::temp_dir().join(format!("pair-test-{}", new_id().unwrap())))
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fixture(region: &str, dir: &Temp) -> (Duel<'static>, Recorder) {
    static CATALOGS: [OnceLock<Catalog>; 2] = [const { OnceLock::new() }; 2];
    let catalog = CATALOGS[usize::from(region == "en")].get_or_init(|| {
        Catalog::standard(region, Default::default())
            .unwrap()
            .with_printings()
            .unwrap()
    });
    let group = if region == "en" { "en-event" } else { "fuzhou" };
    let decks = ["01", "02"].map(|n| {
        let file = cardlab::library::project_root().join(format!("decks/{group}/{n}.json"));
        let deck: Deck = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
        catalog.printed_deck(&deck).unwrap()
    });
    (
        Duel::new(catalog, decks.each_ref(), 42).unwrap(),
        Recorder::new(&dir.0, region, catalog, decks.each_ref(), 42).unwrap(),
    )
}

fn read_rows(path: &Path) -> Vec<Value> {
    fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect()
}

#[test]
fn invalid_commands_never_enter_the_log_and_disconnects_prevent_export() {
    let dir = Temp::new();
    let (mut duel, mut log) = fixture("zh-CN", &dir);
    let actor = duel.actor();
    for (seat, revision, index) in [(1 - actor, 0, 0), (actor, 0, usize::MAX), (actor, 1, 0)] {
        assert!(log.apply(&mut duel, seat, revision, Some(index)).is_err());
    }
    assert_eq!(read_rows(log.path()).len(), 1);
    assert_eq!(duel.revision(), 0);
    assert!(!log.is_finished());
    log.apply(&mut duel, actor, 0, Some(0)).unwrap();
    log.abort("unexpected wire error: private-token").unwrap();
    assert!(log.is_finished());
    assert!(replay(log.path()).is_err());
    log.abort("disconnect").unwrap();
    let rows = read_rows(log.path());
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[2]["type"], "abort");
    assert!(!rows[2].to_string().contains("private-token"));
    assert!(log.apply(&mut duel, actor, 1, None).is_err());
    let out = dir.0.join("dataset.jsonl");
    assert!(export(log.path(), &out).is_err());
    assert!(!out.exists());
}

#[test]
fn concession_is_an_outcome_not_a_policy_move_and_late_corruption_is_rejected() {
    let dir = Temp::new();
    let (mut duel, mut log) = fixture("en", &dir);
    let mut expected = Vec::new();
    for _ in 0..3 {
        expected.push(duel.observation());
        let (seat, revision) = (duel.actor(), duel.revision());
        log.apply(&mut duel, seat, revision, Some(0)).unwrap();
    }
    let winner = duel.actor();
    log.apply(&mut duel, 1 - winner, 3, None).unwrap();
    let (region, frames) = replay(log.path()).unwrap();
    assert_eq!(region, "en");
    assert_eq!(frames.len(), 5);
    assert_eq!(frames[4].frame.view, duel.frame(0).frame.view);
    assert!(frames.iter().all(|f| f.frame.view["viewer"] == 0));
    assert!(log.is_finished());
    let out = dir.0.join("dataset.jsonl");
    assert_eq!(export(log.path(), &out).unwrap(), 3);
    let samples = read_rows(&out);
    assert_eq!(samples.len(), 3);
    for (sample, view) in samples.iter().zip(expected) {
        assert_eq!(sample["observation"], view);
        assert_eq!(sample["seat"], view["actor"]);
        assert_eq!(sample["action_index"], 0);
        assert_eq!(sample["action"], view["actions"][0]);
        assert_eq!(sample["terminal_reason"], "conceded");
        assert_eq!(
            sample["reward"],
            if sample["seat"] == winner { 1 } else { -1 }
        );
        assert!(sample.get("seed").is_none() && sample.get("decks").is_none());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for p in [log.path(), &out] {
            assert_eq!(fs::metadata(p).unwrap().permissions().mode() & 0o077, 0);
        }
    }
    let mut rows = read_rows(log.path());
    rows.last_mut().unwrap()["reward"] = json!([0, 0]);
    let mut corrupt = File::create(log.path()).unwrap();
    for row in rows {
        line(&mut corrupt, &row).unwrap();
    }
    let bad = dir.0.join("bad.jsonl");
    assert!(export(log.path(), &bad).is_err());
    assert!(!bad.exists());
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 2);
}

#[test]
fn full_game_exports_both_seats_in_order() {
    let dir = Temp::new();
    let (mut duel, mut log) = fixture("zh-CN", &dir);
    while !duel.ended() {
        let (seat, revision) = (duel.actor(), duel.revision());
        let obs = duel.observation();
        let index = obs["actions"]
            .as_array()
            .unwrap()
            .iter()
            .position(|a| matches!(a["action"].as_str(), Some("end" | "ready")))
            .unwrap_or(0);
        log.apply(&mut duel, seat, revision, Some(index)).unwrap();
    }
    let out = dir.0.join("decisions.jsonl");
    assert_eq!(export(log.path(), &out).unwrap(), duel.revision());
    let rows = read_rows(&out);
    assert_eq!(rows.len(), duel.revision());
    for seat in [0, 1] {
        assert!(rows.iter().any(|row| row["seat"] == seat));
    }
    for (i, row) in rows.iter().enumerate() {
        assert_eq!(row["revision"], i);
        assert_eq!(row["source"], "human:pair");
        assert_eq!(row["region"], "zh-CN");
        assert_eq!(row["terminal_reason"], "deck_out");
    }
    assert!(export(log.path(), &out).is_err());
    assert_eq!(read_rows(&out), rows);
}

#[test]
fn write_failure_closes_the_journal() {
    let dir = Temp::new();
    let (mut duel, mut log) = fixture("zh-CN", &dir);
    log.file = File::open(log.path()).unwrap();
    let actor = duel.actor();
    assert!(log.apply(&mut duel, actor, 0, Some(0)).is_err());
    assert!(log.is_finished());
    assert!(read(log.path()).is_err());
}
