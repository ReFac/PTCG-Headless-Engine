"""Reconstruct field weights and scores without looking up holdout results."""

from collections import Counter
import json
from pathlib import Path
from unittest import TestCase

from tools.card_sets import fingerprint

ROOT = Path(__file__).resolve().parents[2]


def read(path):
    return json.loads(path.read_bytes())


def deck_key(deck):
    return tuple(sorted(deck.items()))


class RegisteredField(TestCase):
    def test_sources_and_sampling_weights(self):
        for r, expected in (("zh-CN", 139), ("en", 322)):
            with self.subTest(region=r):
                result = read(ROOT / f"reports/training/planning/field-{r}.json")
                matrix = read(ROOT / f"reports/training/registered/matrix-{r}.json")
                source = ROOT / "data/events" / r
                split = read(source / "split.json")
                registers = {
                    row["rank"]: row["deck"]
                    for row in map(
                        json.loads, (source / "decks.jsonl").read_bytes().splitlines()
                    )
                }
                finals = split["fuzhou_train_ranks"]
                training = [read(ROOT / f"decks/fuzhou/{i:02}.json") for i in finals]
                training.extend(registers[i] for i in split["train"])
                digest = fingerprint(
                    json.dumps(training, sort_keys=True, separators=(",", ":")).encode()
                )
                self.assertEqual(digest, result["training_fnv1a64"])
                self.assertEqual(matrix["training_fnv1a64"], digest)
                self.assertEqual(result["region"], r)
                self.assertEqual(result["training_decks"], len(training))
                self.assertEqual(result["sims"], 0)
                self.assertFalse(result["custom_weights"])
                self.assertEqual(
                    set(result["model_fnv1a64"]),
                    {f"hand-{r}.json", "transfer.bin", f"event-{r}.json"},
                )
                for f, hash_ in result["model_fnv1a64"].items():
                    self.assertEqual(
                        fingerprint((ROOT / "models/registered" / f).read_bytes()),
                        hash_,
                    )
                # Count copies only when a complete registered list agrees.
                counts = Counter(deck_key(d) for d in training)
                if finals:
                    for i in (16, 24, 28):
                        counts[deck_key(read(ROOT / f"decks/fuzhou/{i:02}.json"))] += 1
                for rank, why in split["excluded"].items():
                    if why in {"duplicate_registration", "already_in_training"}:
                        key = deck_key(registers[int(rank)])
                        if key in counts:
                            counts[key] += 1
                field = result["field"]
                self.assertEqual(counts.total(), expected)
                self.assertEqual(result["registrations"], expected)
                self.assertEqual(
                    [m["training_index"] for m in field], list(range(len(training)))
                )
                self.assertEqual([m["rank"] for m in field], finals + split["train"])
                for i, row in enumerate(field):
                    n = counts[deck_key(training[i])]
                    self.assertEqual(row["registrations"], n)
                    self.assertAlmostEqual(result["weights"][i], n / expected)
                self.assertEqual(len(result["representatives"]), 8)
                for g, rep in enumerate(result["representatives"]):
                    members = [i for i, x in enumerate(field) if x["group"] == g]
                    self.assertEqual(members, matrix["groups"][g]["members"])
                    self.assertEqual(result["group_sizes"][g], len(members))
                    self.assertEqual(rep["label"], matrix["labels"][g])
                    i = max(members, key=lambda i: field[i]["similarity"])
                    self.assertEqual({k: rep[k] for k in field[i]}, field[i])

    def test_paired_results_and_downside_ranking(self):
        for r in ("en", "zh-CN"):
            d = read(ROOT / f"reports/training/planning/field-{r}.json")
            reps = d["representatives"]
            raw = d["matches"]
            self.assertEqual(
                [m["opponent"] for m in raw], list(range(d["training_decks"]))
            )
            self.assertEqual(d["valid_games"], d["scheduled_games"])
            self.assertEqual(d["excluded_pairs"], 0)
            self.assertEqual(d["valid_games"], sum(d["pairs_per_opponent"]) * 16)
            self.assertEqual(d["stress_fraction"], 0.2)
            for g, rep in enumerate(reps):
                sums, mass = [0.0] * 8, [0.0] * 8
                for i, row in enumerate(raw):
                    self.assertEqual(len(row["games"]), 8)
                    games = row["games"][g]
                    self.assertEqual(len(games), 2 * d["pairs_per_opponent"][i])
                    self.assertTrue(set(games) <= set("WDL"))
                    weight = d["weights"][i]
                    group = d["field"][i]["group"]
                    mass[group] += weight
                    sums[group] += (
                        weight
                        * (games.count("W") + 0.5 * games.count("D"))
                        / len(games)
                    )
                for j in range(8):
                    self.assertAlmostEqual(mass[j], d["group_weights"][j])
                    self.assertAlmostEqual(sums[j] / mass[j], rep["by_group"][j])
                worst = min(rep["by_group"])
                self.assertAlmostEqual(rep["worst_score"], worst)
                self.assertEqual(rep["by_group"][rep["worst_group"]], worst)
                self.assertAlmostEqual(sum(sums), rep["score"])
                self.assertAlmostEqual(
                    0.8 * sum(sums) + 0.2 * worst, rep["robust_score"]
                )
            for prefix in ("", "robust_"):
                order = sorted(reps, key=lambda rep: -rep[prefix + "score"])
                self.assertEqual(
                    d[prefix + "ranking"], [a["training_index"] for a in order]
                )
