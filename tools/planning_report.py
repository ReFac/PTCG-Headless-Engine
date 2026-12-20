"""Validate two-stage training and paired planning ablations without PyTorch."""

import argparse
from functools import lru_cache
import json
from pathlib import Path
from statistics import fmean

if __package__:
    from . import model_audit as audit
else:
    import model_audit as audit

ROOT = audit.ROOT
RUN = ROOT / "reports/training/planning"
MODELS = ROOT / "models/registered"
read, require = audit.read, audit.require


def check_rounds(log, field, cfg):
    region = field["region"]
    reps = [r["training_index"] for r in field["representatives"]]
    n = field["training_decks"]
    count = cfg["games"]
    stages = ["general"] * cfg["general"] + ["specialist"] * cfg["specialist"]
    require(
        log["representatives"] == reps
        and len(set(reps)) == 8
        and set(reps) <= set(range(n))
        and log["region"] == region
        and log["games_per_round"] == count
        and log["seed"] == cfg["seed"]
        and log["opponent_order"]
        == ["current", "history", "league", "event", "transfer"]
        and len(log["rounds"]) == len(stages),
        "wrong curriculum",
    )
    largest_error = 0
    rows = 0
    opponents = [0] * 5
    for i, (stage, r) in enumerate(zip(stages, log["rounds"], strict=True)):
        stats = r["stats"]
        iteration = cfg["offset"] + i
        seed = (0xDF << 56) | (int(region == "en") << 55) | (iteration << 32)
        require(
            r["stage"] == stage
            and 0 <= r["history"] <= i
            and r["iteration"] == iteration
            and int(stats["seed"]) == seed
            and stats["training_fnv1a64"] == field["training_fnv1a64"]
            and stats["region"] == region,
            "wrong round or seed",
        )
        counts = stats["learner_opponent_counts"]
        rivals = stats["opponent_ldw"]
        require(
            not stats["truncated"]
            and not stats["guard"]
            and len(counts) == n
            and len(rivals) == 5
            and all(len(x) == 2 and min(x) >= 0 for x in counts)
            and all(len(x) == 3 and min(x) >= 0 for x in rivals)
            and [sum(side) for side in zip(*counts)] == [count, count]
            and [sum(side) for side in zip(*rivals)] == stats["loss_draw_win"]
            and sum(stats["loss_draw_win"]) == count,
            "bad rollout counts",
        )
        for j, (a, _) in enumerate(counts):
            if stage == "general":
                require(
                    count // n <= a <= -(-count // n), "incomplete general rotation"
                )
            else:
                require(a == (count // 8 if j in reps else 0), "wrong specialist list")
        for j, ldw in enumerate(rivals):
            require(
                count // 5 <= sum(ldw) <= -(-count // 5), "unbalanced rival schedule"
            )
            opponents[j] += sum(ldw)
        errors = r["max_value_logp_error"]
        require(
            r["rows"] == stats["examples"] > 0
            and len(errors) == 2
            and all(0 <= x < 5e-4 for x in errors),
            "runtime parity failed",
        )
        largest_error = max(largest_error, *errors)
        rows += r["rows"]
    return dict(
        games=count * len(stages),
        decisions=rows,
        max_error=largest_error,
        opponents=dict(zip(log["opponent_order"], opponents, strict=True)),
    )


def training(directory, models, region, cfg):
    log = read(directory / f"training-{region}.json")
    path = directory / f"field-{region}.json"
    field = read(path)
    split = read(ROOT / f"data/events/{region}/split.json")
    parent = f"event-{region}.json"
    base = read(MODELS / parent)
    expected = {
        k.removeprefix("registered/"): v
        for k, v in audit.components("real-event", region).items()
    }
    require(
        region == field["region"]
        and not field["custom_weights"]
        and not field["excluded_pairs"]
        and field["model_fnv1a64"] == expected
        and field["controller"] == log["parent"] == parent
        and field["training_decks"] == split["real_training_total"]
        and log["field_fnv1a64"] == audit.fingerprint(path.read_bytes())
        and log["parent_fnv1a64"] == expected[parent]
        and log["registered"] == base["registered"]
        and field["training_fnv1a64"]
        == split["training_fnv1a64"]
        == log["registered"]["training_fnv1a64"],
        "wrong field or parent",
    )
    heads = []
    for stage, name in (("general", "general"), ("specialist", "planning")):
        file = models / f"{name}-{region}.json"
        require(
            log[stage + "_fnv1a64"] == audit.fingerprint(file.read_bytes()),
            "wrong trained checkpoint",
        )
        model = read(file)
        require(
            model["format"] == "league-planning-v1"
            and all(
                model[k] == base[k]
                for k in ("registered", "layers", "region", "experts")
            ),
            "modified frozen weights",
        )
        heads.append(model["planning"])
    a, b = heads
    require(
        a["positions"] == b["positions"]
        and a["layers"][:-1] == b["layers"][:-1]
        and not any(a["layers"][-1])
        and any(b["layers"][-1])
        and len(b["layers"][-1]) == log["specialist_parameters"]
        and len(a["positions"]) + sum(map(len, a["layers"][:-1]))
        == log["general_parameters"],
        "unexpected specialist update",
    )
    return check_rounds(log, field, cfg)


def registration_scores(data):
    """Show dependence on opponent registrations for the first two policies.

    After the seat swap the second deck belongs to the first policy. Keep
    both games of each deal together, including for leave-one-rank-out scores.
    """
    breakdown = {}
    for pool in data["pools"]:
        match = pool["results"][0]
        require(match["players"] == [0, 1], "unexpected focal matchup")
        pairs = audit.score_pairs(match["games"])
        by_opponent = {}
        valid = []
        for i, ((a, b), score) in enumerate(zip(pool["deals"], pairs, strict=True)):
            if score is None:
                continue
            valid.append((a, b, score))
            for opponent, game in zip(
                (b, a), match["games"][2 * i : 2 * i + 2], strict=True
            ):
                record = by_opponent.setdefault(str(opponent), [0, 0, 0])
                record["WDL".index(game)] += 1
        excluded = [
            fmean(x for a, b, x in valid if rank not in (a, b))
            for rank in map(int, by_opponent)
        ]
        breakdown[pool["pool"]] = dict(
            mirror=fmean(x for a, b, x in valid if a == b),
            cross=fmean(x for a, b, x in valid if a != b),
            leave_one_registration_out=[min(excluded), max(excluded)],
            wdl_by_opposing_rank=by_opponent,
        )
    return dict(policies=data["policies"][:2], pools=breakdown)


def report(directory, models=MODELS):
    cfg = read(RUN / "protocol.json")
    require(read(directory / "protocol.json") == cfg, "changed evaluation protocol")
    specs = cfg["evaluation"]
    require(
        len({s["block"] for s in specs.values()}) == len(specs),
        "reused evaluation seed",
    )

    @lru_cache(maxsize=None)
    def component(name):
        return audit.fingerprint((models / name).read_bytes())

    def lookup(name, region):
        if name != "planning" and not name.startswith("plan-"):
            return audit.components(name, region)
        tag = "general" if name == "plan-general" else "planning"
        return {
            "registered/" + f: component(f)
            for f in [f"{tag}-{region}.json", "transfer.bin", f"hand-{region}.json"]
        }

    result = {}
    for region in audit.REGIONS:
        result[region] = {
            "training": training(directory, models, region, cfg["training"])
        }
        for mode, spec in specs.items():
            if spec.get("region", region) != region:
                continue
            data = read(directory / f"{mode}-{region}.json")
            names = [
                cfg["historical"][region] if n == "historical" else n
                for n in spec["policies"]
            ]
            audit.checks(
                data, dict(specs, datasets=cfg["datasets"]), mode, region, names, lookup
            )
            result[region][mode] = audit.summary(data)
            if names[-1] == "v1":
                win_pairs = [
                    [audit.score_pairs(p["results"][0]["games"].replace("D", "L"))]
                    for p in data["pools"]
                ]
                result[region][mode]["wins_against_v1"] = audit.describe(win_pairs)
            if mode in ("main", "long"):
                result[region][mode]["registration_scores"] = registration_scores(data)
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path, nargs="?", default=RUN)
    parser.add_argument("--models", type=Path, default=MODELS)
    args = parser.parse_args()
    print(json.dumps(report(args.directory, args.models), indent=2, allow_nan=False))
