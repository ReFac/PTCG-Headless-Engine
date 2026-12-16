import csv
import json
import math
import tempfile
import unittest
from pathlib import Path

from tools.openings import exact, measure, population, write_report


def card(name, count, kind="Pokemon", tags=("Basic",)):
    return dict(id=name, name=name, count=count, kind=kind, tags=tags)


def deck(cards, rank=1):
    return dict(tournament_id=50, rank=rank, slot=1, deck_id=10, archetype="示例",
                event="示例赛", date="2026-12-06", cards=cards)


class OpeningTests(unittest.TestCase):
    def test_forced_starter_leaves_no_basics_in_prizes(self):
        entry = deck([card("starter", 1), card("energy", 59, "Basic Energy", ())])
        row = measure(entry, 5000, 7)
        self.assertAlmostEqual(row["p_mulligan"], 53 / 60)
        self.assertAlmostEqual(row["mean_redraws"], 53 / 7)
        self.assertEqual(row["mc_p_basic_energy"], 1)
        self.assertEqual(row["mc_p_bench"], 0)
        self.assertEqual(row["mc_mean_prized_basics"], 0)
        self.assertEqual(row["mc_p_prized_singleton"], 0)

    def test_all_basics_no_energy(self):
        row = measure(deck([card(str(i), 1) for i in range(60)]), 5000, 3)
        self.assertEqual(row["mc_p_mulligan"], 0)
        self.assertEqual(row["mc_p_bench"], 1)
        self.assertEqual(row["mc_p_energy_and_bench"], 0)
        self.assertEqual(row["mc_mean_prized_basics"], 6)
        self.assertEqual(row["mc_p_prized_singleton"], 1)

    def test_special_energy_fossil_and_alternate_prints(self):
        cards = [card("X", 1), {**card("X", 1), "id": "alt"},
                 card("化石", 2, "Item"), card("Y", 56, "Special Energy", ())]
        row = measure(deck(cards), 5000, 111)
        self.assertEqual((row["basics"], row["basic_energy"], row["singletons"]), (2, 0, 0))
        self.assertEqual(row["p_basic_energy"], 0)
        self.assertEqual(row["mc_p_prized_singleton"], 0)

    def test_exact_and_monte_carlo(self):
        entry = deck([card("X", 12), card("Y", 9, "Basic Energy", ()), card("Z", 39, "Item", ())])
        row = measure(entry, 20000, 89)
        self.assertAlmostEqual(row["p_mulligan"], math.comb(48, 7) / math.comb(60, 7))
        for key in exact(12, 9):
            self.assertAlmostEqual(row[key], row["mc_" + key], delta=0.025, msg=key)

    def test_validation(self):
        for cards in [[card("X", 59)], [card("X", 60, "Pokemon", ("Stage 1",))],
                      [card("X", 60), card("Y", 0)]]:
            with self.assertRaises(ValueError):
                population(cards)

    def test_report_is_order_independent(self):
        entries = [deck([card("a", 15), card("b", 45, "Item")], i) for i in (1, 2)]
        with tempfile.TemporaryDirectory() as path:
            source, target = Path(path) / "data.jsonl", Path(path) / "out.csv"

            def run(items):
                source.write_text("\n".join(map(json.dumps, items)), encoding="utf-8")
                self.assertEqual(write_report(source, target), 2)
                return list(csv.DictReader(target.read_text(encoding="utf-8").splitlines()))

            rows = run(entries)
            self.assertEqual(rows, run(reversed(entries))[::-1])
            self.assertNotEqual(rows[0]["mc_p_mulligan"], rows[1]["mc_p_mulligan"])
            with self.assertRaises(ValueError):
                write_report(source, target, samples=4999)


if __name__ == "__main__":
    unittest.main()
