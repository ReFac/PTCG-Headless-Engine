#!/usr/bin/env python3
"""Build a text-only mainland Standard catalog. Python 3.10+, standard library."""
import argparse
import csv
import hashlib
import json
import re
import tempfile
import time
import unicodedata
import urllib.request
from collections import Counter, defaultdict
from datetime import date, datetime, timedelta, timezone
from pathlib import Path

if __package__:
    from .card_sets import encode_rows, save_snapshot
else:
    from card_sets import encode_rows, save_snapshot

ROOT = Path(__file__).resolve().parents[1]
RULES = "https://www.pokemon.cn/tcg-rules-regulation"
DATA = "https://raw.githubusercontent.com/duanxr/PTCG-CHS-Datasets/main/ptcg_chs_infos.json"
DEX = "https://raw.githubusercontent.com/PokeAPI/pokeapi/master/data/v2/csv/"
MIK = "https://tcg.mik.moe/api/v3/card/"
BASIC = {"基本" + t + "能量" for t in "草火水雷超斗恶钢"}
BASIC_CODES = dict(zip("草火水雷超斗恶钢", "GRA FIR WAT LIG PSY FIG DAR MET".split()))
KINDS = {"1": "pokemon", "2": "trainer", "3": "energy"}
FOSSILS = {"菊石兽": "贝壳化石", "化石盔": "甲壳化石", "化石翼龙": "秘密琥珀",
           "触手百合": "根状化石", "原盖海龟": "背盖化石", "始祖小鸟": "羽毛化石"}


def fetch(url, body=None):
    req = urllib.request.Request(url, data=None if body is None else json.dumps(body).encode(),
                                 headers={"Content-Type": "application/json"})
    for attempt in range(3):
        try:
            with urllib.request.urlopen(req, timeout=70) as response:
                return response.read()
        except OSError:
            if attempt == 2:
                raise
            time.sleep(2 ** (attempt + 1))


def fetch_sources(folder, bridge):
    for filename, url in [("tcg-rules-regulation", RULES), ("ptcg_chs_infos.json", DATA),
                          ("pokemon_species.csv", DEX + "pokemon_species.csv"),
                          ("pokemon_species_names.csv", DEX + "pokemon_species_names.csv")]:
        (folder / filename).write_bytes(fetch(url))
    if bridge:
        products = json.loads(fetch(MIK + "product-list", {}))["data"]["list"]
        for series in products:
            if series["series"] in {"Sun & Moon", "Sword & Shield"}:
                continue
            sid = series["setId"]
            if not re.fullmatch(r"[\w.-]+", sid):
                raise ValueError(sid)
            time.sleep(1)
            cards = json.loads(fetch(MIK + "product-detail", {"setId": sid}))["data"]
            if len(cards["cards"]) != series["cardsNum"]:
                raise ValueError(f"Incomplete set {sid}")
            (folder / f"m_{sid}.json").write_text(json.dumps(cards, ensure_ascii=False), encoding="utf8")


def check_rules(html):
    # Stop on a format change instead of publishing an unreviewed rotation.
    standard = html.split("可在标准赛制中使用的卡牌", 1)[1].split("开放赛制", 1)[0]
    line = re.search(r"赛制标记为\s*([A-Z、\s]+)的卡牌和8种基本能量卡", standard)
    if not line or "2026年11月6日" not in standard or re.search("禁止|无法使用|不可使用", standard):
        raise ValueError(f"Review current Standard policy at {RULES}")
    marks = set(re.findall("[A-Z]", line[1]))
    if marks != set("GHIJ"):
        raise ValueError(f"Review new regulation marks {marks} at {RULES}")
    legacy = set(re.findall(r'<li class="list-dote">([^<]+)</li>', standard))
    return marks, legacy - {"各种基本能量卡"}


def norm(name):
    return re.sub(r"[\s\u200b-\u200d]", "", unicodedata.normalize("NFKC", name))


def card_name(x):
    return x["cardName"].replace("（红豆杉博士）", "").replace("\u200c", "").strip()


def printing(x):
    code = x["commodityCode"]
    number, _, suffix = x["collectionNumber"].partition("/")
    # Unnumbered promos share "SV-P". Append the source name key. Some
    # alphabetic energy codes are swapped on promo records.
    if number == "SV-P":
        number += "-" + x["yorenCode"]
    elif card_name(x) in BASIC and number.isalpha():
        number = BASIC_CODES[card_name(x)[2]]
    if suffix in ("SV-P", "2V-P", "M-P", "30th-P", "30th"):
        code = {"M-P": "MP", "30th-P": "30thP", "30th": "30thP"}.get(suffix, "SVP")
    elif code.startswith("CSVE"):
        code = re.sub(r"(?<=C)\d$", "", code)
    return code + "-" + number.replace(" ", "")


def clean(s):
    s = re.sub(r"[\u200b-\u200d]", "", s).strip().replace("【超 】", "【超】")
    return "" if s.lower() == "none" else s


def signature(x):
    """Names identify reprinted Trainers/Energy. Pokémon can share a name and differ in play."""
    name = norm(card_name(x))
    if x["cardType"] != "1":
        return (x["cardType"], name)
    abilities = tuple(a["featureName"] for a in x.get("cardFeatureItemList", []))
    attacks = tuple(a["abilityName"] for a in x["abilityItemList"])
    return ("1", name, x["hp"], x["attribute"], x["evolveText"], attacks, abilities)


def resolve_reprints(group):
    # Known inconsistent reprints in the source. Use matching complete prints
    # for numerical conflicts. Never silently merge a new cost/damage variant.
    bad = {"SVP-489", "SVP-471", "SVP-042", "SVP-113", "SVP-031", "SVP-035", "SVP-037",
           "CSV5C-156", "CSVH5C-003", "CBB1C-0104", "CBB3C-0607", "CBB3C-1007"}
    candidates = [x for x in group if printing(x) not in bad] or group
    if group[0]["cardType"] == "1":
        def mechanics(x):
            attacks = tuple((a.get("abilityCost"), a["abilityDamage"],
                             re.sub(r"[^\w]+", "", clean(a["abilityText"]))) for a in x["abilityItemList"])
            abilities = tuple(re.sub(r"[^\w]+", "", a["featureDesc"])
                              for a in x.get("cardFeatureItemList", []))
            return (attacks, abilities, x.get("retreatCost"), modifier(x, "weakness"),
                    modifier(x, "resistance"))
        if any(mechanics(x) != mechanics(candidates[0]) for x in candidates[1:]):
            raise ValueError(f"Review conflicting prints of {card_name(group[0])}: "
                             f"{sorted(set(map(printing, group)))}")
    return max(candidates, key=lambda x: (
        x["regulationMarkText"], x.get("trainerType", ""), len(x.get("ruleText", "")),
        x.get("special_shiny_type") == 0, -int(x["rarity"]), -x["id"]))


def modifier(x, key):
    value = x.get(key + "Formula")
    return (x[key + "Type"], value) if value else None


def read_dex(folder):
    def rows(name):
        return csv.DictReader((folder / name).read_text(encoding="utf8").splitlines())
    names = {int(r["pokemon_species_id"]): norm(r["name"]) for r in rows("pokemon_species_names.csv")
             if r["local_language_id"] == "12"}
    pre = {int(r["id"]): int(r["evolves_from_species_id"] or 0) for r in rows("pokemon_species.csv")}
    return names, pre


def evolution(x, dex, display):
    names, pre = dex
    name = norm(card_name(x)).removesuffix("ex")
    # Some promo prints have a wrong or absent Pokédex number. Resolve by the
    # longest exact species name, retaining the trainer or regional prefix.
    species = max((i for i, n in names.items() if n in name), key=lambda i: len(names[i]))
    if x["evolveText"] == "基础":
        return species, None
    if name in FOSSILS:
        previous = "古老的" + FOSSILS[name]
    else:
        previous = name.replace(names[species], names[pre[species]])
        if name in ("阿罗拉椰蛋树", "阿罗拉嘎啦嘎啦"):
            previous = previous.removeprefix("阿罗拉")
    return species, display.get(previous, previous)


def build(group, vocab, dex, display, bridge):
    x = resolve_reprints(group)
    name = card_name(x)
    category = KINDS[x["cardType"]]
    codes = sorted(set(map(printing, group)))
    special = {s for row in group for s in row.get("specialCard", "").split(",") if s}
    # A few SV-era tools are tagged "Single Strike" by the old source schema.
    special.discard("1")
    if "CSV7C-035" in codes and name == "熔岩蜗牛ex":
        special.add("6")  # TWM 29
    subtypes = [vocab["special_card"][s] for s in sorted(special)]
    stamp = json.dumps(signature(x), ensure_ascii=False).encode()
    record = dict(id="cn-" + hashlib.sha256(stamp).hexdigest()[:16], name=name, category=category,
                  regulation_mark=x["regulationMarkText"], printings=codes, subtypes=subtypes,
                  types=[], attacks=[])
    for code in [printing(x)] + codes:
        other = bridge.get((code, norm(name)))
        if other and other.get("setCodeEn") and other.get("cardIndexEn"):
            record.update(en_id=other["setCodeEn"] + "-" + other["cardIndexEn"], name_en=other["nameEn"])
            if record["en_id"] == "FST-57" and "CSV7C-054" in codes:
                record["en_id"] = "TEF-41"
            break

    abilities = [dict(name=f["featureName"], text=clean(f["featureDesc"]))
                 for f in x.get("cardFeatureItemList", [])]
    lines = ["特性 " + f["name"] + " " + f["text"] for f in abilities]
    record["abilities"] = abilities
    rules = list(dict.fromkeys(clean(t) for t in x.get("ruleText", "").split("|") if clean(t)))
    if category == "pokemon":
        def mods(key):
            m = modifier(x, key)
            return [] if not m else [dict(type=vocab["attribute"][m[0]], value=m[1])]
        stage = x["evolveText"]
        subtypes.insert(0, stage)
        if name.endswith("ex"):
            subtypes.append("宝可梦ex")
            if not rules:
                rules.append("宝可梦ex昏厥时，对手拿取2张奖赏卡。")
        if "太晶" in subtypes:
            rules.append("这只宝可梦在备战区时，不会受到招式的伤害。")
        attacks = []
        for attack in x["abilityItemList"]:
            cost = [vocab["ability_cost"][c] for c in attack.get("abilityCost", "").split(",") if c]
            damage = clean(attack["abilityDamage"])
            if printing(x) == "SVP-171" and name == "榛果球" and not damage:
                damage = "50"  # TEF 2
            text = clean(attack["abilityText"])
            if "SVP-102" in codes and name == "小磁怪":
                text = text.replace("【4】", "【雷】")  # attribute 4, PAL 65
            attacks.append(dict(name=attack["abilityName"], cost=cost, damage=damage, text=text))
            lines.append(" ".join(filter(None, ["".join(f"【{c}】" for c in cost),
                                                 attack["abilityName"], damage, text])))
        species, previous = evolution(x, dex, display)
        retreat = x.get("retreatCost")
        if printing(x) == "SVP-004" and name == "皮卡丘" and retreat is None:
            retreat = 1  # SVP 27
        record.update(hp=x["hp"], stage=stage, pokedex=species,
                      types=[vocab["attribute"][x["attribute"]]], attacks=attacks,
                      weaknesses=mods("weakness"), resistances=mods("resistance"), retreat=retreat)
        if previous:
            record["evolves_from"] = previous
        if x.get("pokedexText"):
            record["flavor"] = clean(x["pokedexText"])
        # The two Chinese sources agree, but differ from the linked English
        # editions. Keep source values and flag for a physical-card check.
        if codes == ["30thP-017"] and attacks[0]["cost"] == ["无色"]:
            record["review_fields"] = ["attacks[0].cost"]
        if codes == ["SVP-120"] and x.get("weaknessType") == "2":
            record["review_fields"] = ["weaknesses"]
        if "SVP-046" in codes and x.get("resistanceFormula") == "-20":
            record["review_fields"] = ["resistances"]
    elif category == "energy":
        subtypes.insert(0, x["energyTypeText"])
        if name in BASIC:
            record["types"] = [name[2]]
            rules = ["提供1个【" + name[2] + "】能量。"]
    else:
        subtypes.insert(0, x["trainerTypeText"])
    if "ACE SPEC" in subtypes:
        rules.append("卡组中最多只能加入1张ACE SPEC卡。")
    record["rules"] = rules
    record["text"] = re.sub(r"\n{3,}", "\n\n", "\n".join(lines + rules))
    return record


def load(folder, today, bridge=True):
    marks, legacy = check_rules((folder / "tcg-rules-regulation").read_text(encoding="utf8"))
    db = json.loads((folder / "ptcg_chs_infos.json").read_bytes())
    vocab = {k: {v["dictCode"]: v["dictValue"] for v in vs} for k, vs in db["dict"].items()}
    dex = read_dex(folder)
    links = {}
    if bridge:
        for path in sorted(folder.glob("m_*.json")):
            for c in json.loads(path.read_bytes())["cards"]:
                links[(c["setCode"] + "-" + c["cardIndex"], norm(c["cardName"]))] = c
    groups = defaultdict(list)
    for product in db["collections"]:
        if date.fromisoformat(product["salesDate"]) > today:
            continue
        for row in product["cards"]:
            x = row["details"]
            if x.get("regulationMarkText") not in marks:
                continue  # All eight energies and legacy names have legal current prints.
            if x.get("energyType") == "1" and card_name(x) not in BASIC:
                continue
            groups[signature(x)].append(x)
    display = {sig[1]: card_name(resolve_reprints(g)) for sig, g in groups.items()}
    records = [build(g, vocab, dex, display, links) for g in groups.values()]
    names = {r["name"] for r in records}
    missing = (legacy | BASIC) - names
    if missing:
        raise ValueError(f"Missing required current reprints: {sorted(missing)}")
    if len({r["id"] for r in records}) != len(records) or not all(r["text"] for r in records):
        raise ValueError("Duplicate card IDs or missing text")
    if len({p for r in records for p in r["printings"]}) != sum(len(r["printings"]) for r in records):
        raise ValueError("A printing is assigned to more than one card")
    return sorted(records, key=lambda r: r["id"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--input-dir", type=Path, help="Rebuild from a local set of source files")
    parser.add_argument("--no-bridge", action="store_true", help="Skip optional Cryst's English links")
    parser.add_argument("--output", "--out", type=Path, help="export one JSONL instead of refreshing data/sets/zh-CN")
    args = parser.parse_args()
    today = datetime.now(timezone(timedelta(hours=8))).date()
    with tempfile.TemporaryDirectory() as tmp:
        folder = args.input_dir or Path(tmp)
        if not args.input_dir:
            fetch_sources(folder, not args.no_bridge)
        records = load(folder, today, not args.no_bridge)
        upstream_hash = hashlib.sha256((folder / "ptcg_chs_infos.json").read_bytes()).hexdigest()
    meta = {
        "as_of": str(today),
        "format": "中国大陆标准赛制",
        "language": "zh-CN",
        "regulation_marks": sorted({r["regulation_mark"] for r in records}),
        "cards": len(records),
        "categories": Counter(r["category"] for r in records),
        "printings": sum(len(r["printings"]) for r in records),
        "english_links": sum("en_id" in r for r in records),
        "review": [r["id"] for r in records if "review_fields" in r],
        "sha256": hashlib.sha256(encode_rows(records)).hexdigest(),
        "upstream_sha256": upstream_hash,
        "sources": [RULES, DATA, DEX] + ([] if args.no_bridge else [MIK]),
    }
    save_snapshot(ROOT / "data", "zh-CN", records, meta, args.output)
    print(json.dumps(meta, ensure_ascii=False))


if __name__ == "__main__":
    main()
