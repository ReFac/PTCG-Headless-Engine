"""Audit the saved training and paired evaluation data without running a model."""

from hashlib import sha256
from itertools import combinations
import json
import math
import statistics
from pathlib import Path
from unittest import TestCase


ROOT = Path(__file__).resolve().parents[2]
REPORTS = ROOT / "reports/training/upgrade"
HOLDOUT = {2, 3, 9, 19, 20, 21, 23, 32}


def read(stem):
    return json.loads((REPORTS / f"{stem}.json").read_bytes())


def score(wdl):
    return (wdl[0] + 0.5 * wdl[1]) / sum(wdl)


class LeagueReports(TestCase):
    def test_training_counts_and_model_shapes(self):
        seeds = set()
        for name, rank, games, examples in (
            ("league", 0, 8192, 441515),
            ("specialist-17", 17, 6144, 351564),
        ):
            report = read(name)
            self.assertEqual(report["rank"], rank)
            self.assertEqual(report["parent"], "league.json" if rank else None)
            model = json.loads((ROOT / f"models/{name}.json").read_bytes())
            self.assertEqual(model["format"], "league-v1")
            self.assertEqual(sum(map(len, model["layers"])), report["parameters"])
            self.assertTrue(
                all(math.isfinite(w) for layer in model["layers"] for w in layer)
            )
            for i, row in enumerate(report["rounds"]):
                self.assertEqual(row["iteration"], i)
                self.assertEqual(
                    sum(r["examples"] for r in row["regions"]), row["rows"]
                )
                examples -= row["rows"]
                for region in row["regions"]:
                    self.assertEqual(region["truncated"], 0)
                    n = sum(region["loss_draw_win"])
                    games -= n
                    start = int(region["seed"])
                    self.assertTrue(seeds.isdisjoint(range(start, start + n)))
                    seeds.update(range(start, start + n))
            self.assertEqual((games, examples), (0, 0))

    def test_training_field_and_response_gap(self):
        m = read("metagame")
        ranks, matrix, mix = m["ranks"], m["matrix"], m["nash"]
        self.assertTrue(HOLDOUT.isdisjoint(ranks))
        self.assertEqual(
            [x["ranks"] for x in m["matchups"]], list(map(list, combinations(ranks, 2)))
        )
        self.assertAlmostEqual(sum(mix), 1)
        self.assertGreaterEqual(min(mix), 0)
        games = 0
        for x in m["matchups"]:
            i, j = map(ranks.index, x["ranks"])
            wdl = [x[k] for k in ("wins", "draws", "losses")]
            self.assertEqual(
                sum(wdl), (m["pairs_per_matchup"] - x["invalid_pairs"]) * 2
            )
            games += sum(wdl)
            self.assertAlmostEqual(matrix[i][j], score(wdl))
            self.assertAlmostEqual(matrix[i][j] + matrix[j][i], 1)
        self.assertEqual(games, m["valid_games"])
        responses = [
            sum(a * b for a, b in zip(row, mix, strict=True)) for row in matrix
        ]
        self.assertAlmostEqual(max(responses) - 0.5, m["exploitability"])
        for candidate in m["ranking"]:
            i = ranks.index(candidate["rank"])
            self.assertAlmostEqual(candidate["vs_equilibrium"], responses[i])
            self.assertAlmostEqual(candidate["uniform"], sum(matrix[i]) / len(ranks))

    def test_specialist_replaces_only_the_selected_deck(self):
        d, m = read("specialist-eval"), read("metagame")
        self.assertEqual(d["training_signature"], m["training_signature"])
        self.assertEqual(d["rank"], read("specialist-17")["rank"])
        self.assertEqual(
            [x["ranks"] for x in d["matchups"]],
            [[d["rank"], r] for r in m["ranks"] if r != d["rank"]],
        )
        for i in (0, 1):
            rows = [x["wdl"][i] for x in d["matchups"]]
            self.assertEqual([sum(v) for v in zip(*rows, strict=True)], d["wdl"][i])
            self.assertEqual(sum(d["wdl"][i]), d["valid_games_per_policy"])
            self.assertAlmostEqual(score(d["wdl"][i]), d["scores"][i])
        hist = [
            sum(v)
            for v in zip(*(x["score_changes"] for x in d["matchups"]), strict=True)
        ]
        self.assertEqual(hist, d["score_changes"])
        self.assertEqual(2 * sum(hist), d["valid_games_per_policy"])
        self.assertAlmostEqual(
            sum((i - 4) * n for i, n in enumerate(hist)) / (4 * sum(hist)),
            d["score_delta"],
        )
        self.assertAlmostEqual(d["scores"][1] - d["scores"][0], d["score_delta"])

    def test_certificates_are_counted_once_per_turn(self):
        p = read("proofs")
        rows = p["records"]
        self.assertEqual(p["training_ranks"], read("metagame")["ranks"])
        self.assertEqual(len(rows), p["opportunities"])
        self.assertEqual(len({(r["deal"], r["turn"]) for r in rows}), len(rows))
        self.assertEqual(len({r["deal"] for r in rows}), p["games_with_proof"])
        self.assertEqual(sum(len(r["certificate"]) > 1 for r in rows), p["multi_step"])
        self.assertEqual(sum(p["league_with_proofs"].values()), len(rows))
        for policy in ("league", "transfer"):
            stats = p[f"{policy}_policy"]
            won = sum(r[f"{policy}_won_turn"] for r in rows)
            self.assertEqual(
                (stats["won_turn"], stats["missed"]), (won, len(rows) - won)
            )
            self.assertEqual(
                stats["different_first"],
                sum(r[f"{policy}_first"] != r["certificate"][0] for r in rows),
            )

    def check_scores(self, d):
        rows = d["records"]
        self.assertEqual((len(rows), len(rows) * 2), (d["pairs"], d["games"]))
        for i, row in enumerate(rows):
            self.assertEqual(len(row["games"]), 2)
            self.assertEqual(row["decks"][0] == row["decks"][1], i % 2 == 0)
        for key, subset in (
            ("summary", rows),
            ("mirror", rows[::2]),
            ("distinct", rows[1::2]),
        ):
            s = d[key]
            valid = [
                r
                for r in subset
                if all(g["result"] in ("W", "D", "L") for g in r["games"])
            ]
            self.assertEqual(len(subset) - len(valid), s["invalid_pairs"])
            results = [g["result"] for r in valid for g in r["games"]]
            self.assertEqual(len(results), s["valid_games"])
            self.assertEqual(
                [results[i::2].count("W") for i in range(2)], s["wins_by_seat"]
            )
            wdl = [results.count(t) for t in "WDL"]
            self.assertEqual(wdl, [s["wins"], s["draws"], s["losses"]])
            self.assertAlmostEqual(score(wdl), s["score_rate"])
            self.assertAlmostEqual(wdl[0] / len(results), s["win_rate"])

    def test_v1_identical_seeds_decks_and_seats(self):
        a, b = read("league-v1"), read("transfer-v1")
        for key in (
            "seed_start",
            "opponent_fnv1a64",
            "sims",
            "opponent_sims",
            "deck_fnv1a64",
            "timeout_ms",
        ):
            self.assertEqual(a[key], b[key])
        self.assertEqual(set(map(int, a["deck_fnv1a64"])), HOLDOUT)
        self.assertEqual(
            [r["decks"] for r in a["records"]], [r["decks"] for r in b["records"]]
        )
        self.check_scores(a)
        self.check_scores(b)

    def test_holdout_scores(self):
        d = read("zh-CN-holdout-32")
        self.assertEqual(set(map(int, d["deck_fnv1a64"])), HOLDOUT)
        self.check_scores(d)

    def test_novel_deck_scores(self):
        for region in ("zh-CN", "en"):
            for sims in (0, 32):
                self.check_scores(read(f"{region}-novel-{sims}"))

    def test_frozen_artifacts(self):
        hashes = read("run")["sha256"]
        for name in (
            "league.json",
            "specialist-17.json",
            "hand.json",
            "neural.json",
            "transfer.bin",
        ):
            self.assertIn(f"models/{name}", hashes)
        for name, expected in hashes.items():
            self.assertEqual(
                sha256((ROOT / name).read_bytes()).hexdigest(), expected, name
            )

    def test_matched_improvement_and_equal_budget(self):
        a, b, fresh = map(read, ("league-v1", "transfer-v1", "league-v1-equal"))
        control = read("transfer-v1-equal")
        for d in (a, b, fresh, control):
            self.assertEqual(d["summary"]["valid_games"], d["games"])
            self.assertEqual(d["summary"]["invalid_pairs"], 0)
            self.assertEqual(d["timeout_ms"], 10000)
        self.check_scores(fresh)
        self.check_scores(control)
        for key in (
            "seed_start",
            "deck_fnv1a64",
            "opponent_fnv1a64",
            "sims",
            "opponent_sims",
        ):
            self.assertEqual(fresh[key], control[key])
        self.assertEqual(control["model_fnv1a64"], b["model_fnv1a64"])
        self.assertEqual(
            [r["decks"] for r in fresh["records"]],
            [r["decks"] for r in control["records"]],
        )
        for field in (
            "deck_fnv1a64",
            "model_fnv1a64",
            "league_components",
            "opponent_fnv1a64",
        ):
            self.assertEqual(a[field], fresh[field])
        self.assertEqual((fresh["sims"], fresh["opponent_sims"]), (128, 128))
        self.assertEqual(fresh["games"], 1024)
        self.assertGreaterEqual(
            int(fresh["seed_start"]), int(a["seed_start"]) + a["pairs"]
        )

        def block(d, i):
            return (
                sum(
                    g["result"] == "W"
                    for row in d["records"][i : i + 2]
                    for g in row["games"]
                )
                / 4
            )

        for left, right, key in (
            (a, b, "win_rate_delta_vs_v1"),
            (fresh, control, "equal_budget_delta_vs_v1"),
        ):
            delta = [
                block(left, i) - block(right, i) for i in range(0, left["pairs"], 2)
            ]
            summary = read("run")["evaluation"][key]
            self.assertEqual(summary["blocks"], len(delta))
            avg = statistics.mean(delta)
            radius = 1.96 * statistics.stdev(delta) / math.sqrt(len(delta))
            self.assertAlmostEqual(avg, summary["mean"])
            lo, hi = summary["paired_normal_ci95"]
            self.assertAlmostEqual(avg - radius, lo)
            self.assertAlmostEqual(avg + radius, hi)

    def test_hand_and_batched_policy(self):
        hand = read("hand")
        self.assertEqual(sum(hand["train"]["games"]), 11379)
        self.assertEqual({r["region"] for r in hand["evaluation"]}, {"zh-CN", "en"})
        for row in hand["evaluation"]:
            self.assertEqual(row["split"], "dev")
            for metric in ("presence_brier", "copies_mse"):
                old, new = row["scores"][metric]
                self.assertTrue(0 <= new < old)
        batch = read("batch-check")["rounds"][0]
        self.assertEqual(batch["rows"], batch["policy_batches"]["decisions"])
        self.assertTrue(1 < batch["policy_batches"]["peak"] <= 64)
        for row in [batch, *read("league")["rounds"], *read("specialist-17")["rounds"]]:
            self.assertLess(max(row["max_value_logp_error"]), 0.0005)
            self.assertTrue(0 <= row["clip_fraction"] <= 1)
