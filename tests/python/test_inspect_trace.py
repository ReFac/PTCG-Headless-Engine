import json
import unittest
from tools.inspect_trace import ROOT, render


class TraceViewTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        with (ROOT / "reports/engine/trace.jsonl").open(encoding="utf-8") as stream:
            cls.rows = list(map(json.loads, stream))

    def test_setup_and_offline_fields_are_hidden(self):
        text = "\n".join(render(self.rows, {}))
        for private in ("digest", "seed", "index", "offline", "decks", "policies"):
            self.assertNotIn(private, text)
        self.assertIn("场面隐藏", text)
        self.assertIn("座位 0 胜", text)
        self.assertNotIn("位置", "\n".join(render(self.rows, {}, step=2)))

    def test_final_step_reports_public_changes_and_no_false_stadium_change(self):
        text = "\n".join(render(self.rows, {}, step=139))
        self.assertIn("领取奖赏 +2", text)
        self.assertIn("昏厥 +1", text)
        self.assertIn("指示物 38", text)
        self.assertNotIn("场地", text)
        self.assertNotIn("第 138 步", text)

    def test_coins_and_turn_filter(self):
        row = self.rows[-2]
        public = dict(row["public"], coins=[True, False, True])
        rows = [dict(row, public=public)]
        self.assertIn("正 反 正", "\n".join(render(rows, {}, turn=18)))
        self.assertEqual([], list(render(rows, {}, turn=17)))

    def test_both_stadium_halves_are_public(self):
        row = self.rows[-2]
        public = dict(row["public"], stadium=[0, "me6-94"], stadium_partner="me6-95")
        rows = [dict(row, action="pair_stadium", public=public)]
        text = "\n".join(render(rows, {"me6-94": "Legendary Pyroduct"}))
        self.assertIn("Legendary Pyroduct（me6-94 + me6-95）", text)
