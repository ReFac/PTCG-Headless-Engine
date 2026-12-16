"""Build the offline multilingual identity and chronological printing indexes."""
import argparse
from collections import Counter, defaultdict
from datetime import date
from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import re
import unicodedata

if __package__:
    from .card_sets import REGIONS, fingerprint, printing_fields, read_snapshot
else:
    from card_sets import REGIONS, fingerprint, printing_fields, read_snapshot

ROOT = Path(__file__).resolve().parents[1]
TYPES = {
    "草": "Grass", "火": "Fire", "水": "Water", "雷": "Lightning", "电": "Lightning",
    "超": "Psychic", "斗": "Fighting", "恶": "Darkness", "钢": "Metal", "龙": "Dragon",
    "无": "Colorless", "无色": "Colorless", "基础": "Basic", "1阶进化": "Stage 1",
    "2阶进化": "Stage 2", "太晶": "Tera", "未来": "Future", "古代": "Ancient",
    "宝可梦ex": "ex", "物品": "Item", "支援者": "Supporter", "宝可梦道具": "Pokémon Tool",
    "竞技场": "Stadium", "基本能量": "Basic", "特殊能量": "Special",
}


def encode(obj):
    return json.dumps(obj, ensure_ascii=False, sort_keys=True, separators=(",", ":"))


def digest(raw):
    return sha256(raw).hexdigest()


def key(text):
    return "".join(c for c in unicodedata.normalize("NFKC", text).casefold() if c.isalnum())


def translate(text):
    return TYPES.get(text, text)


def structural(c):
    """A candidate filter only. Equal stats never prove that two texts are equivalent."""
    tags = sorted(translate(x) for x in c["subtypes"] if x != "MEGA")
    spec = dict(category=c["category"], name=key(c.get("name_en", c["name"])), tags=tags,
                abilities=len(c.get("abilities", [])))
    if "stadium_half" in c:
        spec["stadium_half"] = c["stadium_half"]
    if c["category"] == "pokemon":
        spec.update(hp=c["hp"], stage=translate(c["stage"]), retreat=c["retreat"],
                    types=list(map(translate, c["types"])),
                    costs=[sorted(map(translate, m["cost"])) for m in c["attacks"]],
                    damage=[m["damage"].replace("×", "x") for m in c["attacks"]],
                    effects=[bool(m["text"].strip()) for m in c["attacks"]])
        for k in ("weaknesses", "resistances"):
            spec[k] = sorted((translate(x["type"]), x["value"].replace("−", "-")) for x in c[k])
    return spec


def revision(c):
    # Include the full rule text and evolution. Art and extra printings can change freely.
    return digest(encode({k: v for k, v in c.items() if k not in
                          ("flavor", "printings", "regulation_mark", "en_id", "id")}).encode())


def code(p, codes):
    prefix, n = p.rsplit("-", 1)
    return codes[prefix] + "-" + (str(int(n)) if n.isdecimal() else n)


def basic(c):
    return c["category"] == "energy" and any(translate(t) == "Basic" for t in c["subtypes"])


def identities(raw, codes, reviews):
    en, cn = raw["en"], raw["zh-CN"]
    by_print, by_shape, by_energy = {}, defaultdict(list), {}
    group, why, review = {}, {}, []
    for eid, e in en.items():
        group[eid] = {"en": [eid]}
        by_shape[encode(structural(e))].append(eid)
        for p in e["printings"]:
            token = code(p, codes)
            if token in by_print:
                raise ValueError(f"ambiguous English number {token}")
            by_print[token] = eid
        if basic(e):
            kind, = e["types"]
            if kind in by_energy:
                raise ValueError(f"ambiguous basic energy {kind}")
            by_energy[kind] = eid

    for cid, c in sorted(cn.items(), key=lambda kv: ("same_region_as" in reviews.get(kv[0], {}), kv[0])):
        direct = by_print.get(c.get("en_id"))
        pair = reviews.get(cid)
        target, evidence = None, None
        if c.get("review_fields"):
            review.append(dict(id=cid, reason="review_fields", candidate=direct, fields=c["review_fields"]))
        elif basic(c):
            target = by_energy.get(translate(c["types"][0]))
            evidence = "basic_energy_type"
        elif pair and "en" not in pair:
            first = pair["same_region_as"]
            if (first not in group or group[first] != {"zh-CN": [first]}
                    or revision(cn[first]) != pair["target_hash"] or revision(c) != pair["zh_hash"]):
                raise ValueError(f"recheck changed local link {cid}")
            group[first]["zh-CN"].append(cid)
            why[cid] = pair["reason"]
            continue
        elif pair:
            if pair["en"] not in en or pair["zh_hash"] != revision(c) or pair["en_hash"] != revision(en[pair["en"]]):
                raise ValueError(f"recheck changed manual link {cid}")
            target, evidence = pair["en"], pair["reason"]
        elif direct:
            left, right = structural(c), structural(en[direct])
            if left == right:
                target, evidence = direct, "printing_and_structure"
            else:
                fields = sorted(k for k in left.keys() | right.keys() if left.get(k) != right.get(k))
                review.append(dict(id=cid, candidate=direct, reason="conflicting_fields", fields=fields))
        elif candidates := by_shape.get(encode(structural(c))):
            review.append(dict(id=cid, candidates=candidates, reason="similar_stats_only"))
        if target:
            entry = group[target]
            if "zh-CN" in entry:
                siblings = entry["zh-CN"]
                if not pair or pair.get("same_region_as") not in siblings:
                    review.append(dict(id=cid, reason="duplicate_target", candidate=target))
                    target = None
            if target:
                entry.setdefault("zh-CN", []).append(cid)
                why[cid] = evidence
        if not target:
            group[cid] = {"zh-CN": [cid]}
    return group, why, review


def natural(s):
    return tuple((0, int(x)) if x.isdigit() else (1, x.casefold()) for x in re.split(r"(\d+)", s))


def sort_key(p):
    return (p["release_date"] or "9999-12-31", p["region"], natural(p["set"]),
            natural(p["number"]), p["id"])


def printing(region, c, pid, releases, set_codes):
    fields = printing_fields(region, pid, set_codes)
    series = fields["set"]
    if series not in releases["sets"]:
        raise ValueError(f"unregistered set {region} {series}")
    info = releases["printings"][pid]
    if not {"release_date", "legal_from", "regulation_mark"} <= info.keys():
        raise ValueError(f"incomplete time record for {pid}")
    for field in ("release_date", "legal_from"):
        if info.get(field) is not None and date.fromisoformat(info[field]).isoformat() != info[field]:
            raise ValueError(f"bad {field} for {pid}")
    if info.get("release_date") and not info.get("source"):
        raise ValueError(f"missing evidence for {pid}")
    return dict(**fields, id=pid, record=c["id"],
                regulation_mark=info["regulation_mark"],
                release_date=info.get("release_date"), legal_from=info.get("legal_from"),
                source=info.get("source"), basis=info.get("basis"), legal_source=info.get("legal_source"))


def build(folder, dest):
    raw, meta, sources, prints = {}, {}, {}, []
    for region in REGIONS:
        content = read_snapshot(folder / f"{region}.jsonl")
        records = list(map(json.loads, content.splitlines()))
        raw[region] = {c["id"]: c for c in records}
        if len(raw[region]) != len(records) or not records:
            raise ValueError(f"empty or duplicate {region} ID")
        meta[region] = json.loads((folder / f"{region}.meta.json").read_bytes())
        if digest(content) != meta[region]["sha256"]:
            raise ValueError(f"{region} snapshot hash mismatch")
        releases = json.loads((folder / "releases" / f"{region}.json").read_bytes())
        if releases["region"] != region:
            raise ValueError("release region mismatch")
        for key_name in ("sha256", "as_of"):
            if releases.get(key_name) != meta[region][key_name]:
                raise ValueError(f"{region}: stale release metadata {key_name}")
        seen = set()
        for c in records:
            if not c["printings"]:
                raise ValueError("missing printing for " + c["id"])
            for p in c["printings"]:
                if p in seen:
                    raise ValueError(f"duplicate printing {region} {p}")
                if p not in releases["printings"]:
                    raise ValueError(f"unregistered printing {region} {p}")
                seen.add(p)
                prints.append(printing(region, c, p, releases, meta[region].get("set_codes", {})))
        if seen != releases["printings"].keys():
            raise ValueError(f"{region}: stale printing metadata")
        if len(seen) != meta[region]["printings"] or len(records) != meta[region]["cards"]:
            raise ValueError("incorrect input counts")
        sources[region] = dict(as_of=meta[region]["as_of"], records=len(records), printings=len(seen),
                               marks=meta[region]["regulation_marks"], checksum=fingerprint(content),
                               sha256=digest(content))
    corrections = json.loads((folder / "errata.json").read_bytes())
    for rid, fix in corrections.items():
        row = raw["en"].get(rid) or raw["zh-CN"].get(rid)
        if (not row or revision(row) != fix["before"] or not fix["source"]
                or not set(fix["fields"]) <= {"attacks", "subtypes", "text", "rules"}):
            raise ValueError(f"verify errata for {rid}")
        row.update(fix["fields"])
    pairs = json.loads((folder / "reviewed-links.json").read_bytes())
    groups, reasons, review = identities(raw, meta["en"]["set_codes"], pairs)
    # Reuse previous keys even when a formerly single-region record gains a translation.
    prior, previous_revisions = {}, {}
    if (dest / "cards.jsonl").exists():
        for line in (dest / "cards.jsonl").read_bytes().splitlines():
            old = json.loads(line)
            previous_revisions.update(old.get("revisions", {}))
            for ids in old["versions"].values():
                for rid in ids:
                    prior[rid] = old["id"]
    cards, keys = {}, {}
    for anchor, versions in groups.items():
        ids = [rid for group in versions.values() for rid in group]
        existing = {prior[r] for r in ids if r in prior}
        if len(existing) > 1:
            raise ValueError(f"merge needs ID migration for {ids}: {existing}")
        uid = next(iter(existing), "card:" + anchor)
        if uid in cards:
            raise ValueError(f"split needs ID migration for {uid}")
        cards[uid] = dict(id=uid, versions=versions,
                          names={r: raw[r][v[0]]["name"] for r, v in versions.items()},
                          match={i: reasons[i] for i in ids if i in reasons})
        if any(rid in corrections for rid in ids):
            cards[uid]["corrections"] = {rid: corrections[rid] for rid in ids if rid in corrections}
        if len(ids) > 1:
            revisions = {rid: revision(raw[r][rid]) for r, v in versions.items() for rid in v}
            for rid, value in revisions.items():
                if rid in previous_revisions and previous_revisions[rid] != value:
                    raise ValueError(f"recheck changed rules for linked record {rid}")
            cards[uid]["revisions"] = revisions
        for rid in ids:
            if rid in keys:
                raise ValueError("ambiguous ID " + rid)
            keys[rid] = uid
    prints.sort(key=sort_key)
    ordered = {}
    for i, p in enumerate(prints, 1):
        p.update(sequence=i, canonical_id=keys[p["record"]])
        obj = cards[p["canonical_id"]]
        obj.setdefault("first_known_release", p["release_date"])
        obj.setdefault("first_sequence", i)
        if not p["release_date"]:
            obj["incomplete_release_history"] = True
        ordered[obj["id"]] = obj
    files = {}
    dest.mkdir(exist_ok=True, parents=True)
    for filename, rows in (("cards", ordered.values()), ("printings", prints)):
        body = "".join(encode(x) + "\n" for x in rows).encode()
        files[filename] = fingerprint(body)
        (dest / f"{filename}.jsonl").write_bytes(body)
    inputs = ["reviewed-links.json", "errata.json", *[f"{r}.meta.json" for r in REGIONS],
              *[f"releases/{r}.json" for r in REGIONS]]
    partitions = [f"sets/{r}/index.json" for r in REGIONS if (folder / "sets" / r).is_dir()]
    inputs.extend(partitions)
    report = dict(version=2 if partitions else 1, sources=sources, checksums=files, identities=len(groups),
                  inputs={k: fingerprint((folder / k).read_bytes()) for k in inputs},
                  bilingual=sum(len(x) == 2 for x in groups.values()),
                  records=sum(len(d) for d in raw.values()), printings=len(prints),
                  dates={r: {k: sum(bool(p[k]) for p in prints if p["region"] == r)
                             for k in ("release_date", "legal_from")} for r in REGIONS},
                  match_counts=dict(Counter(reasons.values())), review=review)
    (dest / "manifest.json").write_text(json.dumps(report, indent=2, ensure_ascii=False)+"\n", encoding="utf-8", newline="\n")
    return report


def set_guide(folder, language="en"):
    """Build a localized directory without translating source set names or IDs."""
    if language == "zh-CN":
        lines = [
            "# 卡牌系列", "",
            "[English](README.md) · **简体中文** · [文档目录](../../docs/README.zh-CN.md)", "",
            "[简中系列](#简中系列) · [英文系列](#英文系列) · [分弹存储说明](../../docs/cards/catalog.zh-CN.md#分弹存储)", "",
            "点击系列代码打开该弹的卡牌文件。每个印刷编号占一行，同效异图共用卡种。未编号特典保留来源代码。"
            "表中日期为系列发行日。具体印刷的准用日请查[简中](../releases/zh-CN.json)或[英文](../releases/en.json)发行表。", "",
        ]
        sections = (("zh-CN", "简中系列"), ("en", "英文系列"))
        columns = "| 发行日 | 代码 | 系列 | 卡种 | 印刷 |"
        footer = "由 `python3 tools/catalog.py` 生成。"
    else:
        lines = [
            "# Card sets", "",
            "**English** · [简体中文](README.zh-CN.md) · [All guides](../../docs/README.md)", "",
            "[English sets](#english-sets) · [Chinese sets](#chinese-sets) · "
            "[Storage by set](../../docs/cards/catalog.md#storage-by-set)", "",
            "Select a code to open a set. Each printing has its own row. Alternate artwork shares a card identity. "
            "Unnumbered promos retain their source codes. Dates refer to set releases. "
            "Check individual legal dates in the [English](../releases/en.json) or "
            "[Chinese](../releases/zh-CN.json) release table.", "",
        ]
        sections = (("en", "English sets"), ("zh-CN", "Chinese sets"))
        columns = "| Released | Code | Set | Cards | Prints |"
        footer = "Generated by `python3 tools/catalog.py`."
    for lang, heading in sections:
        sets = json.loads((folder / "sets" / lang / "index.json").read_bytes())["sets"]
        releases = json.loads((folder / "releases" / f"{lang}.json").read_bytes())["sets"]
        lines.extend([f"## {heading}", "", columns, "|---|---|---|---:|---:|"])
        # Latest series first, natural code order within a day, undated series last.
        codes = sorted(sets, key=natural)
        codes.sort(key=lambda c: releases[c].get("release_date") or "", reverse=True)
        for code in codes:
            name = (releases[code].get("name") or code).replace("|", r"\|").replace("\n", " ")
            released = releases[code].get("release_date") or "—"
            lines.append(f"| {released} | [{sets[code]['set_code']}]({lang}/{sets[code]['set_code']}.jsonl) | {name} | "
                         f"{sets[code]['records']} | {sets[code]['printings']} |")
        lines.append("")
    lines.append(footer)
    return ("\n".join(lines) + "\n").encode()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--data", type=Path, default=ROOT / "data")
    parser.add_argument("--out", type=Path)
    parser.add_argument("--check", action="store_true", help="verify without changing the existing index")
    args = parser.parse_args()
    dest = args.out or args.data / "catalog"
    if args.check:
        with TemporaryDirectory() as folder:
            fresh = Path(folder)
            previous = dest / "cards.jsonl"
            (fresh / "cards.jsonl").write_bytes(previous.read_bytes())
            stats = build(args.data, fresh)
            for file in fresh.iterdir():
                if file.read_bytes() != (dest / file.name).read_bytes():
                    parser.error(f"{file.name} stale, run tools/catalog.py")
    else:
        stats = build(args.data, dest)
    if args.out is None and all((args.data / "sets" / lang).is_dir() for lang in REGIONS):
        for language, name in (("en", "README.md"), ("zh-CN", "README.zh-CN.md")):
            guide = args.data / "sets" / name
            body = set_guide(args.data, language)
            if args.check:
                if not guide.is_file() or guide.read_bytes() != body:
                    parser.error(f"sets/{name} stale, run tools/catalog.py")
            else:
                guide.write_bytes(body)
    print(encode({k: v for k, v in stats.items() if k not in ("sources", "review")}))
