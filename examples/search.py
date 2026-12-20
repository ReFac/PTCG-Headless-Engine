"""UCB1 search over complete tournament training decks, with fresh test deals."""

import argparse
import json
import math
from pathlib import Path
import subprocess
import sys

if __package__:
    from .train import ROOT, record_timeouts, release_binary, request
else:
    from train import ROOT, record_timeouts, release_binary, request


def training(region):
    """Use the Rust split to select and validate intact tournament lists."""
    return json.loads(
        subprocess.check_output(
            [release_binary("examples/event_split"), region, "--training"], cwd=ROOT
        )
    )


def origins(region, pool):
    """Follow the checked training order and bind each label to its entire list."""
    folder = ROOT / "data/events" / region
    split = json.loads((folder / "split.json").read_bytes())
    selected = []
    for source, ranks, finals in (
        (ROOT / "data/recent", split["fuzhou_train_ranks"], True),
        (folder, split["train"], False),
    ):
        if not ranks:
            continue
        rows = {
            row["rank"]: row
            for row in map(
                json.loads, (source / "decks.jsonl").read_bytes().splitlines()
            )
        }
        for rank in ranks:
            row = rows[rank]
            deck = (
                json.loads((ROOT / f"decks/fuzhou/{rank:02}.json").read_bytes())
                if finals
                else row["deck"]
            )
            if len(selected) >= len(pool) or pool[len(selected)] != deck:
                raise ValueError(f"registration mismatch at {row['event']} rank {rank}")
            selected.append({k: row[k] for k in ("event", "date", "rank", "archetype")})
    if len(selected) != len(pool):
        raise ValueError("incomplete tournament registration data")
    return selected


def candidates(proc, pool, count, base=None, *, filtered=False):
    """Preserve the original pool indices. A reference never adds a candidate."""
    eligible = []
    for i, deck in enumerate(pool):
        try:
            checked = request(proc, "validate", deck=deck)
        except json.JSONDecodeError:
            raise
        except ValueError:
            if filtered:
                continue
            raise
        if not checked.get("valid") or checked["deck"] != deck:
            raise ValueError(f"training deck {i} changed during validation")
        eligible.append(i)
    if len(eligible) < count:
        raise ValueError(
            f"only {len(eligible)} tournament training decks match this environment"
        )
    if base is not None:
        # Minimum number of individual copies to replace, by rules ID.
        eligible.sort(
            key=lambda i: sum(max(0, n - pool[i].get(k, 0)) for k, n in base.items())
        )
    return eligible[:count], len(eligible)


def evaluate(proc, deck, opponent, seed, pairs, policy, diagnostics):
    score = 0
    for seat in range(2):
        decks = [deck, opponent] if seat == 0 else [opponent, deck]
        s = request(
            proc,
            "batch",
            decks=decks,
            games=pairs,
            seed=seed,
            policies=[policy, policy],
        )
        record_timeouts(diagnostics, s)
        if s["truncated"]:
            raise RuntimeError("step limit reached, aborted evaluation")
        score += s["wins"][seat] + s["draws"] / 2
    return score / (pairs * 2)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--region", choices=["zh-CN", "en"], default="en")
    p.add_argument(
        "--base", type=Path, help="comparison deck for ranking nearby tournament lists"
    )
    p.add_argument(
        "--opponent", type=Path, help="fixed matchup opponent, never added to the pool"
    )
    p.add_argument("--env", type=Path)
    p.add_argument("--cards", type=Path)
    p.add_argument(
        "--policy", choices=["greedy", "trained", "random"], default="greedy"
    )
    p.add_argument("--seed", type=int, default=42)
    p.add_argument(
        "--arms",
        type=int,
        default=12,
        help="number of tournament registrations to compare",
    )
    p.add_argument("--rounds", type=int, default=80)
    p.add_argument("--pairs", type=int, default=10)
    p.add_argument("--holdout", type=int, default=500)
    p.add_argument("--out", type=Path)
    args = p.parse_args()
    if not (2 <= args.arms <= args.rounds and min(args.pairs, args.holdout) > 0):
        p.error("need 2 <= arms <= rounds and positive pairs and holdout")
    out = args.out or ROOT / f".cache/{args.region}-candidate.json"
    command = [release_binary("ptcg-headless"), "serve", args.region]
    if args.env:
        command.extend(["--env", args.env.resolve()])
    if args.cards:
        command.extend(["--cards", args.cards.resolve()])
    pool = training(args.region)
    sources = origins(args.region, pool)
    with subprocess.Popen(
        command,
        cwd=ROOT,
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        text=True,
        encoding="utf-8",
    ) as proc:

        def reference(path):
            return request(proc, "validate", deck=json.loads(path.read_bytes()))["deck"]

        base = reference(args.base) if args.base else None
        indices, eligible = candidates(
            proc, pool, args.arms, base, filtered=bool(args.env or args.cards)
        )
        arms = [pool[i] for i in indices]
        if base is None:
            base = arms[0]
        other = reference(args.opponent) if args.opponent else arms[1]
        n, sums = [0] * len(arms), [0.0] * len(arms)
        diagnostics = {}
        for t in range(args.rounds):

            def bound(i):
                if not n[i]:
                    return math.inf
                return sums[i] / n[i] + math.sqrt(
                    2 * math.log(t + 1) / (n[i] * args.pairs)
                )

            i = max(range(len(arms)), key=bound)
            seed = args.seed + n[i] * args.pairs
            sums[i] += evaluate(
                proc, arms[i], other, seed, args.pairs, args.policy, diagnostics
            )
            n[i] += 1
        # Select by visits. The holdout is used for reporting only.
        best = max(range(len(arms)), key=lambda i: (n[i], sums[i]))
        test_seed = args.seed + args.rounds * args.pairs
        scores = [
            evaluate(proc, d, other, test_seed, args.holdout, args.policy, diagnostics)
            for d in (base, arms[best])
        ]
    out.parent.mkdir(exist_ok=True, parents=True)
    out.write_text(json.dumps(arms[best], indent=2) + "\n", encoding="utf-8")
    changes = {
        k: arms[best].get(k, 0) - base.get(k, 0)
        for k in sorted(base.keys() | arms[best].keys())
        if arms[best].get(k) != base.get(k)
    }
    print(
        json.dumps(
            dict(
                region=args.region,
                source="event_split --training",
                training_count=len(pool),
                eligible_count=eligible,
                training_indices=indices,
                chosen_training_index=indices[best],
                chosen_registration=sources[indices[best]],
                visits=n,
                chosen=best,
                changes=changes,
                test_games_per_deck=args.holdout * 2,
                base_score=scores[0],
                candidate_score=scores[1],
                path=str(out),
                **diagnostics,
            ),
            # Windows pipes can inherit a legacy code page even for Chinese events.
            ensure_ascii=sys.stdout.encoding != "utf-8",
        )
    )


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, subprocess.CalledProcessError) as exc:
        raise SystemExit(str(exc)) from exc
