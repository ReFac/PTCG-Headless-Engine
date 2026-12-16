"""Compare executable card IDs on two versions of CardLab, using identical local data."""
import argparse
from collections import defaultdict
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

if __package__:
    from .rust_bins import executable, release_binary
    from . import card_sets
    from .classify import DEFAULT_DATA, REGIONS, ROOT, label, rust_pool
else:
    from rust_bins import executable, release_binary
    import card_sets
    from classify import DEFAULT_DATA, REGIONS, ROOT, label, rust_pool

BASELINE = DEFAULT_DATA / "baselines" / "pool-baseline.json"
BINARY = release_binary("cardlab")
OUTPUT = ROOT / "target/reports/cards/pool_delta.json"

# The archived 2026-12-14 pool grouped three DLR right halves as reprints.
# Pin both exact byte streams. A later data refresh still needs its own baseline.
# tests/test_pool_delta.py reproduces this migration in both directions.
BEFORE_DLR_SPLIT = "81a3190a2d8e6a331544425ef92aa0b3af3608a94ce45edf68fe5d972f6ffba7"
AFTER_DLR_SPLIT = "8587878f98c7c2886b5260689051bc364e30318038a0c953410105f3ea0fc72d"


def read_snapshot(raw):
    rows = [json.loads(line) for line in raw.splitlines()]
    cards = {row["id"]: row for row in rows}
    if not cards or len(cards) != len(rows):
        raise ValueError("empty snapshot or duplicate card ID")
    return cards


def frozen(raw, cards, ids):
    if not ids <= cards.keys():
        raise ValueError("pool contains unknown card IDs")
    return {"source_sha256": sha256(raw).hexdigest(), "records": len(cards), "ids": sorted(ids)}


def load_before(region, raw, cards, reference):
    old = set(reference["ids"])
    expected = frozen(raw, cards, old)
    if (region == "en" and expected["source_sha256"] == AFTER_DLR_SPLIT
            and reference.get("source_sha256") == BEFORE_DLR_SPLIT
            and old.isdisjoint({"me6-95", "me6-97", "me6-99"})):
        expected.update(source_sha256=BEFORE_DLR_SPLIT, records=2184)
    if reference != expected:
        raise ValueError(f"{region}: baseline must have unique sorted IDs and use the same snapshot")
    return old


def exclusions(binary, region, raw, excluded):
    """Ask the compiler for the first blocking reason. Never infer it from the text."""
    if not excluded:
        return {}
    ids = sorted(excluded)
    queries = "".join(json.dumps({"op": "card", "id": cid}) + "\n" for cid in ids)
    with TemporaryDirectory() as work:
        path = Path(work) / f"{region}.jsonl"
        path.write_bytes(raw)
        replies = subprocess.run([binary, "serve", region, "--cards", path],
                                 input=queries.encode(), stdout=subprocess.PIPE,
                                 check=True, cwd=ROOT).stdout.splitlines()
    reasons = {}
    for cid, line in zip(ids, replies, strict=True):
        row = json.loads(line)
        if (row.get("source", {}).get("id") != cid or row["compiled"] is not None
                or not row["excluded"]):
            raise ValueError(f"{region}: inconsistent exclusion for {cid}")
        reasons[cid] = row["excluded"]
    return reasons


def groups(card):
    yield "all"
    category = card["category"]
    tags = {label(tag) for tag in card["subtypes"]}
    yield category
    if category == "pokemon":
        yield "pokemon_with_ability" if card.get("abilities") else "pokemon_without_ability"
        if "ex" in tags:
            yield "ex"
    elif category == "trainer":
        yield from tags & {"supporter", "item", "tool", "stadium"}
    elif category == "energy":
        if "special" in tags:
            yield "special_energy"
        if "basic" in tags:
            yield "basic_energy"
    if "ace_spec" in tags:
        yield "ace_spec"


def compare(cards, before, after, reasons):
    if (before | after) - cards.keys() or set(reasons) != cards.keys() - after:
        raise ValueError("unrecognized IDs or missing exclusion data")
    added = after - before
    removed = before - after
    # Entries use (card, ordinal), since titles can repeat and some fossil
    # Trainers have their own ability. The other groups all count whole cards.
    buckets = defaultdict(set)
    blocked = defaultdict(list)
    for cid, card in sorted(cards.items()):
        for name in groups(card):
            buckets[name].add((cid, 0))
        for i, _ in enumerate(card.get("abilities", [])):
            buckets["ability_entries"].add((cid, i))
        if cid in reasons:
            blocked[reasons[cid]].append(cid)

    def counts(entries):
        return dict(total=len(entries), before=sum(cid in before for cid, _ in entries),
                    after=sum(cid in after for cid, _ in entries),
                    added=sum(cid in added for cid, _ in entries),
                    removed=sum(cid in removed for cid, _ in entries))

    def brief(cid):
        card = cards[cid]
        return dict(id=cid, name=card["name"], category=card["category"],
                    abilities=[a["name"] for a in card.get("abilities", [])])

    return {"groups": {name: counts(entries) for name, entries in sorted(buckets.items())},
            "added": [brief(cid) for cid in sorted(added)],
            "removed": [dict(brief(cid), reason=reasons[cid]) for cid in sorted(removed)],
            "exclusion_counts": {key: len(ids) for key, ids in blocked.items()},
            "excluded_ids": dict(blocked)}


def summary(region, report):
    names = ("all", "pokemon_with_ability", "ability_entries", "ex", "tool", "stadium",
             "special_energy")
    values = report["groups"]
    text = "  ".join(f"{k}={values[k]['before']}→{values[k]['after']}/{values[k]['total']}"
                     for k in names if k in values)
    return f"{region}  +{len(report['added'])} -{len(report['removed'])}  {text}"


def run(args):
    binary = args.binary.resolve()
    card_sets.protect_sources(args.data_dir, args.save_baseline or args.out)
    if args.save_baseline:
        result = {"version": 1, "provenance": "cardlab pool", "regions": {}}
    else:
        baseline_bytes = args.baseline.read_bytes()
        reference = json.loads(baseline_bytes)
        if reference["version"] != 1:
            raise ValueError("unknown baseline version")
        result = {"version": 1, "baseline_sha256": sha256(baseline_bytes).hexdigest(),
                  "regions": {}}
    for region in REGIONS:
        raw = card_sets.read_snapshot(args.data_dir / f"{region}.jsonl")
        cards = read_snapshot(raw)
        if args.save_baseline:
            ids = rust_pool(binary, region, raw)
            result["regions"][region] = frozen(raw, cards, ids)
            print(f"{region}  {len(ids)}/{len(cards)}")
            continue
        old = load_before(region, raw, cards, reference["regions"][region])
        ids = rust_pool(binary, region, raw)
        reasons = exclusions(binary, region, raw, cards.keys() - ids)
        report = compare(cards, old, ids, reasons)
        report["source_sha256"] = sha256(raw).hexdigest()
        result["regions"][region] = report
        print(summary(region, report))
    if args.save_baseline:
        with args.save_baseline.open("x", encoding="utf8") as fp:
            json.dump(result, fp, ensure_ascii=False, separators=(",", ":"))
            fp.write("\n")
    else:
        if args.out.resolve() in {args.baseline.resolve(), binary}:
            raise ValueError("output must differ from inputs")
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(json.dumps(result, indent=2, ensure_ascii=False) + "\n", encoding="utf8")
        if args.check and any(r["removed"] for r in result["regions"].values()):
            print(f"Previously playable IDs were removed. See {args.out}", file=sys.stderr)
            return 1
    return 0


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--data-dir", type=Path, default=DEFAULT_DATA)
    parser.add_argument("--binary", type=executable, default=BINARY)
    parser.add_argument("--baseline", type=Path, default=BASELINE)
    parser.add_argument("--out", type=Path, default=OUTPUT)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--save-baseline", type=Path, help="create a new reference file, never overwrite")
    mode.add_argument("--check", action="store_true", help="fail if any formerly playable ID was lost")
    try:
        return run(parser.parse_args())
    except (KeyError, ValueError, OSError, subprocess.CalledProcessError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    sys.exit(main())
