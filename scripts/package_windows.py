"""Make a standalone Windows x64 distribution from three release builds.

Run after scripts/check.cmd, or specify the Rust target for cross builds.
Only ship the runtime database, bundled decks and the desktop strategies.
"""

import argparse
import json
import os
from pathlib import Path
import struct
import subprocess
import tempfile
import zipfile

if __package__:
    from .desktop_models import MODEL_FILES
else:
    from desktop_models import MODEL_FILES

ROOT = Path(__file__).resolve().parents[1]
BUNDLE = "PTCG-headless"
EXES = {
    "": ("ptcg-headless", "card-images", "cardlab", "local-client"),
    "net": ("ptcg-server",),
    "gui": ("ptcg-desktop",),
}


def check_exe(path: Path) -> None:
    with path.open("rb") as f:
        f.seek(60)
        (offset,) = struct.unpack("<I", f.read(4))
        f.seek(offset)
        if f.read(6) != b"PE\0\0\x64\x86":
            raise ValueError(f"Expected x64 Windows executable: {path}")


def check_portable(archive: zipfile.ZipFile) -> None:
    """Exercise the extracted package without the source tree or a configured root."""
    env = os.environ.copy()
    env.pop("PTCG_HEADLESS_ROOT", None)
    with tempfile.TemporaryDirectory(prefix="PTCG 测试 ") as folder:
        archive.extractall(folder)
        root = Path(folder) / BUNDLE
        for region, decks in (("en", "en-event"), ("zh-CN", "fuzhou")):
            first, second = (root / "decks" / decks / name for name in ("01.json", "02.json"))
            result = subprocess.run(
                [root / "ptcg-headless.exe", "run", region, first, second, "1", "42"],
                cwd=folder,
                env=env,
                stdout=subprocess.PIPE,
                check=True,
                timeout=60,
            )
            stats = json.loads(result.stdout)
            if stats["games"] != 1 or stats["truncated"] or not stats["steps"]:
                raise ValueError(f"Packaged {region} game failed: {stats}")


def pack(target: str) -> Path:
    output = ROOT / "target" / "PTCG-headless-windows-x64.zip"
    output.parent.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output.parent) as work:
        temp = Path(work) / output.name
        with zipfile.ZipFile(temp, "w", zipfile.ZIP_DEFLATED, compresslevel=6) as z:

            def add(path: Path, name: str) -> None:
                if path.is_symlink() or not path.resolve().is_relative_to(ROOT):
                    raise ValueError(f"Unsafe package path: {path}")
                z.write(path, f"{BUNDLE}/{name}")

            for crate, binaries in EXES.items():
                for binary in binaries:
                    exe = ROOT / crate / "target" / target / "release" / f"{binary}.exe"
                    check_exe(exe)
                    add(exe, exe.name)
            for relative in (
                *MODEL_FILES,
                "mods/card-backs/JP Gold/back.png", "mods/card-backs/Pocket Silver/back.png",
                "mods/bgm/Glass Harbor.ogg", "mods/bgm/Afterburn.ogg", "mods/bgm/Night Market.ogg",
                "mods/card-backs/Polar Tide/back.png", "mods/card-backs/Sunforge/back.png",
                "mods/card-backs/Verdant Crown/back.png",
                "data/errata.json",
                "data/reviewed-links.json",
                "data/en.meta.json",
                "data/zh-CN.meta.json",
                "mods/ui-themes/Ember/theme.json",
                "mods/ui-themes/Iris/theme.json",
                "mods/ui-themes/Jade/theme.json",
                "mods/card-backs/default.txt",
                "mods/card-backs/README.md",
                "mods/card-backs/NOVA/back.png",
                "mods/card-backs/Navy Compass/back.png",
            ):
                add(ROOT / relative, relative)
            for directory in (
                "catalog",
                "sets",
                "releases",
                "effects",
                "events",
                "recent",
            ):
                for path in sorted((ROOT / "data" / directory).rglob("*")):
                    if path.suffix in {".json", ".jsonl", ".tsv"}:
                        add(path, path.relative_to(ROOT).as_posix())
            for pattern in (
                "en-*.json",
                "zh-CN-*.json",
                "starters/*.json",
                "fuzhou/*.json",
                "en-event/*.json",
            ):
                for deck in sorted((ROOT / "decks").glob(pattern)):
                    add(deck, deck.relative_to(ROOT).as_posix())
            add(ROOT / "docs/windows.md", "README.md")
            add(ROOT / "docs/engine/pair.md", "pair.md")
        with zipfile.ZipFile(temp) as z:
            if z.testzip() is not None:
                raise ValueError("Archive failed CRC verification")
            if os.name == "nt":
                check_portable(z)
        os.replace(temp, output)
    return output


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--target",
        choices=["x86_64-pc-windows-gnu", "x86_64-pc-windows-msvc"],
        default="",
        help="Target passed to cargo build --target",
    )
    print(pack(parser.parse_args().target))
