"""Download or check the 32 published Open finals decklists from Fuzhou, 2026-12-06."""
import argparse
import hashlib
import json
import time
from datetime import datetime, timedelta, timezone
from pathlib import Path
from urllib.error import HTTPError
from urllib.request import Request, urlopen

ROOT = Path(__file__).resolve().parents[1]
BASE = "https://tcg.mik.moe/api/v3/"
CST = timezone(timedelta(hours=8))
DEFAULT_OUT = ROOT / "data" / "recent"
TOURNAMENT = 3859
EVENT = "2026福州超级赛 - 公开组正赛"
DATE = "2026-12-06"
ANNOUNCEMENT = "https://www.pokemon.cn/tcg/event/24745.html"


def fetch(endpoint, **params):
    req = Request(BASE + endpoint, json.dumps(params).encode(), {"Content-Type": "application/json"})
    for attempt in range(4):
        time.sleep(2**attempt)
        try:
            with urlopen(req, timeout=40) as response:
                payload = json.load(response)
            if payload["code"] != 200:
                raise ValueError(f"{endpoint} returned {payload['code']}")
            return payload["data"]
        except (OSError, json.JSONDecodeError) as exc:
            if attempt == 3 or (isinstance(exc, HTTPError) and exc.code not in {429, 502, 503, 504}):
                raise


def validate(decks):
    if [row["rank"] for row in decks] != list(range(1, 33)):
        raise ValueError("Expected all 32 placements in order")
    known = {}
    for row in decks:
        if (row["tournament_id"], row["event"], row["date"], row["slot"]) != (TOURNAMENT, EVENT, DATE, 1):
            raise ValueError("Unexpected event or extra deck")
        cards = row["cards"]
        if not all(c["name"] and c["id"] and c["kind"] and isinstance(c["tags"], list)
                   and isinstance(c["count"], int) and c["count"] > 0 for c in cards):
            raise ValueError("Malformed deck")
        if sum(c["count"] for c in cards) != 60:
            raise ValueError(f"Rank {row['rank']} does not have 60 cards")
        if not any(c["kind"] == "Pokemon" and "Basic" in c["tags"] for c in cards):
            raise ValueError(f"Rank {row['rank']} has no Basic Pokémon")
        if known.setdefault(row["deck_id"], cards) != cards:
            raise ValueError("A repeated deck_id has inconsistent contents")


def download():
    event = fetch("tournament/detail", tournamentId=TOURNAMENT)
    if (event["name"] != EVENT or event["date"][:10] != DATE or event["type"] != "Great"
            or event["division"] != "Master" or event["isQual"] or event["isTeam"]
            or event["status"] != "ended" or event["regulation"] != "Standard"
            or event["participantCount"] != 32):
        raise ValueError("Unexpected tournament metadata")
    ranks = fetch("tournament/rank-individual", tournamentId=TOURNAMENT, page=1, pageSize=64)
    if ranks["itemNum"] != 32:
        raise ValueError("Expected 32 finalists")
    known, decks = {}, []
    for row in ranks["list"]:
        deck, = row["decks"]
        did = deck["deckId"]
        if did not in known:
            raw = fetch("deck/detail", deckId=did)["cards"]
            known[did] = [{"id": c["setCode"] + "-" + c["cardIndex"], "name": c["cardName"],
                           "count": c["count"], "kind": c["cardType"], "tags": c["is"]} for c in raw]
        # A shared list contributes a separate observation at every placement.
        decks.append(dict(tournament_id=TOURNAMENT, event=EVENT, date=DATE, rank=row["rank"], slot=1,
                          deck_id=did, archetype=deck["variantName"], cards=known[did]))
    validate(decks)
    return decks, event["regulationMark"]


def summary(decks, content, marks):
    return {
        "as_of": datetime.now(CST).date().isoformat(), "source": BASE,
        "tournament_id": TOURNAMENT, "event": EVENT, "date": DATE, "announcement": ANNOUNCEMENT,
        "regulation_marks": marks, "deck_count": len(decks),
        "distinct_deck_ids": len({r["deck_id"] for r in decks}),
        "archetypes": len({r["archetype"] for r in decks}),
        "distinct_printings": len({c["id"] for r in decks for c in r["cards"]}),
        "sha256": hashlib.sha256(content).hexdigest(),
    }


def write(out, decks, marks):
    out.mkdir(parents=True, exist_ok=True)
    raw = "".join(json.dumps(r, ensure_ascii=False, separators=(",", ":")) + "\n" for r in decks).encode()
    info = summary(decks, raw, marks)
    for filename, content in [("decks.jsonl", raw),
                              ("events.json", (json.dumps(info, ensure_ascii=False, indent=2) + "\n").encode())]:
        tmp = out / (filename + ".tmp")
        tmp.write_bytes(content)
        tmp.replace(out / filename)


def check(out):
    data = (out / "decks.jsonl").read_bytes()
    rows = [json.loads(line) for line in data.splitlines()]
    validate(rows)
    meta = json.loads((out / "events.json").read_bytes())
    expected = summary(rows, data, "GHIJ")
    expected["as_of"] = meta["as_of"]
    if expected != meta:
        raise ValueError("Event metadata, counts or deck checksum mismatch")
    print(f"{len(rows)} placements, {meta['distinct_deck_ids']} deck IDs, {meta['archetypes']} archetypes")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, default=DEFAULT_OUT)
    parser.add_argument("--check", action="store_true", help="Only validate existing local files")
    args = parser.parse_args()
    if not args.check:
        write(args.out, *download())
    check(args.out)


if __name__ == "__main__":
    main()
