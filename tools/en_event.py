"""Fetch the Las Vegas Masters Top 32 or check the saved lists entirely offline."""

import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path
import re
import subprocess

from bs4 import BeautifulSoup
import requests

if __package__:
    from .rust_bins import executable, release_binary
else:
    from rust_bins import executable, release_binary

ROOT = Path(__file__).resolve().parents[1]
DATA = ROOT / "data/recent/en"
DECKS = ROOT / "decks/en-event"
URL = "https://limitlesstcg.com/tournaments/587/decklists"
EVENT = "Regional Las Vegas, NV"
MARKER = b'<div class="tournament-decklist">'
# Reviewed equivalent printings. Keep the source codes in the archive.
REPRINTS = {
    "SVI-171": "WHT-82",  # Energy Retrieval
    "SVI-186": "BLK-84",  # Pokégear 3.0
    **{f"MEE-{n + 8}": f"SVE-{n}" for n in range(1, 9)},
}


def download():
    # Limitless publishes every placement in one document. Stop at rank 33.
    data = bytearray()
    with requests.get(URL, timeout=60, stream=True) as response:
        response.raise_for_status()
        for chunk in response.iter_content(65536):
            data.extend(chunk)
            if data.count(MARKER) >= 33:
                break
    return parse(bytes(data))


def parse(data):
    parts = data.split(MARKER, 33)
    if len(parts) != 34:
        raise ValueError("Missing Top 32 or unexpected page structure")
    header = BeautifulSoup(parts[0], "html.parser", from_encoding="utf-8")
    if (
        header.select_one(".infobox-heading").get_text(strip=True) != EVENT
        or "2876" not in header.select_one(".infobox-line").get_text()
        or header.select_one(".division-nav .active").get_text(strip=True) != "Masters"
    ):
        raise ValueError("Unexpected event")
    lists = []
    for rank, part in enumerate(parts[1:33], 1):
        row = BeautifulSoup(part, "html.parser", from_encoding="utf-8")
        d = row.select_one(".decklist")
        label = row.select_one(".decklist-toggle").get_text(strip=True)
        if (
            d["data-lang"] != "en"
            or int(d["data-id"]) != rank
            or not re.match(rf"^{rank}(st|nd|rd|th) ", label)
        ):
            raise ValueError(f"Unexpected rank or language at {rank}")
        cards = []
        for t in d.select(".decklist-card"):
            code = f"{t['data-set']}-{t['data-number']}"
            if t["data-lang"] != "en":
                raise ValueError(f"Wrong language at {rank}, {code}")
            cards.append(
                dict(
                    printing=code,
                    name=t["data-name"],
                    count=int(t.select_one(".card-count").text),
                )
            )
        lists.append(dict(rank=rank, archetype=d["data-title"], cards=cards))
    return lists


def convert(lists):
    if [r["rank"] for r in lists] != list(range(1, 33)):
        raise ValueError("Require exactly 32 consecutive placements")
    lookup = {}
    for path in sorted((ROOT / "data/sets/en").glob("*.jsonl")):
        with path.open(encoding="utf-8") as file:
            for row in map(json.loads, file):
                key = f"{row['set_code']}-{row['number']}"
                if key in lookup:
                    raise ValueError(f"Ambiguous print {key}")
                lookup[key] = row
    decks = []
    for row in lists:
        deck = Counter()
        for card in row["cards"]:
            code = card["printing"]
            target = REPRINTS.get(code, code)
            rec = lookup.get(target)
            name = card["name"]
            if code.startswith("MEE-"):
                name = "Basic " + name
            if not rec or rec["name"] != name or rec["region"] != "en":
                raise ValueError(
                    f"Rank {row['rank']} has an unmatched printing {code} {name}"
                )
            if type(card["count"]) is not int or card["count"] < 1:
                raise ValueError(f"Invalid count for {code}")
            deck[rec["id"]] += card["count"]
        if deck.total() != 60 or not row["archetype"]:
            raise ValueError(f"Invalid registration at {row['rank']}")
        decks.append(dict(sorted(deck.items())))
    return decks


def validate(decks, binary):
    lines = "".join(json.dumps(dict(op="validate", deck=deck)) + "\n" for deck in decks)
    for date in (["--as-of", "2026-12-05"], []):
        r = subprocess.run(
            [binary, "serve", "en", *date],
            cwd=ROOT,
            encoding="utf-8",
            input=lines,
            capture_output=True,
            check=True,
        )
        for rank, (deck, reply) in enumerate(
            zip(decks, r.stdout.splitlines(), strict=True), 1
        ):
            out = json.loads(reply)
            if out.get("valid") is not True or out["deck"] != deck:
                raise ValueError(f"Rank {rank} failed English validation {date}: {out}")


def content(lists, decks):
    raw = "".join(
        json.dumps(r, ensure_ascii=False, separators=(",", ":")) + "\n" for r in lists
    ).encode()
    metadata = dict(
        event=EVENT,
        division="Masters",
        players=2876,
        format="Standard TEF-DLR",
        region="en",
        start="2026-12-04",
        end="2026-12-06",
        source=URL,
        organizer="https://www.trainerchampionships.com/event/las-vegas-2027/",
        source_index_date="2026-12-03",
        registrations=len(decks),
        distinct_decks=len({tuple(d.items()) for d in decks}),
        archetypes=dict(sorted(Counter(r["archetype"] for r in lists).items())),
        distinct_printings=len({c["printing"] for r in lists for c in r["cards"]}),
        equivalent_printings=REPRINTS,
        sha256=hashlib.sha256(raw).hexdigest(),
    )

    def pretty(obj):
        return (json.dumps(obj, ensure_ascii=False, indent=2) + "\n").encode()

    return {
        DATA / "decks.jsonl": raw,
        DATA / "event.json": pretty(metadata),
        **{
            DECKS / f"{rank:02}.json": pretty(deck)
            for rank, deck in enumerate(decks, 1)
        },
    }


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument(
        "--check",
        action="store_true",
        help="rebuild from the archive in memory, without network access",
    )
    p.add_argument("--bin", type=executable, default=release_binary("ptcg-headless"))
    args = p.parse_args()
    if args.check:
        lists = list(map(json.loads, (DATA / "decks.jsonl").read_bytes().splitlines()))
    else:
        lists = download()
    decks = convert(lists)
    validate(decks, args.bin.resolve())
    files = content(lists, decks)
    for path, data in files.items():
        if args.check:
            if path.read_bytes() != data:
                raise ValueError(f"Stale event data: {path}")
        else:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
    print(
        f"{EVENT} Masters: {len(decks)} decks validated at tournament date and current snapshot"
    )


if __name__ == "__main__":
    main()
