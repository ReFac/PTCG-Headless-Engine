"""Offline regression tests for mainland release dates and regulation marks."""
import json
import sys
import unittest
from datetime import date
from pathlib import Path

if __name__ == "__main__" and not __package__:
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from tools import card_sets, releases_cn as releases


DATA = card_sets.ROOT


class MainlandReleases(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.manifest = json.loads((DATA / "releases/zh-CN.json").read_bytes())
        cls.entries = cls.manifest["printings"]
        cls.sets = cls.manifest["sets"]

    def test_manifest_matches_original_printing_ids(self):
        cards = card_sets.read_snapshot(DATA / "zh-CN.jsonl").splitlines()
        ids = {p for line in cards for p in json.loads(line)["printings"]}
        self.assertEqual(self.manifest["region"], "zh-CN")
        self.assertEqual(self.entries.keys(), ids)
        self.assertEqual(self.sets.keys(), {p.rsplit("-", 1)[0] for p in ids})
        self.assertIn("PROMOSVML02-SV-P", self.sets)
        for items in (self.sets, self.entries):
            self.assertEqual(list(items), list(releases.chronological(items)))
        for p, record in self.entries.items():
            self.assertIn(record["regulation_mark"], releases.STANDARD)
            if record["release_date"] is None:
                self.assertIsNone(record["legal_from"])
                self.assertEqual(record["basis"], "unconfirmed")
                continue
            self.assertTrue(record["source"].startswith("https://"))
            self.assertTrue(record["legal_source"].startswith("https://"))
            self.assertLessEqual(date.fromisoformat(record["release_date"]),
                                 date.fromisoformat(record["legal_from"]), p)

    def test_promos_and_official_exceptions(self):
        self.assertEqual(self.entries["SVP-001"]["release_date"], "2024-08-03")
        self.assertEqual(self.entries["SVP-498"]["release_date"], "2027-01-05")
        self.assertEqual(self.entries["30thP-037"]["release_date"], "2026-12-28")
        self.assertIsNone(self.entries["SVP-496"]["release_date"])
        self.assertEqual(self.entries["PROMOSVML02-GRA"]["release_date"], "2025-07-26")
        self.assertEqual(self.entries["CSVNC-010"]["legal_from"], "2026-05-15")
        self.assertEqual(self.entries["30thP-001"]["legal_from"], "2026-03-20")
        self.assertIsNone(releases.release("SVP-999", "PROMO21", "2025-01-17")[0])

    def test_earliest_product_and_fail_closed(self):
        def product(day, mark):
            detail = dict(collectionNumber="001/100", cardName="测试", commodityCode="XYZ",
                          regulationMarkText=mark)
            return dict(commodityCode="XYZ", salesDate=day, name="测试系列", cards=[dict(details=detail)])

        products = [product("2026-02-01", "G"), product("2025-09-01", "G")]
        db = {"collections": products}
        snapshot = releases.build(db, {"XYZ-001"}, {"G", "H"})
        self.assertEqual(snapshot["printings"]["XYZ-001"]["release_date"], "2025-09-01")
        with self.assertRaisesRegex(ValueError, "Missing printing"):
            releases.build(db, {"XYZ-002"}, {"G"})
        products.append(product("2026-02-16", "H"))
        with self.assertRaisesRegex(ValueError, "Ambiguous regulation"):
            releases.build(db, {"XYZ-001"}, {"G", "H"})


if __name__ == "__main__":
    unittest.main()
