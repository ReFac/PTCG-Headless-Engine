"""Audit seat-swapped expert vs regional games. Event labels are used only post hoc."""

import argparse
import json
import math
import subprocess
from collections import Counter, defaultdict
from pathlib import Path
from statistics import fmean, variance

if __package__:
    from .rust_bins import executable
else:
    from rust_bins import executable

ROOT = Path(__file__).resolve().parents[1]
GROUPS = (("zh-CN", "holdout"), ("zh-CN", "novel"), ("en", "event"), ("en", "novel"))
POINT = {"W": 1, "D": 0.5, "L": 0}


def audit(d, lang, split, budget, models):
    def check(ok, field):
        if not ok:
            raise ValueError(f"{lang}-{split}: inconsistent {field}")

    check((d["region"], d["split"]) == (lang, split), "test pool")
    check(
        d["opponent"] == "regional" and d["policy_order"] == ["candidate", "regional"],
        "policies",
    )
    check(
        d["sims"] == d["opponent_sims"] == budget and d["open_decklists"],
        "search conditions",
    )
    c = d["league_components"]
    check(
        isinstance(c, dict)
        and c == d["opponent_league_components"]
        and c.get(f"hand-{lang}.json")
        and c.get("transfer.bin"),
        "components",
    )
    m = (d["model_fnv1a64"], d["opponent_fnv1a64"], c)
    check(
        m[0] and m[1] and m[0] != m[1] and models.setdefault(lang, m) == m,
        "policy fingerprints",
    )

    records = d["records"]
    check(
        len(records) == d["pairs"] > 0
        and len(records) % 2 == 0
        and d["games"] == 2 * len(records),
        "counts",
    )
    pairs = []
    for i, row in enumerate(records):
        a, b = row["decks"]
        check(
            (a == b) == (i % 2 == 0)
            and all(str(v) in d["deck_fnv1a64"] for v in (a, b)),
            f"pair {i} decks",
        )
        results = [g["result"] for g in row["games"]]
        check(len(results) == 2, f"pair {i} seats")
        # Discard both seats from the point estimate when either game is invalid.
        pairs.append(results if all(r in ("W", "D", "L") for r in results) else None)
    for key, rows in (
        ("summary", pairs),
        ("mirror", pairs[::2]),
        ("distinct", pairs[1::2]),
    ):
        valid = [p for p in rows if p]
        stats = d[key]
        w, drew, lost = (sum(p.count(r) for p in valid) for r in "WDL")
        n = len(valid) * 2
        expected = dict(
            wins=w,
            draws=drew,
            losses=lost,
            valid_games=n,
            invalid_pairs=len(rows) - len(valid),
            wins_by_seat=[sum(p[i] == "W" for p in valid) for i in (0, 1)],
            win_rate=w / n if n else None,
            score_rate=(w + drew / 2) / n if n else None,
        )
        check(all(stats[k] == v for k, v in expected.items()), key)
    return pairs


def pair_rate(pair, draw):
    return (pair.count("W") + draw * pair.count("D")) / 2 if pair else None


def estimate(groups, draw):
    return interval([[pair_rate(p, draw) for p in pairs] for pairs in groups])


def interval(groups, lower=0):
    # Each block contains one mirror and one cross-registration deal. The
    # interval covers the scheduled games even when the causes of loss of
    # data are related to the policies. Never split a seat swap.
    low, high, valid = [], [], []
    var = weight2 = 0
    for pairs in groups:
        values = [v if v is not None else lower for v in pairs]
        blocks = [(x + y) / 2 for x, y in zip(values[::2], values[1::2], strict=True)]
        missing = pairs.count(None)
        low.append(fmean(blocks))
        high.append(low[-1] + (1 - lower) * missing / len(pairs))
        if missing < len(pairs):
            valid.append((sum(values) - lower * missing) / (len(pairs) - missing))
        weight2 += 1 / len(blocks)
        if len(blocks) > 1 and not missing:
            var += variance(blocks) / len(blocks)
    n = len(groups)
    radius = (1 - lower) * math.sqrt(math.log(40) * weight2 / 2) / n
    out = dict(
        rate=fmean(valid) if len(valid) == n else None,
        bounds=[fmean(low), fmean(high)],
        ci95=[max(lower, fmean(low) - radius), min(1, fmean(high) + radius)],
    )
    if all(len(p) > 2 and None not in p for p in groups):
        z = 1.96 * math.sqrt(var) / n
        out["normal_ci95"] = [max(lower, out["rate"] - z), min(1, out["rate"] + z)]
    return out


def summary(groups):
    counts = Counter(r for pairs in groups for p in pairs if p for r in p)
    return dict(
        blocks=sum(map(len, groups)) // 2,
        invalid_pairs=sum(p.count(None) for p in groups),
        wins=counts["W"],
        draws=counts["D"],
        losses=counts["L"],
        win=estimate(groups, 0),
        score=estimate(groups, 0.5),
    )


def matched(records, pairs, labels):
    # games[i] controls seat i with the candidate. In games[1-i] the
    # regional policy occupies that very seat with the same opening deal.
    cells = defaultdict(list)
    own = defaultdict(list)
    cross_same = 0
    for row, pair in zip(records, pairs, strict=True):
        if not pair:
            continue
        a, b = row["decks"]
        cross_same += a != b and labels[a] == labels[b]
        for i, rank in enumerate((a, b)):
            us, them = labels[rank], labels[row["decks"][1 - i]]
            observation = (POINT[pair[i]], 1 - POINT[pair[1 - i]])
            cells[us, them].append(observation)
            own[us].append(observation)

    def stats(rows):
        candidate, regional = map(fmean, zip(*rows, strict=True))
        return dict(
            seats=len(rows),
            candidate=candidate,
            regional=regional,
            delta=candidate - regional,
        )

    return dict(
        different_rank_same_type_pairs=cross_same,
        by_type={k: stats(v) for k, v in sorted(own.items())},
        matchups=[
            dict(own=a, opponent=b, **stats(v)) for (a, b), v in sorted(cells.items())
        ],
    )


def verify_control(d, control):
    for key in (
        "seed_start",
        "seed_block",
        "pairs",
        "sims",
        "opponent_sims",
        "timeout_ms",
        "step_limit",
        "deck_fnv1a64",
        "decks_fnv1a64",
        "record_format",
        "opponent_fnv1a64",
        "opponent_league_components",
    ):
        if d[key] != control[key]:
            raise ValueError(f"control differs in {key}")
    if d["model_fnv1a64"] == control["model_fnv1a64"]:
        raise ValueError("control has identical candidate weights")
    for i, (x, y) in enumerate(zip(d["records"], control["records"], strict=True)):
        if x["decks"] != y["decks"]:
            raise ValueError(f"control decks or seats differ at pair {i}")


def comparison(groups):
    # Difference within each seat swap first: pairing precedes estimation
    # of block variance, preserving the covariance of the two runs.
    rows = [
        [(x, y) if x and y else None for x, y in zip(a, b, strict=True)]
        for a, b in groups
    ]

    def metric(draw):
        deltas = [
            [
                pair_rate(p[0], draw) - pair_rate(p[1], draw) if p else None
                for p in group
            ]
            for group in rows
        ]
        stats = interval(deltas, lower=-1)
        stats["delta"] = stats.pop("rate")
        return stats

    return dict(
        blocks=sum(map(len, rows)) // 2,
        invalid_pairs=sum(g.count(None) for g in rows),
        win=metric(0),
        score=metric(0.5),
    )


def event_profiles(directory, binary):
    """Describe held-out registrations only after evaluation, with frozen routers."""
    result = {}
    for pool, region, source in (
        ("zh-CN-holdout", "zh-CN", "fuzhou"),
        ("en-event", "en", "en-event"),
    ):
        d = json.loads((directory / f"{pool}-32.json").read_bytes())
        ranks = sorted(map(int, d["deck_fnv1a64"]))
        files = [ROOT / "decks" / source / f"{rank:02}.json" for rank in ranks]
        matrix = directory / f"matrix-{region}.json"
        rows = subprocess.check_output([binary, "--inspect", matrix, *files])
        entries = {}
        for rank, row in zip(ranks, map(json.loads, rows.splitlines()), strict=True):
            counts = {
                key: sum(c[key] for c in row["cards"].values())
                for key in ("core", "flex", "tech_candidate", "unseen")
            }
            if sum(counts.values()) != 60 or row["region"] != region:
                raise ValueError(f"invalid inspection for {pool} rank {rank}")
            entries[rank] = dict(
                nearest=row["nearest"],
                similarity=row["similarity"],
                max_weight=row["max_weight"],
                weights=row["profile"]["weights"],
                slots=counts,
            )
        result[pool] = dict(
            mean_similarity=fmean(r["similarity"] for r in entries.values()),
            mean_max_weight=fmean(r["max_weight"] for r in entries.values()),
            by_rank=entries,
        )
    return result


def report(directory, budget=32, control=None):
    pools, groups, models = {}, [], {}
    comparisons, control_models = {}, {}
    seeds = set()
    for lang, split in GROUPS:
        key = f"{lang}-{split}"
        d = json.loads((directory / f"{key}-{budget}.json").read_bytes())
        pairs = audit(d, lang, split, budget, models)
        block = range(int(d["seed_start"]), int(d["seed_start"]) + len(pairs))
        if not seeds.isdisjoint(block):
            raise ValueError("overlapping deal seeds")
        seeds.update(block)
        groups.append(pairs)
        pools[key] = summary([pairs])
        if control is not None:
            ref = json.loads((control / f"{key}-{budget}.json").read_bytes())
            ref_pairs = audit(ref, lang, split, budget, control_models)
            verify_control(d, ref)
            comparisons[key] = (pairs, ref_pairs)
        if split != "novel":
            path = ROOT / "data/recent" / ("en" if lang == "en" else "") / "decks.jsonl"
            labels = {
                r["rank"]: r["archetype"]
                for r in map(json.loads, path.read_bytes().splitlines())
            }
            pools[key]["matched"] = matched(d["records"], pairs, labels)
    if len({m[2]["transfer.bin"] for m in models.values()}) != 1:
        raise ValueError("different encoders across regions")
    result = dict(
        budget=budget,
        overall=summary(groups),
        pools=pools,
        fingerprints={
            lang: dict(candidate=a, regional=b, components=c)
            for lang, (a, b, c) in models.items()
        },
        method=(
            "Equal pool weights. Valid pairs for point rates. Bounds assign both seats "
            "of each invalid pair 0 or 1. Hoeffding 95% on independent four-game blocks. "
            "Normal approximation only for complete groups. Matched scores count draws "
            "as half and compare the same registration, seat and deal. Type breakdowns "
            "are descriptive."
        ),
    )
    if control is not None:
        result["comparison"] = dict(
            overall=comparison(comparisons.values()),
            pools={key: comparison([pair]) for key, pair in comparisons.items()},
            control_fnv1a64={lang: m[0] for lang, m in control_models.items()},
            method="Experiment minus control against the same regional opponent. Drop a deal if either pair is invalid and bound its difference by [-1, 1]. Paired normal intervals require complete four-game blocks.",
        )
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--budget", type=int, choices=(0, 32), default=32)
    parser.add_argument(
        "--control", type=Path, help="matched run against the same regional opponent"
    )
    parser.add_argument(
        "--inspect",
        type=executable,
        metavar="BINARY",
        help="write event profiles using the expert_matrix binary instead of game statistics",
    )
    args = parser.parse_args()
    result = (
        event_profiles(args.directory, args.inspect.resolve())
        if args.inspect
        else report(args.directory, args.budget, args.control)
    )
    print(
        json.dumps(
            result,
            ensure_ascii=False,
            allow_nan=False,
            indent=2,
        )
    )
