"""Fuzhou Open qualifier, places 33–176. Preserve registrations, then resolve rules IDs."""

import argparse
import hashlib
import json
import subprocess
from collections import Counter

if __package__:
    from .rust_bins import executable, release_binary
    from . import card_sets, recent
    from .fuzhou_export import resolve
else:
    from rust_bins import executable, release_binary
    import card_sets
    import recent
    from fuzhou_export import resolve

ROOT = recent.ROOT
DATA = ROOT / "data/events/zh-CN"
EVENT = "fuzhou-2026-qualifier"
RANKS = range(33, 177)
DETAIL = {
    "id": 3862,
    "name": "2026福州超级赛 - 公开组预赛",
    "division": "Master",
    "regulation": "Standard",
    "regulationMark": "GHIJ",
    "type": "Great",
    "isTeam": False,
    "status": "ended",
    "participantCount": 2156,
    "date": "2026-12-06",
}
# The archive uses placeholder printing codes for the eight basic energies.
ENERGY = {
    "CSVE1C-" + code: f"基本{name}能量"
    for code, name in zip(
        "GRA FIR WAT LIG PSY FIG DAR MET".split(),
        "草 火 水 雷 超 斗 恶 钢".split(),
        strict=True,
    )
}


def read(path):
    return list(map(json.loads, path.read_bytes().splitlines()))


def registrations(rows):
    if [r["rank"] for r in rows] != list(RANKS):
        raise ValueError("unexpected Fuzhou qualifier placements")
    result = []
    for row in rows:
        entries = row["decks"]
        if len(entries) not in (1, 2) or not all(
            type(d["deckId"]) is int and d["deckId"] > 0 and d["variantName"]
            for d in entries
        ):
            raise ValueError(f"bad deck registration for rank {row['rank']}")
        # The two days permit changing decks. Their order in the public API
        # has no documented round meaning, so ambiguous entries are excluded.
        if len(entries) == 1:
            result.append(
                dict(
                    rank=row["rank"],
                    deck_id=entries[0]["deckId"],
                    archetype=entries[0]["variantName"],
                )
            )
    return result


def rankings(raw):
    return [
        dict(
            rank=row["rank"],
            decks=[
                dict(deckId=d["deckId"], variantName=d["variantName"])
                for d in row["decks"]
            ],
        )
        for row in raw
        if row["rank"] in RANKS
    ]


def download():
    event = recent.fetch("tournament/detail", tournamentId=DETAIL["id"])
    event["date"] = event["date"][:10]
    if any(event[k] != v for k, v in DETAIL.items()):
        raise ValueError("unexpected tournament")
    rows = []
    for page in range(1, 4):
        data = recent.fetch(
            "tournament/rank-individual",
            tournamentId=DETAIL["id"],
            page=page,
            pageSize=64,
        )
        if data["itemNum"] != DETAIL["participantCount"]:
            raise ValueError("unexpected qualifier size")
        rows.extend(rankings(data["list"]))

    # One detail request at most per missing deck, serialized and paced by
    # recent.fetch. Reuse immutable deck IDs already archived in this project.
    cached = {
        r["deck_id"]: r["cards"] for r in read(recent.DEFAULT_OUT / "decks.jsonl")
    }
    if (DATA / "submitted.jsonl").is_file():
        cached.update(
            {r["deck_id"]: r["cards"] for r in read(DATA / "submitted.jsonl")}
        )
    submissions = []
    for did in sorted({r["deck_id"] for r in registrations(rows)}):
        if did in cached:
            cards = [
                {k: c[k] for k in ("id", "name", "kind", "count")} for c in cached[did]
            ]
        else:
            cards = [
                dict(
                    id=c["setCode"] + "-" + c["cardIndex"],
                    name=c["cardName"],
                    kind=c["cardType"],
                    count=c["count"],
                )
                for c in recent.fetch("deck/detail", deckId=did)["cards"]
            ]
        submissions.append(dict(deck_id=did, cards=cards))
    return rows, submissions


def convert(rows, submissions):
    selected = registrations(rows)
    cards = {r["deck_id"]: r["cards"] for r in submissions}
    expected = {r["deck_id"] for r in selected}
    if len(cards) != len(submissions) or set(cards) != expected:
        raise ValueError("missing, duplicate or unrelated deck ID")
    for deck in cards.values():
        for c in deck:
            if type(c["count"]) is not int or not 1 <= c["count"] <= 60:
                raise ValueError("invalid submitted card count")
            if c["kind"] == "Basic Energy" and ENERGY.get(c["id"]) != c["name"]:
                raise ValueError("invalid energy code")
    catalog = card_sets.read_snapshot(ROOT / "data/zh-CN.jsonl")
    decks, _ = resolve(
        (dict(r, cards=cards[r["deck_id"]]) for r in selected),
        map(json.loads, catalog.splitlines()),
    )
    # Fold only aliases reviewed by the identity catalog. Rank 129 uses
    # a Revavroom printing with a spelling correction to its ability.
    aliases = {}
    for record in read(ROOT / "data/catalog/cards.jsonl"):
        versions = record["versions"].get("zh-CN", [])
        for key in versions[1:]:
            aliases[key] = versions[0]
    for counts in decks.values():
        for key, target in aliases.items():
            if key in counts:
                counts[target] += counts.pop(key)
    return [
        dict(
            event=EVENT,
            date=DETAIL["date"],
            rank=r["rank"],
            archetype=r["archetype"],
            deck=dict(sorted(decks[r["rank"]].items())),
        )
        for r in selected
    ]


def validate(decks, binary):
    commands = "".join(
        json.dumps(dict(op="validate", deck=d["deck"])) + "\n" for d in decks
    )
    for at in (["--as-of", DETAIL["date"]], []):
        response = subprocess.run(
            [binary, "serve", "zh-CN", *at],
            cwd=ROOT,
            encoding="utf-8",
            input=commands,
            capture_output=True,
            check=True,
        )
        for d, out in zip(
            decks, map(json.loads, response.stdout.splitlines()), strict=True
        ):
            if out.get("valid") is not True or out["deck"] != d["deck"]:
                raise ValueError(f"Rank {d['rank']} failed validation {at}: {out}")


def content(rows, submissions, decks):
    def lines(values):
        return "".join(
            json.dumps(v, ensure_ascii=False, separators=(",", ":")) + "\n"
            for v in values
        ).encode()

    files = {
        "registrations.jsonl": lines(rows),
        "submitted.jsonl": lines(submissions),
        "decks.jsonl": lines(decks),
    }
    meta = dict(
        event=EVENT,
        region="zh-CN",
        tournament=DETAIL,
        source="https://tcg.mik.moe/tournaments/3862",
        official=recent.ANNOUNCEMENT,
        api=recent.BASE,
        rank_range=[RANKS.start, RANKS.stop - 1],
        selection="Open qualifier only. Skip all entrants with two deck registrations. No day of play is inferred. Preserve duplicate placements for downstream splitting.",
        excluded_double=[r["rank"] for r in rows if len(r["decks"]) == 2],
        registrations=len(decks),
        distinct_deck_ids=len(submissions),
        distinct_rules_decks=len({tuple(d["deck"].items()) for d in decks}),
        archetypes=dict(sorted(Counter(d["archetype"] for d in decks).items())),
        energy_aliases=ENERGY,
        sha256={name: hashlib.sha256(b).hexdigest() for name, b in files.items()},
    )
    files["event.json"] = (
        json.dumps(meta, indent=2, ensure_ascii=False) + "\n"
    ).encode()
    return files


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--check",
        action="store_true",
        help="rebuild offline and compare to the archive",
    )
    parser.add_argument(
        "--bin", type=executable, default=release_binary("ptcg-headless")
    )
    args = parser.parse_args()
    if args.check:
        rows = read(DATA / "registrations.jsonl")
        submissions = read(DATA / "submitted.jsonl")
    else:
        rows, submissions = download()
    decks = convert(rows, submissions)
    validate(decks, args.bin.resolve())
    for name, b in content(rows, submissions, decks).items():
        path = DATA / name
        if args.check:
            if path.read_bytes() != b:
                raise ValueError(f"Stale qualifier data: {path}")
        else:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(b)
    print(
        f"{EVENT} {len(decks)} registrations, {len(submissions)} submitted decks verified on both dates"
    )


if __name__ == "__main__":
    main()
