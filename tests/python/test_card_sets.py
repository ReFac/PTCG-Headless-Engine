"""Per-set storage, reprint ownership, update safety and compatibility."""
from hashlib import sha256
import json
import os
from pathlib import Path
import shutil
import subprocess
from tempfile import TemporaryDirectory
from unittest import TestCase, skipUnless

from tools import card_sets as store
from tools.rust_bins import release_binary


BINARY = release_binary("ptcg-headless")


class CardSetTests(TestCase):
    def setUp(self):
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.folder = self.root / "sets/en"
        self.alias = self.root / "en.jsonl"
        # Non-monotone original order, foil copies, reprint, hyphenated set.
        self.rows = [
            dict(id="x-10", name="Ten", printings=["x-10", "A-P-005", "x-19"]),
            dict(id="x-2", name="Two", printings=["x-2"]),
        ]
        store.write_sets(self.root, "en", self.rows)

    def read(self):
        return store.read_snapshot(self.alias)

    def rewrite(self, code, rows):
        body = store.encode_rows(rows)
        (self.folder / f"{code}.jsonl").write_bytes(body)
        path = self.folder / "index.json"
        index = json.loads(path.read_bytes())
        index["sets"][code]["checksum"] = store.fingerprint(body)
        path.write_text(json.dumps(index), encoding="utf8")

    def test_set_is_independent_and_merge_is_lossless(self):
        self.assertFalse(self.alias.exists())
        self.assertNotIn(b"\r", (self.folder / "index.json").read_bytes())
        main = (self.folder / "x.jsonl").read_bytes()
        items = list(map(json.loads, main.splitlines()))
        self.assertEqual([c["printing_id"] for c in items], ["x-2", "x-10", "x-19"])
        self.assertEqual([c["id"] for c in items], ["x-2", "x-10", "x-10"])
        self.assertTrue(all("printings" not in c for c in items))
        self.assertEqual(store.read_snapshot(self.folder / "x.jsonl"),
                         store.encode_rows([self.rows[1], dict(self.rows[0], printings=["x-10", "x-19"])]))
        self.assertEqual(store.read_snapshot(self.folder / "A-P.jsonl"),
                         store.encode_rows([dict(self.rows[0], printings=["A-P-005"])]))
        self.assertEqual(self.read(), store.encode_rows(self.rows))
        # Refreshing the same snapshot and then removing a series leaves no stale files.
        store.write_sets(self.root, "en", iter(self.rows))
        self.assertEqual((self.folder / "x.jsonl").read_bytes(), main)
        store.write_sets(self.root, "en", [self.rows[1]])
        self.assertFalse((self.folder / "A-P.jsonl").exists())
        self.assertEqual(self.read(), store.encode_rows(self.rows[1:]))

    def test_reserved_windows_names_rejected_before_opening_set_files(self):
        for code in ("con", "Aux.Print", "PRN", "NUL", "Com1", "LPT9", "sv."):
            with self.subTest(code=code):
                with self.assertRaises(ValueError):
                    store.printing_fields("zh-CN", f"{code}-001", {})
                with self.assertRaises(ValueError):
                    store.printing_fields("en", "x-001", {"x": code})
        self.assertEqual(store.printing_fields("en", "x-001", {"x": "COM10"})["set_code"], "COM10")

    def test_invalid_refresh_does_not_replace_good_snapshot(self):
        expected = self.read()
        for rows in ([], [dict(self.rows[0], printings=[])],
                     [dict(self.rows[0], printings=["../x-2"])],
                     [dict(self.rows[0], printings=["X-2", "x-3"])],
                     [dict(self.rows[0], printings=["x-3A", "x-3a"])],
                     self.rows + [dict(self.rows[1], id="repeat")],
                     self.rows + [dict(self.rows[1], printings=["z-3"])],
                     [dict(self.rows[0], id="cn-wrong-region")]):
            with self.subTest(rows=rows), self.assertRaises(ValueError):
                store.write_sets(self.root, "en", rows)
            self.assertEqual(self.read(), expected)
        extra = self.folder / "notes.md"
        extra.write_text("keep", encoding="utf8")
        with self.assertRaisesRegex(ValueError, "unmanaged"):
            store.write_sets(self.root, "en", self.rows)
        self.assertEqual(extra.read_bytes(), b"keep")

    def test_missing_extra_or_corrupted_files_fail_closed(self):
        path = self.folder / "x.jsonl"
        extra = self.folder / "z.jsonl"
        extra.write_bytes(path.read_bytes())
        with self.assertRaisesRegex(ValueError, "unexpected"):
            self.read()
        extra.unlink()
        path.write_bytes(path.read_bytes() + b"\n")
        with self.assertRaisesRegex(ValueError, "checksum"):
            self.read()
        path.unlink()
        with self.assertRaisesRegex(ValueError, "missing"):
            self.read()

    def test_rehashed_wrong_set_and_conflicting_text_still_fail(self):
        row = json.loads((self.folder / "A-P.jsonl").read_bytes())
        self.rewrite("A-P", [dict(row, printing_id="B-005")])
        with self.assertRaisesRegex(ValueError, "misplaced"):
            self.read()
        self.rewrite("A-P", [dict(row, name="Different")])
        with self.assertRaisesRegex(ValueError, "conflicting reprint"):
            self.read()

    def test_collector_numbers_order_naturally_and_preserve_spelling(self):
        ids = ["te-10", "te-Y108", "te-B", "te-2b", "te-2", "te-2A", "te-001", "te-Y9"]
        rows = [dict(id="te-10", name="Reprint", printings=ids)]
        store.write_sets(self.root, "en", rows, set_codes={"te": "TEF"})
        file = self.folder / "TEF.jsonl"
        items = list(map(json.loads, file.read_bytes().splitlines()))
        numbers = ["001", "2", "2A", "2b", "10", "B", "Y9", "Y108"]
        self.assertEqual([c["number"] for c in items], numbers)
        self.assertEqual([c["official_id"] for c in items], [f"TEF-{n}" for n in numbers])
        self.assertEqual(self.read(), store.encode_rows(rows))

    def test_rehashed_disorder_wrong_number_or_language_still_fails(self):
        rows = list(map(json.loads, (self.folder / "x.jsonl").read_bytes().splitlines()))
        for bad in (rows[::-1], [rows[0], rows[0], rows[2]],
                    [dict(rows[0], number="99"), *rows[1:]],
                    [dict(rows[0], official_id="x-002"), *rows[1:]],
                    [dict(rows[0], region="zh-CN"), *rows[1:]],
                    [dict(rows[0], id="cn-abc"), *rows[1:]]):
            with self.subTest(bad=bad):
                self.rewrite("x", bad)
                with self.assertRaises(ValueError):
                    self.read()
                with self.assertRaises(ValueError):
                    store.read_snapshot(self.folder / "x.jsonl")

    def test_inconsistent_official_abbreviation_is_rejected(self):
        (self.root / "en.meta.json").write_text(json.dumps({"set_codes": {"x": "TEF", "A-P": "A-P"}}))
        with self.assertRaisesRegex(ValueError, "unregistered set code"):
            self.read()

    def test_reject_incomplete_or_wrong_order(self):
        path = self.folder / "index.json"
        index = json.loads(path.read_bytes())
        for order in (index["order"][:-1], [["x-10", ["x-2"]]], [["x-10", ["x-10", "x-10"]]]):
            path.write_text(json.dumps(dict(index, order=order)), encoding="utf8")
            with self.assertRaisesRegex(ValueError, "order"):
                self.read()

    def test_scraper_defaults_to_sets_but_explicit_output_is_portable(self):
        meta = dict(language="en", cards=2)
        store.save_snapshot(self.root, "en", self.rows, meta)
        self.assertFalse(self.alias.exists())
        self.assertEqual(json.loads((self.root / "en.meta.json").read_bytes()), meta)
        custom = self.root / "custom/en.jsonl"
        store.save_snapshot(self.root, "en", self.rows, meta, custom)
        self.assertEqual(store.read_snapshot(custom), self.read())
        self.assertEqual(json.loads(custom.with_suffix(".meta.json").read_bytes()), meta)
        with self.assertRaises(ValueError):
            store.save_snapshot(self.root, "en", self.rows, {}, self.root / "en.tmp")
        self.assertEqual(json.loads((self.root / "en.meta.json").read_bytes()), meta)

    def test_all_printings_present_and_regeneration_is_deterministic(self):
        catalog = {(p["region"], p["id"]): p for p in map(
            json.loads, (store.ROOT / "catalog/printings.jsonl").read_bytes().splitlines())}
        for lang in store.REGIONS:
            with self.subTest(lang=lang):
                source = store.ROOT / "sets" / lang
                index = json.loads((source / "index.json").read_bytes())
                release = json.loads((store.ROOT / f"releases/{lang}.json").read_bytes())
                self.assertEqual(index["sets"].keys(), release["sets"].keys())
                self.assertEqual(sum(x["printings"] for x in index["sets"].values()), len(release["printings"]))
                for code, metadata in index["sets"].items():
                    rows = (source / f"{metadata['set_code']}.jsonl").read_bytes().splitlines()
                    self.assertEqual(len(rows), metadata["printings"])
                    for line in rows:
                        printing = json.loads(line)
                        info = catalog.pop((lang, printing["printing_id"]))
                        self.assertEqual(printing["id"], info["record"])
                        for key in ("official_id", "set_code", "number", "number_kind", "region", "set"):
                            self.assertEqual(printing[key], info[key], printing["printing_id"])
                raw = store.read_snapshot(store.ROOT / f"{lang}.jsonl")
                self.assertEqual(sha256(raw).hexdigest(), release["sha256"])
                store.write_sets(self.root, lang, map(json.loads, raw.splitlines()))
                for path in [source / "index.json", *source.glob("*.jsonl")]:
                    self.assertEqual((self.root / "sets" / lang / path.name).read_bytes(),
                                     path.read_bytes(), path.name)
        self.assertEqual(catalog, {})

    @skipUnless(BINARY.is_file(), "build the engine for cross-language integrity checks")
    def test_rust_checks_both_languages_before_using_the_catalog(self):
        data = self.root / "data"
        shutil.copytree(store.ROOT, data, ignore=shutil.ignore_patterns("art"))
        folder = data / "sets/en"
        def query():
            return subprocess.run([BINARY, "card", "zh-CN", "cn-001381e4696d1629"],
                                  capture_output=True, encoding="utf-8",
                                  env=dict(os.environ, PTCG_HEADLESS_ROOT=str(self.root)))
        good = query()
        self.assertEqual(good.returncode, 0, good.stderr)
        path = folder / "TEF.jsonl"
        original = path.read_bytes()
        for file in (path, folder / "index.json"):
            file.write_bytes(file.read_bytes() + b"\n")
            bad = query()
            self.assertNotEqual(bad.returncode, 0)
            self.assertIn(file.name, bad.stderr)
            path.write_bytes(original)
