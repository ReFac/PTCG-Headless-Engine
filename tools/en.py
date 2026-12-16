"""Refresh the English Standard pool. Requires requests and beautifulsoup4."""

import argparse
import json
import re
import tarfile
from io import BytesIO
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from datetime import date, datetime, timedelta
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory

import requests
from bs4 import BeautifulSoup, SoupStrainer
from requests.adapters import HTTPAdapter
from urllib3.util.retry import Retry

if __package__:
    from .card_sets import ROOT, encode_rows, save_snapshot
    from .stadium import split_halves
else:
    from card_sets import ROOT, encode_rows, save_snapshot
    from stadium import split_halves

RAW = "https://raw.githubusercontent.com/PokemonTCG/pokemon-tcg-data/master"
LIMITLESS = "https://limitlesstcg.com/cards"
DEX = "https://api.tcgdex.net/v2/en/cards"
DESCRIPTIONS = "https://codeload.github.com/tcgdex/cards-database/tar.gz/refs/heads/master"
MARKS = {"H", "I", "J"}
# Last numbers checked against the official promo legality table, 2026-12-14.
PROMOS = {"svp": 225, "mep": 118}
SYMBOLS = dict(
    zip("GRWLPFDMNC", "Grass Fire Water Lightning Psychic Fighting Darkness Metal Dragon Colorless".split())
)
BASIC = list(SYMBOLS.values())[:8]
EX = "When your Pokémon ex is Knocked Out, your opponent takes 2 Prize cards."
MEGA = "When your Mega Evolution Pokémon ex is Knocked Out, your opponent takes 3 Prize cards."
TERA = "As long as this Pokémon is on your Bench, prevent all damage done to this Pokémon by attacks (both yours and your opponent's)."


def fetch(cache, name, url):
    if not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9.-]*", name):
        raise ValueError(f"Invalid upstream set ID {name!r}")
    path = cache / name
    if not path.exists():
        retry = Retry(total=3, backoff_factor=1, status_forcelist=[429, 500, 502, 503, 504])
        with requests.Session() as session:
            session.mount("https://", HTTPAdapter(max_retries=retry))
            response = session.get(url, timeout=45)
            response.raise_for_status()
            path.write_bytes(response.content)
    return path.read_bytes() if name.endswith(".tar.gz") else path.read_text(encoding="utf-8")


def clean(s):
    return " ".join(s.replace("’", "'").split())


def read(element, selector):
    obj = element.select_one(selector)
    return clean(obj.text) if obj else ""


def listing(html):
    """Use the English Standard column, not Standard (JP) or historical API flags."""
    tree = BeautifulSoup(html, "html.parser", parse_only=SoupStrainer("div", class_="card-details-main"))
    entries = {}
    for text in tree.select(".card-text"):
        n = text.select_one(".card-text-name a")["href"].split("/")[-1]
        if n.startswith("CC"):  # e.g. the 30th Classic Collection's CC1, CC2, ...
            continue
        status = read(text.parent, ".card-legality-item")
        if status not in ("Standard legal", "Standard not legal"):
            raise ValueError(f"Unrecognized English Standard label {status!r}")
        mark = read(text.parent, ".regulation-mark").split()[0]
        parts = tuple(clean(s.text) for s in text.select(".card-text-section:not(.card-text-artist)"))
        if n in entries:
            raise ValueError(f"Duplicate set number {n}")
        entries[n] = (mark, status == "Standard legal", parts, text)
    if not entries:
        raise ValueError("Empty Limitless response")
    return entries


def parse_promo(node):
    """Promos missing from the structured source. Other promos reuse the base printing."""
    name = read(node, ".card-text-name")
    category, subtype, *rest = read(node, ".card-text-type").split(" - ")
    result = dict(name=name, supertype=category, subtypes=[subtype])
    if category == "Trainer":
        result["rules"] = [
            clean(s.text) for s in node.select(".card-text-section:not(.card-text-artist)")[1:]
        ]
        return result
    title = read(node, ".card-text-title")
    _, element, hp = title.rsplit(" - ", 2)
    weakness, resistance, retreat = re.fullmatch(
        r"Weakness: (\w+) Resistance: (\w+) Retreat: (\d+)", read(node, ".card-text-wrr")
    ).groups()
    result.update(types=[element], hp=int(hp.split()[0]), convertedRetreatCost=int(retreat))
    if rest:
        result["evolvesFrom"] = rest[0].removeprefix("Evolves from ")
    if weakness != "none":
        result["weaknesses"] = [{"type": weakness, "value": "×2"}]
    if resistance != "none":
        result["resistances"] = [{"type": resistance, "value": "-30"}]
    if name.endswith(" ex"):
        result["subtypes"].append("ex")
        if name.startswith("Mega "):
            result["subtypes"].append("MEGA")
    for ability in node.select(".card-text-ability"):
        heading = read(ability, ".card-text-ability-info")
        if heading == "Tera":
            result["subtypes"].append("Tera")
        else:
            result.setdefault("abilities", []).append(
                {
                    "name": heading.removeprefix("Ability: "),
                    "text": read(ability, ".card-text-ability-effect"),
                }
            )
    for attack in node.select(".card-text-attack"):
        cost = read(attack, ".ptcg-symbol")
        info = read(attack, ".card-text-attack-info").removeprefix(cost).strip()
        match = re.fullmatch(r"(.+?)(?: (\d+[+×−-]?))?", info)
        result.setdefault("attacks", []).append(
            {
                "name": match[1],
                "cost": [SYMBOLS[c] for c in cost if c != "0"],
                "damage": match[2] or "",
                "text": read(attack, ".card-text-attack-effect"),
            }
        )
    return result


def dex_promo(raw):
    """SVP illustration contest cards missing from both main databases."""
    stage = raw["stage"].replace("Stage", "Stage ")
    if raw["regulationMark"] not in MARKS or not raw["legal"]["standard"]:
        raise ValueError(raw["id"])
    return dict(
        name=raw["name"],
        supertype="Pokémon",
        hp=raw["hp"],
        types=raw["types"],
        subtypes=[stage] + ([raw["suffix"]] if "suffix" in raw else []),
        evolvesFrom=raw.get("evolveFrom"),
        convertedRetreatCost=raw["retreat"],
        weaknesses=raw.get("weaknesses", []),
        resistances=raw.get("resistances", []),
        attacks=[
            dict(name=a["name"], cost=a["cost"], damage=str(a.get("damage", "")), text=a.get("effect", ""))
            for a in raw["attacks"]
        ],
    )


def normalize(raw, card_id, mark):
    category = {"Pokémon": "pokemon", "Trainer": "trainer", "Energy": "energy"}[raw["supertype"]]
    name = clean(raw["name"]).replace(" ♀", "♀")
    subtypes = raw.get("subtypes", []).copy()
    rules = [clean(s) for s in raw.get("rules", [])]
    if category == "pokemon":
        if not subtypes and card_id == "me5-42":
            subtypes = ["Basic"]
        # Some Mega cards in the source have both two- and three-prize reminders.
        if "ex" in subtypes:
            rules = ([TERA] if "Tera" in subtypes else []) + [MEGA if "MEGA" in subtypes else EX]
    elif category == "trainer":
        subtypes = [s for s in subtypes if s != "MEGA"]  # TM Machine
        rules = [s for s in rules if not s.startswith("Mega Evolution ex Rule:")]  # Mega Rayquaza Cap
    elif not subtypes:
        subtypes = ["Special"]
    abilities = [dict(name=clean(a["name"]), text=clean(a["text"])) for a in raw.get("abilities", [])]
    attacks = [
        dict(
            name=clean(a["name"]),
            cost=[c for c in a.get("cost", []) if c != "Free"],
            damage=str(a.get("damage", "")),
            text=clean(a.get("text", "")),
        )
        for a in raw.get("attacks", [])
    ]
    if card_id.startswith(("svp-", "mep-")):
        for effect in [*abilities, *attacks]:
            effect["text"] = re.sub(r"\[([GRWLPFDMNC])\]", lambda m: SYMBOLS[m[1]], effect["text"])
    text = [*rules, *(f"Ability: {a['name']} — {a['text']}" for a in abilities)]
    for a in attacks:
        text.append(
            " ".join(filter(None, ["".join(f"[{c}]" for c in a["cost"]), a["name"], a["damage"], a["text"]]))
        )
    types = raw.get("types", [])
    if category == "energy" and "Basic" in subtypes:
        types = [name.split()[1]]
        text = [name]
        mark = ""
    record = dict(
        id=card_id,
        name=name,
        category=category,
        regulation_mark=mark,
        subtypes=subtypes,
        types=types,
        rules=rules,
        abilities=abilities,
        attacks=attacks,
        text="\n".join(text),
        printings=[card_id],
    )
    if raw.get("flavorText"):
        record["flavor"] = clean(raw["flavorText"])
    if raw.get("hp"):
        record["hp"] = int(raw["hp"])
    if category == "pokemon":
        record.update(
            stage=next(s for s in subtypes if s in ("Basic", "Stage 1", "Stage 2")),
            retreat=int(raw.get("convertedRetreatCost", 0)),
            weaknesses=raw.get("weaknesses", []),
            resistances=raw.get("resistances", []),
        )
        if card_id == "me55-96":
            record["evolves_from"] = "Zorua"
        if card_id in {"me55-93", "me55-102"}:
            # TCGdex 30th-093 and 30th-102. The structured feed has ×2 and -20.
            record["resistances"][0]["value"] = "-30"
        if raw.get("evolvesFrom"):
            record["evolves_from"] = (
                clean(raw["evolvesFrom"]).replace("Antiuqe", "Antique").replace(" ♀", "♀")
            )
        if (record["stage"] == "Basic") == ("evolves_from" in record):
            raise ValueError(f"Stage mismatch: {card_id}")
    if not record["text"]:
        raise ValueError(f"No rules or attacks: {card_id}")
    return record


def complete_descriptions(archive, cards, expansions):
    """Supplement optional flavor text only. Never execute or extract the upstream TS files."""
    by_name = {v["name"]: k for k, v in expansions.items()}
    by_name.update({"SVP Black Star Promos": "svp", "MEP Black Star Promos": "mep"})
    wanted = {p: c for c in cards if c["category"] == "pokemon" and "flavor" not in c for p in c["printings"]}

    def english(source, key):
        m = re.search(r"\b" + key + r':\s*\{[^}]*?\ben:\s*("(?:[^"\\]|\\.)*")', source)
        return clean(json.loads(m[1])) if m else ""

    with tarfile.open(fileobj=BytesIO(archive), mode="r|gz") as tar:
        for member in tar:
            path = Path(member.name)
            if not member.isfile() or path.suffix != ".ts" or path.parent.name not in by_name:
                continue
            row = wanted.get(by_name[path.parent.name] + "-" + path.stem.lstrip("0"))
            if row is not None and "flavor" not in row:
                source = tar.extractfile(member).read().decode()
                flavor = english(source, "description")
                if flavor and english(source, "name") == row["name"]:
                    row["flavor"] = flavor


def eligible(release, today):
    """Tournament play begins on the second Friday after the US release."""
    first_friday = (4 - release.weekday()) % 7 or 7
    return release + timedelta(days=first_friday + 7) <= today


def build(cache, today):
    sets = json.loads(fetch(cache, "pkmn", f"{RAW}/sets/en.json"))
    expansions = {}
    for item in sets:
        released = datetime.strptime(item["releaseDate"], "%Y/%m/%d").date()
        if released < date(2024, 3, 22) or item["id"] in {*PROMOS, "me55c"}:
            continue
        if eligible(released, today):
            expansions[item["id"]] = item

    jobs = {"db.tar.gz": DESCRIPTIONS, "sve": f"{RAW}/cards/en/sve.json", "svp": f"{RAW}/cards/en/svp.json"}
    for key, item in expansions.items():
        jobs[key] = f"{RAW}/cards/en/{key}.json"
        jobs[item["ptcgoCode"]] = f"{LIMITLESS}/{item['ptcgoCode']}?display=full"
    for key in PROMOS:
        jobs[key.upper()] = f"{LIMITLESS}/{key.upper()}?display=full"
    for num in [213, 214, 215]:
        jobs[f"svp-{num}"] = f"{DEX}/svp-{num}"
    with ThreadPoolExecutor(3) as pool:
        sources = dict(zip(jobs, pool.map(lambda name: fetch(cache, name, jobs[name]), jobs)))

    cards, representatives = {}, {}
    for raw in json.loads(sources["sve"]):
        if raw["name"] not in representatives:
            cards[raw["id"]] = normalize(raw, raw["id"], "")
            representatives[raw["name"]] = raw["id"]
        else:
            cards[representatives[raw["name"]]]["printings"].append(raw["id"])
    if {c["types"][0] for c in cards.values()} != set(BASIC):
        raise ValueError("Expected eight Basic Energy types")

    for key in [*expansions, *PROMOS]:
        code = key.upper() if key in PROMOS else expansions[key]["ptcgoCode"]
        status = listing(sources[code])
        raw = {x["id"].split("-")[-1]: x for x in json.loads(sources.get(key, "[]"))}
        if key in expansions and (len(raw) != expansions[key]["total"] or raw.keys() != status.keys()):
            raise ValueError(f"Count or number mismatch in {code}. Check source coverage before updating.")
        for number, (mark, legal, signature, node) in status.items():
            if not legal or mark not in MARKS or (key in PROMOS and int(number) > PROMOS[key]):
                continue
            card_id = f"{key}-{number}"
            base = raw.get(number)
            if base is None:
                base = parse_promo(node)
            if base["supertype"] == "Energy" and "Basic" in base.get("subtypes", []):
                signature = base["name"]
            if signature in representatives:
                card = cards[representatives[signature]]
                card["printings"].append(card_id)
                if "flavor" not in card and base.get("flavorText"):
                    card["flavor"] = clean(base["flavorText"])
            else:
                cards[card_id] = normalize(base, card_id, mark)
                representatives[signature] = card_id

    # Limitless omits these numbered English promos. Four are exact reprints.
    aliases = {p: c for c in cards.values() for p in c["printings"]}
    pikachu = {"svp-190": "H", "svp-225": "I", "mep-93": "J"}
    current = [p for p, mark in pikachu.items() if mark in MARKS]
    if current:
        representative = next((aliases[p] for p in current if p in aliases), None)
        if representative is None:
            # Only use the mechanics of the old printing. Start with the first legal reprint.
            old = next(c for c in json.loads(sources["svp"]) if c["id"] == "svp-101")
            first = current[0]
            representative = cards[first] = normalize(old, first, pikachu[first])
        representative["printings"].extend(p for p in current if p not in representative["printings"])
    if "mep-118" not in aliases and "me6-84" in aliases:
        aliases["me6-84"]["printings"].append("mep-118")
    for number in [213, 214, 215]:
        card_id = f"svp-{number}"
        if card_id not in aliases:
            raw = json.loads(sources[card_id])
            if raw["regulationMark"] in MARKS:
                cards[card_id] = normalize(dex_promo(raw), card_id, raw["regulationMark"])

    complete_descriptions(sources["db.tar.gz"], cards.values(), expansions)
    seen = set()
    for card in cards.values():
        for p in card["printings"]:
            if p in seen:
                raise ValueError(f"Printing belongs to more than one card: {p}")
            seen.add(p)
    return list(split_halves(cards.values())), expansions


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, help="export one JSONL instead of refreshing data/sets/en")
    parser.add_argument(
        "--as-of",
        type=date.fromisoformat,
        default=date.today(),
        help="Date for the new expansion waiting period, e.g. 2026-12-14",
    )
    options = parser.parse_args()
    with TemporaryDirectory() as directory:
        cards, expansions = build(Path(directory), options.as_of)
    data = encode_rows(cards)
    info = {
        "as_of": str(options.as_of),
        "format": "Play! Pokémon Standard",
        "language": "en",
        "regulation_marks": sorted(MARKS),
        "promo_max_numbers": PROMOS,
        "expansions": {k: v["name"] for k, v in expansions.items()},
        "set_codes": {
            **{k: v["ptcgoCode"] for k, v in expansions.items()},
            "sve": "SVE",
            "svp": "SVP",
            "mep": "MEP",
        },
        "cards": len(cards),
        "categories": Counter(c["category"] for c in cards),
        "printings": sum(len(c["printings"]) for c in cards),
        "sha256": sha256(data).hexdigest(),
        "sources": [f"{RAW}/sets/en.json", f"{RAW}/cards/en/", LIMITLESS, DEX, DESCRIPTIONS],
    }
    save_snapshot(ROOT, "en", cards, info, options.out)
    print(json.dumps(info, ensure_ascii=False))


if __name__ == "__main__":
    main()
