"""Validate archived round robins and rank controllers on matched tournament deals."""

import argparse
from collections import Counter
from functools import lru_cache
from itertools import combinations
import json
from math import sqrt
from pathlib import Path
from statistics import fmean, variance

if __package__:
    from .card_sets import fingerprint
else:
    from card_sets import fingerprint

ROOT = Path(__file__).resolve().parents[1]
RUN = ROOT / "reports/training/model-audit"
REGIONS = ("zh-CN", "en")
CORE = (
    "master",
    "transfer",
    "league",
    "regional",
    "experts",
    "event",
    "real-transfer",
    "real-league",
    "real-event",
)
REAL = CORE[-3:]
PREFIX = {
    ("zh-CN", "holdout"): 0xF4,
    ("en", "event"): 0xF6,
    ("zh-CN", "siblings"): 0xF7,
    ("en", "siblings"): 0xF8,
}
SWAP = str.maketrans("WL", "LW")


def read(path):
    return json.loads(path.read_bytes())


def require(ok, msg):
    if not ok:
        raise ValueError(msg)


@lru_cache(maxsize=None)
def digest(name):
    return fingerprint((ROOT / "models" / name).read_bytes())


def components(name, region):
    name = name.split("@")[0]
    base = "registered/" if name.startswith("real-") else ""
    tag = name.removeprefix("real-")
    if tag in ("master", "transfer"):
        paths = [base + tag + ".bin"]
    elif name in ("zero", "zero-latest", "battle", "v1"):
        paths = ["neural.json" if name == "v1" else name + ".json"]
    else:
        suffix = "" if name in ("league", "specialist-17") else "-" + region
        file = "league" if name == "regional" else tag
        paths = [
            base + file + suffix + ".json",
            base + "transfer.bin",
            base + "hand" + suffix + ".json",
        ]
    return {path: digest(path) for path in paths}


def checks(data, cfg, mode, region, expected=None, component_lookup=components):
    names = data["policies"]
    if expected is None:
        expected = ["battle", "zero", "zero-latest", *CORE]
        if region == "zh-CN":
            expected.extend(["v1", "specialist-17"])
    require(names == expected and data["region"] == region, "wrong competitors")
    require(
        data["files"] == [component_lookup(n, region) for n in names],
        "wrong model or parent",
    )
    stage = cfg[mode]
    n = stage["pairs_per_pool"]
    block = stage["block"]
    require(
        (data["block"], data["search"], data["pairs_per_pool"])
        == (block, stage["sims"], n),
        "wrong stage",
    )
    require(
        data["timeout_ms"] == 10000 and data["step_limit"] == 1024, "different limits"
    )
    require(
        [p["pool"] for p in data["pools"]] == cfg["datasets"][region], "missing pool"
    )
    for pool in data["pools"]:
        tag = pool["pool"]
        archive = read(ROOT / f"reports/training/registered/{region}-{tag}-32.json")
        require(
            pool["decks_fnv1a64"] == archive["decks_fnv1a64"],
            "different tournament lists",
        )
        ranks = set(map(int, archive["deck_fnv1a64"]))
        require(
            int(pool["seed_start"]) == (PREFIX[region, tag] << 56) | (block << 32),
            "wrong seed",
        )
        require(len(pool["deals"]) == n and n % 2 == 0, "wrong deal count")
        for k, (a, b) in enumerate(pool["deals"]):
            require(
                a in ranks and b in ranks and (a != b) == bool(k % 2),
                "wrong registration or stratum",
            )
        for k in range(0, n, len(ranks)):
            cycle = pool["deals"][k : k + len(ranks)]
            require(len({a for a, b in cycle}) == len(cycle), "duplicate rank in cycle")
        expected_pairs = list(combinations(range(len(names)), 2))
        require(
            [tuple(m["players"]) for m in pool["results"]] == expected_pairs,
            "missing or repeated matchup",
        )
        for match in pool["results"]:
            g = match["games"]
            require(len(g) == 2 * n and set(g) <= set("WDLX"), "invalid results")
            failed = [divmod(i, 2) for i, v in enumerate(g) if v == "X"]
            require(
                failed == [(i, j) for i, j, f in match["failures"]],
                "unexplained invalid games",
            )


def score_pairs(games):
    """Drop an entire seed, even if only one seat failed."""
    return [
        None
        if "X" in (pair := games[i : i + 2])
        else (pair.count("W") + 0.5 * pair.count("D")) / 2
        for i in range(0, len(games), 2)
    ]


def interval(mean, se):
    return [max(0.0, mean - 1.96 * se), min(1.0, mean + 1.96 * se)]


def describe(arrays):
    # Each array entry is a seat-swap pair. For each opponent / pool,
    # center scores and reweight for missing seeds before combining opponents.
    # The columns are the SAME deals across all pairings, not independent games.
    scores, errors, missing_bounds = [], [], []
    for group in arrays:
        residuals = []
        estimates = []
        for row in group:
            valid = [x for x in row if x is not None]
            require(len(valid) > 1, "insufficient valid deals")
            mean = fmean(valid)
            estimates.append(mean)
            residuals.append(
                [0 if x is None else (x - mean) * len(row) / len(valid) for x in row]
            )
            missing_bounds.append(
                (sum(valid) / len(row), (sum(valid) + len(row) - len(valid)) / len(row))
            )
        scores.append(fmean(estimates))
        clusters = list(map(fmean, zip(*residuals, strict=True)))
        errors.append(variance(clusters) / len(clusters))
    overall = fmean(scores)
    return dict(
        score=overall,
        by_pool=scores,
        approx_ci95=interval(overall, sqrt(sum(errors)) / len(scores)),
        missing_bounds=list(map(fmean, zip(*missing_bounds))),
    )


def summary(data):
    names = data["policies"]
    games = {}
    failures = Counter()
    guards = Counter()
    for k, p in enumerate(data["pools"]):
        for m in p["results"]:
            i, j = m["players"]
            a, b = names[i], names[j]
            games[k, a, b] = m["games"]
            games[k, b, a] = m["games"].translate(SWAP)
            for _, _, f in m["failures"]:
                failures[str(f)] += 1
            for key, n in zip((a, b), m["guard"], strict=True):
                guards[key] += n
    paired = {key: score_pairs(g) for key, g in games.items()}

    def stats(a, others):
        subset = [[(k, a, b) for b in others if b != a] for k in (0, 1)]
        result = describe([[paired[key] for key in group] for group in subset])
        counts = Counter()
        for group in subset:
            for key in group:
                for i, x in enumerate(paired[key]):
                    if x is None:
                        counts["invalid"] += 1
                    else:
                        counts.update(games[key][2 * i : 2 * i + 2])
        result.update(wdl=[counts[ch] for ch in "WDL"], invalid_pairs=counts["invalid"])
        return result

    table = {name: stats(name, names) for name in names}
    ranking = sorted(names, key=lambda n: -table[n]["score"])
    matrix = {a: {b: stats(a, [b]) for b in names if b != a} for a in names}
    if set(CORE) <= set(names):
        for name in CORE:
            table[name]["core_only"] = stats(name, CORE)["score"]
        for name in REAL:
            table[name]["real_only"] = stats(name, REAL)["score"]
    return dict(
        ranking=ranking,
        table=table,
        matrix=matrix,
        guard=guards,
        failures=failures,
        scheduled=len(names) * (len(names) - 1) * data["pairs_per_pool"] * 2,
        invalid_pairs=sum(r["invalid_pairs"] for r in table.values()) // 2,
    )


def lineage(lang, order):
    pure = next(n for n in order if n in REAL)
    other = next(n for n in order if n not in REAL)
    names = [pure, other]
    if lang == "zh-CN" and "v1" not in names:
        names.append("v1")
    return names


def report(path):
    cfg = read(path / "protocol.json")
    require(
        len(
            {
                cfg[k]["block"]
                for k in ("raw", "main", "confirm", "budgets", "lineage", "deep")
            }
        )
        == 6,
        "overlapping blocks",
    )
    results = {}
    for region in REGIONS:
        results[region] = {}
        for mode in ("raw", "main", "confirm", "budgets", "lineage", "deep"):
            data = read(path / f"{region}-{mode}.json")
            head = results[region]["main"]["ranking"][:2] if mode == "confirm" else None
            if mode == "budgets":
                leader = results[region]["main"]["ranking"][0]
                head = [f"{leader}@{n}" for n in cfg[mode]["budgets"]]
            if mode in ("lineage", "deep"):
                head = lineage(region, results[region]["main"]["ranking"])
                if mode == "deep":
                    head = head[:2]
            checks(data, cfg, mode, region, head)
            results[region][mode] = summary(data)
    return results


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("directory", type=Path, nargs="?", default=RUN)
    selector = p.add_mutually_exclusive_group()
    selector.add_argument("--finalists", choices=REGIONS)
    selector.add_argument("--lineage", choices=REGIONS)
    args = p.parse_args()
    if args.finalists or args.lineage:
        lang = args.finalists or args.lineage
        data = read(args.directory / f"{lang}-main.json")
        checks(data, read(args.directory / "protocol.json"), "main", lang)
        order = summary(data)["ranking"]
        print(*(lineage(lang, order) if args.lineage else order[:2]))
    else:
        print(json.dumps(report(args.directory), indent=2, allow_nan=False))
