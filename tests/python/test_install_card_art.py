"""Standalone, local card art packs must leave the source and other packs intact."""

import hashlib
import json
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase

from tools.install_card_art import install


class InstallCardArtTests(TestCase):
    def setUp(self):
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.source = Path(tmp.name) / "scans"
        self.mods = Path(tmp.name) / "mods"
        self.image = self.source / "zh-CN/CSV9.5C/small/CSV9.5C-023.png"
        self.image.parent.mkdir(parents=True)
        self.image.write_bytes(b"scan")
        self.record = dict(
            region="zh-CN",
            set_code="CSV9.5C",
            official_id="CSV9.5C-023",
            path=self.image.relative_to(self.source).as_posix(),
            sha256=hashlib.sha256(self.image.read_bytes()).hexdigest(),
        )
        self.index = self.source / "index.jsonl"
        self.index.write_text(json.dumps(self.record), encoding="utf-8")

    def test_copy_normalizes_layout_and_never_overwrites_an_existing_pack(self):
        self.assertEqual(install(self.source, self.mods, "实卡", True), 1)
        self.assertEqual(
            (self.mods / "active.txt").read_text(encoding="utf-8").strip(), "实卡"
        )
        dest = self.mods / "实卡/zh-CN/CSV9.5C/CSV9.5C-023.png"
        self.assertEqual(dest.read_bytes(), self.image.read_bytes())
        dest.write_bytes(b"custom")
        self.assertEqual(self.image.read_bytes(), b"scan")
        with self.assertRaises(ValueError):
            install(self.source, self.mods, "实卡", True)
        self.assertEqual(dest.read_bytes(), b"custom")
        install(self.source, self.mods, "another", False)
        self.assertEqual(
            (self.mods / "active.txt").read_text(encoding="utf-8").strip(), "实卡"
        )

    def test_invalid_input_does_not_publish_or_enable_a_partial_pack(self):
        record = self.record
        for rows in [
            [record, record],
            [dict(record, sha256="invalid")],
            [dict(record, path="../outside.png")],
            [dict(record, set_code="../escape")],
            [dict(record, region="other")],
            [],
        ]:
            self.index.write_text("\n".join(map(json.dumps, rows)), encoding="utf-8")
            with self.subTest(rows=rows), self.assertRaises(ValueError):
                install(self.source, self.mods, "test", True)
            self.assertFalse(list(self.mods.iterdir()))
