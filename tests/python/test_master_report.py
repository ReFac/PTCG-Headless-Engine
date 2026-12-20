"""Cross-check the recorded curriculum, active card vocabulary and frozen checkpoint."""
from collections import Counter
import gzip
import hashlib
import json
from pathlib import Path
from unittest import TestCase


ROOT = Path(__file__).resolve().parents[2]
REPORTS = ROOT / "reports/training/master"


class MasterReports(TestCase):
    def test_model_and_training_artifacts(self):
        run = json.loads((REPORTS / "run.json").read_bytes())
        for path, expected in run["sha256"].items():
            self.assertEqual(hashlib.sha256((ROOT / path).read_bytes()).hexdigest(), expected, path)

    def test_each_active_card_has_exposure_and_a_gradient(self):
        coverage = json.loads((REPORTS / "coverage.json").read_bytes())
        keys = set()
        targets = Counter()
        for region in coverage["catalogs"]:
            cards = region["cards"]
            self.assertEqual(len(cards), region["total"])
            self.assertEqual(len(cards), region["seen"])
            self.assertEqual(len(cards), region["played_or_deployed"])
            self.assertEqual(sum(bool(r["decisions"]["played"]) for r in cards), region["played"])
            for card in cards:
                key = region["region"], card["id"]
                self.assertNotIn(key, targets)
                targets[key] = 3
                keys.add(card["key"])
                self.assertTrue(card["updated"] and card["nonzero_gradient"])
                seen = card["decisions"]
                self.assertGreater(seen["hand"], 0)
                self.assertLessEqual(seen["played"], seen["legal"])
                self.assertGreater(seen["played"] + seen["on_field"], 0)
        for name in ("unique", "updated", "nonzero_gradient"):
            self.assertEqual(len(keys), coverage[name])

        with (ROOT / "models/master.bin").open("rb") as model:
            header = json.loads(model.readline())
            self.assertEqual(header["format"], "master-v1")
            self.assertEqual(header["ids"], sorted(keys))
            self.assertEqual(len(model.read()), 4 * coverage["parameters"])

        sources = Counter()
        seen_targets = Counter()
        seeds = set()
        actions = 0
        with gzip.open(REPORTS / "teachers.jsonl.gz") as log:
            for raw in log:
                game = json.loads(raw)
                self.assertNotIn(game["seed"], seeds)
                seeds.add(game["seed"])
                self.assertEqual(game["seats"], [True, True])
                actions += len(game["actions"])
                source = game["source"]
                if source.startswith("bot:tactics:"):
                    source, focus = source.rsplit(":", 1)
                    self.assertIn(focus, game["decks"][0])
                    seen_targets[game["region"], focus] += 1
                sources[source] += 1
        self.assertEqual(seen_targets, targets)
        self.assertEqual(sources, coverage["sources"])
        self.assertEqual(len(seeds), coverage["games"])
        self.assertEqual(header["games"], len(seeds) * len(coverage["progress"]))
        for epoch in coverage["progress"]:
            self.assertEqual(epoch["decisions"], actions)

    def test_unseen_deals_and_ablation(self):
        exam = json.loads((REPORTS / "exam.json").read_bytes())
        self.assertEqual({r["region"] for r in exam}, {"zh-CN", "en"})
        for r in exam:
            self.assertEqual(r["round"], 3)
            for metric in ["non_forced", "focus_plays"]:
                results = r[metric]
                self.assertGreaterEqual(results["choices"], results["student"])
                self.assertGreater(results["student"], results["v1"])
                self.assertGreater(results["student"], results["no_card_inputs"])

    def test_natural_deals_and_loop_guard(self):
        raw = json.loads((REPORTS / "pool-duel-raw.json").read_bytes())
        guarded = json.loads((REPORTS / "pool-duel.json").read_bytes())
        self.assertEqual(len(raw), 2)
        for before, after in zip(raw, guarded, strict=True):
            self.assertEqual(before["region"], after["region"])
            self.assertEqual(before["seed_start"], after["seed_start"])
            self.assertEqual(before["pairs"], after["pairs"])
            self.assertFalse(before["guarded"])
            self.assertTrue(before["truncated_pairs"])
            self.assertTrue(after["guarded"])
            self.assertFalse(after["truncated_pairs"])
            self.assertGreater(after["interventions"], 0)
            for row in (before, after):
                games = Counter()
                cutoffs = 0
                for i, (card, pair) in enumerate(row["records"]):
                    self.assertEqual(card, i)
                    if None in pair:
                        cutoffs += 1
                    else:
                        games.update(pair)
                self.assertEqual(cutoffs, len(row["truncated_pairs"]))
                self.assertEqual(sum(games.values()), 2 * (row["pairs"] - cutoffs))
                self.assertEqual([games[1], games[0], games[-1]],
                                 [row["wins"], row["draws"], row["losses"]])

    def test_swapped_seats_and_frozen_opponents(self):
        model_ids = set()
        for split, size in [("all", 29), ("holdout", 8)]:
            for opponent in ["neural", "trained", "zero", "zero-latest", "greedy", "random"]:
                first = None
                for budget, suffix, block in [(192, "", 0), (256, "-256", 1)]:
                    path = REPORTS / f"{split}-{opponent}{suffix}.json"
                    run = json.loads(path.read_bytes())
                    model_ids.add(run["model_fnv1a64"])
                    self.assertEqual(run["mode"], split)
                    self.assertEqual(len(run["ranks"]), size)
                    self.assertEqual(run["opponent"], opponent)
                    self.assertEqual(run["opponent_sims"], 128 if opponent == "neural" else 0)
                    self.assertEqual(run["sims"], budget)
                    self.assertEqual(run["seed_block"], block)
                    self.assertEqual(len(run["records"]), run["pairs"])
                    if first is not None:
                        self.assertEqual(first["opponent_fnv1a64"], run["opponent_fnv1a64"])
                        self.assertEqual(first["decks_fnv1a64"], run["decks_fnv1a64"])
                        self.assertGreater(int(run["seed_start"]), int(first["seed_start"]) + first["pairs"])
                    first = run
                    games = Counter()
                    for i, (ranks, results) in enumerate(run["records"]):
                        self.assertEqual(ranks[0] == ranks[1], i % 2 == 0)
                        self.assertEqual(len(results), 2)
                        games.update(results)
                    self.assertFalse(games.keys() - {"W", "D", "L"})
                    stats = run["summary"]
                    self.assertEqual(stats["valid_games"], 2 * run["pairs"])
                    self.assertEqual(stats["invalid_pairs"], 0)
                    self.assertEqual([games["W"], games["D"], games["L"]],
                                     [stats["wins"], stats["draws"], stats["losses"]])
                    self.assertAlmostEqual(games["W"] / stats["valid_games"], stats["win_rate"])
        self.assertEqual(len(model_ids), 1)
