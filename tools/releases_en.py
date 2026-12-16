"""Compile reviewed US printing chronology for the English text snapshot, offline."""
import argparse
from datetime import date, timedelta
from hashlib import sha256
import json
from pathlib import Path
import re

if __package__:
    from . import card_sets
else:
    import card_sets

ROOT = Path(__file__).resolve().parents[1]
SETS_URL = "https://raw.githubusercontent.com/PokemonTCG/pokemon-tcg-data/master/sets/en.json"
HANDBOOK = "https://www.pokemon.com/static-assets/content-assets/cms2/pdf/play-pokemon/rules/play-pokemon-tcg-tournament-handbook-en.pdf"
PROMO_STATUS = "https://www.pokemon.com/us/pokemon-tcg-promo-card-legality-status"
WIKI = "https://bulbapedia.bulbagarden.net/wiki/"
PROMOS = {"svp": "Scarlet_%26_Violet", "mep": "Mega_Evolution"}

# Release dates in the reviewed Pokémon TCG data snapshot. SVP and MEP span
# many unrelated products, so never assign an entire promo series one date.
DATES = {
    "sve": "2023-03-31", "sv5": "2024-03-22", "sv6": "2024-05-24",
    "sv6pt5": "2024-08-02", "sv7": "2024-09-13", "sv8": "2024-11-08",
    "sv8pt5": "2025-01-17", "sv9": "2025-03-28", "sv10": "2025-05-30",
    "zsv10pt5": "2025-07-18", "rsv10pt5": "2025-07-18",
    "me1": "2025-09-26", "me2": "2025-11-14", "me2pt5": "2026-01-30",
    "me3": "2026-03-27", "me4": "2026-05-22", "me5": "2026-07-17",
    "me55": "2026-09-16", "me6": "2026-11-06",
}

# Do not copy a representative's regulation mark onto a different printing.
# These are relative to this snapshot only. --cache reads every mark anew.
REVIEWED_SHA256 = "8587878f98c7c2886b5260689051bc364e30318038a0c953410105f3ea0fc72d"
MARKS = {"sv6pt5-98": "H", "sv6pt5-99": "H", "me6-92": "J", "me6-128": "J",
         "svp-224": "I", "mep-92": "J", "svp-225": "I", "mep-93": "J"}

# Inclusive promo ranges, grouped by distribution date. The first day of a
# prerelease event applies only to the promo, never to its expansion.
MEP = [
    (1, 4, "2025-09-13"), (5, 10, "2025-09-26"), (11, 11, "2025-10-10"),
    (12, 12, "2025-11-07"), (13, 13, "2025-12-05"), (14, 17, "2025-11-01"),
    (18, 24, "2025-11-14"), (25, 25, "2025-12-05"), (26, 27, "2025-10-24"),
    (28, 28, None), (29, 31, "2026-02-20"), (32, 33, "2026-03-20"),
    (34, 36, "2026-04-24"), (37, 45, "2026-03-20"), (46, 54, "2026-06-19"),
    (55, 63, "2026-08-07"), (64, 67, "2026-03-14"), (68, 70, "2026-03-27"),
    (71, 71, "2026-05-22"), (72, 73, "2026-06-05"), (74, 77, "2026-05-09"),
    (78, 80, "2026-05-22"), (81, 81, "2026-07-03"), (82, 85, "2026-07-04"),
    (86, 88, "2026-07-17"), (89, 91, "2026-08-28"), (92, 92, None), (93, 93, "2026-08-21"),
    (94, 101, "2026-09-16"), (102, 103, "2026-10-30"), (104, 110, "2026-11-06"),
    (111, 114, "2026-10-23"), (115, 117, "2026-11-06"), (118, 118, None),
]
SVP = [
    (87, 87, "2024-03-01"), (89, 92, "2024-03-09"), (97, 98, "2024-03-22"),
    (105, 114, "2024-06-21"), (115, 118, "2024-05-11"), (122, 123, "2024-05-24"),
    (126, 126, "2024-06-21"), (127, 128, "2024-05-24"), (129, 129, "2024-08-23"),
    (131, 131, "2024-08-02"), (133, 136, "2024-08-31"), (141, 141, "2024-09-13"),
    (144, 147, "2024-09-06"), (148, 148, "2024-06-21"), (149, 149, "2024-08-02"),
    (150, 150, None), (151, 154, "2024-10-26"), (155, 159, "2024-11-08"),
    (162, 162, "2024-10-04"), (163, 165, "2024-11-22"), (166, 166, "2024-11-15"),
    (170, 173, "2025-01-17"), (174, 174, "2025-05-16"), (175, 176, "2025-09-26"),
    (177, 177, "2024-11-15"), (178, 180, "2025-02-21"), (181, 184, "2025-03-15"),
    (185, 189, "2025-03-28"), (190, 190, "2024-08-02"), (193, 193, "2025-03-28"),
    (194, 194, "2025-04-11"), (195, 195, "2025-04-25"), (197, 198, "2025-05-16"),
    (199, 203, "2025-05-30"), (204, 205, "2025-06-13"), (206, 207, "2025-05-16"),
    (208, 208, "2025-08-01"), (209, 212, "2025-07-18"), (213, 215, "2025-02-21"),
    (216, 218, "2025-09-05"), (219, 220, "2025-10-24"), (224, 225, None),
]


def second_friday(day):
    released = date.fromisoformat(day)
    return (released + timedelta(days=((4 - released.weekday()) % 7 or 7) + 7)).isoformat()


def from_cache(cache, codes):
    """Reconstruct individual marks without using deduplicated card data."""
    releases = {x["id"]: x["releaseDate"].replace("/", "-")
                for x in json.loads((cache / "pkmn").read_bytes())}
    for key, day in DATES.items():
        if releases.get(key) != day:
            raise ValueError(f"check the release of {key}")
    marks = {c["id"]: "" for c in json.loads((cache / "sve").read_bytes())}
    for key, code in codes.items():
        if key == "sve":
            continue
        for item in (cache / code).read_text(encoding="utf-8").split('class="card-text-name"')[1:]:
            n = re.search(r'href="/cards/[^/]+/([^"]+)"', item)
            mark = re.search(r'class="regulation-mark">\s*([A-Z])', item)
            if n and mark:
                marks[f"{key}-{n[1]}"] = mark[1]
    for n in (213, 214, 215):
        key = f"svp-{n}"
        marks.setdefault(key, json.loads((cache / key).read_bytes())["regulationMark"])
    for key, mark in {"svp-190": "H", "svp-225": "I", "mep-93": "J",
                      "mep-118": marks["me6-84"]}.items():
        marks.setdefault(key, mark)
    return marks


def build(folder, cache=None):
    meta = json.loads((folder / "en.meta.json").read_bytes())
    raw = card_sets.read_snapshot(folder / "en.jsonl")
    checksum = sha256(raw).hexdigest()
    if checksum != meta["sha256"]:
        raise ValueError("English snapshot disagrees with en.meta.json")
    if cache is None and checksum != REVIEWED_SHA256:
        raise ValueError("changed snapshot, use --cache with the matching tools/en.py inputs")
    codes = meta["set_codes"]
    cached = from_cache(cache, codes) if cache is not None else None
    names = {**meta["expansions"], "sve": "Scarlet & Violet Energies",
             "svp": "SVP Black Star Promos", "mep": "MEP Black Star Promos"}
    sets = {}
    for k in codes:
        if k in PROMOS:
            url = WIKI + k.upper() + "_Black_Star_Promos_%28TCG%29"
            sets[k] = dict(name=names[k], release_date=None, legal_from=None, source=url)
        else:
            day = DATES[k]
            sets[k] = dict(name=names[k], release_date=day,
                           legal_from=None if k == "sve" else second_friday(day), source=SETS_URL)
    promo_days = {}
    for series, ranges in (("svp", SVP), ("mep", MEP)):
        for first, last, day in ranges:
            for n in range(first, last + 1):
                pid = f"{series}-{n}"
                if pid in promo_days:
                    raise ValueError(f"overlapping distribution dates for {pid}")
                promo_days[pid] = day
    printed = {}
    for row in map(json.loads, raw.splitlines()):
        for pid in row["printings"]:
            if pid in printed:
                raise ValueError(f"duplicate printing {pid}")
            k, n = pid.rsplit("-", 1)
            mark = cached[pid] if cached is not None else MARKS.get(pid, row["regulation_mark"])
            info = sets[k]
            day, legal, url = info["release_date"], info["legal_from"], info["source"]
            basis = "us_expansion"
            if k in PROMOS:
                day = promo_days[pid]
                basis = "promo_distribution" if day else "unverified_distribution"
                url = WIKI + PROMOS[k] + "_TCG_Series_merchandise"
                if pid == "svp-190":
                    url = "https://www.pokemon.com/uk/news/get-a-worlds-2024-celebratory-pikachu-promo-card"
                if pid in ("svp-213", "svp-214", "svp-215"):
                    url = "https://www.pokemon.com/uk/news/pokemon-trading-card-game-illustration-contest-2024-winners-promo-cards"
                if pid == "mep-93":
                    url = "https://www.pokebeach.com/2026/08/worlds-pikachu-promo-now-available-at-hot-topic"
                if pid == "mep-118":
                    legal, url = "2026-11-20", PROMO_STATUS
            elif k == "sve":
                basis = "basic_energy"
                url = WIKI + "SVE"
                if 9 <= int(n) <= 16:
                    day = DATES["sv7"]
                elif 17 <= int(n) <= 24:
                    day = DATES["zsv10pt5"]
                elif not 1 <= int(n) <= 8:
                    raise ValueError(f"unregistered Energy printing {pid}")
            if day and date.fromisoformat(day).isoformat() != day:
                raise ValueError(f"bad date for {pid}")
            printed[pid] = dict(release_date=day, legal_from=legal, source=url, basis=basis,
                                regulation_mark=mark)
    if len(printed) != meta["printings"]:
        raise ValueError("unexpected printing count")
    def order(key):
        series, number = key.rsplit("-", 1)
        return printed[key]["release_date"] or "9999", series, number.zfill(6)
    return dict(region="en", as_of=meta["as_of"], sha256=checksum,
                legal_sources=[HANDBOOK, PROMO_STATUS], sets=sets,
                printings={key: printed[key] for key in sorted(printed, key=order)})


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--cache", type=Path)
    p.add_argument("--check", action="store_true")
    args = p.parse_args()
    folder = ROOT / "data"
    output = folder / "releases" / "en.json"
    result = build(folder, args.cache)
    text = json.dumps(result, indent=2, ensure_ascii=False) + "\n"
    if args.check:
        if output.read_text(encoding="utf-8") != text:
            raise SystemExit("English release index differs")
    else:
        output.parent.mkdir(exist_ok=True)
        output.write_text(text, encoding="utf-8", newline="\n")
    print({f: sum(bool(v[f]) for v in result["printings"].values())
           for f in ("release_date", "legal_from", "regulation_mark")})


if __name__ == "__main__":
    main()
