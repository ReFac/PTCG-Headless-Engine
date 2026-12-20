"""Build the standalone 20.0 official card art pack in mods/card-art/."""

from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import io
import json
import subprocess
import tempfile
import urllib.request
from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
SCANS = ROOT / "data/art/scans"
DECODED = ROOT / "mods/card-art/标准赛实卡"
POOL = ROOT / "data/environments/zh-CN/20.0/pool.tsv"
OUT = ROOT / "mods/card-art/20.0官方卡图"

# Official CardCorpus 960px scans for the 20 BS20 preview cards (matched by rules).
EXTRA_CC_IDS = {
    "pokemon-03581": "42d711def8d879711af3f0b3037e3613",  # Diancie (ASR-068, Princess's Curtain)
    "pokemon-04250": "a9ee513caf6da39c94398af52fcda185",  # Wiglett (SVI-055, 60HP Dig/Ram)
    "pokemon-04255": "a5a14a8b38115f84a300754db5c8b84f",  # Wattrel (PAL-080, 60HP)
    "pokemon-04396": "05e1dc4fa5bcebbb5f5b62fcf6ba606d",  # Frigibax (PAL-058, 70HP)
    "pokemon-04490": "3d3109c012b4bb00022088a873ce91e9",  # Shroodle (PAL-144, 60HP)
    "supporter-00142": "9f3ad49584c47e407a1d85e95ae96b0f",  # Ball Guy (SHF-057)
    "supporter-00202": "b06e2d532dadae1038451b7648554df0",  # Arezu (LOR-153)
}

# Fallback local EN scan names for the remaining 13 BS20 preview cards.
EXTRA_LOCAL_EN = {
    "pokemon-04227": "Tandemaus",
    "pokemon-04307": "Nymble",
    "pokemon-04381": "Bramblin",
    "pokemon-04384": "Rellor",
    "pokemon-04391": "Cetoddle",
    "pokemon-04680": "Clefairy",
    "pokemon-04721": "Capsakid",
    "pokemon-04796": "Varoom",
    "pokemon-04886": "Toedscool",
    "pokemon-04910": "Flittle",
    "pokemon-04946": "Nymble",
    "pokemon-04997": "Oinkologne",
    "pokemon-05051": "Quaxly",
}


def decode_avif_via_ffmpeg(data: bytes) -> bytes:
    with tempfile.TemporaryDirectory() as tmp:
        src = Path(tmp) / "in.avif"
        dst = Path(tmp) / "out.png"
        src.write_bytes(data)
        subprocess.run(
            ["ffmpeg", "-loglevel", "error", "-y", "-i", str(src), str(dst)],
            check=True,
        )
        return dst.read_bytes()


def encode_webp(data: bytes, target: Path, is_avif: bool = False):
    if target.is_file() and target.stat().st_size > 0:
        return
    if is_avif:
        data = decode_avif_via_ffmpeg(data)
    target.parent.mkdir(parents=True, exist_ok=True)
    with Image.open(io.BytesIO(data)) as im:
        im = im.convert("RGBA" if im.mode in ("RGBA", "LA", "P") else "RGB")
        # Preserve native HD (868x1212 / 960x1340) for Retina display; never upscale.
        if im.width > 960:
            new_h = round(im.height * 960 / im.width)
            im = im.resize((960, new_h), Image.Resampling.LANCZOS)
        tmp = target.with_suffix(".tmp.webp")
        im.save(tmp, format="WEBP", quality=80, method=6)
        tmp.replace(target)


def fetch_cc(image_id: str) -> bytes:
    url = f"https://img.cardcorpus.com/s1/960/{image_id}.avif"
    req = urllib.request.Request(url, headers={"User-Agent": "PTCG-headless/0.2"})
    with urllib.request.urlopen(req, timeout=30) as resp:
        return resp.read()


def main():
    zh_by_rec = {}
    zh_by_cid = {}
    for line in (ROOT / "data/art/zh-CN/index.jsonl").read_text(encoding="utf-8").splitlines():
        r = json.loads(line)
        zh_by_rec.setdefault(r["record"], []).append((r["set_code"], r["official_id"]))

    en_by_rec = {}
    for line in (ROOT / "data/art/en/index.jsonl").read_text(encoding="utf-8").splitlines():
        r = json.loads(line)
        en_by_rec.setdefault(r["record"], []).append((r["set_code"], r["official_id"]))

    scans = {}
    en_by_name = {}
    for line in (SCANS / "index.jsonl").read_text(encoding="utf-8").splitlines():
        r = json.loads(line)
        scans[(r["region"], r["set_code"], r["official_id"])] = r
        if r["region"] == "zh-CN" and r.get("canonical_id"):
            zh_by_cid.setdefault(r["canonical_id"], []).append(r)
        if r["region"] == "en":
            en_by_name.setdefault(r["name"], []).append(r)

    def pick_best(rows):
        return max(rows, key=lambda r: (r.get("width", 0), r.get("release_date") or ""))

    local_jobs = []
    remote_jobs = []
    covered = 0

    def local_source(row) -> Path:
        scan_path = SCANS / row["path"]
        ext = ".png" if scan_path.suffix.lower() == ".avif" else scan_path.suffix
        decoded = DECODED / row["region"] / row["set_code"] / f"{row['official_id']}{ext}"
        return decoded if decoded.is_file() else scan_path

    for line in POOL.read_text(encoding="utf-8").splitlines():
        parts = line.split("\t")
        if len(parts) == 2 and parts[1].startswith("cn-"):
            rec = parts[1]
            hits = [
                scans[("zh-CN", s, o)]
                for s, o in zh_by_rec.get(rec, [])
                if ("zh-CN", s, o) in scans
            ]
            seen = {(r["set_code"], r["official_id"]) for r in hits}
            for cid in {r.get("canonical_id") for r in hits if r.get("canonical_id")}:
                for alt in zh_by_cid.get(cid, []):
                    key_pair = (alt["set_code"], alt["official_id"])
                    if key_pair not in seen:
                        hits.append(alt)
                        seen.add(key_pair)
            if not hits:
                raise RuntimeError(f"Missing zh-CN scan for {rec}")
            # Include every official printing of each 20.0 card so print switching works.
            for row in hits:
                src = local_source(row)
                dst = OUT / "zh-CN" / row["set_code"] / f"{row['official_id']}.webp"
                local_jobs.append((src, dst))
            covered += 1
        else:
            key, ref = parts[0], parts[1]
            dst = OUT / "zh-CN" / "BS20" / f"cn-bs20-{key}.webp"
            if key in EXTRA_CC_IDS:
                remote_jobs.append((key, EXTRA_CC_IDS[key], dst))
                covered += 1
            elif ref != "-":
                hits = [
                    scans[("en", s, o)]
                    for s, o in en_by_rec.get(ref, [])
                    if ("en", s, o) in scans
                ]
                if not hits:
                    raise RuntimeError(f"Missing EN scan for transferred {key} ({ref})")
                row = pick_best(hits)
                local_jobs.append((local_source(row), dst))
                covered += 1
            elif key in EXTRA_LOCAL_EN:
                hits = en_by_name.get(EXTRA_LOCAL_EN[key], [])
                if not hits:
                    raise RuntimeError(f"Missing local EN scan for extra {key}")
                row = pick_best(hits)
                local_jobs.append((local_source(row), dst))
                covered += 1
            else:
                raise RuntimeError(f"Unmapped 20.0 card {key}")

    print(f"20.0 cards covered: {covered}/2775 | local_jobs={len(local_jobs)} remote_jobs={len(remote_jobs)}", flush=True)

    for key, img_id, dst in remote_jobs:
        print(f"Downloading official scan for {key} ({img_id})...", flush=True)
        data = fetch_cc(img_id)
        encode_webp(data, dst, is_avif=True)

    def run_local(job):
        src, dst = job
        encode_webp(src.read_bytes(), dst, is_avif=src.suffix.lower() == ".avif")

    with ThreadPoolExecutor(max_workers=12) as pool:
        for i, _ in enumerate(pool.map(run_local, local_jobs), 1):
            if i % 500 == 0 or i == len(local_jobs):
                print(f"Encoded {i}/{len(local_jobs)}", flush=True)

    (ROOT / "mods/card-art/active.txt").write_text("20.0官方卡图\n", encoding="utf-8")
    total_files = sum(1 for p in OUT.rglob("*.webp"))
    total_bytes = sum(p.stat().st_size for p in OUT.rglob("*.webp"))
    print(f"DONE: {OUT} | files={total_files} | size={total_bytes / (1024*1024):.1f} MiB")


if __name__ == "__main__":
    main()
