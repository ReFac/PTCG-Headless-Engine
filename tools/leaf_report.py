"""Recheck frozen registrations, leaf weights, paired games and raw timing samples."""

import argparse
import json
from math import isclose
from pathlib import Path
from statistics import median

if __package__:
    from . import model_audit as audit
    from .planning_report import registration_scores
else:
    import model_audit as audit
    from planning_report import registration_scores

ROOT, read, require = audit.ROOT, audit.read, audit.require
RUN = ROOT / "reports/training/leaf"
MODELS = ROOT / "models/registered"
MODES = ["legacy", "planning", "distilled"]


def check_splits(data, cfg, count, region):
    require(
        data["region"] == region and data["config"] == cfg,
        "different training configuration",
    )
    a, b = data["splits"]
    require(
        sorted(a["training_indices"] + b["training_indices"]) == list(range(count))
        and len(b["training_indices"]) == (count + 7) // 8,
        "overlap or missing training deck",
    )
    for i, (part, n) in enumerate(
        zip([a, b], [cfg["train_games"], cfg["validation_games"]], strict=True)
    ):
        seed = (0xC7 << 56) | (int(region == "en") << 55) | (i << 48)
        rows = part["turns_per_game"]
        require(
            int(part["seed"]) == seed
            and len(rows) == part["games"] == n
            and min(rows) >= 0
            and rows.count(0) == part["skipped"]
            and sum(rows) == part["samples"] > 0,
            "bad training turn count or seed",
        )
    require(
        len(data["train_mse"]) == cfg["epochs"]
        and all(0 <= v <= 4 for v in data["train_mse"]),
        "invalid training loss",
    )
    for name in MODES:
        scores = data["validation"][name]
        require(
            0 <= scores["teacher_mse"] <= 4
            and 0 <= scores["outcome_mse"] <= 4
            and abs(scores["mean_value"]) <= 1,
            "invalid validation metrics",
        )


def training(directory, models, region, cfg, hashes):
    log = read(directory / f"training-{region}.json")
    verify = read(directory / f"verify-{region}.json")
    split = read(ROOT / f"data/events/{region}/split.json")
    check_splits(log, cfg, split["real_training_total"], region)
    train, valid = log["splits"]
    name = f"leaf-{region}.json"
    net = read(models / name)
    require(
        net["format"] == "planning-leaf-v1"
        and net["region"] == region
        and net["training_fnv1a64"]
        == log["training_fnv1a64"]
        == split["training_fnv1a64"]
        and net["teacher_fnv1a64"]
        == log["teacher_fnv1a64"]
        == hashes[f"planning-{region}.json"]
        and log["leaf_fnv1a64"] == hashes[name],
        "incompatible weights",
    )
    layers = net["layers"]
    require(
        list(map(len, layers)) == [514 * 64, 65 * 32, 33]
        and sum(map(len, layers)) == log["parameters"]
        and all(abs(v) <= 16 for layer in layers for v in layer),
        "bad leaf shape or range",
    )
    require(
        verify["region"] == region
        and verify["checked"] == valid["samples"]
        and 0 <= verify["max_error"] <= 5e-5,
        "failed CPU parity",
    )
    return dict(
        training_samples=train["samples"],
        validation_samples=valid["samples"],
        validation=log["validation"],
        max_error=verify["max_error"],
    )


def benchmark(data, spec, count, *, modes=MODES, search="gumbel-long"):
    n = spec["positions"]
    require(
        data["positions"] == n == len(data["samples"])
        and data["sims"] == spec["sims"]
        and data["modes"] == modes
        and data["search"] == search,
        "wrong benchmark",
    )
    times = [[], [], []]
    diffs = [[0] * 3 for _ in modes]
    previous = 0
    for row in data["samples"]:
        seed = int(row["deal_seed"])
        require(
            seed > previous
            and seed ^ 0x5AC92AB3F35D3164 == int(row["search_seed"])
            and seed >> 55 == ((0xC6 << 1) | int(data["region"] == "en"))
            and len(row["training_indices"]) == 2
            and all(0 <= a < count for a in row["training_indices"]),
            "bad benchmark position",
        )
        previous = seed
        picks = row["decisions"]
        require(
            len(picks) == 3
            and min(picks) >= 0
            and max(picks) < row["choices"]
            and row["choices"] >= 2
            and row["turn"] > 0,
            "invalid choice",
        )
        order = row["order"]
        require(
            len(order) == 3
            and all(
                sorted(q) == [0, 1, 2] for q in [*order, *zip(*order, strict=True)]
            ),
            "unbalanced timing order",
        )
        require(len(row["elapsed_ns"]) == 3, "missing timing round")
        for t in row["elapsed_ns"]:
            require(len(t) == 3 and min(t) > 0, "invalid latency")
            for i, v in enumerate(t):
                times[i].append(v)
        for i, a in enumerate(picks):
            for j, b in enumerate(picks):
                diffs[i][j] += int(a != b)
    require(diffs == data["disagreements"], "different decision counts")
    stats = data["stats"]
    for name, vals in zip(modes, times, strict=True):
        vals.sort()
        k = len(vals)
        expected = dict(
            calls=k,
            mean_us=sum(vals) / k / 1000,
            median_us=median(vals) / 1000,
            p95_us=vals[(95 * k + 99) // 100 - 1] / 1000,
        )
        require(
            all(
                isclose(stats[name][key], v, rel_tol=1e-12)
                for key, v in expected.items()
            ),
            "wrong timings",
        )
    return dict(stats=stats, disagreements=diffs)


def report(directory, models=MODELS):
    cfg = read(RUN / "protocol.json")
    require(cfg == read(directory / "protocol.json"), "different protocol")
    specs = cfg["evaluation"]
    require(len({x["block"] for x in specs.values()}) == len(specs), "reused deals")
    result = {}
    for r in audit.REGIONS:
        sources = [
            f"planning-{r}.json",
            f"hand-{r}.json",
            "transfer.bin",
            f"leaf-{r}.json",
        ]
        hashes = {f: audit.fingerprint((models / f).read_bytes()) for f in sources}
        require(
            all(hashes[f] == audit.digest("registered/" + f) for f in sources[:3]),
            "changed root model",
        )
        section = {"training": training(directory, models, r, cfg["training"], hashes)}
        bench = read(directory / f"bench-{r}.json")
        split = read(ROOT / f"data/events/{r}/split.json")
        require(
            bench["region"] == r
            and bench["training_fnv1a64"] == split["training_fnv1a64"]
            and bench["model_fnv1a64"] == hashes,
            "wrong timed models",
        )
        section["benchmark"] = benchmark(
            bench, cfg["bench"], split["real_training_total"]
        )

        def lookup(name, region, files=hashes):
            if name == "v1":
                return audit.components(name, region)
            return {
                "registered/" + k: v
                for k, v in files.items()
                if name == "leaf-distilled" or not k.startswith("leaf-")
            }

        for key, spec in specs.items():
            if spec.get("region", r) != r:
                continue
            data = read(directory / f"{key}-{r}.json")
            audit.checks(
                data,
                dict(specs, datasets=cfg["datasets"]),
                key,
                r,
                spec["policies"],
                lookup,
            )
            section[key] = audit.summary(data)
            if key == "zero":
                for pool in data["pools"]:
                    games = {m["games"] for m in pool["results"]}
                    require(
                        len(games) == 1
                        and set(audit.score_pairs(games.pop())) == {0.5},
                        "changed no-search policy",
                    )
            if key == "main":
                section[key]["registration_scores"] = registration_scores(data)
        result[r] = section
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path, nargs="?", default=RUN)
    parser.add_argument("--models", type=Path, default=MODELS)
    args = parser.parse_args()
    print(json.dumps(report(args.directory, args.models), indent=2, allow_nan=False))
