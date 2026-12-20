"""The original test decks and the new transfer lists must never reach PPO."""

from collections import Counter
from pathlib import Path
from unittest import TestCase
import json

ROOT = Path(__file__).resolve().parents[2]
RUN = ROOT / "reports/training/events"


def read(p):
    return json.loads(p.read_bytes())


def changes(a, b):
    return 60 - (Counter(a) & Counter(b)).total()


class EventTraining(TestCase):
    def test_exclusions_and_card_copy_distances(self):
        for lang in ("zh-CN", "en"):
            directory = ROOT / "data/events" / lang
            split = read(directory / "split.json")
            raw = directory / "decks.jsonl"
            decks = {
                r["rank"]: r["deck"]
                for r in map(json.loads, raw.read_bytes().splitlines())
            }
            held = set(split["siblings"])
            added = set(split["train"])
            rejected = set(map(int, split["excluded"]))
            self.assertEqual(len(added) + len(held) + len(rejected), len(decks))
            self.assertEqual(added | held | rejected, set(decks))
            self.assertEqual(
                Counter(split["excluded"].values()), split["exclusion_counts"]
            )
            matrix = read(RUN / f"matrix-{lang}.json")
            train = [decks[j] for j in split["train"]]
            if lang == "en":
                old = [read(p) for p in (ROOT / "decks/en-event").glob("*.json")]
            else:

                def fuzhou(j):
                    return read(ROOT / f"decks/fuzhou/{j:02}.json")

                old = [fuzhou(j) for j in [2, 3, 9, 19, 20, 21, 23, 32]]
                train.extend(fuzhou(j) for j in matrix["fuzhou_train_ranks"])
            self.assertEqual(matrix["event_ranks"], split["train"])
            self.assertEqual(matrix["variants"], 0)
            self.assertEqual(len(train), matrix["training_decks"])
            self.assertEqual(len(train), len({tuple(sorted(d.items())) for d in train}))
            self.assertTrue(all(changes(d, b) > 1 for d in old for b in train))
            for j in held:
                count = min(changes(decks[j], b) for b in train)
                self.assertIn(count, range(2, 7))
                self.assertEqual(split["nearest_training_edits"][str(j)], count)

    def test_training_sources_and_disjoint_seed_ranges(self):
        cfg = read(RUN / "protocol.json")["training"]
        starts = set()
        for lang in ("zh-CN", "en"):
            actor = read(ROOT / f"models/event-{lang}.json")
            self.assertEqual(
                actor["layers"], read(ROOT / f"models/league-{lang}.json")["layers"]
            )
            matrix = read(RUN / f"matrix-{lang}.json")
            self.assertFalse(actor["experts"]["control"])
            for key in ("router", "matrix"):
                self.assertEqual(matrix[key], actor["experts"][key])
            for i, directory in enumerate([RUN, RUN / "seed2"]):
                d = read(directory / f"training-{lang}.json")
                self.assertEqual(
                    (d["region"], d["seed"], len(d["rounds"])),
                    (lang, cfg["seeds"][i], cfg["rounds"]),
                )
                self.assertEqual(
                    d["event_pool"]["training_fnv1a64"], matrix["training_fnv1a64"]
                )
                for iteration, step in enumerate(d["rounds"], cfg["offsets"][i]):
                    (row,) = step["regions"]
                    self.assertEqual(
                        (step["iteration"], row["truncated"], row["region"]),
                        (iteration, 0, lang),
                    )
                    self.assertEqual(sum(row["loss_draw_win"]), cfg["games"])
                    self.assertLess(max(step["max_value_logp_error"]), 5e-4)
                    start = int(row["seed"])
                    self.assertFalse(start & 0xFFFFFFFF)
                    self.assertNotIn(start, starts)
                    starts.add(start)

    def test_archived_results_match_paired_games(self):
        from tools.event_report import report

        for directory in [RUN, RUN / "seed2"]:
            for name, budget, siblings in [
                ("0", 0, False),
                ("32", 32, False),
                ("siblings", 32, True),
            ]:
                actual = report(directory, budget, RUN / "previous", siblings)
                self.assertEqual(actual, read(directory / f"summary-{name}.json"))
                self.assertEqual(actual["overall"]["comparison"]["invalid_pairs"], 0)
                for lang, models in actual["fingerprints"].items():
                    self.assertEqual(
                        models["previous"],
                        read(RUN.parent / "experts/summary-32.json")["fingerprints"][
                            lang
                        ]["candidate"],
                    )

        historical = read(RUN / "event-v1.json")
        previous = read(RUN.parent / "experts/experts-v1.json")
        for key in (
            "seed_start",
            "deck_fnv1a64",
            "opponent_fnv1a64",
            "opponent_sims",
            "sims",
            "pairs",
        ):
            self.assertEqual(historical[key], previous[key])
        self.assertEqual(
            [row["decks"] for row in historical["records"]],
            [row["decks"] for row in previous["records"]],
        )
        self.assertEqual(
            historical["model_fnv1a64"],
            read(RUN / "summary-32.json")["fingerprints"]["zh-CN"]["candidate"],
        )
        self.assertEqual(historical["summary"]["invalid_pairs"], 0)
