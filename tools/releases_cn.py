#!/usr/bin/env python3
"""Rebuild mainland printing dates from the pinned catalog input, without network access."""
import argparse
import hashlib
import json
from collections import defaultdict
from datetime import date
from pathlib import Path

if __package__:
    from . import card_sets
    from .cn_cards import DATA, ROOT, RULES, printing
else:
    import card_sets
    from cn_cards import DATA, ROOT, RULES, printing

OUTPUT = ROOT / "data/releases/zh-CN.json"
TCG = "https://www.pokemon.cn/tcg/"
WIKI = "https://wiki.52poke.com/zh-hans/"
# Do not infer dates for individual giveaways from the catch-all PROMO21 listing.
# Each secondary source is the mainland printing row on that card's page.
PROMOS = {
    "30thP-036": ("2026-09-30", "阿罗拉_椰蛋树（30th）"),
    "MP-001": ("2026-08-07", "皮卡丘（SV-P_120）"),
    "SVP-001": ("2024-08-03", "皮卡丘（SV-P_120）"),
    "SVP-002": ("2025-08-02", "皮卡丘（SV-P_120）"),
    "SVP-003": ("2025-03-15", "梦幻ex（SV2a）"),
    "SVP-004": ("2025-01-17", "皮卡丘（SV-P）"),
    "SVP-018": ("2025-04-05", "闪电鸟ex（SV2a）"),
    "SVP-033": ("2025-03-19", "新叶喵（SVBSP_191）"),
    "SVP-034": ("2025-03-19", "呆火鳄（SVBSP_192）"),
    "SVP-035": ("2025-03-19", "新叶喵（SV1a_004）"),
    "SVP-036": ("2025-03-19", "呆火鳄（SV1a_017）"),
    "SVP-037": ("2025-03-19", "润水鸭（SV1a_028）"),
    "SVP-064": ("2025-07-26", "古剑豹ex（SV2P）"),
    "SVP-065": ("2025-07-11", "角金鱼（SV2a）"),
    "SVP-086": ("2025-09-10", "大岩蛇（SV2a）"),
    "SVP-087": ("2025-08-08", "奇树（TCG）"),
    "SVP-088": ("2025-09-19", "辛俐（TCG）"),
    "SVP-089": ("2025-09-20", "喷火龙ex（SV3）"),
    "SVP-113": ("2025-09-26", "比克提尼ex（SVD）"),
    "SVP-114": ("2025-09-28", "比克提尼ex（SVD）"),
    "SVP-115": ("2025-10-30", "轻身鳕（SV2P）"),
    "SVP-116": ("2025-11-21", "火箭雀（SV2D）"),
    "SVP-121": ("2025-12-19", "冰砌鹅（SV2P）"),
    "SVP-122": ("2025-12-19", "狠辣椒（SV3）"),
    "SVP-169": ("2025-12-04", "虫电宝（SV5M）"),
    "SVP-170": ("2026-01-25", "古月鳥（SV5a）"),
    "SVP-242": ("2026-01-30", "幼基拉斯（SV3）"),
    "SVP-243": ("2026-05-15", "晃晃斑（SV4K）"),
    "SVP-244": ("2026-04-30", "由克希（SV8）"),
    "SVP-245": ("2026-04-30", "粉香香（SVM）"),
    "SVP-300": ("2026-04-30", "青铜钟（SV2P）"),
    "SVP-353": ("2026-04-24", "喷火龙ex（SV3）"),
    "SVP-365": ("2026-07-03", "齒輪組（SV7）"),
    "SVP-366": ("2026-07-11", "大舌贝（SV2a）"),
    "SVP-367": ("2026-08-22", "波克基斯（SV8）"),
    "SVP-368": ("2026-11-14", "功夫鼬（SV7）"),
    "SVP-420": ("2026-10-26", "鬼斯（SV5K）"),
    "SVP-421": ("2026-08-21", "耿鬼ex（SV5K）"),
    "SVP-423": ("2026-07-25", "铁哑铃（SV5M）"),
    "SVP-424": ("2026-08-02", "海星星（SV2a）"),
    "SVP-425": ("2026-09-05", "火神蛾（SVM）"),
    "SVP-426": ("2026-09-12", "蚊香君（SV6）"),
    "SVP-427": ("2026-09-12", "溜溜糖球（SV4M）"),
    "SVP-428": ("2026-09-12", "朝北鼻（SV5a）"),
    "SVP-429": ("2026-08-29", "懶人獺（SV8）"),
    "SVP-430": ("2026-09-12", "聒噪鸟（SV5K）"),
    "SVP-433": ("2026-08-22", "急凍鳥（SV9）"),
    "SVP-434": ("2026-08-29", "太陽岩（SV3）"),
    "SVP-436": ("2026-11-08", "斑斑馬（SV8）"),
    "SVP-488": ("2026-10-13", "大嘴娃（SV5M）"),
}
EVENTS = {
    "30thP-034": (None, "event/23993"),  # End date only, eligibility varies by player.
    "30thP-035": (None, "event/23993"),
    "30thP-037": ("2026-12-28", "event/24869"),
    "30thP-038": ("2026-12-28", "event/24869"),
    "30thP-039": ("2026-12-28", "event/24869"),
    "30thP-040": (None, "event/24711"),  # Tentative mailing schedule.
    "SVP-489": ("2026-12-04", "product/22846"),
    "SVP-496": (None, "event/24622"),  # Distributed at the final, not the qualifier.
    "SVP-498": ("2027-01-05", "event/24951"),
}
# First day of distribution for tournament packs. The podium cards are awarded on day two.
MASTERS = {
    "PROMOSV02": ("2025-04-05", "2025-04-06", "event/15527"),
    "PROMOSVML02": ("2025-07-26", "2025-07-27", "event/15455"),
    "PROMOSVML03": ("2025-09-20", "2025-09-21", "event/17951"),
    "PROMOSVML04": ("2025-12-06", "2025-12-07", "event/19733"),
}
SERIES_NAMES = {"SVP": "朱&紫 特典卡", "30thP": "30周年庆典 特典卡", "MP": "超级进化 特典卡"}
# A conservative date that is supported by a published rules page, not necessarily
# the first day a given promotional exception could be played.
STANDARD = {
    "G": ("2025-01-17", TCG + "other/17144.html"),
    "H": ("2026-01-16", TCG + "other/19843.html"),
    "I": ("2026-07-16", TCG + "other/22563.html"),
    "J": ("2026-11-06", RULES),
}


def release(p, code, day):
    if p in EVENTS:
        day, location = EVENTS[p]
        return day, TCG + location + ".html", "official" if day else "unconfirmed"
    if p in PROMOS:
        day, page = PROMOS[p]
        return day, WIKI + page, "wiki"
    if code in MASTERS:
        first, final, location = MASTERS[code]
        if p.endswith("-Y1271") or p == "PROMOSV02-SV-P-Y89":
            first = final
        return first, TCG + location + ".html", "official"
    if code == "PROMO21":
        return None, None, "unconfirmed"
    return day, DATA, "salesDate"


def eligible(p, code, day, mark):
    start, source = STANDARD[mark]
    if code == "30th-P-01":
        return day, TCG + "product/20725.html"
    if p in {"CSVNC-010", "CSVNC-012", "CSVNC-016", "CSVNC-023"}:
        return day, TCG + "product/19697.html"
    return max(day, start) if day else None, source


def chronological(items):
    return dict(sorted(items.items(), key=lambda kv: (kv[1]["release_date"] or "9999", kv[0])))


def build(db, wanted, marks):
    candidates = defaultdict(list)
    names = {}
    for product in db["collections"]:
        code = product["commodityCode"]
        names[code] = product["name"]
        for card in product["cards"]:
            detail = card["details"]
            mark = detail.get("regulationMarkText")
            if mark not in marks:
                continue
            p = printing(detail)
            if p not in wanted:
                continue
            day, source, basis = release(p, code, product["salesDate"])
            if day and date.fromisoformat(day).isoformat() != day:
                raise ValueError(f"Invalid date for {p}: {day}")
            legal, rules = eligible(p, code, day, mark)
            candidates[p].append(dict(release_date=day, legal_from=legal, source=source,
                                      basis=basis, product_code=code, regulation_mark=mark,
                                      legal_source=rules))
    missing = wanted - candidates.keys()
    if missing:
        raise ValueError(f"Missing printing IDs: {sorted(missing)}")

    entries = {}
    for p, options in candidates.items():
        if len({o["regulation_mark"] for o in options}) != 1:
            raise ValueError(f"Ambiguous regulation marks for {p}")
        # A card number can be reprinted in multiple products in the same series.
        entries[p] = min(options, key=lambda o: (o["release_date"] or "9999", o["product_code"]))
    entries = chronological(entries)
    sets = {}
    for p, entry in entries.items():
        series = p.rsplit("-", 1)[0]
        if series not in sets:
            sets[series] = {k: entry[k] for k in ("release_date", "legal_from", "source")}
            sets[series]["name"] = SERIES_NAMES.get(series, names[entry["product_code"]])
        start = entry["legal_from"]
        if start and start < (sets[series]["legal_from"] or "9999"):
            sets[series]["legal_from"] = start
    return {"region": "zh-CN", "sets": sets, "printings": entries}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path, help="ptcg_chs_infos.json used to build the zh-CN snapshot")
    parser.add_argument("--data", type=Path, default=ROOT / "data")
    parser.add_argument("--out", type=Path, default=OUTPUT)
    args = parser.parse_args()
    card_sets.protect_sources(args.data, args.out)
    raw = args.source.read_bytes()
    meta = json.loads((args.data / "zh-CN.meta.json").read_bytes())
    if hashlib.sha256(raw).hexdigest() != meta["upstream_sha256"]:
        raise ValueError("Source SHA-256 mismatch. Use the same input as the zh-CN snapshot")
    cards = card_sets.read_snapshot(args.data / "zh-CN.jsonl")
    if hashlib.sha256(cards).hexdigest() != meta["sha256"]:
        raise ValueError("Catalog SHA-256 mismatch. Update the zh-CN snapshot and its metadata together")
    wanted = {p for line in cards.splitlines() for p in json.loads(line)["printings"]}
    if len(wanted) != meta["printings"]:
        raise ValueError("Printing count differs from the catalog metadata")
    manifest = build(json.loads(raw), wanted, set(meta["regulation_marks"]))
    manifest.update(as_of=meta["as_of"], sha256=meta["sha256"])
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf8", newline="\n")
    known = sum(bool(v["release_date"]) for v in manifest["printings"].values())
    print(f"{len(manifest['sets'])} sets, {known}/{len(wanted)} known printing dates")


if __name__ == "__main__":
    main()
