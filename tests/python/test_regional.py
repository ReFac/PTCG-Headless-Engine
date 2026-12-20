"""Offline checks for the two regional learners and the held-out event."""

import gzip
import json
from pathlib import Path
from unittest import TestCase

from tools import en_event

ROOT = Path(__file__).resolve().parents[2]
MODELS = ROOT / "models"
REPORTS = ROOT / "reports/training/regional"


def read(directory, name):
    return json.loads((directory / f"{name}.json").read_bytes())


def fingerprint(name):
    h = 0xCBF29CE484222325
    for byte in (MODELS / name).read_bytes():
        h = ((h ^ byte) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return f"{h:016x}"


class Regional(TestCase):
    def test_only_the_latest_32_and_no_matching_teacher_lists(self):
        raw = (en_event.DATA / "decks.jsonl").read_bytes()
        rows = list(map(json.loads, raw.splitlines()))
        decks = en_event.convert(rows)
        self.assertEqual(
            {p.name for p in en_event.DECKS.glob("*.json")},
            {f"{i:02d}.json" for i in range(1, 33)},
        )
        for path, data in en_event.content(rows, decks).items():
            self.assertEqual(data, path.read_bytes())

        def key(deck):
            return tuple(sorted(deck.items()))

        unique = {key(deck) for deck in decks}
        self.assertEqual(len(unique), 30)
        self.assertEqual(decks[0], decks[8])
        self.assertEqual(decks[13], decks[23])
        with gzip.open(ROOT / "reports/training/transfer/teachers.jsonl.gz") as log:
            for row in map(json.loads, log):
                if row["region"] == "en":
                    self.assertTrue(
                        all(key(deck) not in unique for deck in row["decks"])
                    )
        rows[0]["cards"][0]["printing"] = "MEG-1"
        with self.assertRaises(ValueError):
            en_event.convert(rows)

    def test_training_is_region_only(self):
        seeds = set()
        for lang, n in (("zh-CN", 5832), ("en", 5547)):
            info = read(REPORTS, f"league-{lang}")
            self.assertEqual(info["region"], lang)
            self.assertIsNone(info["parent"])
            self.assertEqual(len(info["rounds"]), 16)
            for i, step in enumerate(info["rounds"]):
                (row,) = step["regions"]
                self.assertEqual(
                    (row["region"], row["truncated"], row["examples"]),
                    (lang, 0, step["rows"]),
                )
                self.assertEqual(sum(row["loss_draw_win"]), 512)
                seed = int(row["seed"])
                self.assertEqual(seed >> 56, 0xDF)
                self.assertEqual(step["iteration"], i)
                self.assertTrue(seeds.isdisjoint(range(seed, seed + 512)))
                seeds.update(range(seed, seed + 512))
                self.assertLess(max(step["max_value_logp_error"]), 0.0005)
            for part in ("hand", "league"):
                self.assertEqual(read(MODELS, f"{part}-{lang}")["region"], lang)
            hand = read(REPORTS, f"hand-{lang}")
            self.assertEqual(hand["train"]["regions"], [lang])
            self.assertEqual(hand["train"]["games"], [n])
            self.assertEqual([e["region"] for e in hand["evaluation"]], [lang])

    def test_paired_same_budget_and_correct_weights(self):
        shared = fingerprint("league.json")
        for lang, split, size in (
            ("zh-CN", "holdout", 8),
            ("zh-CN", "novel", 64),
            ("en", "event", 32),
            ("en", "novel", 64),
        ):
            ref = None
            for sims in (0, 32):
                d = read(REPORTS, f"{lang}-{split}-{sims}")
                self.assertEqual(
                    (d["region"], d["split"], d["opponent"]), (lang, split, "league")
                )
                self.assertEqual((d["sims"], d["opponent_sims"]), (sims, sims))
                self.assertEqual(d["opponent_fnv1a64"], shared)
                self.assertEqual(d["model_fnv1a64"], fingerprint(f"league-{lang}.json"))
                hand = f"hand-{lang}.json"
                self.assertEqual(d["league_components"][hand], fingerprint(hand))
                self.assertEqual(
                    d["opponent_league_components"]["hand.json"],
                    fingerprint("hand.json"),
                )
                self.assertEqual(
                    d["league_components"]["transfer.bin"],
                    d["opponent_league_components"]["transfer.bin"],
                )
                pairs = d["records"]
                self.assertEqual(len(pairs), 512)
                key = (
                    d["seed_start"],
                    d["deck_fnv1a64"],
                    [row["decks"] for row in pairs],
                )
                if ref is not None:
                    self.assertEqual(ref, key)
                ref = key
                s = d["summary"]
                self.assertEqual(
                    (s["decks_played"], s["invalid_pairs"], s["valid_games"]),
                    (size, 0, 1024),
                )
                results = [g["result"] for p in pairs for g in p["games"]]
                self.assertEqual(
                    [results.count(r) for r in "WDL"],
                    [s["wins"], s["draws"], s["losses"]],
                )
                self.assertAlmostEqual(results.count("W") / 1024, s["win_rate"])
                for i, row in enumerate(pairs):
                    a, b = row["decks"]
                    self.assertEqual(a == b, i % 2 == 0)
                    self.assertEqual(len(row["games"]), 2)
