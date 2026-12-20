"""Distillation data, matched timings and game-record regression checks."""

from copy import deepcopy
from unittest import TestCase

from tools.leaf_report import RUN, benchmark, check_splits, read, report


class LeafTest(TestCase):
    def test_recompute_all_published_scores(self):
        new = report(RUN)
        self.assertEqual(new, read(RUN / "summary.json"))
        for data in new.values():
            for mode, result in data.items():
                if mode in {"training", "benchmark"}:
                    continue
                counted = sum(sum(m["wdl"]) for m in result["table"].values())
                self.assertEqual(
                    counted // 2 + 2 * result["invalid_pairs"], result["scheduled"]
                )
            # A zero budget cannot use a leaf, change the winner or consume a rollout.
            for m in data["zero"]["table"].values():
                self.assertEqual(m["approx_ci95"], [0.5, 0.5])

    def test_training_split_integrity(self):
        data = read(RUN / "training-zh-CN.json")
        cfg = read(RUN / "protocol.json")["training"]
        n = sum(len(s["training_indices"]) for s in data["splits"])
        check_splits(data, cfg, n, "zh-CN")
        for issue in ("overlap", "repeat", "region", "incomplete"):
            with self.subTest(issue=issue):
                obj = deepcopy(data)
                train, valid = obj["splits"]
                if issue == "overlap":
                    valid["training_indices"][0] = train["training_indices"][0]
                elif issue == "repeat":
                    valid["seed"] = train["seed"]
                elif issue == "region":
                    obj["region"] = "en"
                else:
                    valid["turns_per_game"][-1] += 1
                with self.assertRaises(ValueError):
                    check_splits(obj, cfg, n, "zh-CN")

    def test_reject_unmatched_or_invalid_timing(self):
        cfg = read(RUN / "protocol.json")["bench"]
        data = read(RUN / "bench-en.json")
        n = sum(
            len(s["training_indices"]) for s in read(RUN / "training-en.json")["splits"]
        )
        for issue in ("deal", "seed", "order", "pick", "time", "report"):
            with self.subTest(issue=issue):
                obj = deepcopy(data)
                a, b = obj["samples"][:2]
                if issue == "deal":
                    obj["samples"][1] = a
                elif issue == "seed":
                    b["search_seed"] = a["search_seed"]
                elif issue == "order":
                    b["order"][1] = b["order"][0]
                elif issue == "pick":
                    b["decisions"][0] = b["choices"]
                elif issue == "time":
                    b["elapsed_ns"][0][1] = 0
                else:
                    obj["stats"]["legacy"]["median_us"] += 1
                with self.assertRaises(ValueError):
                    benchmark(obj, cfg, n)
