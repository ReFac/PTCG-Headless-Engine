"""Recompute response wins and reject mismatched training or game records."""

from copy import deepcopy
from unittest import TestCase

from tools.response_report import RUN, check_training, evaluate, read, report, scores


class ResponseTest(TestCase):
    def test_archived_results(self):
        new = report()
        self.assertEqual(new, read(RUN / "summary.json"))
        for region in new.values():
            self.assertEqual(region["standard"]["budgets"], [32, 32])
            self.assertEqual(region["strong"]["budgets"], [256, 32])
            self.assertEqual(region["matched"]["budgets"], [128, 128])
            self.assertEqual(region["cli"]["budgets"], [256, 128])
            self.assertEqual(region["deep"]["budgets"], [1024, 128])
            for name, stage in region.items():
                if name in ("training", "benchmark"):
                    continue
                pools = stage["by_pool"].values()
                self.assertEqual(
                    stage["wdl"],
                    [sum(v) for v in zip(*(p["wdl"] for p in pools), strict=True)],
                )
                rate = stage["wdl"][0] / sum(stage["wdl"])
                self.assertEqual(stage["win_rate"], rate)
                self.assertEqual(stage["target_met"], rate >= 0.60)

    def test_paired_win_rate(self):
        # Each retained pair wins one game, hence no variation between deals.
        matches = [
            dict(games="WDWLWX", guard=[1, 0]),
            dict(games="LWWDDW", guard=[0, 2]),
        ]
        out = scores(matches)
        self.assertEqual(out["wdl"], [5, 3, 2])
        self.assertEqual(out["invalid_pairs"], 1)
        self.assertEqual(out["scheduled_games"], 12)
        self.assertEqual(out["win_rate_if_excluded_pairs_lost"], 5 / 12)
        self.assertEqual(out["approx_ci95"], [0.5, 0.5])
        matches[0]["games"] = "DDLLWX"
        self.assertEqual(scores(matches)["win_rate"], 3 / 10)

    def test_game_provenance(self):
        cfg = read(RUN / "protocol.json")
        original = read(RUN / "standard-en.json")
        hashes = original["files"][0]
        evaluate(original, cfg, "standard", "en", hashes)
        timeout = deepcopy(original)
        game = timeout["pools"][0]["results"][0]
        game["games"] = "X" + game["games"][1:]
        game["failures"] = [[0, 0, {"Timeout": 1}]]
        result = evaluate(timeout, cfg, "standard", "en", hashes)
        self.assertEqual(result["failures"], {"Timeout(1)": 1})
        self.assertEqual(result["invalid_pairs"], 1)
        for issue in ("seed", "budget", "override", "leaf", "rival", "failure"):
            with self.subTest(issue=issue):
                data = deepcopy(original)
                pool = data["pools"][0]
                if issue == "seed":
                    pool["seed_start"] = str(int(pool["seed_start"]) + 1)
                elif issue == "budget":
                    data["search"] *= 2
                elif issue == "override":
                    data["policies"][0] = "response@128"
                elif issue == "leaf":
                    data["files"][1]["registered/leaf-en.json"] = "other"
                elif issue == "rival":
                    del data["files"][0]["registered/rival-en.json"]
                else:
                    match = pool["results"][0]
                    match["games"] = "X" + match["games"][1:]
                with self.assertRaises(ValueError):
                    evaluate(data, cfg, "standard", "en", hashes)

    def test_training_integrity(self):
        hashes = read(RUN / "standard-en.json")["files"][0]
        original = read(RUN / "rival-en.json")
        check_training(original, "en", hashes)
        for issue in ("overlap", "seed", "dataset", "validation", "counts"):
            with self.subTest(issue=issue):
                log = deepcopy(original)
                train, valid = log["splits"]
                if issue == "overlap":
                    valid["training_indices"][0] = train["training_indices"][0]
                elif issue == "seed":
                    valid["seed"] = train["seed"]
                elif issue == "dataset":
                    log["training_fnv1a64"] = "different"
                elif issue == "validation":
                    log["validation"]["matches"] += 1
                else:
                    train["rows"] += 1
                with self.assertRaises(ValueError):
                    check_training(log, "en", hashes)
