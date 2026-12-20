"""Compare two sets of expert policies against identical regional opponents."""

import argparse
import json
from collections import Counter
from pathlib import Path

if __package__:
    from . import expert_report as er
else:
    import expert_report as er

SIBLINGS = (("zh-CN", "siblings"), ("en", "siblings"))
REGISTERED = (("zh-CN", "holdout"), ("en", "event"))


def diagnostics(d):
    """Count individual failures, including both seats of a failed pair."""
    bad = Counter()
    guards = [0, 0]
    for pair in d["records"]:
        for game in pair["games"]:
            for i, n in enumerate(game["guard"]):
                guards[i] += n
            result = game["result"]
            if result in ("W", "D", "L"):
                continue
            if isinstance(result, dict):
                ((kind, value),) = result.items()
                if kind == "Invalid":
                    value = "".join(word.title() for word in value.split("_"))
                elif kind not in ("Timeout", "Illegal") or value not in (0, 1):
                    raise ValueError("unexpected failure")
                result = f"{kind}({value})"
            elif result not in ("StepLimit", "Inventory"):
                raise ValueError("unexpected finish")
            bad[result] += 1
    if (
        bad != d["summary"]["anomalies"]
        or guards != d["summary"]["guard_interventions"]
    ):
        raise ValueError("inconsistent anomalies or guard counts")
    return bad, guards


def stratum(groups, index):
    # The shared estimator expects two deals per block. For each stratum a
    # block is one deal. Feed that deal into both halves of its block so the
    # block mean, effective sample count, variance and missing fraction agree.
    selected = [
        tuple([p for p in arm[index::2] for _ in range(2)] for arm in group)
        for group in groups
    ]
    stats = er.comparison(selected)
    stats["invalid_pairs"] //= 2
    return stats


def aggregate(groups):
    current, previous = zip(*groups, strict=True)
    return dict(
        candidate=er.summary(current),
        previous=er.summary(previous),
        comparison=er.comparison(groups),
        mirror=stratum(groups, 0),
        distinct=stratum(groups, 1),
    )


def protocol(directory, previous, siblings):
    """A second training seed can inherit its protocol from the shared run."""
    for root in (directory, previous.parent):
        path = root / "protocol.json"
        if not path.exists():
            continue
        cfg = json.loads(path.read_bytes())
        if "old_candidate" not in cfg:
            continue
        independent = cfg.get("independent_candidate_components", False)
        if type(independent) is not bool:
            raise ValueError("expected boolean independent_candidate_components")
        if siblings:
            return cfg, SIBLINGS, independent
        keys = cfg["primary"]["pools"]
        for groups in (REGISTERED, er.GROUPS):
            if sorted(keys) == sorted(f"{lang}-{pool}" for lang, pool in groups):
                return cfg, groups, independent
        raise ValueError("unsupported protocol pools")
    return None, SIBLINGS if siblings else er.GROUPS, False


def check_protocol(cfg, budget, pools, block, timeout, siblings):
    if cfg is None:
        return
    modes = ("siblings",) if siblings else ("primary", "secondary")
    plans = [cfg[k] for k in modes if cfg.get(k, {}).get("sims_both") == budget]
    if (
        len(plans) != 1
        or cfg["opponent"] != "regional"
        or cfg["timeout_ms"] != timeout
        or plans[0]["block"] != block
        or sorted(plans[0].get("pools", cfg[modes[0]]["pools"])) != sorted(pools)
        or any(len(a) != plans[0]["pairs_per_pool"] for a, _ in pools.values())
    ):
        raise ValueError("evaluation disagrees with protocol")


def check_registered_models(models, directory, cfg):
    """Pin the old policy and the regional opponent to the preceding experiment."""
    archive = er.ROOT / "reports/training/events/summary-32.json"
    old = json.loads(archive.read_bytes())["fingerprints"]
    for lang, (actor, opponent, components) in models["candidate"].items():
        frozen = old[lang]
        if models["previous"][lang] != (
            frozen["candidate"],
            frozen["regional"],
            frozen["components"],
        ):
            raise ValueError(f"{lang}: previous or regional weights changed")
        if set(components) != set(frozen["components"]):
            raise ValueError(f"{lang}: unexpected candidate components")
        # Siblings and zero-search trials must use the same checkpoint as the
        # primary when its reports are present. A different seed has its own directory.
        split = dict(REGISTERED)[lang]
        main = directory / f"{lang}-{split}-{cfg['primary']['sims_both']}.json"
        if main.exists():
            d = json.loads(main.read_bytes())
            if (actor, opponent, components, frozen["components"]) != (
                d["model_fnv1a64"],
                d["opponent_fnv1a64"],
                d["league_components"],
                d["opponent_league_components"],
            ):
                raise ValueError(f"{lang}: weights differ from primary evaluation")


def report(directory, budget=32, previous=None, siblings=False):
    arms = {"candidate": directory, "previous": previous or directory / "previous"}
    cfg, groups, independent = protocol(directory, arms["previous"], siblings)
    models = {arm: {} for arm in arms}
    failures = {arm: Counter() for arm in arms}
    guards = {arm: [0, 0] for arm in arms}
    pools, seeds, conditions = {}, set(), set()
    for lang, split in groups:
        key = f"{lang}-{split}"
        source, data = [], []
        for arm, folder in arms.items():
            d = json.loads((folder / f"{key}-{budget}.json").read_bytes())
            # The shared auditor assumes a single component set per game.
            # Validate the candidate set here. verify_control checks the actual
            # opponent against the previous arm using the unmodified records.
            check = d
            if independent and arm == "candidate":
                check = dict(d, opponent_league_components=d["league_components"])
            data.append(er.audit(check, lang, split, budget, models[arm]))
            source.append(d)
            bad, counts = diagnostics(d)
            failures[arm].update(bad)
            for i, n in enumerate(counts):
                guards[arm][i] += n
        er.verify_control(*source)
        d = source[0]
        conditions.add((d["seed_block"], d["timeout_ms"], d["step_limit"]))
        start = int(d["seed_start"])
        block = range(start, start + d["pairs"])
        if not seeds.isdisjoint(block):
            raise ValueError("overlapping deal seeds")
        seeds.update(block)
        pools[key] = tuple(data)
    if len(conditions) != 1:
        raise ValueError("mixed seed blocks, timeouts or step limits")
    if len({m[2]["transfer.bin"] for m in models["candidate"].values()}) != 1:
        raise ValueError("different encoders across regions")
    block, timeout, limit = conditions.pop()
    check_protocol(cfg, budget, pools, block, timeout, siblings)
    if independent:
        check_registered_models(models, directory, cfg)
    return dict(
        budget=budget,
        seed_block=block,
        timeout_ms=timeout,
        step_limit=limit,
        overall=aggregate(list(pools.values())),
        regions={
            lang: aggregate([v for k, v in pools.items() if k.startswith(lang + "-")])
            for lang in models["candidate"]
        },
        pools={k: aggregate([v]) for k, v in pools.items()},
        diagnostics={
            arm: dict(
                anomalies=failures[arm],
                timeouts=[failures[arm][f"Timeout({i})"] for i in range(2)],
                guard_interventions=guards[arm],
            )
            for arm in arms
        },
        fingerprints={
            lang: dict(
                candidate=a,
                previous=models["previous"][lang][0],
                regional=b,
                components=models["previous"][lang][2],
                **({"candidate_components": c} if independent else {}),
            )
            for lang, (a, b, c) in models["candidate"].items()
        },
        method=(
            "Pool weights are equal. Counts are raw, rates use each policy's valid pairs. "
            "Comparison is candidate minus previous vs regional on jointly valid deals. "
            "Mirror and distinct refer to registration IDs. Blocks keep swapped seats together "
            "and combine adjacent mirror and distinct deals for the combined rate. "
            "Hoeffding 95% intervals bound missing differences by [-1, 1]. "
            "Paired normal intervals require complete blocks. Diagnostic arrays list the "
            "tested policy first and regional second."
        ),
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--budget", type=int, default=32)
    parser.add_argument("--previous", type=Path, help="shared previous-policy reports")
    parser.add_argument(
        "--siblings",
        action="store_true",
        help="only evaluate held-out registrations with similar cores",
    )
    args = parser.parse_args()
    result = report(args.directory, args.budget, args.previous, args.siblings)
    print(json.dumps(result, indent=2, allow_nan=False))
