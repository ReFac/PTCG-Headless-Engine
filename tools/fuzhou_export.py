"""Resolve the 32 Fuzhou submissions against the mainland catalog, preserving rank."""
import argparse
import csv
import json
from collections import Counter

if __package__:
    from . import card_sets
    from .recent import ROOT, DEFAULT_OUT, check
else:
    import card_sets
    from recent import ROOT, DEFAULT_OUT, check


def resolve(decks, catalog):
    printings = {}
    energies = {}
    for card in catalog:
        if "基本能量" in card["subtypes"]:
            energies[card["name"]] = card
        for code in card["printings"]:
            if code in printings:
                raise ValueError(f"Ambiguous printing {code}")
            printings[code] = card

    decks_by_rank, rows = {}, []
    for d in decks:
        counts = Counter()
        for c in d["cards"]:
            card = energies[c["name"]] if c["kind"] == "Basic Energy" else printings[c["id"]]
            if card["name"] != c["name"]:
                raise ValueError(f"Catalog mismatch at rank {d['rank']} for {c['id']}")
            counts[card["id"]] += c["count"]
            rows.append((d["rank"], d["deck_id"], d["archetype"], c["kind"], c["id"],
                         c["name"], c["count"], card["id"]))
        if sum(counts.values()) != 60:
            raise ValueError(f"Rank {d['rank']} does not have 60 cards")
        decks_by_rank[d["rank"]] = counts
    return decks_by_rank, rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="compare submissions with local rules IDs without writing")
    args = parser.parse_args()
    check(DEFAULT_OUT)
    catalog = card_sets.read_snapshot(ROOT / "data/zh-CN.jsonl")
    with (DEFAULT_OUT / "decks.jsonl").open(encoding="utf8") as source:
        decks, rows = resolve(map(json.loads, source), map(json.loads, catalog.splitlines()))
    folder = ROOT / "decks" / "fuzhou"
    if args.check:
        for rank, counts in decks.items():
            saved = json.loads((folder / f"{rank:02}.json").read_bytes())
            if saved != dict(counts):
                raise ValueError(f"Deck differs from the Fuzhou submission at rank {rank}")
        print(f"{len(decks)} Fuzhou decks match submitted printings")
        return
    reports = ROOT / "reports" / "fuzhou"
    folder.mkdir(parents=True, exist_ok=True)
    reports.mkdir(parents=True, exist_ok=True)
    for rank, counts in decks.items():
        (folder / f"{rank:02}.json").write_text(
            json.dumps(counts, sort_keys=True, indent=2) + "\n", encoding="utf8", newline="\n")
    with (reports / "fuzhou.csv").open("w", encoding="utf-8-sig", newline="") as out:
        writer = csv.writer(out)
        writer.writerow(("名次", "牌组编号", "牌组类型", "卡牌类别", "原始卡牌编号", "卡牌名称", "数量", "简中卡牌ID"))
        writer.writerows(rows)
    print(f"{len(decks)} decks exported, {len(rows)} printing rows")


if __name__ == "__main__":
    main()
