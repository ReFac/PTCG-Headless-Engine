"""Offline provenance and conversion checks for the Fuzhou qualifier."""

import json
from copy import deepcopy
from unittest import TestCase
from unittest.mock import patch

from tools import expand_cn as cn


class Qualifier(TestCase):
    @classmethod
    def setUpClass(cls):
        cls.regs = cn.read(cn.DATA / "registrations.jsonl")
        cls.submitted = cn.read(cn.DATA / "submitted.jsonl")
        cls.decks = cn.convert(cls.regs, cls.submitted)

    def test_open_qualifier_only_and_reproducible(self):
        self.assertEqual([r["rank"] for r in self.regs], list(range(33, 177)))
        self.assertEqual((len(self.decks), len(self.submitted)), (127, 112))
        self.assertEqual(len({r["archetype"] for r in self.decks}), 27)
        self.assertEqual(
            [r["rank"] for r in self.decks],
            [r["rank"] for r in self.regs if len(r["decks"]) == 1],
        )
        for r in self.decks:
            self.assertEqual(
                (r["event"], r["date"]), ("fuzhou-2026-qualifier", "2026-12-06")
            )
            self.assertEqual(sum(r["deck"].values()), 60)
            self.assertTrue(all(k.startswith("cn-") for k in r["deck"]))
        for name, data in cn.content(self.regs, self.submitted, self.decks).items():
            self.assertEqual((cn.DATA / name).read_bytes(), data)
        meta = json.loads((cn.DATA / "event.json").read_bytes())
        self.assertEqual(meta["tournament"]["id"], 3862)
        self.assertEqual(meta["tournament"]["division"], "Master")
        self.assertEqual(meta["tournament"]["regulation"], "Standard")
        revavroom = next(r["deck"] for r in self.decks if r["rank"] == 129)
        self.assertEqual(revavroom["cn-1e6d1fbcda9e67b8"], 1)
        self.assertNotIn("cn-d2ebce89d20c668a", revavroom)

    def test_refresh_filters_source_fields_and_reuses_cached_decks(self):
        def fetch(endpoint, **params):
            self.assertEqual(params["tournamentId"], 3862)
            if endpoint == "tournament/detail":
                return dict(cn.DETAIL, date="2026-12-06T00:00:00Z")
            self.assertEqual(endpoint, "tournament/rank-individual")
            end = params["page"] * params["pageSize"]
            rows = [
                dict(r, extra="unrelated")
                for r in self.regs
                if end - 64 < r["rank"] <= end
            ]
            return dict(itemNum=2156, list=rows)

        with patch.object(cn.recent, "fetch", side_effect=fetch):
            self.assertEqual(cn.download(), (self.regs, self.submitted))

    def test_inconsistent_records_fail_before_use(self):
        with self.assertRaises(ValueError):
            cn.convert(self.regs[1:], self.submitted)
        with self.assertRaises(ValueError):
            cn.convert(self.regs, self.submitted[:-1])
        with self.assertRaises(ValueError):
            cn.convert(self.regs, self.submitted + [self.submitted[0]])
        bad = deepcopy(self.submitted)
        energy = next(
            c for row in bad for c in row["cards"] if c["kind"] == "Basic Energy"
        )
        energy["id"] = "wrong-energy-id"
        with self.assertRaisesRegex(ValueError, "energy code"):
            cn.convert(self.regs, bad)
        bad = deepcopy(self.submitted)
        mon = next(c for row in bad for c in row["cards"] if c["kind"] == "Pokemon")
        mon["name"] = "wrong name"
        with self.assertRaisesRegex(ValueError, "Catalog mismatch"):
            cn.convert(self.regs, bad)
