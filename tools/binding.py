"""Print proposed data/effects/bindings.tsv rows for specified, manually reviewed IDs."""
import argparse
import json
from pathlib import Path

if __package__:
    from . import card_sets
else:
    import card_sets

ROOT = Path(__file__).resolve().parents[1]
FIELDS = ("name", "category", "subtypes", "types", "stage", "evolves_from", "hp",
          "retreat", "weaknesses", "resistances", "abilities", "attacks", "rules", "text")


def row(card):
    fields = FIELDS + (("stadium_half",) if "stadium_half" in card else ())
    payload = json.dumps([card.get(k) for k in fields], ensure_ascii=False,
                         sort_keys=True, separators=(",", ":")).encode()
    return f"{card['id']}\t{card_sets.fingerprint(payload)}\t{card['name']}"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("region", choices=["en", "zh-CN"])
    parser.add_argument("ids", nargs="+")
    args = parser.parse_args()
    source = card_sets.read_snapshot(ROOT / f"data/{args.region}.jsonl")
    cards = {c["id"]: c for c in map(json.loads, source.splitlines())}
    for key in args.ids:
        print(row(cards[key]))
