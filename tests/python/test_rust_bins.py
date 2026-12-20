"""Windows and Unix must invoke the same Cargo artifacts, including examples."""
import os
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase
from unittest.mock import patch

from tools.rust_bins import ROOT, executable, release_binary


class CargoTools(TestCase):
    def test_windows_target_with_spaces_and_non_ascii(self):
        with TemporaryDirectory() as tmp, patch("sys.platform", "win32"):
            target = Path(tmp) / "卡牌 对局"
            with patch.dict(os.environ, CARGO_TARGET_DIR=str(target)):
                expected = target / "release/examples/event_split.exe"
                self.assertEqual(release_binary("examples/event_split"), expected)
                self.assertEqual(executable(expected), expected)
                self.assertEqual(release_binary("cardlab"), target / "release/cardlab.exe")

    def test_relative_target_uses_project_root_and_unix_has_no_extension(self):
        with patch("sys.platform", "linux"), patch.dict(os.environ, CARGO_TARGET_DIR="custom"):
            self.assertEqual(release_binary("cardlab"), ROOT / "custom/release/cardlab")
