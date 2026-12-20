"""Synthetic fixtures for paired scores, including one-sided invalid games."""

import json
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase
from unittest.mock import patch

from tools import expert_report as er


def fixture():
    common = dict(
        valid_games=2,
        invalid_pairs=0,
        wins=1,
        losses=0,
        draws=1,
        wins_by_seat=[1, 0],
        win_rate=0.5,
        score_rate=0.75,
    )
    return dict(
        region="en",
        split="event",
        opponent="regional",
        policy_order=["candidate", "regional"],
        model_fnv1a64="expert",
        opponent_fnv1a64="regional",
        league_components={"hand-en.json": "hand", "transfer.bin": "base"},
        opponent_league_components={"hand-en.json": "hand", "transfer.bin": "base"},
        sims=32,
        opponent_sims=32,
        open_decklists=True,
        seed_start="42",
        seed_block=23,
        timeout_ms=10000,
        step_limit=1024,
        record_format="by candidate seat",
        decks_fnv1a64="pool",
        games=4,
        pairs=2,
        deck_fnv1a64={"1": "f", "2": "g"},
        records=[
            dict(decks=ids, games=[dict(result="W"), dict(result="D")])
            for ids in ([1, 1], [1, 2])
        ],
        mirror=common.copy(),
        distinct=common.copy(),
        summary=dict(common, valid_games=4, wins=2, draws=2, wins_by_seat=[2, 0]),
    )


class ExpertReport(TestCase):
    def test_matching_uses_same_seat_and_distinguishes_type_from_rank(self):
        d = fixture()
        pairs = er.audit(d, "en", "event", 32, {})
        table = er.matched(d["records"], pairs, {1: "A", 2: "B"})
        ab = next(
            x for x in table["matchups"] if (x["own"], x["opponent"]) == ("A", "B")
        )
        self.assertEqual((ab["candidate"], ab["regional"], ab["delta"]), (1, 0.5, 0.5))
        self.assertEqual(
            table["by_type"]["B"], dict(seats=1, candidate=0.5, regional=0, delta=0.5)
        )
        same = er.matched(d["records"], pairs, {1: "A", 2: "A"})
        self.assertEqual(same["different_rank_same_type_pairs"], 1)
        self.assertEqual(same["by_type"]["A"]["seats"], 4)

    def test_audit_rejects_outcome_model_or_budget_mismatch(self):
        models = {}
        er.audit(fixture(), "en", "event", 32, models)
        for key, value in [
            ("opponent_sims", 1),
            ("model_fnv1a64", "regional"),
            ("opponent_fnv1a64", "other"),
            ("opponent_league_components", {}),
            ("summary", dict(fixture()["summary"], draws=1)),
        ]:
            with self.subTest(key=key), self.assertRaises(ValueError):
                er.audit(dict(fixture(), **{key: value}), "en", "event", 32, models)

    def test_one_timeout_excludes_both_seats_and_widens_bounds(self):
        d = fixture()
        d["records"][1]["games"][1]["result"] = {"Timeout": 1}
        d["summary"] = dict(d["mirror"], invalid_pairs=1)
        d["distinct"] = dict(
            wins=0,
            losses=0,
            draws=0,
            valid_games=0,
            invalid_pairs=1,
            wins_by_seat=[0, 0],
            score_rate=None,
            win_rate=None,
        )
        pairs = er.audit(d, "en", "event", 32, {})
        s = er.summary([pairs])
        self.assertEqual((s["wins"], s["draws"], s["invalid_pairs"]), (1, 1, 1))
        self.assertEqual(s["score"]["rate"], 0.75)
        self.assertEqual(s["score"]["bounds"], [0.375, 0.875])
        self.assertNotIn("normal_ci95", s["score"])
        self.assertIsNone(er.estimate([[None, None]], 0)["rate"])

    def test_equal_pool_weight_and_four_game_blocks(self):
        s = er.summary([["WW"] * 4, ["LL"] * 8])
        self.assertEqual(s["win"]["rate"], 0.5)
        self.assertEqual(s["blocks"], 6)
        even = er.estimate([["WW", "LL"] * 40], 0)
        clustered = er.estimate([["WW", "WW", "LL", "LL"] * 20], 0)
        self.assertEqual(even["normal_ci95"], [0.5, 0.5])
        self.assertLess(clustered["normal_ci95"][0], 0.5)
        self.assertLess(even["ci95"][0], 0.5)

    def test_control_requires_identical_conditions_and_distinct_models(self):
        d = fixture()
        ref = dict(fixture(), model_fnv1a64="control")
        er.verify_control(d, ref)
        for key in (
            "seed_start",
            "seed_block",
            "opponent_sims",
            "timeout_ms",
            "deck_fnv1a64",
            "opponent_fnv1a64",
            "opponent_league_components",
        ):
            with self.subTest(key=key), self.assertRaisesRegex(ValueError, key):
                er.verify_control(d, dict(ref, **{key: None}))
        with self.assertRaisesRegex(ValueError, "identical"):
            er.verify_control(d, d)
        ref["records"][1]["decks"].reverse()
        with self.assertRaisesRegex(ValueError, "seats"):
            er.verify_control(d, ref)

    def test_control_is_paired_before_estimating_variance_and_equal_weighting(self):
        a = ["WW", "WL", "LL", "WW"]
        b = ["WL", "WD", "LL", "WL"]
        # WDL outcomes differ, but both four-game blocks gained one win.
        pool = er.comparison([(a, b)])
        self.assertEqual(pool["win"]["delta"], 0.25)
        self.assertEqual(pool["win"]["normal_ci95"], [0.25, 0.25])
        self.assertEqual(pool["score"]["delta"], 0.1875)
        combined = er.comparison([(a, b), (b * 2, a * 2)])
        self.assertEqual(combined["win"]["delta"], 0)
        self.assertEqual(combined["score"]["delta"], 0)
        invalid = er.comparison([(["WW", None, "LL", "WW"], ["WL", "WW", None, "WD"])])
        self.assertEqual(invalid["invalid_pairs"], 2)
        self.assertEqual(invalid["win"]["delta"], 0.5)
        self.assertEqual(invalid["win"]["bounds"], [-0.25, 0.75])
        self.assertNotIn("normal_ci95", invalid["win"])

    def test_control_preserves_unpaired_report(self):
        with (
            TemporaryDirectory() as root,
            patch.object(er, "GROUPS", (("en", "novel"),)),
        ):
            base = Path(root)
            control = base / "control"
            control.mkdir()
            d = dict(fixture(), split="novel")
            (base / "en-novel-32.json").write_text(json.dumps(d))
            (control / "en-novel-32.json").write_text(
                json.dumps(dict(d, model_fnv1a64="control"))
            )
            result = er.report(base, control=control)
            paired = result.pop("comparison")
            self.assertEqual(result, er.report(base))
            self.assertEqual(paired["overall"]["win"]["delta"], 0)
            self.assertEqual(paired["pools"]["en-novel"]["score"]["delta"], 0)
