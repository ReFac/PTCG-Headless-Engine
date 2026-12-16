"""Test both approved identity joins and cases that must remain separate."""
import json
import shutil
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase

from tools import catalog


DATA = catalog.ROOT / "data"


class CatalogTests(TestCase):
    @classmethod
    def setUpClass(cls):
        cls.raw = {r: {c["id"]: c for c in map(json.loads, catalog.read_snapshot(DATA / f"{r}.jsonl").splitlines())}
                   for r in catalog.REGIONS}
        cls.codes = json.loads((DATA / "en.meta.json").read_bytes())["set_codes"]
        cls.links = json.loads((DATA / "reviewed-links.json").read_bytes())

    def test_reproducible_and_chronological(self):
        with TemporaryDirectory() as d:
            target = Path(d)
            for _ in range(2):
                manifest = catalog.build(DATA, target)
                for name in ("manifest.json", "cards.jsonl", "printings.jsonl"):
                    self.assertEqual((target / name).read_bytes(), (DATA / "catalog" / name).read_bytes())
            cards = list(map(json.loads, (target / "cards.jsonl").read_bytes().splitlines()))
            rows = list(map(json.loads, (target / "printings.jsonl").read_bytes().splitlines()))
        self.assertEqual(len(cards), manifest["identities"])
        self.assertEqual(len(rows), manifest["printings"])
        self.assertEqual(rows, sorted(rows, key=catalog.sort_key))
        self.assertEqual([p["sequence"] for p in rows], list(range(1, len(rows)+1)))
        self.assertEqual(len({(p["region"], p["id"]) for p in rows}), len(rows))
        by_id = {c["id"]: c for c in cards}
        all_ids = [rid for c in cards for group in c["versions"].values() for rid in group]
        self.assertCountEqual(all_ids, [k for region in self.raw.values() for k in region])
        for p in rows:
            card = by_id[p["canonical_id"]]
            self.assertIn(p["record"], card["versions"][p["region"]])
            self.assertEqual(card["first_known_release"], rows[card["first_sequence"]-1]["release_date"])
            if p["release_date"]:
                self.assertTrue(p["source"])

    def test_no_join_from_name_or_stats_and_no_merging_conflicting_costs(self):
        cn = self.raw["zh-CN"]
        for cid, expected in (("cn-4f6bd6a305065228", "similar_stats_only"),
                              ("cn-297fdf265acad143", "review_fields")):
            groups, _, pending = catalog.identities({"zh-CN": {cid: cn[cid]}, "en": self.raw["en"]},
                                                     self.codes, {})
            self.assertEqual(groups[cid], {"zh-CN": [cid]})
            self.assertEqual(pending[0]["reason"], expected)
        first = dict(cn["cn-297fdf265acad143"])
        first.pop("review_fields")
        _, _, pending = catalog.identities({"zh-CN": {first["id"]: first}, "en": self.raw["en"]}, self.codes, {})
        self.assertIn("costs", pending[0]["fields"])

    def test_stale_links_and_stale_metadata_are_rejected(self):
        cid = "cn-ec45fb3da2454b62"
        record = dict(self.raw["zh-CN"][cid], text="new text")
        with self.assertRaisesRegex(ValueError, "recheck changed manual"):
            catalog.identities({"zh-CN": {cid: record}, "en": self.raw["en"]}, self.codes, self.links)
        with TemporaryDirectory() as d:
            root = Path(d)
            for lang in catalog.REGIONS:
                shutil.copy(DATA / f"{lang}.meta.json", root)
            shutil.copytree(DATA / "sets", root / "sets")
            shutil.copytree(DATA / "releases", root / "releases")
            path = root / "releases/en.json"
            dates = json.loads(path.read_bytes())
            del dates["printings"]["svp-225"]
            path.write_text(json.dumps(dates))
            with self.assertRaisesRegex(ValueError, "unregistered printing"):
                catalog.build(root, root / "catalog")
