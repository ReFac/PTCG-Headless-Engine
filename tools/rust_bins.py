"""Resolve Cargo tools by path, including Windows executables and custom target dirs."""
import os
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[1]


def executable(value):
    """Accept a Cargo binary name or an explicit executable path."""
    path = Path(value)
    if sys.platform == "win32" and not path.suffix:
        return path.with_suffix(".exe")
    return path


def release_binary(name):
    directory = ROOT / os.environ.get("CARGO_TARGET_DIR", "target") / "release"
    return executable(directory / name)
