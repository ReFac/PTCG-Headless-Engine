import json
from pathlib import Path
import sys
import unittest

if __name__ == "__main__" and not __package__:
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from tools import card_sets, releases_en as releases

DATA = card_sets.ROOT


class EnglishReleases(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.index = releases.build(DATA)
        cls.by_id = cls.index["printings"]

    def test_reproducible_and_complete(self):
        self.assertEqual(json.loads((DATA / "releases/en.json").read_bytes()), self.index)
        rows = map(json.loads, card_sets.read_snapshot(DATA / "en.jsonl").splitlines())
        self.assertCountEqual(self.by_id, [pid for c in rows for pid in c["printings"]])
        dates = [v["release_date"] or "9999" for v in self.by_id.values()]
        self.assertEqual(dates, sorted(dates))
        for pid, p in self.by_id.items():
            if pid.startswith("sve-"):
                self.assertEqual(p["regulation_mark"], "")
            else:
                self.assertIn(p["regulation_mark"], ("H", "I", "J"))

    def test_printing_specific_metadata(self):
        for pid, mark in releases.MARKS.items():
            self.assertEqual(self.by_id[pid]["regulation_mark"], mark)
        self.assertEqual(self.by_id["sve-9"]["release_date"], "2024-09-13")
        self.assertEqual(self.by_id["sve-1"]["release_date"], "2023-03-31")
        self.assertEqual(self.by_id["me55-G"]["legal_from"], "2026-09-25")
        self.assertEqual(self.by_id["me6-84"]["legal_from"], "2026-11-20")
        self.assertEqual(self.by_id["mep-118"]["legal_from"], "2026-11-20")
        self.assertIsNone(self.by_id["mep-118"]["release_date"])
        self.assertIsNone(self.by_id["mep-28"]["legal_from"])
        self.assertEqual(self.by_id["svp-129"]["release_date"], "2024-08-23")
        self.assertLess(self.by_id["svp-89"]["release_date"], self.index["sets"]["sv5"]["release_date"])


if __name__ == "__main__":
    unittest.main()
