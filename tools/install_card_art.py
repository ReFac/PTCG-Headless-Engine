"""Build a standalone desktop art pack from an indexed local scan collection."""

import argparse
import hashlib
import io
import json
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from tempfile import TemporaryDirectory

ROOT = Path(__file__).resolve().parents[1]


def component(name: str) -> str:
    if (
        not name
        or name.startswith(".")
        or name != name.strip()
        or any(c in name for c in "/\\:\r\n\0")
    ):
        raise ValueError(f"无效的路径名 {name!r}")
    return name


def prepare(source: Path, dest: Path):
    seen = set()
    with (source / "index.jsonl").open(encoding="utf-8") as index:
        for line in index:
            row = json.loads(line)
            region = row["region"]
            code = component(row["set_code"])
            number = component(row["official_id"])
            if region not in ("zh-CN", "en") or (region, code, number) in seen:
                raise ValueError(f"地区无效或印刷编号重复 {region}/{code}/{number}")
            seen.add((region, code, number))
            path = (source / row["path"]).resolve()
            ext = path.suffix.lower()
            if not path.is_relative_to(source) or ext not in (
                ".png",
                ".jpg",
                ".jpeg",
                ".webp",
                ".avif",
            ):
                raise ValueError(f"卡图路径或格式无效 {path}")
            folder = dest / region / code
            folder.mkdir(parents=True, exist_ok=True)
            target = folder / (number + (".png" if ext == ".avif" else ext))
            yield path, target, row["sha256"]


def install_one(job):
    path, target, digest = job
    data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() != digest:
        raise ValueError(f"校验失败 {path}")
    if path.suffix.lower() == ".avif":
        from PIL import Image

        # GPUI does not enable AVIF decoding. Keep every decoded pixel.
        with Image.open(io.BytesIO(data)) as image:
            try:
                image.load()
            except OSError as exc:
                raise ValueError(
                    f"无法解码 {path}，请检查源文件和 Pillow 的 AVIF 支持"
                ) from exc
            image.save(target, format="PNG", compress_level=2)
    else:
        target.write_bytes(data)


def install(source: Path, root: Path, name: str, activate: bool) -> int:
    root.mkdir(parents=True, exist_ok=True)
    pack = root / component(name)
    if pack.exists():
        raise ValueError(f"{pack} 已存在，请用 --name 指定新包名")
    with TemporaryDirectory(dir=root, prefix=".install-") as tmp:
        stage = Path(tmp)
        jobs = list(prepare(source.resolve(), stage))
        if not jobs:
            raise ValueError("索引为空")
        if any(path.suffix.lower() == ".avif" for path, _, _ in jobs):
            try:
                from PIL import AvifImagePlugin
            except ImportError as exc:
                raise ValueError("导入 AVIF 需要安装支持 AVIF 的 Pillow 12") from exc
            AvifImagePlugin.DEFAULT_MAX_THREADS = 1
        with ThreadPoolExecutor(max_workers=6) as pool:
            for count, _ in enumerate(pool.map(install_one, jobs), 1):
                if count % 500 == 0:
                    print(f"{count}/{len(jobs)}", flush=True)
        stage.rename(pack)
    if activate:
        (root / "active.txt").write_text(name + "\n", encoding="utf-8")
    return len(jobs)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, default=ROOT / "data/art/scans")
    parser.add_argument("--name", default="标准赛实卡", type=component)
    parser.add_argument("--activate", action="store_true", help="启用此包")
    args = parser.parse_args()
    root = ROOT / "mods/card-art"
    try:
        count = install(args.source, root, args.name, args.activate)
    except (KeyError, OSError, ValueError) as exc:
        parser.error(str(exc))
    print(f"{root / args.name}  共 {count} 张")


if __name__ == "__main__":
    main()
