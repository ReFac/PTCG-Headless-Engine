"""Offline checks for drift between the submitted lists and the training inputs."""
from collections import Counter
import csv
import json
import unittest

from tools import card_sets
from tools.binding import row
from tools.coverage import load_decks
from tools.fuzhou_export import ROOT, resolve


class EventTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.catalog = {r["id"]: r for r in map(
            json.loads, card_sets.read_snapshot(ROOT / "data/zh-CN.jsonl").splitlines()
        )}
        cls.ranked = list(load_decks(cls.catalog))

    def test_training_jsons_match_the_submitted_printings_and_csv(self):
        entries = [e for e, _ in self.ranked]
        self.assertEqual(list(range(1, 33)), [e["rank"] for e in entries])
        self.assertEqual({3859}, {e["tournament_id"] for e in entries})
        decks, expected = resolve(entries, self.catalog.values())
        self.assertEqual(29, len({tuple(sorted(d.items())) for d in decks.values()}))
        with (ROOT / "reports/fuzhou/fuzhou.csv").open(encoding="utf-8-sig") as source:
            actual = list(csv.reader(source))[1:]
        self.assertEqual([[str(v) for v in line] for line in expected], actual)

    def test_rules_revisions_are_unique_and_cover_every_submitted_card(self):
        rows = (ROOT / "data/effects/bindings.tsv").read_text(encoding="utf8").splitlines()
        by_id = {r.split("\t")[0]: r for r in rows}
        self.assertEqual(len(rows), len(by_id))
        counts = Counter()
        for _, d in self.ranked:
            counts.update(d)
        self.assertEqual((159, 1920), (len(counts), sum(counts.values())))
        for key in counts:
            self.assertEqual(row(self.catalog[key]), by_id[key], key)

    def test_effect_index_matches_per_card_counts(self):
        with (ROOT / "reports/fuzhou/effects.csv").open(encoding="utf-8-sig") as source:
            rows = list(csv.DictReader(source))
        counts = Counter()
        for _, d in self.ranked:
            counts.update(d)
        self.assertEqual(len(rows), len(counts))
        self.assertEqual(counts, {r["简中卡牌ID"]: int(r["投入张数"]) for r in rows})
        self.assertTrue(all(r["效果处理器"] for r in rows))
        for r in rows:
            ranks = [str(e["rank"]) for e, d in self.ranked if r["简中卡牌ID"] in d]
            self.assertEqual("、".join(ranks), r["赛事名次"])


if __name__ == "__main__":
    unittest.main()
