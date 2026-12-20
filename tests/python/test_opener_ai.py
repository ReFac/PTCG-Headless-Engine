from hashlib import sha256
import json
import random
import unittest

from tools import card_sets
from tools.opener_ai import CARDS, DECKS, ROOT, Card, choose, context, deal, evaluate, load_groups, reward, train


class OpenerTests(unittest.TestCase):
    def test_payment_checks_use_basic_energy_only(self):
        blank = Card("blank", 0, None, ())
        fire = Card("fire", 0, "火", ())
        water = Card("water", 0, "水", ())
        active = Card("A", 70, None, (("火",), ("水", "水")))
        hand = [active] + [water] * 6
        self.assertEqual(context(active, hand), "typed_missing")
        self.assertEqual(reward(active, hand, blank), 0)
        self.assertEqual(reward(active, hand, fire), 1)
        self.assertEqual(reward(active._replace(costs=(("无色",),)), hand, blank), 1)
        self.assertEqual(reward(active._replace(costs=((),)), [blank] * 7, blank), 1)
        self.assertEqual(reward(active._replace(costs=()), hand, fire), 0)

    def test_prizes_excluded_from_draw(self):
        starter = Card("A", 70, None, (("火",),))
        blank = Card("X", 0, None, ())
        energy = Card("fire", 0, "火", ())

        class Fixed:
            def sample(self, deck, count):
                return deck[:count]

        hand, draw = deal([starter] + [blank] * 6 + [energy] * 6 + [blank] * 47, Fixed())
        self.assertEqual(reward(starter, hand, draw), 0)

    def test_holdout_artifacts(self):
        groups = load_groups()
        self.assertEqual(len(groups), 29)
        model = json.loads((ROOT / "models/opener.json").read_bytes())
        self.assertEqual(model["input_sha256"], {
            DECKS.name: sha256(DECKS.read_bytes()).hexdigest(),
            CARDS.name: sha256(card_sets.read_snapshot(CARDS)).hexdigest(),
        })
        report = json.loads((ROOT / "reports/training/opener.json").read_bytes())
        train_ranks = model["train_ranks"]
        test_ranks = [r["ranks"] for r in report["by_list"]]
        self.assertEqual(sorted(train_ranks + test_ranks), sorted(groups.values()))
        self.assertEqual(sum(s["visits"] for s in model["arms"].values()), report["train_starts"])
        self.assertEqual(sum(r["starts"] for r in report["by_list"]), report["test"]["starts"])

    def test_repeatability_and_frozen_test(self):
        first, second = list(load_groups())[:2]
        model = train([first], 50, 42, 0.1)
        saved = json.dumps(model)
        result = evaluate(second, [2], model, 50)
        self.assertEqual(result, evaluate(second, [2], model, 50))
        self.assertEqual(json.dumps(model), saved)
        hand, _ = deal(second, random.Random(1))
        self.assertTrue(hand[choose(hand, model, random.Random(2))].basic_hp)


if __name__ == "__main__":
    unittest.main()
