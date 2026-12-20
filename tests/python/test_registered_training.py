"""Reconstruct both training pools from tournament records and audit saved runs."""

from collections import Counter
import gzip
import json
from pathlib import Path
from unittest import TestCase

from tools import event_report
from tools.card_sets import fingerprint

ROOT = Path(__file__).resolve().parents[2]
RUN = ROOT / "reports/training/registered"
MODELS = ROOT / "models/registered"
COUNTS = {"zh-CN": 117, "en": 296}


def read(path):
    return json.loads(path.read_bytes())


def canonical(obj):
    return json.dumps(obj, sort_keys=True, separators=(",", ":")).encode()


def registrations(region):
    source = ROOT / "data/events" / region
    split = read(source / "split.json")
    ranks = split["train"]
    records = {
        row["rank"]: row["deck"]
        for row in map(json.loads, (source / "decks.jsonl").read_bytes().splitlines())
    }
    finals = split["fuzhou_train_ranks"]
    decks = [read(ROOT / f"decks/fuzhou/{rank:02}.json") for rank in finals]
    return finals, ranks, decks + [records[i] for i in ranks]


class RegisteredTraining(TestCase):
    def test_both_teacher_seats_are_unmodified_registrations(self):
        allowed = {r: set(map(canonical, registrations(r)[2])) for r in COUNTS}
        seen = {r: [set(), set()] for r in COUNTS}
        games = Counter()
        seeds = set()
        with gzip.open(RUN / "teachers.jsonl.gz") as f:
            raw = f.read()
        base = read(MODELS / "base.json")
        self.assertEqual(read(RUN / "base.json"), base)
        self.assertEqual(fingerprint(raw), base["teachers_fnv1a64"])
        self.assertEqual(base["parent"], "models/neural.json")
        self.assertEqual(
            fingerprint((ROOT / base["parent"]).read_bytes()), base["parent_fnv1a64"]
        )
        for row in map(json.loads, raw.splitlines()):
            region = row["region"]
            self.assertEqual(row["source"], "bot:registered-tactics")
            self.assertEqual(row["seats"], [True, True])
            self.assertEqual(len(row["decks"]), 2)
            self.assertNotIn(row["seed"], seeds)
            seeds.add(row["seed"])
            games[region] += 1
            for seat, deck in enumerate(row["decks"]):
                self.assertEqual(sum(deck.values()), 60)
                self.assertIn(canonical(deck), allowed[region])
                seen[region][seat].add(canonical(deck))
        self.assertEqual(games, {r: 1024 for r in COUNTS})
        for r in COUNTS:
            self.assertEqual(seen[r], [allowed[r], allowed[r]])

    def test_pool_and_components_are_bound_at_every_stage(self):
        base = read(MODELS / "base.json")
        transfer = fingerprint((MODELS / "transfer.bin").read_bytes())
        self.assertEqual(transfer, base["transfer_fnv1a64"])
        for region, count in COUNTS.items():
            finals, ranks, decks = registrations(region)
            self.assertEqual(len(decks), count)
            self.assertEqual(len(set(map(canonical, decks))), count)
            expected = fingerprint(canonical(decks))
            entry = next(d for d in base["regions"] if d["region"] == region)
            self.assertEqual(entry["training_fnv1a64"], expected)
            matrix = read(RUN / f"matrix-{region}.json")
            self.assertEqual(matrix["fuzhou_train_ranks"], finals)
            self.assertEqual(matrix["event_ranks"], ranks)
            self.assertEqual(matrix["training_fnv1a64"], expected)
            self.assertEqual(matrix["variants"], 0)
            self.assertEqual(matrix["valid_games"], 5376)
            hand = MODELS / f"hand-{region}.json"
            binding = dict(
                training_fnv1a64=expected,
                transfer_fnv1a64=transfer,
                hand_fnv1a64=fingerprint(hand.read_bytes()),
            )
            layers = read(MODELS / f"league-{region}.json")["layers"]
            for stage in ("league", "event"):
                name = f"{stage}-{region}.json"
                policy = read(MODELS / name)
                self.assertEqual(policy["registered"], binding)
                self.assertEqual(policy["layers"], layers)
                log = read(RUN / name)
                self.assertEqual(log["registered"], binding)
                self.assertEqual(log["event_pool"]["real"], count)
                self.assertEqual(log["event_pool"]["real_probability"], 1.0)
                self.assertEqual(len(log["rounds"]), 16)
                totals = [[0] * count for _ in range(2)]
                for step in log["rounds"]:
                    (stats,) = step["regions"]
                    self.assertEqual(stats["training_fnv1a64"], expected)
                    self.assertEqual(stats["region"], region)
                    self.assertEqual(stats["truncated"], 0)
                    self.assertEqual(sum(stats["loss_draw_win"]), 512)
                    pairs = stats["learner_opponent_counts"]
                    self.assertEqual(len(pairs), count)
                    left, right = zip(*pairs)
                    for total, side in zip(totals, (left, right)):
                        self.assertEqual(sum(side), 512)
                        for i, n in enumerate(side):
                            total[i] += n
                self.assertTrue(all(all(side) for side in totals))

    def test_fixed_control_and_real_held_out_decks(self):
        for name, budget, siblings in (
            ("0", 0, False),
            ("32", 32, False),
            ("siblings", 32, True),
        ):
            saved = read(RUN / f"summary-{name}.json")
            self.assertEqual(event_report.report(RUN, budget, siblings=siblings), saved)
            for region in COUNTS:
                paths = saved["fingerprints"][region]
                actor = MODELS / f"event-{region}.json"
                self.assertEqual(fingerprint(actor.read_bytes()), paths["candidate"])
                for file, digest in paths["candidate_components"].items():
                    self.assertEqual(fingerprint((MODELS / file).read_bytes()), digest)
