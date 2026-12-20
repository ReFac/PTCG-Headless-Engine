"""Check the frozen experiments using only local records and the standard library."""

import json
from collections import Counter
from itertools import combinations
from pathlib import Path
from unittest import TestCase

from tools import expert_report

ROOT = Path(__file__).resolve().parents[2]
MODELS = ROOT / "models"
RUN = ROOT / "reports/training/experts"


def read(path):
    return json.loads(path.read_bytes())


def fingerprint(path):
    h = 0xCBF29CE484222325
    for byte in path.read_bytes():
        h = ((h ^ byte) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return f"{h:016x}"


class ExpertRun(TestCase):
    def test_matrix_training_pairs_and_saved_policy(self):
        protocol = read(RUN / "protocol.json")["training"]
        summary = read(RUN / "summary-32.json")
        k = protocol["cluster_count"]
        for lang, count in (("zh-CN", 357), ("en", 336)):
            data = read(RUN / f"matrix-{lang}.json")
            parent = f"league-{lang}.json"
            path = MODELS / f"experts-{lang}.json"
            model = read(path)
            hashes = summary["fingerprints"][lang]
            self.assertEqual(fingerprint(path), hashes["candidate"])
            self.assertEqual(fingerprint(MODELS / parent), hashes["regional"])
            self.assertEqual(
                data["weights_fnv1a64"],
                {**hashes["components"], parent: hashes["regional"]},
            )
            self.assertEqual(model["layers"], read(MODELS / parent)["layers"])
            self.assertFalse(model["experts"]["control"])
            for key in ("router", "matrix"):
                self.assertEqual(model["experts"][key], data[key])
            self.assertEqual(data["training_decks"], count)
            self.assertEqual(data["variants"], 336)
            self.assertTrue(
                set(data["fuzhou_train_ranks"]).isdisjoint(
                    [2, 3, 9, 19, 20, 21, 23, 32]
                )
            )
            groups = [g["members"] for g in data["groups"]]
            self.assertEqual(
                sorted(x for ids in groups for x in ids), list(range(count))
            )
            self.assertEqual(
                [tuple(row["groups"]) for row in data["matchups"]],
                list(combinations(range(k), 2)),
            )
            self.assertEqual(data["invalid_pairs"], 0)
            self.assertEqual(
                data["valid_games"], k * (k - 1) * protocol["matchup_pairs"]
            )
            prior = data["prior_games"]
            for row in data["matchups"]:
                i, j = row["groups"]
                scores = Counter()
                self.assertEqual(len(row["samples"]), protocol["matchup_pairs"])
                for a, b, x, y in row["samples"]:
                    self.assertIn(a, groups[i])
                    self.assertIn(b, groups[j])
                    scores.update([x, y])
                self.assertEqual(
                    [scores[r] for r in "WDL"],
                    [row[f] for f in ("wins", "draws", "losses")],
                )
                self.assertEqual(
                    sum(scores[r] for r in "WDL"), 2 * protocol["matchup_pairs"]
                )
                p = (scores["W"] + (scores["D"] + prior) / 2) / (scores.total() + prior)
                self.assertAlmostEqual(data["matrix"][i][j], p, places=6)
                self.assertAlmostEqual(data["matrix"][j][i], 1 - p, places=6)

    def test_matched_ppo_and_inference_parity(self):
        cfg = read(RUN / "protocol.json")["training"]
        for lang in ("zh-CN", "en"):
            paired = []
            for control, directory in [(False, RUN), (True, RUN / "control")]:
                d = read(directory / f"training-{lang}.json")
                self.assertEqual(
                    (d["region"], d["control"], d["parent"], d["trainable"]),
                    (lang, control, f"league-{lang}.json", 12816),
                )
                self.assertEqual(len(d["rounds"]), cfg["rounds"])
                seeds = []
                for i, step in enumerate(d["rounds"], start=cfg["offset"]):
                    (row,) = step["regions"]
                    seeds.append((step["past"], row["seed"]))
                    self.assertEqual(
                        (step["iteration"], row["region"], row["truncated"]),
                        (i, lang, 0),
                    )
                    self.assertEqual(sum(row["loss_draw_win"]), cfg["games"])
                    self.assertEqual(row["examples"], step["rows"])
                    self.assertLess(max(step["max_value_logp_error"]), 5e-4)
                    self.assertEqual(step["mean_abs_matchup"] == 0, control)
                    uniform = all(abs(p - 0.125) < 1e-6 for p in step["mean_routing"])
                    self.assertEqual(uniform, control)
                paired.append((d["seed"], seeds))
            self.assertEqual(*paired)

    def test_recompute_paired_reports(self):
        protocol = read(RUN / "protocol.json")
        for budget in (protocol["primary_sims"], protocol["secondary_sims"]):
            r = expert_report.report(RUN, budget, RUN / "control")
            self.assertEqual(r, read(RUN / f"summary-{budget}.json"))
            self.assertEqual(r["comparison"]["overall"]["invalid_pairs"], 0)
            for name in protocol["sets"]:
                data = read(RUN / f"{name}-{budget}.json")
                self.assertEqual(data["seed_block"], protocol["seed_block"])
                self.assertEqual(data["timeout_ms"], protocol["timeout_ms"])
                self.assertEqual(data["pairs"], protocol["pairs_per_set"])

    def test_historical_reference_uses_identical_deals(self):
        cfg = read(RUN / "historical-protocol.json")
        pairs = []
        key = None
        for name in ("experts", "league"):
            row = read(RUN / f"{name}-v1.json")
            self.assertEqual(
                row["model_fnv1a64"], fingerprint(MODELS / f"{name}-zh-CN.json")
            )
            self.assertEqual(
                row["opponent_fnv1a64"], fingerprint(MODELS / "neural.json")
            )
            self.assertEqual(
                (row["sims"], row["opponent_sims"]), (cfg["sims_both"],) * 2
            )
            self.assertEqual(
                (row["pairs"], row["seed_block"]), (cfg["pairs"], cfg["seed_block"])
            )
            self.assertEqual(row["summary"]["invalid_pairs"], 0)
            current = (
                row["seed_start"],
                row["deck_fnv1a64"],
                row["league_components"],
                [r["decks"] for r in row["records"]],
            )
            if key is not None:
                self.assertEqual(current, key)
            key = current
            results = [[g["result"] for g in r["games"]] for r in row["records"]]
            self.assertEqual(sum(p.count("W") for p in results), row["summary"]["wins"])
            pairs.append(results)
        self.assertEqual(
            expert_report.comparison([pairs]), read(RUN / "historical-delta.json")
        )
