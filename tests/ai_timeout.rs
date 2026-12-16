//! Drive each public runner with a zero inference budget. Keep the environment
//! change local to this child process so parallel policy tests stay deterministic.
mod common;
use common::Jsonl;
use serde_json::{json, Value};
use std::process::Command;

#[test]
fn batch_and_local_opponents_use_the_same_timeout_while_players_remain_in_control() {
    let mut server = Jsonl::new(
        Command::new(env!("CARGO_BIN_EXE_ptcg-headless"))
            .args(["serve", "en"])
            .env("PTCG_AI_TIMEOUT_MS", "0"),
    );
    let deck: Value = serde_json::from_str(include_str!("../decks/en-fire.json")).unwrap();
    let batch = server.ok(json!({"op":"batch","games":1,"seed":42,"decks":[deck,deck]}));
    for count in batch["ai_timeouts"].as_array().unwrap() {
        assert!(count.as_u64().unwrap() > 1);
    }
    assert_eq!(batch["truncated"], 0);
    for client in ["learner", "player"] {
        let mut view = server.ok(json!({
            "op":format!("{client}_reset"), (client):0,
            "seed":42, "decks":[deck,deck], "opponent":"greedy"
        }));
        for _ in 0..7 {
            assert_eq!(view["actor"], 0);
            assert_eq!(view["ai_timeouts"][0], 0);
            assert_eq!(view, server.ok(json!({"op":"observe"})));
            let actions = view["actions"].as_array().unwrap();
            let index = actions
                .iter()
                .position(|a| matches!(a["action"].as_str(), Some("ready" | "end" | "skip")))
                .unwrap_or(0);
            view = server.ok(json!({"op":"step","index":index}));
        }
        assert!(view["ai_timeouts"][1].as_u64().unwrap() > 1);
        assert!(view["turn"].as_u64().unwrap() > 2);
    }
}
