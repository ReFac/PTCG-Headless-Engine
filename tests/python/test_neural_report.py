"""Verify archived neural runs from the seat-level records without retraining."""
from collections import Counter
import hashlib
import json
from pathlib import Path
from unittest import TestCase


ROOT = Path(__file__).resolve().parents[2]
REPORTS = ROOT / "reports/training/neural"


def read(name):
    return json.loads((REPORTS / f"{name}.json").read_bytes())


class NeuralReports(TestCase):
    def test_frozen_training_run(self):
        run = read("run")
        data = (ROOT / "models/neural.json").read_bytes()
        self.assertEqual(hashlib.sha256(data).hexdigest(), run["hashes"]["models/neural.json"])
        model = json.loads(data)
        self.assertEqual(run["training_games"], model["games"])
        self.assertEqual(sum(map(sum, run["wdl"])), model["games"])
        self.assertEqual(run["parameters"], len(model["weights"]))
        self.assertEqual(run["cards"], sum(t is not None for t in model["tokens"]))
        self.assertGreater(run["multi"], 0)
        self.assertLessEqual(run["multi"], run["rollouts"])
        self.assertLessEqual(run["rollouts"], run["sims"] * run["searches"])

    def test_matched_deals_and_recomputed_win_counts(self):
        run = read("run")
        trained = json.loads((ROOT / "models/battle.json").read_bytes())["weights"]
        for mode, size in [("all", 29), ("holdout", 8)]:
            ref = read(f"{mode}-128")
            self.assertEqual(len(set(ref["ranks"])), size)
            self.assertEqual(ref["sims"], 128)
            self.assertEqual(ref["training_games"], run["training_games"])
            deals = [ranks for ranks, _ in ref["records"]]
            self.assertEqual(len(deals), ref["pairs"])
            self.assertEqual(sum(a == b for a, b in deals) * 2, len(deals))
            variants = ["0", "prior", "128"]
            if mode == "all":
                variants.append("no-cards")
            for variant in variants:
                with self.subTest(mode=mode, variant=variant):
                    r = read(f"{mode}-{variant}")
                    self.assertEqual(r["trained_weights"], trained)
                    if variant != "no-cards":
                        self.assertEqual(r["model_fnv1a64"], ref["model_fnv1a64"])
                    self.assertEqual(r["seed_start"], ref["seed_start"])
                    self.assertEqual([row[0] for row in r["records"]], deals)
                    counts = Counter(outcome for _, pair in r["records"] for outcome in pair)
                    s = r["summary"]
                    self.assertEqual(s["invalid_pairs"], 0)
                    self.assertEqual(s["valid_games"], 2 * len(deals))
                    self.assertEqual([counts[k] for k in "WDL"], [s["wins"], s["draws"], s["losses"]])
                    self.assertAlmostEqual(s["win_rate"], counts["W"] / s["valid_games"])
