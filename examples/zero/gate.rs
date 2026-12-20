use serde_json::{json, Value};

const MIN_PAIRS: usize = 1024;

/// Each row uses one fresh seed and both seats. Head contains terminal rewards
/// (-1/0/1). The other rows contain challenger minus incumbent terminal rewards
/// with the same seed, deck, seat and frozen opponent in both runs.
pub fn assess(
    head: &[[i8; 2]],
    versus_greedy: &[[i8; 2]],
    versus_archive: &[[i8; 2]],
    invalid_pairs: usize,
) -> Value {
    let complete = head.len() >= MIN_PAIRS
        && head.len() == versus_greedy.len()
        && head.len() == versus_archive.len();
    let head = check(head, 1, 0.0, 0.0005);
    let greedy = check(versus_greedy, 2, -0.05, 0.025);
    let archive = check(versus_archive, 2, -0.05, 0.025);
    let passed = [&head, &greedy, &archive]
        .iter()
        .all(|group| group["passed"] == true);
    json!({
        "promoted": complete && invalid_pairs == 0 && passed,
        "invalid_pairs": invalid_pairs,
        "complete": complete,
        "min_pairs": MIN_PAIRS,
        "head": head,
        "versus_greedy": greedy,
        "versus_archive": archive,
    })
}

fn check(rows: &[[i8; 2]], limit: i8, threshold: f64, alpha: f64) -> Value {
    // Average the swapped seats, then convert reward to score (win 1, draw 0.5).
    // Head is relative to 50%. Other scores are relative to the incumbent.
    let mut counts = [0usize; 9];
    let mut total = 0_i64;
    for &[a, b] in rows {
        if !(-limit..=limit).contains(&a) || !(-limit..=limit).contains(&b) {
            return json!({"pairs": rows.len(), "passed": false, "error": "reward_out_of_range"});
        }
        counts[(a + b + 4) as usize] += 1;
        total += i64::from(a + b);
    }
    if rows.is_empty() {
        return json!({"pairs": 0, "passed": false, "error": "empty"});
    }
    let mean = total as f64 / (4.0 * rows.len() as f64);
    let floor = -f64::from(limit) / 2.0;

    // Invert a one-sided bounded-mean test. Under E[X] <= t each factor
    // 1 + bet * (X - t) / (t - floor) is nonnegative with expectation <= 1.
    // Independent pairs let us multiply factors, even if seats are correlated.
    // Markov's inequality and a union bound cover the fixed bets per evaluation.
    const BETS: [f64; 7] = [0.04, 0.08, 0.125, 0.2, 0.35, 0.6, 0.95];
    let cutoff = (BETS.len() as f64 / alpha).ln();
    let (mut low, mut high) = (floor, mean);
    for _ in 0..32 {
        let t = (low + high) / 2.0;
        if t <= floor {
            break;
        }
        let rejected = BETS.iter().any(|bet| {
            counts
                .iter()
                .enumerate()
                .filter(|(_, n)| **n > 0)
                .map(|(i, &n)| {
                    let x = (i as f64 - 4.0) / 4.0;
                    n as f64 * (bet * (x - t) / (t - floor)).ln_1p()
                })
                .sum::<f64>()
                > cutoff
        });
        if rejected {
            low = t;
        } else {
            high = t;
        }
    }
    json!({
        "pairs": rows.len(),
        "score_delta": mean,
        "lower_bound": low,
        "alpha": alpha,
        "threshold": threshold,
        "passed": low > threshold,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINS: [[i8; 2]; MIN_PAIRS] = [[1, 1]; MIN_PAIRS];
    const SAME: [[i8; 2]; MIN_PAIRS] = [[0, 0]; MIN_PAIRS];

    #[test]
    fn incumbent_and_challenger_can_both_lose_to_greedy() {
        let report = assess(&WINS, &SAME, &SAME, 0);
        assert_eq!(report["promoted"], true);
        assert_eq!(report["head"]["score_delta"], 0.5);
        assert_eq!(report["versus_greedy"]["score_delta"], 0.0);
    }

    #[test]
    fn seat_advantage_and_insignificant_leads_fail() {
        let mut head = [[1, -1]; MIN_PAIRS];
        assert_eq!(assess(&head, &SAME, &SAME, 0)["promoted"], false);
        head[..554].fill([1, 1]);
        head[554..].fill([-1, -1]);
        let report = assess(&head, &SAME, &SAME, 0);
        assert!(report["head"]["score_delta"].as_f64().unwrap() > 0.04);
        assert_eq!(report["promoted"], false);
        head[..620].fill([1, 1]);
        assert_eq!(assess(&head, &SAME, &SAME, 0)["promoted"], true);
    }

    #[test]
    fn regression_against_either_frozen_opponent_blocks_promotion() {
        let mut delta = SAME;
        delta[..60].fill([-2, -2]);
        assert_eq!(assess(&WINS, &delta, &SAME, 0)["promoted"], false);
        assert_eq!(assess(&WINS, &SAME, &delta, 0)["promoted"], false);
        delta[..60].fill([2, 2]);
        assert_eq!(assess(&WINS, &delta, &SAME, 0)["promoted"], true);
    }

    #[test]
    fn noninferiority_uses_uncertainty_in_the_paired_differences() {
        let mut delta = SAME;
        delta[..250].fill([2, 0]);
        delta[250..500].fill([0, -2]);
        assert_eq!(assess(&WINS, &delta, &SAME, 0)["promoted"], true);
        delta[500..560].fill([0, -2]);
        let report = assess(&WINS, &delta, &SAME, 0);
        let greedy = &report["versus_greedy"];
        assert!(greedy["score_delta"].as_f64().unwrap() > -0.05);
        assert!(greedy["lower_bound"].as_f64().unwrap() < -0.05);
        assert_eq!(report["promoted"], false);
    }

    #[test]
    fn rejects_missing_invalid_or_out_of_range_results() {
        assert_eq!(assess(&WINS, &SAME, &SAME, 1)["promoted"], false);
        assert_eq!(assess(&WINS, &SAME, &SAME[1..], 0)["promoted"], false);
        assert_eq!(
            assess(&WINS[1..], &SAME[1..], &SAME[1..], 0)["promoted"],
            false
        );
        assert_eq!(assess(&[], &[], &[], 0)["promoted"], false);
        let mut bad = WINS;
        bad[0] = [2, 0];
        assert_eq!(assess(&bad, &SAME, &SAME, 0)["promoted"], false);
        bad[0] = [i8::MIN, 3];
        assert_eq!(assess(&WINS, &SAME, &bad, 0)["promoted"], false);
    }
}
