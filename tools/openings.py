"""Measure 7-card starts and 6 face-down prizes of 60-card tournament decks."""
import argparse
import csv
import json
import random
from collections import Counter
from math import comb
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
META = ("tournament_id", "event", "date", "rank", "slot", "deck_id", "archetype")


def population(cards):
    """A singleton is the only copy of a name, irrespective of its printing."""
    names = Counter()
    for c in cards:
        if type(c["count"]) is not int or not 1 <= c["count"] <= 60:
            raise ValueError(f"invalid count on {c['id']}")
        names[c["name"]] += c["count"]
    if sum(names.values()) != 60:
        raise ValueError("expected exactly 60 cards")
    pool = []
    for c in cards:
        basic = c["kind"] == "Pokemon" and "Basic" in c["tags"]
        energy = c["kind"] == "Basic Energy"
        pool.extend([(basic, energy, names[c["name"]] == 1)] * c["count"])
    if not any(b for b, _, _ in pool):
        raise ValueError("no Basic Pokémon. Check card tags before simulating")
    return pool


def exact(b, e):
    """Unconditional mulligans and valid-hand conditional probabilities."""
    total = comb(60, 7)
    invalid = comb(60 - b, 7)
    valid = total - invalid
    no_energy = comb(60 - e, 7) - comb(60 - b - e, 7)
    one_basic = b * comb(60 - b, 6)
    one_basic_no_energy = b * comb(60 - b - e, 6)
    mean_hand_basics = 7 * b * total / (60 * valid)
    return {
        "p_mulligan": invalid / total,
        "mean_redraws": invalid / valid,
        "p_basic_energy": (valid - no_energy) / valid,
        "p_bench": (valid - one_basic) / valid,
        "p_energy_and_bench": (valid - one_basic - no_energy + one_basic_no_energy) / valid,
        "mean_prized_basics": max(0.0, (b - mean_hand_basics) * 6 / 53),
    }


def simulate(pool, samples, rng):
    """Reject hands without Basics. A fresh 13-card prefix is drawn on each attempt."""
    first_failures = redraws = energy = bench = both = prize_basics = prize_singletons = 0
    sample = rng.sample
    for _ in range(samples):
        first = True
        while True:
            top = sample(pool, 13)
            starters = energies = 0
            for basic, basic_energy, _single in top[:7]:
                starters += basic
                energies += basic_energy
            if starters:
                break
            first_failures += first
            first = False
            redraws += 1
        energy += energies > 0
        bench += starters >= 2
        both += starters >= 2 and energies > 0
        prized_single = False
        for basic, _energy, single in top[7:]:
            prize_basics += basic
            prized_single |= single
        prize_singletons += prized_single
    return {
        "mc_p_mulligan": first_failures / samples,
        "mc_mean_redraws": redraws / samples,
        "mc_p_basic_energy": energy / samples,
        "mc_p_bench": bench / samples,
        "mc_p_energy_and_bench": both / samples,
        "mc_mean_prized_basics": prize_basics / samples,
        "mc_p_prized_singleton": prize_singletons / samples,
    }


def measure(deck, samples, seed):
    row = {key: deck[key] for key in META}
    pool = population(deck["cards"])
    b = sum(x[0] for x in pool)
    e = sum(x[1] for x in pool)
    # Stable independent stream per entry, even if new tournaments are inserted.
    identity = (seed, deck["tournament_id"], deck["rank"], deck["slot"], deck["deck_id"])
    rng = random.Random(json.dumps(identity))
    row.update(seed=seed, samples=samples, basics=b, basic_energy=e, singletons=sum(x[2] for x in pool))
    row.update(exact(b, e))
    row.update(simulate(pool, samples, rng))
    return {k: round(v, 8) if isinstance(v, float) else v for k, v in row.items()}


def write_report(source, output, samples=5000, seed=42):
    if samples < 5000:
        raise ValueError("at least 5000 valid starts per deck are required for the report")
    if source.resolve() == output.resolve():
        raise ValueError("input and output must be different files")
    entries = [json.loads(s) for s in source.read_text(encoding="utf-8").splitlines() if s.strip()]
    if not entries:
        raise ValueError("no tournament entries")
    rows = []
    for entry in entries:
        try:
            rows.append(measure(entry, samples, seed))
        except (KeyError, ValueError) as exc:
            raise ValueError(f"deck {entry.get('deck_id')}: {exc}") from exc
    output.parent.mkdir(exist_ok=True, parents=True)
    temp = output.with_suffix(output.suffix + ".tmp")
    with temp.open("w", encoding="utf-8", newline="") as stream:
        writer = csv.DictWriter(stream, fieldnames=list(rows[0]), lineterminator="\n")
        writer.writeheader()
        writer.writerows(rows)
    temp.replace(output)
    return len(entries)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--input", type=Path, default=ROOT / "data/recent/decks.jsonl")
    parser.add_argument("--output", type=Path, default=ROOT / "reports/fuzhou/openings.csv")
    parser.add_argument("--samples", type=int, default=5000, help="valid starts per deck (min 5000)")
    parser.add_argument("--seed", type=int, default=42)
    args = parser.parse_args()
    try:
        count = write_report(args.input, args.output, args.samples, args.seed)
    except (ValueError, OSError) as exc:
        parser.error(str(exc))
    print(json.dumps(dict(entries=count, valid_starts=count * args.samples, output=str(args.output))))


if __name__ == "__main__":
    main()
