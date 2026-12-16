"""Offline tests for the research index. No Rust build or external service required."""
from collections import Counter
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

if __name__ == "__main__" and not __package__:
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from tools import card_sets, classify as audit


def part(card, kind, i=0):
    return [c for c in audit.classify(card)["components"] if c["kind"] == kind][i]


class RuleIndexTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.sources = {}
        for region in audit.REGIONS:
            path = audit.DEFAULT_DATA / f"{region}.jsonl"
            snapshot = card_sets.read_snapshot(path)
            cls.sources[region] = {c["id"]: c for c in map(json.loads, snapshot.splitlines())}
        cls.cn = cls.sources["zh-CN"]

    def test_printed_damage_is_distinct_from_an_unrecognized_extra_rule(self):
        damage = {"cost": [], "damage": "20"}
        plain = audit.annotate("attack", "", "attacks/0", attack=damage)
        other = audit.annotate("attack", "Unmapped phenomenon", "attacks/1", attack=damage)
        self.assertNotIn("unclassified", plain)
        self.assertEqual(plain["cost"], [])
        self.assertEqual(plain["effects"], ["damage"])
        self.assertTrue(other["unclassified"])
        unknown = audit.annotate("attack", "", "attacks/2", attack={"cost": None})
        self.assertIsNone(unknown["cost"])
        self.assertTrue(unknown["unclassified"])

    def test_legendary_stadium_sides_survive_classification(self):
        for n in range(94, 100):
            row = audit.classify(self.sources["en"][f"me6-{n}"])
            self.assertEqual(row["stadium_half"], "left" if n % 2 == 0 else "right")

    def test_bilingual_draw_without_source_prose(self):
        for text in ["从自己牌库上方抽取1张卡牌。", "Draw a card."]:
            x = audit.annotate("attack", text, "attacks/0", attack={"cost": ["火"]})
            self.assertEqual(x["effects"], ["draw"])
            self.assertIn("deck", x["sources"])
            self.assertEqual(x["cost"], ["fire"])
            self.assertNotIn(text, json.dumps(x, ensure_ascii=False))

    def test_card_context_and_attack_count_basis(self):
        gold = self.cn["cn-f6e2ca2ea245db46"]
        card = audit.classify(gold)
        self.assertEqual(card["stage"], "stage_1")
        self.assertEqual(card["types"], ["metal"])
        self.assertEqual(card["weaknesses"], [{"type": "fire", "value": "×2"}])
        self.assertEqual(card["retreat"], 2)
        self.assertIn("ex", card["tags"])
        fuel = part(gold, "attack")
        self.assertEqual(fuel["formula"], "times")
        self.assertIn("energy", fuel["counts"])
        self.assertIn("hand", fuel["sources"])
        self.assertIn("basic_energy", fuel["targets"])
        self.assertIn("once_per_turn", part(gold, "ability")["gates"])
        self.assertIn("active", part(gold, "ability")["board"])
        self.assertIn("on_ko", part(gold, "rule")["triggers"])
        board = part(self.cn["cn-69d944837089b91f"], "attack", 1)
        self.assertIn("attached", board["sources"])
        self.assertNotIn("hand", board["sources"])

    def test_trainer_reminders_and_embedded_technical_machines(self):
        trainer = next(c for c in self.cn.values() if c["name"] == "巢穴球")
        self.assertEqual(audit.classify(trainer)["limits"], ["items"])
        self.assertIn("search", part(trainer, "trainer")["effects"])
        self.assertNotIn("item", part(trainer, "trainer")["targets"])
        stadium = next(c for c in self.cn.values() if c["name"] == "阻碍之塔")
        self.assertEqual(part(stadium, "trainer")["effects"], ["tool_lock"])
        machine = self.cn["cn-97dc4094b8d4fc6c"]
        self.assertEqual(part(machine, "attack")["cost"], ["colorless"])
        self.assertIn("grant_attack", part(machine, "trainer")["effects"])
        fluorite = next(c for c in self.cn.values() if c["name"] == "招式学习器 萤石")
        self.assertEqual(part(fluorite, "attack")["cost"], ["grass", "water", "psychic"])
        fossil = self.cn["cn-2b2b0a70eec9abbe"]
        self.assertEqual({x["kind"] for x in audit.classify(fossil)["components"]},
                         {"ability", "trainer"})

    def test_energy_provision_and_switch_trigger(self):
        basic = part(self.sources["en"]["sve-1"], "energy")
        self.assertIn("provide_energy", basic["effects"])
        jet = part(self.cn["cn-4d677a78f6fe9120"], "energy")
        self.assertIn("switch", jet["effects"])
        self.assertIn("on_attach", jet["triggers"])
        self.assertNotIn("attach_energy", jet["effects"])

    def test_victory_condition_differs_from_attack_restriction_and_bonus_prizes(self):
        for region, name, index, expected in [
            ("zh-CN", "N的象征鸟", 1, "win_game"),
            ("en", "N's Sigilyph", 1, "win_game"),
            ("zh-CN", "招式学习器 临危一击", 0, "attack_requirement"),
        ]:
            card = next(c for c in self.sources[region].values() if c["name"] == name)
            attack = part(card, "attack", index)
            self.assertIn(expected, attack["effects"])
            self.assertNotIn("prize_change", attack["effects"])
            self.assertEqual(attack["quantities"]["remaining_prizes"], [1])
        briar = next(c for c in self.cn.values() if c["name"] == "白蕾雅")
        rule = part(briar, "trainer")
        self.assertIn("prize_change", rule["effects"])
        self.assertNotIn("attack_requirement", rule["effects"])
        self.assertEqual(rule["quantities"]["remaining_prizes"], [2])

    def test_thresholds_and_counter_operations_keep_their_units(self):
        for region, name, effect, key, n in [
            ("zh-CN", "甜冷美后ex", "counters_to_hp", "remaining_hp", 30),
            ("zh-CN", "噬沙堡爷ex", "counters_to_hp", "remaining_hp", 100),
            ("en", "Watchog", "set_base_damage", "base_damage", 240),
            ("en", "N's Vanilluxe", "multiply_counters", "counter_multiplier", 2),
            ("en", "Spiritomb", "multiply_counters", "counter_multiplier", 4),
            ("en", "Yveltal ex", "ko", "max_remaining_hp", 50),
            ("en", "Glaceon ex", "ko", "damage_counters", 6),
        ]:
            with self.subTest(card=name):
                matches = [p for c in self.sources[region].values() if c["name"] == name
                           for p in audit.classify(c)["components"] if effect in p["effects"]]
                self.assertTrue(matches)
                self.assertEqual(matches[0]["quantities"][key], [n])

    def test_special_permissions_and_prohibitions_do_not_depend_on_ids(self):
        cases = [
            ("attack", "即使这只宝可梦在备战区也能使用。", "attack_from_bench"),
            ("attack", "若符合条件，则仅需2个【水】能量便可使用。", "alternate_cost"),
            ("attack", "This attack can be used for Metal.", "alternate_cost"),
            ("attack", "没有附着满足招式所需能量，依然可以使用。", "waive_cost"),
            ("ability", "It can evolve during the turn you play it.", "early_evolution"),
            ("ability", "It can use attacks during your first turn.", "first_turn_attack"),
            ("ability", "It can use any attack from its previous Evolutions.", "use_previous_attacks"),
            ("ability", "可以使用自己备战宝可梦所拥有的全部招式。", "use_bench_attacks"),
            ("ability", "It is Grass and Psychic type.", "modify_type"),
            ("ability", "这只宝可梦不会陷入特殊状态。", "status_immunity"),
            ("ability", "Damage counters can't be moved.", "counter_move_lock"),
            ("attack", "Energy can't be attached from hand.", "attachment_lock"),
        ]
        for kind, text, expected in cases:
            with self.subTest(expected=expected):
                component = audit.annotate(kind, text, "test")
                self.assertIn(expected, component["effects"])
        # A reaction to a knockout does not cause the knockout.
        reaction = audit.annotate("ability", "When this Pokémon is Knocked Out, draw a card.", "test")
        self.assertIn("on_ko", reaction["triggers"])
        self.assertNotIn("ko", reaction["effects"])
        unknown = audit.annotate("ability", "If it is in play, gluons resonate.", "test")
        self.assertTrue(unknown["unclassified"])

    def test_index_determinism_duplicate_rejection_and_unknown_retention(self):
        cards = [{"id": key, "name": "X", "category": "trainer", "rules": ["?"]}
                 for key in ("b", "a")]
        with TemporaryDirectory() as folder:
            source, out = Path(folder) / "input", Path(folder) / "index"
            def run(order):
                source.write_text("".join(json.dumps(c) + "\n" for c in order), encoding="utf8")
                return audit.index_snapshot(source, out, "en")
            self.assertEqual(run(cards)["unclassified"], 2)
            first = out.read_bytes()
            self.assertNotIn(b"in_pool", first)
            run(reversed(cards))
            self.assertEqual(out.read_bytes(), first)
            with self.assertRaises(ValueError):
                run(cards * 2)
            with self.assertRaises(ValueError):
                audit.index_snapshot(source, source, "en")

    def test_index_cannot_overwrite_a_set(self):
        with TemporaryDirectory() as folder:
            data = Path(folder)
            source = data / "en.jsonl"
            card_sets.write_sets(data, "en", [self.sources["en"]["sve-1"]])
            directory = data / "sets" / "en"
            index = json.loads((directory / "index.json").read_bytes())
            target = directory / (index["sets"]["sve"]["set_code"] + ".jsonl")
            original = target.read_bytes()
            with self.assertRaises(ValueError):
                audit.index_snapshot(source, target, "en")
            self.assertEqual(target.read_bytes(), original)

    def test_pool_uses_requested_snapshot_and_only_named_ids(self):
        def fake_pool(cmd, cwd, **options):
            self.assertEqual(cmd[1:], ["pool", "en", "--cards", str(Path(cwd) / "data" / "en.jsonl")])
            self.assertEqual((Path(cwd) / "data" / "en.jsonl").read_bytes(), data)
            reply = {"records": 2, "playable": 1, "cards": [{"id": "sve-1"}]}
            return subprocess.CompletedProcess(cmd, 0, stdout=json.dumps(reply))
        with TemporaryDirectory() as folder, patch.object(audit.subprocess, "run", fake_pool):
            source, out = Path(folder) / "input", Path(folder) / "index"
            data = b"".join(json.dumps(self.sources["en"][i]).encode() + b"\n"
                            for i in ["sve-1", "sve-2"])
            source.write_bytes(data)
            summary = audit.index_snapshot(source, out, "en", "local-binary")
            self.assertEqual(summary["pool"]["cards"], 1)
            self.assertEqual(summary["source_sha256"], sha256(data).hexdigest())
            self.assertEqual([x["in_pool"] for x in map(json.loads, out.read_bytes().splitlines())],
                             [True, False])

    def test_both_full_snapshots_cover_every_id_and_structured_component(self):
        with TemporaryDirectory() as folder:
            for region, source in self.sources.items():
                path = audit.DEFAULT_DATA / f"{region}.jsonl"
                out = Path(folder) / path.name
                summary = audit.index_snapshot(path, out, region)
                rows = list(map(json.loads, out.read_bytes().splitlines()))
                self.assertEqual([c["id"] for c in rows], sorted(source))
                parts = Counter(p["kind"] for c in rows for p in c["components"])
                self.assertEqual(parts, summary["by_kind"])
                for field in ("trainer", "energy"):
                    self.assertEqual(parts[field], sum(c["category"] == field for c in source.values()))
                self.assertEqual(parts["ability"], sum(len(c["abilities"]) for c in source.values()))
                extras = sum(c["name"].startswith("招式学习器 ") and not c["attacks"]
                             for c in source.values())
                self.assertEqual(parts["attack"], extras + sum(len(c["attacks"]) for c in source.values()))
                self.assertFalse(any(k in c for c in rows for k in ["text", "flavor", "rules"]))
                self.assertTrue(all(p["effects"] or p.get("unclassified")
                                    for c in rows for p in c["components"]))


if __name__ == "__main__":
    unittest.main()
