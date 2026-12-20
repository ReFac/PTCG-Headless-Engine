"""Offline protocol, weighting and holdout checks, plus optional local Rust integration."""
import json
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
from unittest import TestCase, skipUnless
from unittest.mock import MagicMock, patch

from tools.rust_bins import release_binary
from tools.metagame import (
    BINARY, CONFIG, ROOT, Metagame, Rules, check_config, load_deck, open_field, paired, read_json, serve,
)


class Server:
    def __init__(self):
        self.batches = []

    def __call__(self, op, **payload):
        if op == "pool":
            return {"cards": [{"id": "cn-48ccbb87fac6142d"}, {"id": "cn-94510224c73d30c6"}],
                    "env": {"label": "test"}}
        if op == "validate":
            return {"valid": True, "deck": payload["deck"]}
        if op != "batch":
            raise AssertionError(op)
        self.batches.append(payload)
        # Make rank 8 win when present on exactly one side, otherwise draw.
        a, b = (d == load_deck(8) for d in payload["decks"])
        n = payload["games"]
        return dict(games=n, wins=[n * (a and not b), n * (b and not a)],
                    draws=n * (a == b), truncated=0)


class FieldTests(TestCase):
    def setUp(self):
        self.cfg = read_json(CONFIG)
        self.server = Server()

    def field(self, **changes):
        return Metagame({**self.cfg, **changes}, self.server)

    def test_zero_override_follows_the_deck_and_detects_changed_weights(self):
        with TemporaryDirectory() as tmp:
            path = Path(tmp) / "zero.json"
            path.write_text('{"weights":[1]}', encoding="utf8")
            with patch.dict("os.environ", PTCG_ZERO_MODEL=str(path)):
                field = self.field(opponents=[5], policies=["zero", "trained"])
                field.score(load_deck(8))
                self.assertEqual([row["policies"] for row in self.server.batches],
                                 [["zero", "trained"], ["trained", "zero"]])
                path.write_text('{"weights":[2]}', encoding="utf8")
                with self.assertRaisesRegex(RuntimeError, "policy model changed"):
                    field.score(load_deck(8))

    def test_placements_keep_the_four_identical_submissions(self):
        grouped = self.field().opponents
        self.assertEqual(len(grouped), 29)
        self.assertEqual(sum(len(g["refs"]) for g in grouped), 32)
        shared = next(g for g in grouped if 13 in g["refs"])
        self.assertEqual(shared["refs"], [13, 16, 24, 28])
        self.assertEqual(shared["weight"], 4/32)
        self.assertAlmostEqual(sum(g["weight"] for g in grouped), 1)
        unique = self.field(mode="unique").opponents
        self.assertTrue(all(g["weight"] == 1/29 for g in unique))

    def test_weighted_score_and_custom_file(self):
        field = self.field(opponents=[5, 8, "decks/fuzhou/05.json", 13],
                           weights={"5": 2, "13": 0}, archetype_weights={"密勒顿": 3})
        self.assertEqual(field.excluded[0]["ref"], 13)
        self.assertEqual(len(field.opponents), 2)
        self.assertEqual(field.score(load_deck(8)), .75)
        self.assertEqual(field.score(load_deck(5)), .25)
        self.assertEqual(len(self.server.batches), 8)

    def test_sides_seeds_policy_identity_and_truncation(self):
        cfg = {**self.cfg, "policies": ["trained", "random"], "train": {"seed": 17, "pairs": 4}}
        a, b = load_deck(5), load_deck(8)
        reply = MagicMock(side_effect=[
            dict(games=4, wins=[2, 0], draws=1, truncated=1),
            dict(games=4, wins=[3, 1], draws=0, truncated=0),
        ])
        self.assertEqual(paired(reply, a, b, cfg, "train"),
                         dict(wins=3, losses=3, draws=1, truncated=1))
        left, right = (call.kwargs for call in reply.call_args_list)
        self.assertEqual(left["decks"], [a, b])
        self.assertEqual(right["decks"], [b, a])
        self.assertEqual(left["policies"], ["trained", "random"])
        self.assertEqual(right["policies"], ["random", "trained"])
        self.assertEqual((left["seed"], right["seed"]), (17, 17))

    def test_holdout_only_after_selection_and_only_for_the_winner(self):
        field = self.field(opponents=[5, 8])
        report = field.experiment()
        self.assertEqual(report["selected"], 8)
        self.assertEqual(report["holdout"]["games"], 4 * self.cfg["holdout"]["pairs"])
        seeds = [b["seed"] for b in self.server.batches]
        self.assertEqual(seeds, [self.cfg["train"]["seed"]]*8 + [self.cfg["holdout"]["seed"]]*4)
        for i, b in enumerate(self.server.batches[-4:]):
            self.assertEqual(b["decks"][i % 2], load_deck(8))

    def test_invalid_schedules_and_weights_fail_early(self):
        for changes in (dict(holdout=self.cfg["train"]), dict(mode="typo"),
                        dict(train={"seed": 2**64-1, "pairs": 2}),
                        dict(weights={"4": -1}), dict(weights={"32": float("nan")}),
                        dict(weights={"missing": 1}), dict(policies=["random"]),
                        dict(opponents=[1, 1]), dict(limit=True), dict(unexpected=1)):
            with self.subTest(changes=changes), self.assertRaises(ValueError):
                check_config({**self.cfg, **changes}, {})

    def test_ban_and_limit_apply_to_both_sides(self):
        cfg = dict(opponents=[5, 8], banned=["神奇糖果"])
        with self.assertRaisesRegex(ValueError, "opponent 5"):
            self.field(**cfg)
        field = self.field(**cfg, exclude_ineligible_opponents=True)
        self.assertEqual([r["ref"] for r in field.excluded], [5])
        self.assertNotIn("cn-48ccbb87fac6142d", field.pool)
        self.assertIn("cn-94510224c73d30c6", field.pool)
        with self.assertRaisesRegex(ValueError, "神奇糖果"):
            field.score(load_deck(5))
        with self.assertRaisesRegex(ValueError, "exceeds limit"):
            self.field(opponents=[5], limits={"cn-9dc86b9572e878e9": 2})
        with self.assertRaisesRegex(ValueError, "no positive"):
            self.field(opponents=[5], weights={"5": 0})
        with self.assertRaisesRegex(ValueError, "unknown card"):
            self.field(banned=["unknown"])
        with self.assertRaisesRegex(ValueError, "60 cards"):
            field.validate({"cn-94510224c73d30c6": 59})

    def test_named_cap_combines_distinct_ids_and_basic_energy_ignores_marks(self):
        cards = {"a": dict(name="甲", regulation_mark="J", subtypes=[]),
                 "b": dict(name="甲", regulation_mark="J", subtypes=[]),
                 "c": dict(name="乙", regulation_mark="G", subtypes=[]),
                 "e": dict(name="基本火能量", regulation_mark="H", subtypes=["基本能量"])}
        rules = Rules(dict(regulation_marks=["J"], limits={"甲": 2}, banned=[]), cards)
        rules.check({"a": 1, "b": 1, "e": 58})
        with self.assertRaisesRegex(ValueError, "exceeds limit"):
            rules.check({"a": 1, "b": 2})
        with self.assertRaisesRegex(ValueError, "regulation marks"):
            rules.check({"c": 1})

    @patch("tools.metagame.subprocess.Popen")
    def test_engine_environment_is_forwarded_without_shell_interpolation(self, proc):
        cfg = {**self.cfg, "engine_env": "local config.json"}
        with serve(cfg, "bin") as request:
            stream = proc.return_value.__enter__.return_value
            stream.stdout.readline.return_value = '{"valid":true}\n'
            request("validate", deck=load_deck(5))
            payload = json.loads(stream.stdin.write.call_args_list[0].args[0])
            self.assertEqual(payload["deck"], load_deck(5))
        self.assertEqual(proc.call_args.args[0], ["bin", "serve", "zh-CN", "--env", ROOT / "local config.json"])

    def test_missing_engine_confirmation_is_rejected(self):
        def request(op):
            self.assertEqual(op, "pool")
            return {"cards": []}
        cfg = {**self.cfg, "engine_env": "configs/synergy.json"}
        with self.assertRaisesRegex(RuntimeError, "acknowledge"):
            Metagame(cfg, request)

    @skipUnless(BINARY.is_file() and release_binary("local-client").is_file(),
                "build the release engine and local client")
    def test_printed_decks_use_rules_identity_for_opponents_candidates_and_limits(self):
        src, dst = "zh-CN:CSVH4pC-006", "zh-CN:CSVH6aC-002"
        choose = {"op": "choose", "seat": 0, "index": 0}  # zh-CN-fire.json
        action = {"op": "replace_print", "seat": 0, "from": src, "to": dst, "count": 1}
        reply = subprocess.check_output([release_binary("local-client"), "zh-CN"], cwd=ROOT,
                                        text=True, encoding="utf-8",
                                        input=json.dumps(choose) + "\n" + json.dumps(action) + "\n")
        original_print, changed = map(json.loads, reply.splitlines())
        self.assertEqual(original_print["deck"][src], 4)
        printed = changed["deck"]
        self.assertEqual((printed[src], printed[dst]), (3, 1))
        original = "decks/zh-CN-fire.json"
        deck = load_deck(original)
        with TemporaryDirectory() as folder:
            alt = Path(folder) / "mixed.json"
            alt.write_text(json.dumps(printed), encoding="utf8")
            cfg = {**self.cfg, "opponents": [original, str(alt)], "train": {"seed": 1, "pairs": 1}}
            with open_field(cfg) as field:
                self.assertEqual(len(field.opponents), 1)
                self.assertEqual(field.opponents[0]["refs"], cfg["opponents"])
                self.assertEqual(field.opponents[0]["deck"], deck)
                self.assertEqual(field.evaluate(printed), field.evaluate(deck))
                self.assertEqual(printed, read_json(alt))
                mixed = printed.copy()
                mixed["en:PRE-76"] = mixed.pop(dst)
                with self.assertRaises(ValueError):
                    field.evaluate(mixed)
        with open_field({**self.cfg, "opponents": [8], "limits": {"cn-8e83efedaaad2cc8": 3}}) as field:
            with self.assertRaisesRegex(ValueError, "exceeds limit"):
                field.validate(printed)

    @skipUnless(BINARY.is_file(), "build the local cardlab engine with cargo build --release")
    def test_linked_ids_share_caps_without_banning_other_cards_of_the_same_name(self):
        thorns, alt = "cn-2b25cfb749abd2eb", "cn-7599fb689a0f76a2"
        rev, promo, other = "cn-1e6d1fbcda9e67b8", "cn-d2ebce89d20c668a", "cn-17c423b8b2e5d896"
        energy = "cn-94510224c73d30c6"
        cfg = {**self.cfg, "opponents": [5], "banned": [promo],
               "limits": {alt: 1, thorns: 3, rev: 2, "普隆隆姆": 2}}
        with open_field(cfg) as field:
            self.assertNotIn(rev, field.pool)
            self.assertIn(other, field.pool)
            self.assertEqual(field.validate({alt: 1, other: 2, energy: 57}),
                             {thorns: 1, other: 2, energy: 57})
            for key in (rev, promo, "zh-CN:SVP-047"):
                with self.subTest(key=key), self.assertRaisesRegex(ValueError, "exceeds limit 0"):
                    field.validate({alt: 1, key: 1, energy: 58})
            with self.assertRaisesRegex(ValueError, "exceeds limit 1"):
                field.validate({thorns: 1, "zh-CN:CSV7C-206": 1, energy: 58})
            with self.assertRaisesRegex(ValueError, "普隆隆姆 exceeds limit 2"):
                field.validate({alt: 1, other: 2, "cn-1ef1f0840931fcd7": 1, energy: 56})

    @skipUnless(BINARY.is_file(), "build the local cardlab engine with cargo build --release")
    def test_real_baseline_and_synergy_engines(self):
        cfg = {**self.cfg, "opponents": [1, 4, 8, 17, 32]}
        results = {}
        for profile in (None, "configs/baseline.json", "configs/synergy.json"):
            with self.subTest(profile=profile), open_field({**cfg, "engine_env": profile}) as field:
                if profile:
                    source = read_json(ROOT / profile)
                    self.assertEqual(field.engine_env["label"], source["label"])
                    self.assertEqual([m["key"] for m in field.engine_env["modifiers"]],
                                     [m["key"] for m in source["modifiers"]])
                results[profile] = field.evaluate(load_deck(5))
                self.assertEqual(results[profile]["games"], 10 * cfg["train"]["pairs"])
                self.assertAlmostEqual(sum(results[profile]["rates"].values()), 1)
        self.assertEqual(results[None], results["configs/baseline.json"])
        self.assertNotEqual(results[None]["by_opponent"],
                            results["configs/synergy.json"]["by_opponent"])

    @skipUnless(BINARY.is_file(), "build the local cardlab engine with cargo build --release")
    def test_real_validation_preserves_edited_deck_and_checks_copy_limit(self):
        with open_field({**self.cfg, "opponents": [8]}) as field:
            d = load_deck(5)
            d["cn-94510224c73d30c6"] += 1
            d["cn-9dc86b9572e878e9"] -= 1
            old = d.copy()
            self.assertTrue(0 <= field.score(d) <= 1)
            self.assertEqual(d, old)
            d["cn-9171026269827e5b"] += 1
            d["cn-94510224c73d30c6"] -= 1
            self.assertEqual(sum(d.values()), 60)
            with self.assertRaises(ValueError):
                field.score(d)
