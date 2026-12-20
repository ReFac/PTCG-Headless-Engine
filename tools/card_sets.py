"""Text snapshots partitioned by printing set. No network or third-party dependencies."""
import argparse
from collections import defaultdict
from functools import lru_cache
import json
from pathlib import Path
import re
from tempfile import TemporaryDirectory

REGIONS = ("zh-CN", "en")
ROOT = Path(__file__).resolve().parents[1] / "data"


# Several checks read the same sets. Key by immutable bytes so edits are never hidden.
@lru_cache(maxsize=128)
def fingerprint(data):
    # FNV-1a, shared with the Rust loader.
    h = 0xcbf29ce484222325
    for byte in data:
        h = ((h ^ byte) * 0x100000001b3) & ((1 << 64) - 1)
    return f"{h:016x}"


def encode_rows(records):
    return "".join(json.dumps(c, ensure_ascii=False, separators=(",", ":")) + "\n"
                   for c in records).encode()


def protect_sources(data_dir, destination):
    root, path = Path(data_dir).resolve(), Path(destination).resolve()
    protected = {(root / f"{region}.{suffix}").resolve()
                 for region in REGIONS for suffix in ("jsonl", "meta.json")}
    if path.is_relative_to((root / "sets").resolve()) or path in protected:
        raise ValueError(f"refusing to overwrite card source {path}")


def _valid_code(code):
    """Keep generated filenames usable on every supported OS, like library::sets."""
    return (isinstance(code, str)
            and re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9._-]*", code)
            and not code.endswith(".")
            and not re.fullmatch(r"CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9]", code.partition(".")[0].upper()))


def _set_code(pid):
    # Some set codes themselves contain hyphens, e.g. PROMO22-SV-P.
    if not isinstance(pid, str):
        raise ValueError(f"invalid printing ID {pid!r}")
    code, _, number = pid.rpartition("-")
    if not re.fullmatch(r"[A-Za-z0-9]+", number) or not _valid_code(code):
        raise ValueError(f"invalid printing ID {pid!r}")
    return code


def printing_fields(region, pid, set_codes):
    """Retain the upstream key and original collector number, including leading zeros."""
    code = _set_code(pid)
    number = pid.rsplit("-", 1)[1]
    set_code = set_codes.get(code, code) if region == "en" else code
    if not _valid_code(set_code):
        raise ValueError(f"invalid set code {set_code!r}")
    # cn_cards.printing maps unnumbered promos to source keys and normalizes
    # some energy codes. Keep them distinct from ordinary collector numbers.
    kind = "collector"
    if region == "zh-CN":
        if code.endswith("-SV-P") and re.fullmatch(r"Y[0-9]+", number):
            kind = "unprinted"
        elif number in {"GRA", "FIR", "WAT", "LIG", "PSY", "FIG", "DAR", "MET"}:
            kind = "energy_code"
    return dict(number=number, set_code=set_code, official_id=f"{set_code}-{number}",
                number_kind=kind, region=region, set=code)


def _number(number):
    # Same comparison as library::compare_numbers. A final spelling tie-break
    # preserves distinct official strings even when their numeric values match.
    tokens = tuple((0, int(s)) if s.isdigit() else (1, s.lower())
                   for s in re.findall(r"[0-9]+|[A-Za-z]+", number))
    return tokens, number


def _split(folder, region, records, set_codes):
    sets = defaultdict(list)
    order = []
    for card in records:
        order.append([card["id"], card["printings"]])
        for pid in card["printings"]:
            fields = printing_fields(region, pid, set_codes)
            if fields.keys() & card.keys() or "printing_id" in card:
                raise ValueError(f"reserved printing fields in {card['id']}")
            # Substitute in place so reconstruction preserves the original
            # object key order, required for source digests.
            fields.update(("printing_id", pid) if k == "printings" else (k, v)
                          for k, v in card.items())
            sets[fields["set"]].append(fields)

    if len({code.casefold() for code in sets}) != len(sets):
        raise ValueError("set codes collide on case-insensitive filesystems")
    if len({rows[0]["set_code"].casefold() for rows in sets.values()}) != len(sets):
        raise ValueError("duplicate set code on case-insensitive filesystems")
    manifest = {}
    for code, rows in sorted(sets.items()):
        rows.sort(key=lambda row: _number(row["number"]))
        body = encode_rows(rows)
        (folder / f"{rows[0]['set_code']}.jsonl").write_bytes(body)
        manifest[code] = dict(set_code=rows[0]["set_code"], records=len({c["id"] for c in rows}),
                              printings=len(rows), checksum=fingerprint(body))
    # Model/replay order is independent of physical collector-number order.
    fields = dict(version=2, region=region, sets=manifest)
    entries = ",\n".join("    " + json.dumps(row, ensure_ascii=False) for row in order)
    header = json.dumps(fields, indent=2, ensure_ascii=False).removesuffix("\n}")
    text = header + ',\n  "order": [\n' + entries + '\n  ]\n}\n'
    (folder / "index.json").write_text(text, encoding="utf8", newline="\n")


def _unpack(rows, region, code, set_code):
    """Check a single set and merge physical printings into local card records."""
    if region not in REGIONS or not isinstance(set_code, str):
        raise ValueError(f"invalid region or code in {code}")
    cards, printings, numbers = {}, {}, set()
    previous = None
    for row in rows:
        pid = row.get("printing_id")
        if _set_code(pid) != code:
            raise ValueError(f"misplaced printing {pid} in {code}")
        fields = printing_fields(region, pid, {code: set_code})
        if fields["set_code"] != set_code or any(row.pop(k, None) != v for k, v in fields.items()):
            raise ValueError(f"incorrect printing metadata for {pid}")
        key = _number(fields["number"])
        folded = fields["number"].lower()
        if folded in numbers or (previous is not None and previous >= key):
            raise ValueError(f"duplicate or out-of-order printing {pid}")
        numbers.add(folded)
        previous = key
        rid = row.get("id")
        if (not isinstance(rid, str) or not rid or rid.startswith("cn-") != (region == "zh-CN")
                or "printings" in row):
            raise ValueError(f"invalid regional record for {pid}")
        row = dict(("printings", []) if k == "printing_id" else (k, v) for k, v in row.items())
        if cards.setdefault(rid, row) != row:
            raise ValueError(f"conflicting reprint {rid} in {code}")
        printings.setdefault(rid, []).append(pid)
    return [dict(card, printings=printings[rid]) for rid, card in cards.items()]


def _join(folder, region):
    index = json.loads((folder / "index.json").read_bytes())
    if index["version"] != 2 or index["region"] != region or not index["sets"]:
        raise ValueError(f"invalid set index for {region}")
    expected = {f"{meta['set_code']}.jsonl" for meta in index["sets"].values()}
    found = {p.name for p in folder.glob("*.jsonl")}
    if expected != found:
        raise ValueError(f"{region} missing or unexpected sets: {sorted(expected ^ found)}")
    # A partial refresh must never publish filenames under outdated English
    # series abbreviations. A staged write has no sibling metadata file yet.
    metadata = folder.parent.parent / f"{region}.meta.json"
    official = {}
    if region == "en" and metadata.exists():
        official = json.loads(metadata.read_bytes()).get("set_codes", {})
    cards, owners, codes = {}, {}, set()
    for code, meta in index["sets"].items():
        set_code = meta["set_code"]
        if not _valid_code(code) or not _valid_code(set_code) or (official and official.get(code) != set_code):
            raise ValueError(f"unregistered set code {set_code!r} in {region}/{code}")
        path = folder / f"{set_code}.jsonl"
        body = path.read_bytes()
        if fingerprint(body) != meta["checksum"]:
            raise ValueError(f"{path} checksum mismatch")
        if set_code.lower() in codes:
            raise ValueError(f"duplicate set code {set_code} in {region}")
        codes.add(set_code.lower())
        lines = body.splitlines()
        local = _unpack(map(json.loads, lines), region, code, set_code)
        if not local or len(local) != meta["records"] or len(lines) != meta["printings"]:
            raise ValueError(f"{path} invalid set counts")
        for row in local:
            rid = row["id"]
            for pid in row["printings"]:
                owners[pid] = rid
            row["printings"] = []
            if cards.setdefault(rid, row) != row:
                raise ValueError(f"{path} conflicting reprint {rid}")

    result = []
    for rid, ids in index["order"]:
        if rid not in cards or not ids:
            raise ValueError(f"invalid record order for {rid}")
        for pid in ids:
            if owners.pop(pid, None) != rid:
                raise ValueError(f"invalid printing order for {pid}")
        card = cards.pop(rid)
        card["printings"] = ids
        result.append(card)
    if cards or owners:
        raise ValueError(f"{region} incomplete record or printing order")
    return encode_rows(result)


def read_snapshot(path):
    """Accept legacy regional paths, physical set files and custom JSONL files."""
    path = Path(path)
    folder = path.parent / "sets" / path.stem
    if path.name in ("en.jsonl", "zh-CN.jsonl") and folder.is_dir():
        return _join(folder, path.stem)
    raw = path.read_bytes()
    if b'"printing_id"' not in raw:
        return raw
    rows = list(map(json.loads, raw.splitlines()))
    first = rows[0]
    return encode_rows(_unpack(rows, first["region"], first["set"], first["set_code"]))


def write_sets(root, region, records, *, set_codes=None):
    """Validate the complete replacement before publishing a region's set files."""
    if region not in REGIONS:
        raise ValueError(f"unsupported region {region}")
    records = list(records)
    if not records or any(not isinstance(c.get("id"), str) or not c["id"]
                          or c["id"].startswith("cn-") != (region == "zh-CN")
                          or not isinstance(c.get("printings"), list) or not c["printings"]
                          for c in records):
        raise ValueError(f"empty or invalid {region} card snapshot")
    if set_codes is None:
        path = Path(root) / f"{region}.meta.json"
        if not path.exists():
            path = ROOT / path.name
        set_codes = json.loads(path.read_bytes()).get("set_codes", {})
    target = Path(root) / "sets" / region
    target.parent.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(dir=target.parent) as tmp:
        staged = Path(tmp) / region
        staged.mkdir()
        _split(staged, region, records, set_codes)
        if _join(staged, region) != encode_rows(records):
            raise ValueError(f"lossy set split for {region}")
        previous = Path(tmp) / "previous"
        if target.exists():
            old = json.loads((target / "index.json").read_bytes())
            managed = {"index.json", *(f"{meta.get('set_code', code)}.jsonl"
                                       for code, meta in old["sets"].items())}
            if any(p.name not in managed or not p.is_file() for p in target.iterdir()):
                raise ValueError(f"unmanaged files in {target}")
            target.rename(previous)
        try:
            staged.rename(target)
        except OSError:
            if previous.exists():
                previous.rename(target)
            raise


def save_snapshot(root, region, records, meta, output=None):
    """Default scraper output is per-set. Explicit --out exports one raw JSONL."""
    if output is None:
        write_sets(root, region, records, set_codes=meta.get("set_codes", {}))
        path = Path(root) / f"{region}.meta.json"
    else:
        protect_sources(root, output)
        protect_sources(root, output.with_suffix(".meta.json"))
        output.parent.mkdir(parents=True, exist_ok=True)
        with TemporaryDirectory(dir=output.parent) as tmp:
            temp = Path(tmp) / "snapshot"
            temp.write_bytes(encode_rows(records))
            temp.replace(output)
        path = output.with_suffix(".meta.json")
    path.write_text(json.dumps(meta, ensure_ascii=False, indent=2) + "\n", encoding="utf8", newline="\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("region", choices=REGIONS)
    parser.add_argument("--data", type=Path, default=ROOT)
    action = parser.add_mutually_exclusive_group(required=True)
    action.add_argument("--export", type=Path, help="write a merged snapshot for tools using one file")
    action.add_argument("--import-file", type=Path, help="partition a raw snapshot by printing set")
    args = parser.parse_args()
    if args.export:
        protect_sources(args.data, args.export)
        data = read_snapshot(args.data / f"{args.region}.jsonl")
        args.export.parent.mkdir(parents=True, exist_ok=True)
        args.export.write_bytes(data)
    else:
        write_sets(args.data, args.region, [json.loads(line) for line in args.import_file.read_bytes().splitlines()])
