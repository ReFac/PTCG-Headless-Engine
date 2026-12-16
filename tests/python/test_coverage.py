"""Offline checks for Fuzhou coverage accounting. No compiled binary required."""
import csv
import sys
import tempfile
import unittest
from pathlib import Path

if __name__ == "__main__" and not __package__:
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from tools.coverage import coverage, write_reports


class CoverageTests(unittest.TestCase):
    catalog = {
        "A": {"name": "皮卡丘", "category": "pokemon"},
        "B": {"name": "皮卡丘", "category": "pokemon"},
        "T": {"name": "高级球", "category": "trainer"},
        "E": {"name": "基本雷能量", "category": "energy"},
    }
    deck = {"A": 1, "B": 3, "T": 2, "E": 54}

    def ranked(self, deck):
        return [({"rank": rank, "deck_id": 42, "archetype": "测试"}, deck) for rank in (1, 2)]

    def test_same_name_separate_ids_and_repeated_submissions(self):
        results, missing = coverage(self.ranked(self.deck), self.catalog, {"A", "E"})
        self.assertEqual(results[0][3:7], (55, 5, "91.67%", 2))
        self.assertIn("[B]", results[0][-1])
        self.assertNotIn("[A]", results[0][-1])
        self.assertEqual(missing, [("皮卡丘", "B", 2, 6, "宝可梦"), ("高级球", "T", 2, 4, "训练家")])

    def test_no_missing_and_header_only_report(self):
        results, missing = coverage(self.ranked(self.deck), self.catalog, self.catalog.keys())
        self.assertEqual(results[1][3:], (60, 0, "100.00%", 0, ""))
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            write_reports(folder, results, missing)
            for filename, size in [("coverage.csv", 3), ("missing.csv", 1)]:
                path = folder / filename
                self.assertTrue(path.read_bytes().startswith(b"\xef\xbb\xbf"))
                with path.open(encoding="utf-8-sig", newline="") as stream:
                    self.assertEqual(len(list(csv.reader(stream))), size)

    def test_reject_corrupt_deck(self):
        for deck in ({"A": 59}, {"unknown": 60}, {"A": -1, "E": 61}):
            with self.assertRaises(ValueError):
                coverage(self.ranked(deck), self.catalog, set())


if __name__ == "__main__":
    unittest.main()
