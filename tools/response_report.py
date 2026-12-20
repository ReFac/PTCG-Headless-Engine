"""Audit the opponent model and paired games against the frozen leaf controller."""

import argparse
from collections import Counter
import json
from math import isfinite, sqrt
from pathlib import Path
from statistics import variance

if __package__:
    from . import model_audit as audit
    from .leaf_report import benchmark
else:
    import model_audit as audit
    from leaf_report import benchmark

ROOT, read, require = audit.ROOT, audit.read, audit.require
RUN = ROOT / "reports/training/response"
MODELS = ROOT / "models/registered"


def check_training(log, region, hashes):
    split = read(ROOT / f"data/events/{region}/split.json")
    train, valid = log["splits"]
    n = split["real_training_total"]
    require(
        log["region"] == region
        and log["teacher_fnv1a64"] == hashes[f"registered/planning-{region}.json"]
        and log["model_fnv1a64"] == hashes[f"registered/rival-{region}.json"]
        and log["training_fnv1a64"] == split["training_fnv1a64"]
        and log["seed"] == 20261218
        and log["epochs"] == 24,
        "wrong student, teacher or training configuration",
    )
    require(
        sorted(train["training_indices"] + valid["training_indices"]) == list(range(n))
        and len(valid["training_indices"]) == (n + 7) // 8,
        "overlap or missing training deck",
    )
    for i, part in enumerate(log["splits"]):
        seed = (0xC9 << 56) | (int(region == "en") << 55) | (i << 48)
        require(
            int(part["seed"]) == seed
            and part["games"] == (2048, 256)[i]
            and 0 <= part["excluded"] < part["games"]
            and min(part["outside"], part["unambiguous"], part["top1"]) >= 0
            and part["top1"] <= part["rows"]
            and part["rows"]
            == part["decisions"] - part["outside"] - part["unambiguous"]
            > 0,
            "wrong training seed or decision counts",
        )
    v = log["validation"]
    require(
        0 <= v["matches"] <= valid["rows"]
        and v["agreement"] == (v["matches"] + valid["unambiguous"]) / valid["decisions"]
        and v["tactical_agreement"]
        == (valid["top1"] + valid["unambiguous"]) / valid["decisions"]
        and isfinite(v["loss"])
        and v["loss"] >= 0,
        "invalid validation metrics",
    )
    return dict(
        training_samples=train["rows"],
        validation_samples=valid["rows"],
        validation=v,
        model_fnv1a64=log["model_fnv1a64"],
    )


def scores(matches):
    """Weight by valid games, clustering swapped seats and stratifying by pool."""
    totals = Counter()
    guard = [0, 0]
    invalid, error = 0, 0.0
    for match in matches:
        games = match["games"]
        paired = audit.score_pairs(games.replace("D", "L"))
        valid = []
        for i, score in enumerate(paired):
            if score is None:
                invalid += 1
            else:
                valid.append(score)
                totals.update(games[2 * i : 2 * i + 2])
        require(len(valid) > 1, "insufficient valid deals")
        error += len(valid) * variance(valid)
        for j, count in zip(range(2), match["guard"], strict=True):
            require(count >= 0, "negative guard count")
            guard[j] += count
    n = sum(totals.values())
    rate = totals["W"] / n
    scheduled = n + 2 * invalid
    return dict(
        wdl=[totals[c] for c in "WDL"],
        scheduled_games=scheduled,
        valid_games=n,
        invalid_pairs=invalid,
        guard=guard,
        win_rate=rate,
        win_rate_if_excluded_pairs_lost=totals["W"] / scheduled,
        approx_ci95=audit.interval(rate, 2 * sqrt(error) / n),
    )


def failure_name(reason):
    if isinstance(reason, str):
        return reason
    [(name, code)] = reason.items()
    return f"{name}({code})"


def evaluate(data, cfg, stage, region, hashes):
    def lookup(name, _region):
        if name.partition("@")[0] == "response":
            return hashes
        return {
            k: v for k, v in hashes.items() if not k.startswith("registered/rival-")
        }

    spec = cfg["stages"][stage]
    require(
        [p.partition("@")[0] for p in spec["policies"]]
        == ["response", "leaf-distilled"],
        "wrong matchup",
    )
    audit.checks(
        data,
        dict(cfg["stages"], datasets=cfg["datasets"]),
        stage,
        region,
        spec["policies"],
        lookup,
    )
    budgets = [int(p.partition("@")[2] or data["search"]) for p in data["policies"]]
    matches = {p["pool"]: p["results"][0] for p in data["pools"]}
    total = scores(matches.values())
    return dict(
        **total,
        budgets=budgets,
        failures=dict(
            Counter(failure_name(f[2]) for m in matches.values() for f in m["failures"])
        ),
        target_met=total["win_rate"] >= cfg["target"],
        by_pool={p: scores([m]) for p, m in matches.items()},
    )


def latency(directory, region, spec, hashes):
    split = read(ROOT / f"data/events/{region}/split.json")
    stats, deals = {}, None
    files = {Path(k).name: v for k, v in hashes.items()}
    for sims in spec["sims"]:
        d = read(directory / f"bench-{sims}-{region}.json")
        require(
            d["region"] == region
            and d["model_fnv1a64"] == files
            and d["training_fnv1a64"] == split["training_fnv1a64"],
            "different latency models or pool",
        )
        current = [
            (p["deal_seed"], p["training_indices"], p["step"], p["choices"])
            for p in d["samples"]
        ]
        require(deals is None or current == deals, "different latency positions")
        deals = current
        stats[str(sims)] = benchmark(
            d,
            dict(positions=spec["positions"], sims=sims),
            split["real_training_total"],
            modes=[
                f"leaf-distilled@{sims}",
                f"response@{sims}",
                f"response@{8 * sims}",
            ],
            search="response",
        )
    return stats


def report(directory=RUN, models=MODELS):
    cfg = read(RUN / "protocol.json")
    require(cfg == read(directory / "protocol.json"), "different protocol")
    require(
        cfg["target"] == 0.60
        and cfg["datasets"] == read(RUN.parent / "leaf/protocol.json")["datasets"],
        "different win threshold or pools",
    )
    result = {}
    transfer = audit.fingerprint((models / "transfer.bin").read_bytes())
    for r in audit.REGIONS:
        hashes = {"registered/transfer.bin": transfer}
        for key in ("planning", "hand", "leaf"):
            path = models / f"{key}-{r}.json"
            hashes["registered/" + path.name] = audit.fingerprint(path.read_bytes())
        frozen = read(RUN.parent / f"leaf/main-{r}.json")["files"][0]
        require(hashes == frozen, "changed frozen leaf model")
        rival = (models / f"rival-{r}.json").read_bytes()
        hashes[f"registered/rival-{r}.json"] = audit.fingerprint(rival)
        net = json.loads(rival)
        require(
            net["format"] == "rival-v1"
            and net["region"] == r
            and list(map(len, net["layers"])) == [97 * 16, 17]
            and all(abs(v) <= 32 for layer in net["layers"] for v in layer),
            "invalid rival weights",
        )
        log = read(directory / f"rival-{r}.json")
        result[r] = {
            "training": check_training(log, r, hashes),
            "benchmark": latency(directory, r, cfg["benchmark"], hashes),
        }
        blocks = set()
        for key, spec in cfg["stages"].items():
            if spec.get("region", r) != r:
                continue
            require(spec["block"] not in blocks, "reused deals")
            blocks.add(spec["block"])
            data = read(directory / f"{key}-{r}.json")
            result[r][key] = evaluate(data, cfg, key, r, hashes)
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path, nargs="?", default=RUN)
    parser.add_argument("--models", type=Path, default=MODELS)
    args = parser.parse_args()
    print(json.dumps(report(args.directory, args.models), indent=2, allow_nan=False))
