"""Check pool comparisons without relying on the current implementation count."""
from argparse import Namespace
from contextlib import redirect_stderr, redirect_stdout
from io import StringIO
from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase, skipUnless
from unittest.mock import patch

from tools import card_sets, pool_delta as delta
from tools.stadium import split_halves


class PoolDeltaTests(TestCase):
    def test_exact_dlr_split_migration_preserves_historical_snapshots(self):
        def encode(rows):
            return "".join(json.dumps(c, ensure_ascii=False, separators=(",", ":")) + "\n"
                           for c in rows).encode()

        current = card_sets.read_snapshot(delta.DEFAULT_DATA / "en.jsonl")
        cards = delta.read_snapshot(current)
        before = []
        for source in cards.values():
            row = source.copy()
            side = row.pop("stadium_half", None)
            if side == "right":
                continue
            if side == "left":
                row["printings"] = [row["id"], f'me6-{int(row["id"].split("-")[1]) + 1}']
            before.append(row)
        self.assertEqual(sha256(encode(before)).hexdigest(), delta.BEFORE_DLR_SPLIT)
        self.assertEqual(encode(split_halves(before)), current)
        baseline = json.loads(delta.BASELINE.read_bytes())["regions"]["en"]
        self.assertEqual(delta.load_before("en", current, cards, baseline), set(baseline["ids"]))
        with self.assertRaises(ValueError):
            delta.load_before("en", current + b" ", cards, baseline)
        merged = next(c for c in before if c["id"] == "me6-94")
        with self.assertRaisesRegex(ValueError, "review Legendary"):
            list(split_halves([dict(merged, printings=["unknown-1"])]))

    def setUp(self):
        self.cards = {
            "A": dict(category="pokemon", subtypes=["基础", "宝可梦ex"], name="甲",
                      abilities=[{"name": "示例"}]),
            "B": dict(category="pokemon", subtypes=["Stage 1", "MEGA", "ex"], name="乙"),
            "C": dict(category="trainer", subtypes=["Pokémon Tool", "ACE SPEC"], name="丙"),
            "D": dict(category="trainer", subtypes=["物品"], name="丁",
                      abilities=[{"name": "示例"}, {"name": "测试"}]),
            "E": dict(category="energy", subtypes=["特殊能量"], name="戊"),
            "F": dict(category="trainer", subtypes=["Stadium"], name="己"),
        }

    def test_counts_are_overlapping_and_abilities_include_non_pokemon(self):
        report = delta.compare(self.cards, {"A", "B"}, {"A", "D", "C", "F"}, {
            "B": "unreachable_evolution", "E": "revision_mismatch"})
        groups = report["groups"]
        self.assertEqual(groups["all"], dict(before=2, after=4, added=3, removed=1, total=6))
        self.assertEqual(groups["pokemon_with_ability"]["after"], 1)
        self.assertEqual(groups["pokemon_without_ability"]["removed"], 1)
        self.assertEqual(groups["ability_entries"]["after"], 3)
        self.assertEqual(groups["ex"]["before"], 2)
        for group in ["tool", "ace_spec", "stadium", "item"]:
            self.assertEqual(groups[group]["added"], 1)
        self.assertEqual(groups["special_energy"]["total"], 1)
        self.assertEqual(groups["special_energy"]["after"], 0)
        self.assertEqual(report["excluded_ids"]["revision_mismatch"], ["E"])
        self.assertEqual([r["id"] for r in report["added"]], ["C", "D", "F"])
        self.assertEqual(report["removed"][0]["reason"], "unreachable_evolution")

    def test_require_exact_snapshot_and_consistent_exclusion_ids(self):
        ref = delta.frozen(b"seed", self.cards, {"B"})
        self.assertEqual(delta.load_before("en", b"seed", self.cards, ref), {"B"})
        with self.assertRaises(ValueError):
            delta.load_before("en", b"changed", self.cards, ref)
        for ids in (["B", "B"], ["unknown"]):
            with self.assertRaises(ValueError):
                delta.load_before("en", b"seed", self.cards, dict(ref, ids=ids))
        with self.assertRaises(ValueError):
            delta.compare(self.cards, set(), {"A"}, {})
        with self.assertRaises(ValueError):
            delta.read_snapshot(b'{"id":"a"}\n{"id":"a"}\n')

    @patch("tools.pool_delta.subprocess.run")
    def test_protocol_mismatches_are_fatal(self, execute):
        for line in (b"", b'{"error":"oops"}',
                     b'{"source":{"id":"other"},"compiled":null,"excluded":"review_fields"}',
                     b'{"source":{"id":"A"},"compiled":{"kind":"X"},"excluded":null}'):
            execute.return_value.stdout = line
            with self.subTest(line=line), self.assertRaises(ValueError):
                delta.exclusions("local", "en", b"test", {"A"})

    @patch("tools.pool_delta.exclusions")
    @patch("tools.pool_delta.rust_pool")
    def test_same_total_but_dropped_id_triggers_check_and_keeps_report(self, pool, exclusions):
        with TemporaryDirectory() as work, redirect_stdout(StringIO()), redirect_stderr(StringIO()):
            folder = Path(work)
            for region in delta.REGIONS:
                (folder / f"{region}.jsonl").write_text(
                    "".join(json.dumps(dict(card, id=cid)) + "\n" for cid, card in self.cards.items()))
            path = folder / "old.json"
            args = Namespace(data_dir=folder, baseline=path, save_baseline=path,
                             binary=delta.BINARY, check=False, out=folder / "diff.json")
            pool.return_value = {"A"}
            self.assertEqual(delta.run(args), 0)
            with self.assertRaises(FileExistsError):
                delta.run(args)
            args.save_baseline = None
            args.check = True
            pool.return_value = {"C"}
            exclusions.return_value = {cid: "revision_mismatch" for cid in self.cards if cid != "C"}
            self.assertEqual(delta.run(args), 1)
            for result in json.loads(args.out.read_text(encoding="utf8"))["regions"].values():
                self.assertEqual(result["removed"][0]["id"], "A")
            args.check = False
            self.assertEqual(delta.run(args), 0)
            args.out = args.baseline
            with self.assertRaises(ValueError):
                delta.run(args)
            args.out = folder / "sets/zh-CN/index.json"
            with self.assertRaises(ValueError):
                delta.run(args)
            self.assertFalse(args.out.exists())

    @skipUnless(delta.BINARY.is_file(), "build cardlab to include live CLI coverage")
    def test_cli_reproduces_its_own_pool_in_both_languages(self):
        with TemporaryDirectory() as work, redirect_stdout(StringIO()):
            folder = Path(work)
            path = folder / "reference.json"
            args = Namespace(data_dir=delta.DEFAULT_DATA, baseline=path, save_baseline=path,
                             binary=delta.BINARY, check=False, out=folder / "report.json")
            self.assertEqual(delta.run(args), 0)
            args.save_baseline = None
            args.check = True
            self.assertEqual(delta.run(args), 0)
            for result in json.loads(args.out.read_text(encoding="utf8"))["regions"].values():
                total = result["groups"]["all"]
                self.assertEqual(total["added"], 0)
                self.assertEqual(total["removed"], 0)
                self.assertEqual(total["after"] + sum(result["exclusion_counts"].values()), total["total"])
