"""Regression checks for the frozen tournaments and the unit of inference."""

from copy import deepcopy
from itertools import combinations
from unittest import TestCase

from tools import model_audit as audit
from tools.model_audit_html import render


class AuditStatistics(TestCase):
    def test_invalid_discards_winning_seat_and_bounds_unknown_result(self):
        pairs = audit.score_pairs("WWLDXWLL")
        self.assertEqual(pairs, [1, 0.25, None, 0])
        stats = audit.describe([[pairs]])
        self.assertAlmostEqual(stats["score"], 1.25 / 3)
        self.assertEqual(stats["missing_bounds"], [1.25 / 4, 2.25 / 4])

    def test_shared_deals_do_not_create_artificial_precision(self):
        row = [0.5, 1, 0, 0.25, 0.75]
        self.assertEqual(audit.describe([[row]]), audit.describe([[row] * 20]))
        result = audit.describe([[row, [1 - x for x in row]]])
        self.assertEqual(result["approx_ci95"], [0.5, 0.5])

    def test_unequal_coverage_preserves_field_weights(self):
        score = audit.describe([[[0, 0, None, None], [1, 1, 1, 1]]])
        self.assertEqual(score["score"], 0.5)
        self.assertEqual(score["missing_bounds"], [0.5, 0.75])


class ModelAudit(TestCase):
    def test_corruption_is_rejected(self):
        cfg = audit.read(audit.RUN / "protocol.json")
        data = audit.read(audit.RUN / "en-raw.json")
        audit.checks(data, cfg, "raw", "en")
        for failure in ("repeat", "rank", "seed", "weights", "game", "component"):
            with self.subTest(failure=failure):
                obj = deepcopy(data)
                pool = obj["pools"][0]
                if failure == "repeat":
                    pool["results"][1] = pool["results"][0]
                elif failure == "rank":
                    pool["deals"][0] = [1000, 1000]
                elif failure == "seed":
                    pool["seed_start"] = "0"
                elif failure == "weights":
                    obj["files"][1] = obj["files"][2]
                elif failure == "component":
                    obj["files"][-1].pop("registered/transfer.bin")
                else:
                    pool["results"][0]["games"] = "X" * 128
                with self.assertRaises(ValueError):
                    audit.checks(obj, cfg, "raw", "en")

    def test_published_scores_and_matchups(self):
        report = audit.report(audit.RUN)
        self.assertEqual(report, audit.read(audit.RUN / "summary.json"))
        self.assertEqual(
            render(report), (audit.RUN / "index.html").read_text(encoding="utf-8")
        )
        files = set()
        for region, stages in report.items():
            source = audit.read(audit.RUN / f"{region}-main.json")
            for paths in source["files"]:
                files.update(paths)
            for stage in stages.values():
                n = sum(sum(s["wdl"]) for s in stage["table"].values())
                self.assertEqual(
                    n // 2 + 2 * stage["invalid_pairs"], stage["scheduled"]
                )
                for a, b in combinations(stage["ranking"], 2):
                    ab = stage["matrix"][a][b]
                    ba = stage["matrix"][b][a]
                    self.assertAlmostEqual(ab["score"] + ba["score"], 1.0)
                    self.assertEqual(ab["wdl"], ba["wdl"][::-1])
        files.update(["registered/base.json", "opener.json"])
        # Later checkpoints have their own frozen training and duel audit.
        files.update(
            f"registered/{stage}-{region}.json"
            for stage in ("general", "planning", "leaf", "rival")
            for region in audit.REGIONS
        )
        root = audit.ROOT / "models"
        self.assertEqual(
            files,
            {
                p.relative_to(root).as_posix()
                for p in root.rglob("*")
                if p.suffix in {".json", ".bin"}
            },
        )
