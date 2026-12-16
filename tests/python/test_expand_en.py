"""Offline checks for additional Las Vegas registrations and provenance."""

import json
from types import SimpleNamespace
from unittest import TestCase
from unittest.mock import patch

from tools import expand_en as en


def source_lists():
    rows = (en.DATA / "registrations.jsonl").read_bytes().splitlines()
    return list(map(json.loads, rows)), json.loads(
        (en.DATA / "names.json").read_bytes()
    )


class LasVegasExpansion(TestCase):
    def test_source_archive_rebuilds_exactly(self):
        raw, names = source_lists()
        rows = en.convert(raw, names)
        for filename, expected in en.content(raw, names, rows).items():
            self.assertEqual((en.DATA / filename).read_bytes(), expected)
        self.assertEqual([row["rank"] for row in rows], list(range(33, 517)))
        self.assertEqual(len(names), 381)
        self.assertEqual({r["date"] for r in rows}, {"2026-12-05"})
        self.assertTrue(all(sum(r["deck"].values()) == 60 for r in rows))
        self.assertEqual(
            {r["rank"] for r in rows if r["archetype"] == "Decklist"}, {508}
        )
        distinct = {tuple(sorted(r["deck"].items())) for r in rows}
        reserved = {
            tuple(sorted(json.loads(path.read_bytes()).items()))
            for path in en.en_event.DECKS.glob("*.json")
        }
        self.assertEqual(len(distinct), 369)
        self.assertEqual(len(distinct - reserved), 360)
        self.assertEqual(len(reserved), 30)

    def test_reject_bad_registration_or_unverified_print(self):
        raw, names = source_lists()
        with self.assertRaises(ValueError):
            en.convert(raw[1:], names)
        with self.assertRaises(ValueError):
            en.convert(raw, dict(names, **{"TWM-128": "Dragapult ex"}))
        raw[0]["cards"]["TWM-128"] = True
        with self.assertRaises(ValueError):
            en.convert(raw, names)

    def test_only_explicit_undated_promos_can_block_historical_replay(self):
        raw, names = source_lists()
        unresolved = en.undated_promos(raw)
        self.assertEqual(set(unresolved), {"SVP-149", "MEP-46", "MEP-52", "MEP-86"})
        self.assertEqual(
            len({rank for p in unresolved.values() for rank in p["ranks"]}), 22
        )
        row = next(r for r in en.convert(raw, names) if r["rank"] == 90)
        valid = SimpleNamespace(stdout=json.dumps({"valid": True, "deck": row["deck"]}))

        def rejected(code):
            return SimpleNamespace(
                stdout=json.dumps(
                    {
                        "error": f"unknown or unsupported card: {code} (outside_environment)"
                    }
                )
            )

        with patch.object(
            en.subprocess, "run", side_effect=[valid, rejected("svp-129")]
        ):
            en.validate([row], unresolved, "unused")
        with (
            patch.object(en.subprocess, "run", side_effect=[rejected("svp-129")]),
            self.assertRaises(ValueError),
        ):
            en.validate([row], unresolved, "unused")
        with (
            patch.object(en.subprocess, "run", side_effect=[valid, rejected("mep-86")]),
            self.assertRaises(ValueError),
        ):
            en.validate([row], unresolved, "unused")
