"""Check the published transfer data, including both seats of every deal."""
from collections import Counter
import gzip
import hashlib
import json
from pathlib import Path
from unittest import TestCase


ROOT = Path(__file__).resolve().parents[2]
DIR = ROOT / "reports/training/transfer"


def read(name):
    return json.loads((DIR / f"{name}.json").read_bytes())


class TransferReports(TestCase):
    def test_shared_head_did_not_change_the_original_weights(self):
        for path, digest in read("run")["sha256"].items():
            self.assertEqual(hashlib.sha256((ROOT / path).read_bytes()).hexdigest(), digest, path)
        with (ROOT / "models/master.bin").open("rb") as old, (ROOT / "models/transfer.bin").open("rb") as new:
            before, after = json.loads(old.readline()), json.loads(new.readline())
            self.assertEqual(before["ids"], after["ids"])
            self.assertEqual(old.read(), new.read())
        train = read("training")
        self.assertEqual(len(before["ids"]), train["frozen_card_ids"])
        self.assertEqual(after["shared"]["tokens"], [])
        self.assertEqual(len(after["shared"]["weights"]), train["shared_parameters"])
        self.assertEqual(after["shared"]["games"], train["games"] * len(train["progress"]))

    def test_no_evaluation_deck_in_training(self):
        identities = {
            (r["region"], card["id"]): card["key"]
            for r in read("../master/coverage")["catalogs"] for card in r["cards"]
        }

        def key(region, deck):
            self.assertEqual(sum(deck.values()), 60)
            return tuple(sorted(identities[region, card] for card, n in deck.items() for _ in range(n)))

        blocked = {key(region, deck) for region in ("en", "zh-CN") for deck in read(f"{region}-decks")}
        self.assertEqual(len(blocked), 128)
        for rank in (2, 3, 9, 19, 20, 21, 23, 32):
            deck = json.loads((ROOT / f"decks/fuzhou/{rank:02d}.json").read_bytes())
            blocked.add(key("zh-CN", deck))
        self.assertEqual(len(blocked), 136)
        counts = Counter()
        seeds = set()
        steps = 0
        with gzip.open(DIR / "teachers.jsonl.gz") as log:
            for line in log:
                game = json.loads(line)
                pair = [key(game["region"], deck) for deck in game["decks"]]
                self.assertNotEqual(*pair)
                self.assertTrue(blocked.isdisjoint(pair))
                self.assertEqual(game["seats"], [True, True])
                self.assertNotIn(game["seed"], seeds)
                seeds.add(game["seed"])
                steps += len(game["actions"])
                counts[game["source"]] += 1
        train = read("training")
        self.assertEqual(counts, train["sources"])
        self.assertEqual(len(seeds), train["games"])
        for epoch in train["progress"]:
            self.assertEqual(steps, epoch["decisions"])

    def test_paired_scores_and_matching_schedules(self):
        schedules = {}
        for path in DIR.glob("*.json"):
            report = read(path.stem)
            if "records" not in report:
                continue
            summary = report["summary"]
            self.assertEqual(summary["invalid_pairs"], 0)
            self.assertEqual(summary["decks_played"], report["deck_count"])
            key = (report["region"], report["split"], report["seed_block"])
            schedule = [r["decks"] for r in report["records"]]
            self.assertEqual(len(schedule), report["pairs"])
            prev = schedules.get(key, [])
            common = min(len(prev), len(schedule))
            self.assertEqual(prev[:common], schedule[:common])
            schedules[key] = max(schedule, prev, key=len)
            results = Counter()
            for i, pair in enumerate(report["records"]):
                a, b = pair["decks"]
                self.assertEqual(a == b, i % 2 == 0)
                self.assertEqual(len(pair["games"]), 2)
                results.update(g["result"] for g in pair["games"])
            self.assertEqual(summary["valid_games"], report["games"])
            for code, name in zip("WDL", ("wins", "draws", "losses"), strict=True):
                self.assertEqual(results[code], summary[name])
            self.assertAlmostEqual(results["W"] / report["games"], summary["win_rate"])
