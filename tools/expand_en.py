"""Import Las Vegas Masters registrations after the reserved Top 32.

The source lists use printing IDs. Resolve only documented reprints and
keep counts per placement, including decks identical to another ranking.
"""

import argparse
from collections import Counter
import hashlib
import json
import re
import subprocess

from bs4 import BeautifulSoup
import requests

if __package__:
    from .rust_bins import executable, release_binary
    from . import en_event
else:
    from rust_bins import executable, release_binary
    import en_event


ROOT = en_event.ROOT
DATA = ROOT / "data/events/en"
FIRST = 33
LAST = 516
EVENT = "las-vegas-2026"
DATE = "2026-12-05"


def parse(page):
    parts = page.split(en_event.MARKER)
    if len(parts) != LAST + 1:
        raise ValueError("Unexpected number of published placements")
    soup = BeautifulSoup(parts[0], "html.parser", from_encoding="utf-8")
    if (
        soup.select_one(".infobox-heading").get_text(strip=True) != en_event.EVENT
        or "2876" not in soup.select_one(".infobox-line").get_text()
        or soup.select_one(".division-nav .active").get_text(strip=True) != "Masters"
    ):
        raise ValueError("Unexpected tournament or division")

    registrations, names = [], {}
    for rank, part in enumerate(parts[FIRST:], FIRST):
        row = BeautifulSoup(part, "html.parser", from_encoding="utf-8")
        d = row.select_one(".decklist")
        label = row.select_one(".decklist-toggle").get_text(strip=True)
        if (
            d["data-lang"] != "en"
            or int(d["data-id"]) != rank
            or not re.match(rf"^{rank}(st|nd|rd|th) ", label)
        ):
            raise ValueError(f"Unexpected rank or language at {rank}")
        cards = Counter()
        for t in d.select(".decklist-card"):
            code = f"{t['data-set']}-{t['data-number']}"
            name = t["data-name"]
            count = int(t.select_one(".card-count").text)
            if (
                t["data-lang"] != "en"
                or names.setdefault(code, name) != name
                or count < 1
            ):
                raise ValueError(f"Inconsistent card at {rank}, {code}")
            cards[code] += count
        registrations.append(dict(rank=rank, archetype=d["data-title"], cards=cards))
    return registrations, dict(sorted(names.items()))


def convert(registrations, names):
    if [r["rank"] for r in registrations] != list(range(FIRST, LAST + 1)):
        raise ValueError("Require exactly the published ranks after Top 32")
    if set(names) != {k for r in registrations for k in r["cards"]}:
        raise ValueError("Printing names and registrations disagree")
    lookup = {}
    for path in sorted((ROOT / "data/sets/en").glob("*.jsonl")):
        with path.open(encoding="utf-8") as file:
            for card in map(json.loads, file):
                code = f"{card['set_code']}-{card['number']}"
                if code in lookup:
                    raise ValueError(f"Ambiguous print {code}")
                lookup[code] = card
    rows = []
    for r in registrations:
        deck = Counter()
        for code, count in r["cards"].items():
            target = en_event.REPRINTS.get(code, code)
            rec = lookup.get(target)
            name = names.get(code)
            if name and code.startswith("MEE-"):
                name = "Basic " + name
            if not rec or rec["name"] != name or rec["region"] != "en":
                raise ValueError(f"Unmatched printing at {r['rank']}, {code} {name}")
            if type(count) is not int or count < 1:
                raise ValueError(f"Invalid count for {code}")
            deck[rec["id"]] += count
        if deck.total() != 60 or not r["archetype"]:
            raise ValueError(f"Invalid registration at {r['rank']}")
        rows.append(
            dict(
                event=EVENT,
                date=DATE,
                rank=r["rank"],
                archetype=r["archetype"],
                deck=dict(sorted(deck.items())),
            )
        )
    return rows


def undated_promos(registrations):
    # The catalog treats undated eligibility conservatively in --as-of.
    # An actual tournament registration is not a first-eligibility date.
    cards = {
        c["official_id"]: c
        for c in map(
            json.loads,
            (ROOT / "data/catalog/printings.jsonl").read_bytes().splitlines(),
        )
        if c["region"] == "en"
    }
    unknown = {}
    for row in registrations:
        for code in row["cards"]:
            card = cards[en_event.REPRINTS.get(code, code)]
            if card["legal_from"]:
                if card["legal_from"] > DATE:
                    raise ValueError(f"Printing not yet legal: {code}")
                continue
            if card["set_code"] == "SVE":
                continue
            if (
                card["set_code"] not in ("SVP", "MEP")
                or not card["release_date"]
                or card["release_date"] > DATE
            ):
                raise ValueError(f"Unexpected undated printing: {code}")
            unknown.setdefault(
                code,
                dict(
                    release_date=card["release_date"], record=card["record"], ranks=[]
                ),
            )["ranks"].append(row["rank"])
    return unknown


def validate(rows, unknown, binary):
    requests_json = "".join(
        json.dumps(dict(op="validate", deck=r["deck"])) + "\n" for r in rows
    )
    for flags in ([], ["--as-of", DATE]):
        replies = subprocess.run(
            [binary, "serve", "en", *flags],
            cwd=ROOT,
            encoding="utf-8",
            input=requests_json,
            capture_output=True,
            check=True,
        ).stdout.splitlines()
        for r, reply in zip(rows, map(json.loads, replies), strict=True):
            if reply.get("valid") is True and reply["deck"] == r["deck"]:
                continue
            if flags and any(
                r["rank"] in promo["ranks"]
                and promo["record"] in r["deck"]
                and reply.get("error")
                == f"unknown or unsupported card: {promo['record']} (outside_environment)"
                for promo in unknown.values()
            ):
                continue
            raise ValueError(f"Validation failed at rank {r['rank']}, {flags}: {reply}")


def content(registrations, names, rows):
    def pretty(x):
        return (json.dumps(x, ensure_ascii=False, indent=2) + "\n").encode()

    def lines(xs):
        return "".join(
            json.dumps(x, ensure_ascii=False, separators=(",", ":")) + "\n" for x in xs
        ).encode()

    files = {
        "registrations.jsonl": lines(registrations),
        "names.json": pretty(names),
        "decks.jsonl": lines(rows),
    }
    unknown = undated_promos(registrations)
    files["event.json"] = pretty(
        dict(
            event=EVENT,
            title=en_event.EVENT,
            division="Masters",
            players=2876,
            format="Standard TEF-DLR",
            region="en",
            start="2026-12-04",
            date=DATE,
            end="2026-12-06",
            source=en_event.URL,
            standings="https://limitlesstcg.com/tournaments/587",
            organizer="https://www.trainerchampionships.com/event/las-vegas-2027/",
            source_index_date="2026-12-03",
            first_rank=FIRST,
            last_rank=LAST,
            registrations=len(rows),
            distinct_decks=len({tuple(row["deck"].items()) for row in rows}),
            archetypes=dict(sorted(Counter(row["archetype"] for row in rows).items())),
            distinct_printings=len(names),
            unlabeled_ranks=[r["rank"] for r in rows if r["archetype"] == "Decklist"],
            eligibility_unknown=unknown,
            eligibility_unknown_count=len(
                {rank for p in unknown.values() for rank in p["ranks"]}
            ),
            eligibility_note="Current English legality is required for every list. Historical eligibility dates are absent for the listed promos. No dates inferred from registrations.",
            equivalent_printings={
                k: v for k, v in en_event.REPRINTS.items() if k in names
            },
            sha256={k: hashlib.sha256(v).hexdigest() for k, v in files.items()},
        )
    )
    return files


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--check",
        action="store_true",
        help="verify saved registrations entirely offline",
    )
    parser.add_argument(
        "--bin", type=executable, default=release_binary("ptcg-headless")
    )
    args = parser.parse_args()
    if args.check:
        registrations = list(
            map(json.loads, (DATA / "registrations.jsonl").read_bytes().splitlines())
        )
        names = json.loads((DATA / "names.json").read_bytes())
    else:
        response = requests.get(en_event.URL, timeout=120)
        response.raise_for_status()
        registrations, names = parse(response.content)
    rows = convert(registrations, names)
    validate(rows, undated_promos(registrations), args.bin.resolve())
    files = content(registrations, names, rows)
    for name, value in files.items():
        path = DATA / name
        if args.check:
            if path.read_bytes() != value:
                raise ValueError(f"Stale file {path}")
        else:
            DATA.mkdir(parents=True, exist_ok=True)
            path.write_bytes(value)
    print(
        f"{EVENT} Masters ranks {FIRST} through {LAST}, {len(rows)} valid registrations"
    )


if __name__ == "__main__":
    main()
