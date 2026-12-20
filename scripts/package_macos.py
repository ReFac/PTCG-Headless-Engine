"""Build the offline Apple Silicon macOS app and its Installer package."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import plistlib
import shutil
import subprocess
import tempfile

if __package__:
    from .desktop_models import MODEL_FILES
else:
    from desktop_models import MODEL_FILES

ROOT = Path(__file__).resolve().parents[1]
VERSION = "0.1.8"
MIN_OS = "14.0"
BUNDLE_ID = "local.ptcg.desktop"
NAME = f"PTCG-headless-{VERSION}-macOS-AppleSilicon.pkg"
BINARIES = {
    "": ("ptcg-headless", "local-client", "card-images", "cardlab"),
    "net": ("ptcg-server",),
    "gui": ("ptcg-desktop",),
}
ARCH = "aarch64-apple-darwin"
PACK_20 = Path("mods/card-art/20.0官方卡图")


def run(*args, **kwargs):
    subprocess.run(args, check=True, cwd=ROOT, **kwargs)


def build(out: Path):
    out.mkdir(parents=True)
    os.environ["MACOSX_DEPLOYMENT_TARGET"] = MIN_OS
    for crate, names in BINARIES.items():
        manifest = ROOT / crate / "Cargo.toml"
        targets = ROOT / crate / "target"
        run(
            "cargo",
            "build",
            "--locked",
            "--release",
            "--bins",
            "--target",
            ARCH,
            "--manifest-path",
            manifest,
            "--target-dir",
            targets,
        )
        for name in names:
            shutil.copyfile(targets / ARCH / "release" / name, out / name)


def copy_resources(dest: Path):
    # Ship only the 20.0 official card art pack and V27 model stack.
    # Never include personal decks, recordings, local selection or old packs.
    for rel in MODEL_FILES:
        src = ROOT / rel
        if not src.is_file() or src.resolve() != src:
            raise ValueError(f"Missing or invalid model: {src}")
        (dest / rel).parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(src, dest / rel)
    for folder in ("configs", "decks", "gui/assets", "data", PACK_20):
        src = ROOT / folder
        if not src.is_dir() or src.is_symlink():
            raise ValueError(f"Missing or invalid resource folder: {src}")
        for path in sorted(src.rglob("*")):
            rel = path.relative_to(ROOT)
            if rel.is_relative_to("decks/custom") or rel.is_relative_to(
                "data/art/scans"
            ):
                continue
            if path.is_symlink():
                raise ValueError(f"Refusing a resource symlink: {path}")
            if path.is_file() and not any(
                p.startswith(".") or p == "__pycache__" for p in rel.parts
            ):
                target = dest / rel
                target.parent.mkdir(exist_ok=True, parents=True)
                shutil.copyfile(path, target)

    (dest / PACK_20.parent / "active.txt").write_text(
        PACK_20.name + "\n", encoding="utf-8"
    )
    if not (dest / "configs/subway-20.json").is_file():
        raise ValueError("Missing configs/subway-20.json")
    if not (dest / "data/environments/zh-CN/20.0/subway.jsonl").is_file():
        raise ValueError("Missing 20.0 subway.jsonl decks")
    bs20_count = sum(1 for _ in (dest / PACK_20 / "zh-CN/BS20").glob("cn-bs20-*.webp"))
    if bs20_count != 312:
        raise ValueError(f"Expected 312 BS20 preview textures, got {bs20_count}")
    total_20 = sum(1 for _ in (dest / PACK_20 / "zh-CN").rglob("*.webp"))
    if total_20 < 6278:
        raise ValueError(f"Expected >= 6278 20.0 textures, got {total_20}")
    finish_resources(dest)


def finish_resources(dest: Path):
    shutil.copyfile(dest / "gui/assets/PTCG.icns", dest / "PTCG.icns")
    # Bundle all curated BGM tracks, card backs, UI themes, and playmats.
    for folder, patterns in (
        ("mods/bgm", ("*.ogg",)),
        ("mods/card-backs", ("default.txt", "README.md", "*/back.png", "*/back.jpg", "*/back.webp")),
        ("mods/ui-themes", ("*/theme.json",)),
        ("mods/playmats", ("*/background.png", "*/background.jpg", "*/background.jpeg", "*/background.webp")),
    ):
        base = ROOT / folder
        if not base.is_dir():
            continue
        for pat in patterns:
            for src in sorted(base.glob(pat)):
                rel = src.relative_to(ROOT)
                if any(part.startswith(".") for part in rel.parts):
                    continue
                if not src.is_file() or src.is_symlink() or src.resolve() != src:
                    raise ValueError(f"Refusing a resource symlink or non-file: {rel}")
                (dest / rel.parent).mkdir(parents=True, exist_ok=True)
                shutil.copyfile(src, dest / rel)
    for region in ("en", "zh-CN"):
        index = dest / "data/art" / region / "index.jsonl"
        for line in index.read_text(encoding="utf-8").splitlines():
            path = Path(json.loads(line)["path"])
            if (
                not path.is_relative_to(Path("data/art") / region)
                or ".." in path.parts
                or not (dest / path).is_file()
            ):
                raise ValueError(f"Missing original face: {path}")
    for name in ("cards/art.md", "engine/desktop.md", "engine/pair.md", "macos.md"):
        path = Path("docs") / name
        (dest / path.parent).mkdir(parents=True, exist_ok=True)
        shutil.copyfile(ROOT / path, dest / path)


def stage(app: Path, arm64: Path):
    contents = app / "Contents"
    bin_dir = contents / "MacOS"
    bin_dir.mkdir(parents=True)
    for names in BINARIES.values():
        for name in names:
            exe = bin_dir / name
            shutil.copyfile(arm64 / name, exe)
            exe.chmod(0o755)
            # Require a thin, little-endian ARM64 Mach-O for every helper too.
            with exe.open("rb") as f:
                if f.read(8) != bytes.fromhex("cffaedfe0c000001"):
                    raise ValueError(f"Expected a thin arm64 executable: {exe}")
    plist = dict(
        CFBundleDisplayName="PTCG-headless",
        CFBundleName="PTCG-headless",
        CFBundleIdentifier=BUNDLE_ID,
        CFBundleExecutable="ptcg-desktop",
        CFBundleIconFile="PTCG.icns",
        CFBundleInfoDictionaryVersion="6.0",
        CFBundlePackageType="APPL",
        CFBundleShortVersionString=VERSION,
        CFBundleVersion="9",
        CFBundleDevelopmentRegion="zh-Hans",
        LSApplicationCategoryType="public.app-category.card-games",
        LSMinimumSystemVersion=MIN_OS,
        NSHighResolutionCapable=True,
        NSLocalNetworkUsageDescription="用于与同一局域网中的好友进行双人对战。",
        CFBundleURLTypes=[
            dict(
                CFBundleURLName="local.ptcg.desktop.invite",
                CFBundleURLSchemes=["ptcg"],
            )
        ],
    )
    (contents / "Info.plist").write_bytes(plistlib.dumps(plist))
    resources = contents / "Resources"
    copy_resources(resources)


def package(app: Path, output: Path):
    # Sign nested executables before sealing the resources of the main app.
    for exe in (app / "Contents/MacOS").iterdir():
        if exe.name != "ptcg-desktop":
            run("codesign", "--force", "--sign", "-", exe)
    run("codesign", "--force", "--sign", "-", app)
    run("codesign", "--verify", "--deep", "--strict", app)
    run("productbuild", "--component", app, "/Applications", output)
    run("pkgutil", "--payload-files", output, stdout=subprocess.DEVNULL)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--arm64-dir", type=Path, help="Use prebuilt arm64 binaries"
    )
    parser.add_argument(
        "--stage-only", type=Path, help="Write an unsigned .app here and stop"
    )
    args = parser.parse_args()
    output = ROOT / "dist" / NAME
    with tempfile.TemporaryDirectory(prefix="ptcg-mac-") as work:
        arm64 = args.arm64_dir or Path(work) / "arm64"
        if args.arm64_dir is None:
            build(arm64)
        app = (args.stage_only or Path(work)) / "PTCG-headless.app"
        if app.exists():
            raise FileExistsError(app)
        stage(app, arm64)
        if args.stage_only:
            print(app)
            return
        output.parent.mkdir(exist_ok=True)
        package(app, output)
        with output.open("rb") as file:
            sha = hashlib.file_digest(file, "sha256").hexdigest()
        output.with_suffix(".pkg.sha256").write_text(
            f"{sha}  {NAME}\n", encoding="ascii"
        )
        print(output)


if __name__ == "__main__":
    main()
