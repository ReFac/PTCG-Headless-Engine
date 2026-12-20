"""Build an incremental Apple Silicon macOS update .pkg (0.1.6 -> 0.1.7)."""

import argparse
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
from xml.sax.saxutils import escape

ROOT = Path(__file__).resolve().parents[1]
BUNDLE_ID = "local.ptcg.desktop"
MIN_OS = "14.0"
ARCH = "aarch64-apple-darwin"
BINARIES = {
    "": ("ptcg-headless", "local-client", "card-images", "cardlab"),
    "net": ("ptcg-server",),
    "gui": ("ptcg-desktop",),
}
ALL_BINS = tuple(name for names in BINARIES.values() for name in names)
MACHO_ARM64_MAGIC = bytes.fromhex("cffaedfe0c000001")


def run(*args, **kwargs):
    subprocess.run(args, check=True, cwd=ROOT, **kwargs)


def build(out: Path):
    out.mkdir(parents=True, exist_ok=True)
    env = os.environ.copy()
    env["MACOSX_DEPLOYMENT_TARGET"] = MIN_OS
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
            str(manifest),
            "--target-dir",
            str(targets),
            env=env,
        )
        for name in names:
            src = targets / ARCH / "release" / name
            dst = out / name
            shutil.copyfile(src, dst)
            dst.chmod(0o755)


def verify_macho_arm64(exe: Path):
    with exe.open("rb") as f:
        header = f.read(8)
    if header != MACHO_ARM64_MAGIC:
        raise ValueError(f"Expected thin arm64 Mach-O executable: {exe}")


def write_scripts(
    scripts_dir: Path,
    arm64_dir: Path,
    from_version: str,
    to_version: str,
    build_number: str,
):
    payload_macos = scripts_dir / "payload" / "MacOS"
    payload_macos.mkdir(parents=True, exist_ok=True)

    checksums = []
    for name in ALL_BINS:
        src = arm64_dir / name
        dst = payload_macos / name
        shutil.copyfile(src, dst)
        dst.chmod(0o755)
        verify_macho_arm64(dst)
        # Pre-sign helper binaries cleanly so payload checksums match final bytes.
        if name != "ptcg-desktop":
            run("codesign", "--force", "--sign", "-", str(dst))
        with dst.open("rb") as f:
            digest = hashlib.file_digest(f, "sha256").hexdigest()
        checksums.append(f"{digest}  MacOS/{name}\n")

    (scripts_dir / "payload" / "SHA256SUMS").write_text(
        "".join(checksums), encoding="ascii"
    )

    bins_list = " ".join(ALL_BINS)
    preinstall = f"""#!/bin/sh
set -eu

APP="/Applications/PTCG-headless.app"
PLIST="$APP/Contents/Info.plist"
PLIST_BUDDY="/usr/libexec/PlistBuddy"

if [ ! -d "$APP" ] || [ ! -f "$PLIST" ]; then
    echo "错误：未找到已安装的 $APP，请先安装完整版 {from_version}。" >&2
    exit 1
fi

INSTALLED_ID="$("$PLIST_BUDDY" -c "Print :CFBundleIdentifier" "$PLIST" 2>/dev/null || true)"
if [ "$INSTALLED_ID" != "{BUNDLE_ID}" ]; then
    echo "错误：应用标识不匹配（期望 {BUNDLE_ID}，实际 $INSTALLED_ID）。" >&2
    exit 1
fi

INSTALLED_VER="$("$PLIST_BUDDY" -c "Print :CFBundleShortVersionString" "$PLIST" 2>/dev/null || true)"
if [ "$INSTALLED_VER" != "{from_version}" ] && [ "$INSTALLED_VER" != "{to_version}" ]; then
    echo "错误：此更新包仅适用于 {from_version}（当前已安装 $INSTALLED_VER）。" >&2
    exit 1
fi

if pgrep -f "$APP/Contents/MacOS/ptcg-desktop" >/dev/null 2>&1; then
    echo "错误：请先完全退出 PTCG-headless，再运行更新包。" >&2
    exit 1
fi

exit 0
"""

    postinstall = f"""#!/bin/sh
set -eu

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
APP="${{PTCG_TARGET_APP:-/Applications/PTCG-headless.app}}"
CONTENTS="$APP/Contents"
MACOS="$CONTENTS/MacOS"
PLIST="$CONTENTS/Info.plist"
PLIST_BUDDY="/usr/libexec/PlistBuddy"
PAYLOAD="$SCRIPT_DIR/payload"
BINS="{bins_list}"

if [ ! -d "$MACOS" ] || [ ! -f "$PLIST" ]; then
    echo "错误：目标应用结构不完整：$APP" >&2
    exit 1
fi

(
    cd "$PAYLOAD"
    /usr/bin/shasum -a 256 -c SHA256SUMS >/dev/null
)

BACKUP="$(mktemp -d "${{TMPDIR:-/tmp}}/ptcg-rollback.XXXXXX")"
SUCCESS=0

rollback() {{
    rc=$?
    if [ "$SUCCESS" -ne 1 ] && [ -d "$BACKUP" ]; then
        echo "更新失败，正在回滚至原有文件..." >&2
        if [ -d "$BACKUP/MacOS" ]; then
            for name in $BINS; do
                if [ -f "$BACKUP/MacOS/$name" ]; then
                    cp -p "$BACKUP/MacOS/$name" "$MACOS/.$name.rb"
                    mv -f "$MACOS/.$name.rb" "$MACOS/$name"
                fi
            done
        fi
        if [ -f "$BACKUP/Info.plist" ]; then
            cp -p "$BACKUP/Info.plist" "$PLIST.rb"
            mv -f "$PLIST.rb" "$PLIST"
        fi
        if [ -d "$BACKUP/_CodeSignature" ]; then
            rm -rf "$CONTENTS/_CodeSignature"
            cp -Rp "$BACKUP/_CodeSignature" "$CONTENTS/_CodeSignature"
        fi
    fi
    rm -rf "$BACKUP"
    exit "$rc"
}}
trap rollback EXIT

mkdir -p "$BACKUP/MacOS"
for name in $BINS; do
    if [ -f "$MACOS/$name" ]; then
        cp -p "$MACOS/$name" "$BACKUP/MacOS/$name"
    fi
done
cp -p "$PLIST" "$BACKUP/Info.plist"
if [ -d "$CONTENTS/_CodeSignature" ]; then
    cp -Rp "$CONTENTS/_CodeSignature" "$BACKUP/_CodeSignature"
fi

OWNER="root:wheel"
if [ "$(id -u)" -ne 0 ]; then
    OWNER="$(id -un):$(id -gn)"
fi

for name in $BINS; do
    src="$PAYLOAD/MacOS/$name"
    tmp="$MACOS/.$name.new"
    cp "$src" "$tmp"
    chown "$OWNER" "$tmp"
    chmod 755 "$tmp"
    mv -f "$tmp" "$MACOS/$name"
done

"$PLIST_BUDDY" -c "Set :CFBundleShortVersionString {to_version}" "$PLIST"
"$PLIST_BUDDY" -c "Set :CFBundleVersion {build_number}" "$PLIST"

for name in $BINS; do
    if [ "$name" != "ptcg-desktop" ]; then
        /usr/bin/codesign --force --sign - "$MACOS/$name"
    fi
done
/usr/bin/codesign --force --sign - "$APP"
/usr/bin/codesign --verify --deep --strict "$APP"

touch "$APP"
SUCCESS=1
exit 0
"""

    for filename, content in (("preinstall", preinstall), ("postinstall", postinstall)):
        path = scripts_dir / filename
        path.write_text(content, encoding="utf-8")
        path.chmod(0o755)


def build_pkg(
    arm64_dir: Path,
    output: Path,
    from_version: str,
    to_version: str,
    build_number: str,
):
    component_id = f"{BUNDLE_ID}.update.{to_version}"
    with tempfile.TemporaryDirectory(prefix="ptcg-mac-upd-") as work:
        work_path = Path(work)
        scripts_dir = work_path / "scripts"
        resources_dir = work_path / "resources"
        component_pkg = work_path / "PTCG-headless-update.pkg"
        resources_dir.mkdir(parents=True)

        write_scripts(scripts_dir, arm64_dir, from_version, to_version, build_number)

        welcome = resources_dir / "welcome.html"
        welcome.write_text(
            f"""<!DOCTYPE html>
<html lang="zh-Hans">
<head><meta charset="utf-8"><style>
body {{ font-family: -apple-system, sans-serif; font-size: 13px; line-height: 1.55; padding: 8px 4px; }}
h2 {{ margin: 0 0 8px; font-size: 16px; }}
ul {{ padding-left: 18px; margin: 8px 0; }}
</style></head>
<body>
<h2>PTCG-headless {escape(from_version)} → {escape(to_version)} 更新包</h2>
<p>此增量更新包仅替换 <code>/Applications/PTCG-headless.app/Contents/MacOS/</code> 下的可执行文件并更新版本号（Build {escape(build_number)}），不会改动卡图、模型、BGM、卡背或个人存档。</p>
<ul>
<li>选牌、向对手展示及检索牌库时，完整卡牌改为显示在最上层浮层（可收起查看牌桌）。</li>
<li>本回合可用与不可用卡牌使用翠绿 / 珊瑚红双色与角标明确区分。</li>
<li>不可用卡牌仍可拖动并显示红色预览与具体原因提示。</li>
<li>修复背景音乐在没有出牌音效时被暂停的问题。</li>
</ul>
<p>请先退出正在运行的 PTCG-headless，再继续安装。安装完成后需要重新签名资源，耗时约 20–60 秒。</p>
</body>
</html>
""",
            encoding="utf-8",
        )

        run(
            "pkgbuild",
            "--nopayload",
            "--identifier",
            component_id,
            "--version",
            to_version,
            "--scripts",
            str(scripts_dir),
            str(component_pkg),
        )

        dist_xml = work_path / "Distribution.xml"
        dist_xml.write_text(
            f"""<?xml version="1.0" encoding="utf-8"?>
<installer-gui-script minSpecVersion="2">
    <title>PTCG-headless {escape(to_version)} 更新包</title>
    <welcome file="welcome.html"/>
    <options customize="never" require-scripts="true" hostArchitectures="arm64"/>
    <domains enable_anywhere="false" enable_currentUserHome="false" enable_localSystem="true"/>
    <volume-check>
        <allowed-os-versions>
            <os-version min="{MIN_OS}"/>
        </allowed-os-versions>
    </volume-check>
    <choices-outline>
        <line choice="default"><line choice="{escape(component_id)}"/></line>
    </choices-outline>
    <choice id="default"/>
    <choice id="{escape(component_id)}" visible="false" title="PTCG-headless {escape(to_version)} 更新">
        <pkg-ref id="{escape(component_id)}"/>
    </choice>
    <pkg-ref id="{escape(component_id)}" version="{escape(to_version)}" auth="Root" onConclusion="none">#PTCG-headless-update.pkg</pkg-ref>
</installer-gui-script>
""",
            encoding="utf-8",
        )

        output.parent.mkdir(parents=True, exist_ok=True)
        run(
            "productbuild",
            "--distribution",
            str(dist_xml),
            "--resources",
            str(resources_dir),
            "--package-path",
            str(work_path),
            str(output),
        )
        run("pkgutil", "--payload-files", str(output), stdout=subprocess.DEVNULL)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--from-version", default="0.1.6")
    parser.add_argument("--to-version", default="0.1.7")
    parser.add_argument("--build-number", default="8")
    parser.add_argument("--arm64-dir", type=Path, help="Use prebuilt arm64 binaries")
    args = parser.parse_args()

    name = (
        f"PTCG-headless-{args.from_version}-to-{args.to_version}"
        f"-update-macOS-AppleSilicon.pkg"
    )
    output = ROOT / "dist" / name
    with tempfile.TemporaryDirectory(prefix="ptcg-mac-bin-") as work:
        arm64_dir = args.arm64_dir or Path(work) / "arm64"
        if args.arm64_dir is None:
            build(arm64_dir)
        build_pkg(
            arm64_dir,
            output,
            args.from_version,
            args.to_version,
            args.build_number,
        )
    with output.open("rb") as f:
        sha = hashlib.file_digest(f, "sha256").hexdigest()
    output.with_suffix(".pkg.sha256").write_text(f"{sha}  {name}\n", encoding="ascii")
    print(output)


if __name__ == "__main__":
    main()
