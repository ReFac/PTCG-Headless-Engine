"""Build the offline Universal 2 macOS app and its Installer package."""

import argparse
import hashlib
import os
from pathlib import Path
import plistlib
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
VERSION = "0.1.4"
MIN_OS = "14.0"
BUNDLE_ID = "local.ptcg.desktop"
NAME = f"PTCG-headless-{VERSION}-macOS-Universal.pkg"
BINARIES = {
    "": ("ptcg-headless", "local-client", "card-images", "cardlab"),
    "net": ("ptcg-server",),
    "gui": ("ptcg-desktop",),
}
ARCHES = ["aarch64-apple-darwin", "x86_64-apple-darwin"]


def run(*args, **kwargs):
    subprocess.run(args, check=True, cwd=ROOT, **kwargs)


def build(out: Path):
    out.mkdir(parents=True)
    os.environ["MACOSX_DEPLOYMENT_TARGET"] = MIN_OS
    for crate, names in BINARIES.items():
        manifest = ROOT / crate / "Cargo.toml"
        targets = ROOT / crate / "target"
        for arch in ARCHES:
            run(
                "cargo",
                "build",
                "--locked",
                "--release",
                "--bins",
                "--target",
                arch,
                "--manifest-path",
                manifest,
                "--target-dir",
                targets,
            )
        for name in names:
            paths = [targets / arch / "release" / name for arch in ARCHES]
            run("lipo", "-create", *paths, "-output", out / name)


def copy_resources(dest: Path):
    """Use an allowlist. Runtime imports, recordings and personal decks stay local."""
    def copy(relative):
        src = ROOT / relative
        if not src.is_file() or src.resolve() != src:
            raise ValueError(f"Missing or unsafe resource: {relative}")
        dest_path = dest / relative
        dest_path.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(src, dest_path)

    for relative in (
        "data/errata.json",
        "data/reviewed-links.json",
        "data/en.meta.json",
        "data/zh-CN.meta.json",
        "gui/assets/PTCG.icns",
    ):
        copy(Path(relative))
    for folder in ("catalog", "sets", "releases", "effects", "events", "recent"):
        for src in sorted((ROOT / "data" / folder).rglob("*")):
            if src.suffix in {".json", ".jsonl", ".tsv"}:
                copy(src.relative_to(ROOT))
    for pattern in ("en-*.json", "zh-CN-*.json", "fuzhou/*.json", "en-event/*.json", "starters/*.json"):
        for deck in sorted((ROOT / "decks").glob(pattern)):
            copy(deck.relative_to(ROOT))
    for doc in sorted((ROOT / "docs").rglob("*.md")):
        copy(doc.relative_to(ROOT))
    shutil.copyfile(dest / "gui/assets/PTCG.icns", dest / "PTCG.icns")


def stage(app: Path, universal: Path):
    contents = app / "Contents"
    bin_dir = contents / "MacOS"
    bin_dir.mkdir(parents=True)
    for names in BINARIES.values():
        for name in names:
            exe = bin_dir / name
            shutil.copyfile(universal / name, exe)
            exe.chmod(0o755)
            run(
                shutil.which("lipo") or "llvm-lipo",
                exe,
                "-verify_arch",
                "arm64",
                "x86_64",
            )
    plist = dict(
        CFBundleDisplayName="PTCG-headless",
        CFBundleName="PTCG-headless",
        CFBundleIdentifier=BUNDLE_ID,
        CFBundleExecutable="ptcg-desktop",
        CFBundleIconFile="PTCG.icns",
        CFBundleInfoDictionaryVersion="6.0",
        CFBundlePackageType="APPL",
        CFBundleShortVersionString=VERSION,
        CFBundleVersion="5",
        CFBundleDevelopmentRegion="zh-Hans",
        LSApplicationCategoryType="public.app-category.card-games",
        LSMinimumSystemVersion=MIN_OS,
        NSHighResolutionCapable=True,
        NSLocalNetworkUsageDescription="用于与同一局域网中的好友进行双人对战。",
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
        "--universal-dir", type=Path, help="Use prebuilt universal binaries"
    )
    parser.add_argument(
        "--stage-only", type=Path, help="Write an unsigned .app here and stop"
    )
    args = parser.parse_args()
    output = ROOT / "dist" / NAME
    with tempfile.TemporaryDirectory(prefix="ptcg-mac-") as work:
        universal = args.universal_dir or Path(work) / "universal"
        if args.universal_dir is None:
            build(universal)
        app = (args.stage_only or Path(work)) / "PTCG-headless.app"
        if app.exists():
            raise FileExistsError(app)
        stage(app, universal)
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
