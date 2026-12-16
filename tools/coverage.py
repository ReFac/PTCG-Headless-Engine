"""Report engine support for all 32 Fuzhou submissions against the current Rust pool."""
import argparse
import csv
import json
import subprocess
from collections import Counter
from pathlib import Path

if __package__:
    from .rust_bins import executable, release_binary
    from . import card_sets
    from .recent import ROOT, DEFAULT_OUT, check
    from .fuzhou_export import resolve
else:
    from rust_bins import executable, release_binary
    import card_sets
    from recent import ROOT, DEFAULT_OUT, check
    from fuzhou_export import resolve


CATEGORY = {"pokemon": "宝可梦", "trainer": "训练家", "energy": "能量"}


def coverage(ranked_decks, catalog, supported):
    """Count copies and placements independently. Two submissions may use the same list."""
    totals, placements = Counter(), Counter()
    result = []
    for entry, deck in ranked_decks:
        if not all(type(n) is int and n > 0 for n in deck.values()) or sum(deck.values()) != 60:
            raise ValueError(f"Rank {entry['rank']} is not a 60-card deck")
        unknown = deck.keys() - catalog.keys()
        if unknown:
            raise ValueError(f"Missing catalog IDs: {sorted(unknown)}")
        missing = {k: n for k, n in deck.items() if k not in supported}
        totals.update(missing)
        placements.update(missing.keys())
        blocked = sum(missing.values())
        descriptions = [
            f"{catalog[k]['name']} ×{missing[k]} [{k}]"
            for k in sorted(missing, key=lambda k: (-missing[k], catalog[k]["name"], k))
        ]
        result.append((entry["rank"], entry["deck_id"], entry["archetype"], 60 - blocked, blocked,
                       f"{(60 - blocked) / 60:.2%}", len(missing), "、".join(descriptions)))
    details = []
    for k in sorted(totals, key=lambda k: (-placements[k], -totals[k], k)):
        record = catalog[k]
        details.append((record["name"], k, placements[k], totals[k], CATEGORY[record["category"]]))
    return result, details


def load_decks(catalog):
    check(DEFAULT_OUT)
    with (DEFAULT_OUT / "decks.jsonl").open(encoding="utf8") as stream:
        entries = list(map(json.loads, stream))
    expected, _ = resolve(entries, catalog.values())
    for entry in entries:
        path = ROOT / "decks" / "fuzhou" / f"{entry['rank']:02}.json"
        deck = json.loads(path.read_bytes())
        if deck != expected[entry["rank"]]:
            raise ValueError(f"{path} diverges from the submitted deck")
        yield entry, deck


def write_effects(out, ranked, catalog, pool):
    """Only include cards used in this event. Handler IDs describe code, not rulings."""
    compiled = {card["id"]: card["kind"] for card in pool["cards"]}
    categories = {"Pokemon": "宝可梦", "Energy": "基本能量", "Special": "特殊能量",
                  "Trainer": "物品或支援者", "Stadium": "竞技场", "Tool": "宝可梦道具"}
    keys = set().union(*(d.keys() for _, d in ranked))
    rows = []
    for k in sorted(keys):
        ranks = [str(e["rank"]) for e, d in ranked if k in d]
        copies = sum(d.get(k, 0) for _, d in ranked)
        name = catalog[k]["name"]
        category, impl = next(iter(compiled.get(k, {"": None}).items()))
        power, handler = "", ""
        if category == "Pokemon":
            power = impl["power"] or ""
            handler = " / ".join(a["name"] + " → " + (
                a["effect"] if isinstance(a["effect"], str) else
                json.dumps(a["effect"], ensure_ascii=False, separators=(",", ":"))
            ) for a in impl["attacks"])
        elif category:
            handler = impl if isinstance(impl, str) else json.dumps(impl, ensure_ascii=False)
        rows.append((categories.get(category, "阻塞"), name, k, copies, len(ranks),
                     power, handler, "、".join(ranks)))
    with (out / "effects.csv").open("w", encoding="utf-8-sig", newline="") as f:
        writer = csv.writer(f)
        writer.writerow(["类别", "名称", "简中卡牌ID", "投入张数", "牌表数", "特性处理器",
                         "效果处理器", "赛事名次"])
        writer.writerows(sorted(rows))


def write_reports(out, result, details):
    out.mkdir(exist_ok=True, parents=True)
    for filename, columns, rows in [
        ("coverage.csv", ["名次", "牌组编号", "牌组类型", "可执行张数", "阻塞张数", "覆盖率",
                          "阻塞卡种数", "阻塞卡（名称 × 张数 [简中卡牌ID]）"], result),
        ("missing.csv", ["卡牌名称", "简中卡牌ID", "涉及牌组数", "总张数", "类别"], details),
    ]:
        with (out / filename).open("w", encoding="utf-8-sig", newline="") as out_file:
            writer = csv.writer(out_file)
            writer.writerow(columns)
            writer.writerows(rows)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=executable, default=release_binary("cardlab"))
    parser.add_argument("--out", type=Path, default=ROOT / "reports" / "fuzhou")
    args = parser.parse_args()
    card_sets.protect_sources(ROOT / "data", args.out)
    command = [args.binary.resolve(), "pool", "zh-CN"]
    pool = json.loads(subprocess.check_output(command, cwd=ROOT))
    supported = {card["id"] for card in pool["cards"]}
    source = card_sets.read_snapshot(ROOT / "data/zh-CN.jsonl")
    catalog = {card["id"]: card for card in map(json.loads, source.splitlines())}
    if not supported or not supported <= catalog.keys():
        raise ValueError("Engine pool is empty or incompatible with the zh-CN snapshot")
    ranked = list(load_decks(catalog))
    result, details = coverage(ranked, catalog, supported)
    write_reports(args.out, result, details)
    write_effects(args.out, ranked, catalog, pool)
    copies = sum(row[3] for row in result)
    total = len(result) * 60
    print(f"福州 32 强按提交名次计数，可执行 {copies}/{total} 张（{copies/total:.2%}），"
          f"仍有 {len(details)} 种阻塞卡，全部卡牌可执行的牌组 {sum(row[4] == 0 for row in result)}/{len(result)}。")
    if details:
        print("按涉及牌组数排序，最常见的阻塞卡为" +
              "、".join(f"{r[0]}（{r[2]} 副，共 {r[3]} 张）" for r in details[:5]) + "。")


if __name__ == "__main__":
    main()
