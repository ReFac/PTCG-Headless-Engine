"""Offline regression tests for the mainland catalog."""
import json
import sys
import unittest
from collections import Counter
from copy import deepcopy
from hashlib import sha256
from pathlib import Path

if __name__ == "__main__" and not __package__:
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from tools import card_sets
from tools.cn_cards import BASIC, ROOT, check_rules, resolve_reprints, signature


class CatalogTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.body = card_sets.read_snapshot(ROOT / "data/zh-CN.jsonl")
        cls.records = [json.loads(line) for line in cls.body.splitlines()]

    def test_manifest(self):
        meta = json.loads((ROOT / "data/zh-CN.meta.json").read_bytes())
        self.assertEqual(meta["sha256"], sha256(self.body).hexdigest())
        self.assertEqual(meta["cards"], len(self.records))
        self.assertEqual(meta["categories"], Counter(r["category"] for r in self.records))

    def test_standard_only(self):
        self.assertEqual({r["regulation_mark"] for r in self.records}, set("GHIJ"))
        energies = [r["name"] for r in self.records if "基本能量" in r["subtypes"]]
        self.assertCountEqual(energies, BASIC)
        html = "可在标准赛制中使用的卡牌 2026年11月6日 赛制标记为 G、H、I 、J的卡牌和8种基本能量卡 开放赛制"
        self.assertEqual(check_rules(html)[0], set("GHIJ"))
        with self.assertRaises(ValueError):
            check_rules(html.replace("G、", ""))

    def test_structure(self):
        self.assertEqual(len(self.records), len({r["id"] for r in self.records}))
        names = {r["name"] for r in self.records}
        seen = set()
        for r in self.records:
            self.assertTrue(r["text"].strip())
            self.assertFalse({"image", "images", "rarity", "image_url"} & r.keys())
            self.assertTrue(r["printings"])
            self.assertFalse(seen.intersection(r["printings"]))
            seen.update(r["printings"])
            if r["category"] == "pokemon":
                self.assertIsInstance(r["retreat"], int)
                self.assertGreater(r["hp"], 0)
                self.assertTrue(r["attacks"] or r["abilities"])
                for attack in r["attacks"]:
                    self.assertIsInstance(attack["cost"], list)
                    self.assertTrue(attack["text"] or attack["damage"])
                if r["stage"] != "基础":
                    self.assertIn(r["evolves_from"], names)
                else:
                    self.assertNotIn("evolves_from", r)

    def test_equivalence(self):
        names = Counter(r["name"] for r in self.records)
        self.assertEqual(names["博士的研究"], 1)
        self.assertEqual(names["老大的指令"], 1)
        self.assertGreater(names["皮卡丘ex"], 1)
        group = [r for r in self.records if "CSV9C-054" in r["printings"]]
        self.assertEqual(len(group), 1)
        self.assertIn("SVP-489", group[0]["printings"])
        self.assertEqual(group[0]["attacks"][0]["damage"], "300")
        self.assertEqual(group[0]["attacks"][0]["cost"], ["草", "雷", "钢"])

    def test_new_conflict_blocks_refresh(self):
        sample = dict(cardName="样例", cardType="1", hp=70, attribute="1", evolveText="基础",
                      commodityCode="TEST", collectionNumber="001/002",
                      abilityItemList=[dict(abilityName="招式", abilityDamage="10", abilityText="none")])
        variant = deepcopy(sample)
        variant["collectionNumber"] = "002/002"
        variant["abilityItemList"][0]["abilityDamage"] = "20"
        self.assertEqual(signature(sample), signature(variant))
        with self.assertRaisesRegex(ValueError, "conflicting prints"):
            resolve_reprints([sample, variant])


if __name__ == "__main__":
    unittest.main()
