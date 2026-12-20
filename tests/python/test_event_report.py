"""Audit paired transfer summaries against published and synthetic deals."""

import json
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase

from tools import event_report as ev

ARCHIVE = Path(__file__).resolve().parents[2] / "reports/training/experts"
EVENTS = ARCHIVE.parent / "events"


def registered(tmp):
    """Reuse recorded deals but give the new model separate test signatures."""
    run = Path(tmp)
    previous = run / "previous"
    previous.mkdir()
    cfg = json.loads((EVENTS / "protocol.json").read_bytes())
    cfg.update(
        old_candidate="models/event-{region}.json",
        independent_candidate_components=True,
    )
    cfg["primary"]["pools"] = ["zh-CN-holdout", "en-event"]
    (run / "protocol.json").write_text(json.dumps(cfg))
    for lang, split in ev.REGISTERED + ev.SIBLINGS:
        name = f"{lang}-{split}-32.json"
        data = (EVENTS / name).read_bytes()
        (previous / name).write_bytes(data)
        d = json.loads(data)
        d["model_fnv1a64"] = "aeaeaeaeaeaeaeae" if lang == "en" else "bebebebebebebebe"
        d["league_components"] = {
            "transfer.bin": "ffeffeffeffeffef",
            f"hand-{lang}.json": "a543564837486716",
        }
        (run / name).write_text(json.dumps(d))
    return run


class EventReport(TestCase):
    def test_real_pools_and_new_components_are_explicit(self):
        with TemporaryDirectory() as tmp:
            run = registered(tmp)
            result = ev.report(run)
            profile = result["fingerprints"]["en"]
            self.assertEqual(set(result["pools"]), {"zh-CN-holdout", "en-event"})
            self.assertEqual(result["overall"]["comparison"]["win"]["delta"], 0.0)
            self.assertNotEqual(profile["components"], profile["candidate_components"])
            self.assertEqual(
                result["fingerprints"], ev.report(run, siblings=True)["fingerprints"]
            )

            sibling = run / "en-siblings-32.json"
            d = json.loads(sibling.read_bytes())
            d["league_components"]["hand-en.json"] = "1111111111111111"
            sibling.write_text(json.dumps(d))
            with self.assertRaisesRegex(ValueError, "primary evaluation"):
                ev.report(run, siblings=True)

            protocol = run / "protocol.json"
            cfg = json.loads(protocol.read_bytes())
            del cfg["independent_candidate_components"]
            protocol.write_text(json.dumps(cfg))
            with self.assertRaisesRegex(ValueError, "components"):
                ev.report(run)

    def test_new_encoder_cannot_change_opponent_or_deals(self):
        with TemporaryDirectory() as tmp:
            run = registered(tmp)
            path = run / "en-event-32.json"
            data = path.read_bytes()
            d = json.loads(data)
            d["league_components"]["transfer.bin"] = "abcdefabcdefabcd"
            path.write_text(json.dumps(d))
            with self.assertRaisesRegex(ValueError, "different encoders"):
                ev.report(run)
            d = json.loads(data)
            d["records"][1]["decks"].reverse()
            path.write_text(json.dumps(d))
            with self.assertRaisesRegex(ValueError, "decks or seats"):
                ev.report(run)
            d = json.loads(data)
            d["opponent_league_components"]["hand-en.json"] = "abcdefabcdefabcd"
            path.write_text(json.dumps(d))
            with self.assertRaisesRegex(ValueError, "opponent_league_components"):
                ev.report(run)
            path.write_bytes(data)
            for p in [path, run / "previous" / path.name]:
                d = json.loads(p.read_bytes())
                d["opponent_fnv1a64"] = "abcdefabcdefabcd"
                p.write_text(json.dumps(d))
            with self.assertRaisesRegex(ValueError, "regional weights changed"):
                ev.report(run)

    def test_shared_previous_for_independent_sibling_run(self):
        with TemporaryDirectory() as tmp:
            shared, second = Path(tmp) / "previous", Path(tmp) / "seed2"
            shared.mkdir()
            second.mkdir()
            for lang in ("zh-CN", "en"):
                for source, dest in [(ARCHIVE, second), (ARCHIVE / "control", shared)]:
                    d = json.loads((source / f"{lang}-novel-32.json").read_bytes())
                    d["split"] = "siblings"
                    (dest / f"{lang}-siblings-32.json").write_text(json.dumps(d))
            plan = dict(
                old_candidate="experts",
                opponent="regional",
                timeout_ms=10000,
                siblings=dict(
                    block=23,
                    sims_both=32,
                    pairs_per_pool=512,
                    pools=["zh-CN-siblings", "en-siblings"],
                ),
            )
            protocol = shared.parent / "protocol.json"
            protocol.write_text(json.dumps(plan))
            result = ev.report(second, previous=shared, siblings=True)
            self.assertEqual(set(result["pools"]), set(plan["siblings"]["pools"]))
            self.assertEqual(result["overall"]["comparison"]["blocks"], 512)
            plan["siblings"]["pairs_per_pool"] = 128
            protocol.write_text(json.dumps(plan))
            with self.assertRaisesRegex(ValueError, "protocol"):
                ev.report(second, previous=shared, siblings=True)

    def test_equal_pool_weight_and_registration_strata(self):
        # Unequal pool sizes and an odd number of seat swaps per stratum.
        pools = [(["WW", "WL"] * 3, ["LL", "WL"] * 3), (["LL", "DD"], ["WW", "WL"])]
        out = ev.aggregate(pools)
        self.assertEqual(out["candidate"]["wins"], 9)
        self.assertEqual(out["candidate"]["win"]["rate"], 0.375)
        self.assertEqual(out["comparison"]["win"]["delta"], -0.125)
        self.assertEqual(out["mirror"]["win"]["delta"], 0.0)
        self.assertEqual(out["distinct"]["win"]["delta"], -0.25)
        self.assertEqual(out["distinct"]["score"]["delta"], 0.0)
        self.assertEqual(out["distinct"]["blocks"], 4)
        self.assertNotIn("normal_ci95", out["mirror"]["win"])

    def test_each_registration_interval_uses_independent_deals(self):
        out = ev.aggregate([(["WW", "LL", "LL", "LL"], ["LL"] * 4)])
        self.assertEqual(out["distinct"]["win"]["normal_ci95"], [0.0, 0.0])
        low, high = out["mirror"]["win"]["normal_ci95"]
        self.assertAlmostEqual(low, 0.5 - 1.96 * 0.5)
        self.assertEqual(high, 1.0)

    def test_one_timeout_drops_the_entire_joint_deal(self):
        out = ev.aggregate([(["WD", None, "WL", "WW"], ["LL", "WW", "WW", "LW"])])
        self.assertEqual(out["comparison"]["invalid_pairs"], 1)
        self.assertEqual(out["mirror"]["invalid_pairs"], 0)
        self.assertEqual(out["distinct"]["invalid_pairs"], 1)
        self.assertEqual(out["distinct"]["win"]["bounds"], [-0.25, 0.75])
        self.assertNotIn("normal_ci95", out["distinct"]["win"])
        raw = dict(
            summary=dict(anomalies={"Timeout(1)": 1}, guard_interventions=[1, 2]),
            records=[
                dict(
                    games=[
                        dict(result={"Timeout": 1}, guard=[1, 0]),
                        dict(result="W", guard=[0, 2]),
                    ]
                )
            ],
        )
        self.assertEqual(ev.diagnostics(raw)[0], {"Timeout(1)": 1})
        raw["summary"]["anomalies"].clear()
        with self.assertRaisesRegex(ValueError, "anomalies"):
            ev.diagnostics(raw)

    def test_same_joint_result_as_expert_audit_and_rejects_mismatched_deals(self):
        with TemporaryDirectory() as tmp:
            folder = Path(tmp)
            (folder / "previous").mkdir()
            for lang, split in ev.er.GROUPS:
                name = f"{lang}-{split}-32.json"
                (folder / name).write_bytes((ARCHIVE / name).read_bytes())
                ref = folder / "previous" / name
                ref.write_bytes((ARCHIVE / "control" / name).read_bytes())
            saved = json.loads((ARCHIVE / "summary-32.json").read_bytes())
            result = ev.report(folder)
            self.assertEqual(result["overall"]["candidate"], saved["overall"])
            self.assertEqual(
                result["overall"]["comparison"], saved["comparison"]["overall"]
            )
            self.assertEqual(result["diagnostics"]["previous"]["timeouts"], [0, 0])
            self.assertEqual(set(result["regions"]), {"en", "zh-CN"})
            shared = folder / "previous"
            self.assertEqual(result, ev.report(folder, previous=shared))
            plan = ARCHIVE.parent / "events" / "protocol.json"
            (folder / "protocol.json").write_bytes(plan.read_bytes())
            with self.assertRaisesRegex(ValueError, "protocol"):
                ev.report(folder)
            (folder / "protocol.json").unlink()
            d = json.loads(ref.read_bytes())
            d["seed_block"] += 1
            ref.write_text(json.dumps(d))
            with self.assertRaisesRegex(ValueError, "seed_block"):
                ev.report(folder)
