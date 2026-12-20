"""Deck search must select whole, eligible tournament registrations."""

import json
import os
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase, skipUnless
from unittest.mock import patch

from examples import search


def read(path):
    return json.loads(path.read_bytes())


class TournamentCandidates(TestCase):
    def test_source_cannot_be_attached_to_an_unregistered_list(self):
        with self.assertRaisesRegex(ValueError, "registration mismatch"):
            search.origins("en", [{"sve-1": 60}])

    def test_environment_can_only_remove_existing_options(self):
        pool = [
            read(search.ROOT / f"decks/fuzhou/{rank:02}.json") for rank in (1, 4, 5)
        ]

        def restricted(proc, op, deck):
            self.assertEqual(op, "validate")
            if deck == pool[1]:
                raise ValueError("ineligible")
            return {"valid": True, "deck": deck}

        with patch.object(search, "request", side_effect=restricted):
            with self.assertRaisesRegex(ValueError, "ineligible"):
                search.candidates(None, pool, 2)
            self.assertEqual(
                search.candidates(None, pool, 2, filtered=True), ([0, 2], 2)
            )
            with self.assertRaisesRegex(ValueError, "only 2"):
                search.candidates(None, pool, 3, filtered=True)

    def test_reject_changed_canonical_counts(self):
        pool = [read(search.ROOT / f"decks/fuzhou/{rank:02}.json") for rank in (1, 4)]
        with patch.object(
            search, "request", return_value={"valid": True, "deck": pool[1]}
        ):
            with self.assertRaisesRegex(ValueError, "changed"):
                search.candidates(None, pool, 2, filtered=True)


@skipUnless(
    all(
        search.release_binary(name).is_file()
        for name in ("ptcg-headless", "examples/event_split")
    ),
    "build ptcg-headless and event_split for end-to-end deck search tests",
)
class TournamentCLI(TestCase):
    def test_manual_opponent_cannot_smuggle_in_a_reserved_list(self):
        with TemporaryDirectory() as folder:
            model = Path(folder) / "run.json"
            common = [
                sys.executable,
                "examples/train.py",
                "--binary",
                search.release_binary("ptcg-headless"),
                "--model",
                model,
                "--region",
                "zh-CN",
                "--episodes",
                "1",
                "--decks",
                "decks/fuzhou/01.json",
            ]
            for file in ("decks/fuzhou/02.json", "decks/zh-CN-water.json"):
                reject = subprocess.run(
                    [*common, file],
                    cwd=search.ROOT,
                    capture_output=True,
                    text=True,
                    timeout=30,
                )
                self.assertNotEqual(reject.returncode, 0)
                self.assertIn("seat 1 is outside", reject.stderr)
                self.assertFalse(model.exists())
            subprocess.check_output(
                [*common, "decks/fuzhou/04.json"], cwd=search.ROOT, timeout=30
            )
            self.assertEqual(read(model)["episodes"], 1)

    def test_default_training_pair_comes_from_the_same_split(self):
        with TemporaryDirectory() as folder:
            for region in ("zh-CN", "en"):
                with self.subTest(region=region):
                    path = Path(folder) / f"{region}-model.json"
                    subprocess.check_output(
                        [
                            sys.executable,
                            "examples/train.py",
                            "--region",
                            region,
                            "--episodes",
                            "1",
                            "--model",
                            path,
                            "--binary",
                            search.release_binary("ptcg-headless"),
                        ],
                        cwd=search.ROOT,
                        timeout=60,
                    )
                    decks = read(path)["decks"]
                    self.assertNotEqual(decks[0], decks[1])
                    self.assertEqual(decks, search.training(region)[:2])

    def test_search_never_adds_references_or_writes_generated_variants(self):
        with TemporaryDirectory() as folder:
            for region in ("zh-CN", "en"):
                with self.subTest(region=region):
                    out = Path(folder) / f"{region}.json"
                    base = search.ROOT / f"decks/{region}-fire.json"
                    opponent = search.ROOT / f"decks/{region}-water.json"
                    pool = search.training(region)
                    result = subprocess.check_output(
                        [
                            sys.executable,
                            "examples/search.py",
                            "--region",
                            region,
                            "--base",
                            base,
                            "--opponent",
                            opponent,
                            "--arms",
                            "3",
                            "--rounds",
                            "4",
                            "--pairs",
                            "1",
                            "--holdout",
                            "2",
                            "--out",
                            out,
                        ],
                        env={**os.environ, "PYTHONIOENCODING": "cp1252"},
                        cwd=search.ROOT,
                        timeout=60,
                    )
                    report = json.loads(result)
                    reference = read(base)
                    self.assertNotIn(reference, pool)
                    self.assertNotIn(read(opponent), pool)
                    label = report["chosen_registration"]
                    path = search.ROOT / f"data/events/{region}/decks.jsonl"
                    if label["rank"] <= 32:
                        self.assertEqual(region, "zh-CN")
                        path = search.ROOT / "data/recent/decks.jsonl"
                    rows = map(json.loads, path.read_bytes().splitlines())
                    row = next(r for r in rows if r["rank"] == label["rank"])
                    self.assertEqual(
                        label,
                        {k: row[k] for k in ("event", "date", "rank", "archetype")},
                    )
                    self.assertEqual(report["training_count"], len(pool))
                    self.assertEqual(sum(report["visits"]), 4)
                    self.assertEqual(report["test_games_per_deck"], 4)
                    self.assertEqual(read(out), pool[report["chosen_training_index"]])
                    self.assertEqual(
                        report["training_indices"][report["chosen"]],
                        report["chosen_training_index"],
                    )

                    # Shared copies depend on quantities, including repeated energy cards.
                    def copies(i):
                        return sum(
                            min(n, pool[i].get(card, 0))
                            for card, n in reference.items()
                        )

                    expected = sorted(range(len(pool)), key=copies, reverse=True)[:3]
                    self.assertEqual(report["training_indices"], expected)
