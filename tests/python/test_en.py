"""Offline checks for the shipped 2026 Standard snapshot and the expansion gate."""
import json
import sys
import unittest
from datetime import date
from hashlib import sha256
from pathlib import Path

if __name__ == "__main__" and not __package__:
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from tools import card_sets
from tools.en import BASIC, MARKS, eligible


class EnglishCatalogTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        root = card_sets.ROOT
        cls.body = card_sets.read_snapshot(root / "en.jsonl")
        cls.meta = json.loads((root / "en.meta.json").read_text(encoding="utf-8"))
        cls.rows = [json.loads(line) for line in cls.body.splitlines()]
        cls.cards = {row["id"]: row for row in cls.rows}
        cls.by_print = {p: row for row in cls.rows for p in row["printings"]}

    def test_second_friday(self):
        self.assertFalse(eligible(date(2026, 11, 6), date(2026, 11, 19)))
        self.assertTrue(eligible(date(2026, 11, 6), date(2026, 11, 20)))
        self.assertTrue(eligible(date(2026, 9, 16), date(2026, 9, 25)))

    def test_integrity(self):
        self.assertEqual(sha256(self.body).hexdigest(), self.meta["sha256"])
        self.assertEqual(len(self.rows), len(self.cards))
        self.assertEqual(len(self.rows), self.meta["cards"])
        self.assertEqual(len(self.by_print), sum(len(c["printings"]) for c in self.rows))
        self.assertEqual(len(self.by_print), self.meta["printings"])
        self.assertIn("me6-141", self.by_print)
        self.assertIn("mep-118", self.by_print)
        self.assertNotIn(b"http", self.body)
        self.assertNotIn(b'"images"', self.body)

    def test_legality(self):
        basics = []
        for row in self.rows:
            self.assertTrue(row["text"].strip())
            self.assertEqual(row["id"], row["printings"][0])
            if row["regulation_mark"] not in MARKS:
                self.assertEqual(row["category"], "energy")
                self.assertEqual(row["subtypes"], ["Basic"])
                basics.append(row["types"][0])
        self.assertCountEqual(basics, BASIC)
        for stale in ("sv5-22", "sv5-140", "sv5-149", "sv6-161", "sv6-226", "sv8-252", "svp-85"):
            self.assertNotIn(stale, self.by_print)

    def test_identity(self):
        self.assertIs(self.by_print["me6-84"], self.by_print["me6-141"])
        self.assertIs(self.by_print["me6-84"], self.by_print["mep-118"])
        self.assertIs(self.by_print["svp-190"], self.by_print["mep-93"])
        self.assertIsNot(self.by_print["me1-8"], self.by_print["mep-46"])  # Both Chikorita, Razor Leaf
        self.assertNotIn("svp-101", self.by_print)
        self.assertEqual(self.cards["me55-96"]["evolves_from"], "Zorua")
        self.assertEqual(self.cards["me5-42"]["stage"], "Basic")
        for row in self.rows:
            for mod in row.get("resistances", []):
                self.assertLess(int(mod["value"]), 0)
            if "MEGA" in row["subtypes"]:
                self.assertIn("3 Prize cards", row["text"])
                self.assertNotIn("takes 2 Prize cards", row["text"])


if __name__ == "__main__":
    unittest.main()
