"""Recompute the planning tournament and verify training data separation."""

from copy import deepcopy
from unittest import TestCase

from tools.planning_report import RUN, audit, check_rounds, read, report


class PlanningTest(TestCase):
    def test_archived_scores_and_training(self):
        result = report(RUN)
        self.assertEqual(read(RUN / "summary.json"), result)
        for region in audit.REGIONS:
            stages = result[region]
            self.assertEqual(stages["training"]["games"], 12288)
            for name, data in stages.items():
                if name == "training":
                    continue
                if "wins_against_v1" in data:
                    baseline = "planning" if name == "reference" else "plan-gumbel"
                    row = data["matrix"][baseline]["v1"]
                    self.assertEqual(row["invalid_pairs"], 0)
                    self.assertAlmostEqual(
                        data["wins_against_v1"]["score"],
                        row["wdl"][0] / sum(row["wdl"]),
                    )
                if name in ("main", "long"):
                    detail = data["registration_scores"]
                    a, b = detail["policies"]
                    games = [
                        row
                        for pool in detail["pools"].values()
                        for row in pool["wdl_by_opposing_rank"].values()
                    ]
                    self.assertEqual(
                        list(map(sum, zip(*games))), data["matrix"][a][b]["wdl"]
                    )
                counted = sum(sum(s["wdl"]) for s in data["table"].values())
                self.assertEqual(
                    counted // 2 + 2 * data["invalid_pairs"], data["scheduled"]
                )
                self.assertLessEqual(
                    data["invalid_pairs"], sum(data["failures"].values())
                )

    def test_bad_training_records_rejected(self):
        training = read(RUN / "training-en.json")
        field = read(RUN / "field-en.json")
        cfg = read(RUN / "protocol.json")["training"]
        for issue in (
            "duplicate_seed",
            "future_checkpoint",
            "wrong_deck",
            "wrong_region",
            "wrong_score",
            "divergence",
        ):
            with self.subTest(issue=issue):
                log = deepcopy(training)
                r = log["rounds"][-1]
                stats = r["stats"]
                if issue == "duplicate_seed":
                    stats["seed"] = log["rounds"][0]["stats"]["seed"]
                elif issue == "future_checkpoint":
                    r["history"] = len(log["rounds"])
                elif issue == "wrong_deck":
                    counts = stats["learner_opponent_counts"]
                    source = log["representatives"][0]
                    other = next(i for i, (n, _) in enumerate(counts) if not n)
                    counts[source][0] -= 1
                    counts[other][0] += 1
                elif issue == "wrong_region":
                    stats["region"] = "zh-CN"
                elif issue == "wrong_score":
                    stats["opponent_ldw"][0][2] += 1
                else:
                    r["max_value_logp_error"][0] = 0.01
                with self.assertRaises(ValueError):
                    check_rounds(log, field, cfg)
