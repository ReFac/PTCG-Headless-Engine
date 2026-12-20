"""Two independent first-visit Monte Carlo agents driving cardlab over JSONL."""
import argparse
import hashlib
import json
from pathlib import Path
import random
import subprocess
import sys
import warnings

# Keep both `python examples/train.py` and `python -m examples.train` working.
if not __package__:
    sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from tools.rust_bins import ROOT, executable, release_binary


def request(proc, op, **params):
    print(json.dumps(dict(op=op, **params)), file=proc.stdin, flush=True)
    line = proc.stdout.readline()
    if not line:
        raise RuntimeError("cardlab closed its output")
    result = json.loads(line)
    if "error" in result:
        raise ValueError(result["error"])
    return result


def record_timeouts(totals, result):
    """The engine reports cumulative seat counts. Read only the last frame or a batch."""
    count = sum(result.get("ai_timeouts", ()))
    if count:
        warnings.warn("AI timeout fallback used. Check PTCG_AI_TIMEOUT_MS before comparing results.",
                      RuntimeWarning)
        totals["ai_timeout_count"] = totals.get("ai_timeout_count", 0) + count


def keys(obs, cards):
    """Coarse public state and move features. Never learn a transient legal-list index."""
    me = obs["actor"]
    mine, other = obs["boards"][me], obs["boards"][1 - me]
    field = mine["field"]
    active = field[0] if field and not mine["needs_promotion"] else None
    state = [obs["phase"], min(3, len(active["energy"])) if active else -1,
             len(field) > 1, mine["prize_count"] < other["prize_count"],
             any(a["action"] == "attack" for a in obs["actions"])]
    for a in obs["actions"]:
        move = [a["action"]]
        if "card" in a:
            move.append(cards[a["card"]]["id"])
        if "hand" in a:
            move.append(cards[obs["hand"][a["hand"]]]["id"])
        if a["action"] == "resolve":
            # A resolution may refer to the opponent, the deck, or a cost.
            move.extend([obs.get("pending"), a["slot"], a["index"]])
        elif "slot" in a:
            unit = field[a["slot"]]
            move.extend([a["slot"] == 0 and active is not None, cards[unit["stack"][-1]]["id"]])
        if "attack" in a:
            source = other["field"][0] if a["action"] == "copy" else active
            move.extend([cards[source["stack"][-1]]["id"], a["attack"]])
        if "target" in a:
            move.append(a["target"] == 0)
        for attr in ("go_first", "draw"):
            if attr in a:
                move.append(a[attr])
        yield json.dumps(state + move, separators=(",", ":"))


def choose(options, table, rng, epsilon):
    if rng.random() < epsilon:
        return rng.randrange(len(options))

    def score(i):
        count, total = table.get(options[i], (1, 0))
        return total / count, rng.random()

    return max(range(len(options)), key=score)


def episode(proc, decks, cards, model, epsilon):
    seed = (model["seed"] + model["episodes"]) % (1 << 64)
    rng = [random.Random(f"{seed}/{seat}") for seat in range(2)]
    seen = [{}, {}]
    if model.get("opponent"):
        obs = request(proc, "learner_reset", decks=decks, seed=seed,
                      learner=model["learner"], opponent=model["opponent"])
    else:
        obs = request(proc, "reset", decks=decks, seed=seed)
    while not (obs["terminated"] or obs["truncated"]):
        seat = obs["actor"]
        options = list(keys(obs, cards))
        i = choose(options, model["agents"][seat], rng[seat], epsilon)
        seen[seat][options[i]] = None
        obs = request(proc, "step", index=i)
    model["episodes"] += 1
    record_timeouts(model, obs)
    if obs["truncated"]:
        return "truncated"
    for visited, table, reward in zip(seen, model["agents"], obs["reward"]):
        for key in visited:
            entry = table.setdefault(key, [0, 0])
            entry[0] += 1
            entry[1] += reward
    winner = obs["outcome"]["winner"]
    return "draw" if winner is None else ("seat0", "seat1")[winner]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--region", choices=["en", "zh-CN"], default="en")
    parser.add_argument("--decks", type=Path, nargs=2, metavar=("A", "B"),
                        help="two registered tournament lists, default to the first two training registrations")
    parser.add_argument("--episodes", type=int, default=100, help="additional episodes")
    parser.add_argument("--seed", type=int, help="defaults to stored seed or 42")
    parser.add_argument("--epsilon", type=float, default=0.15)
    parser.add_argument("--env", type=Path, help="local JSON experiment profile")
    parser.add_argument("--cards", type=Path, help="local JSONL snapshot")
    parser.add_argument("--opponent", choices=["trained", "greedy", "random"])
    parser.add_argument("--learner", choices=[0, 1], type=int, default=0)
    parser.add_argument("--model", type=Path)
    parser.add_argument("--binary", type=executable, default=release_binary("ptcg-headless"))
    args = parser.parse_args()
    if args.episodes < 1 or not 0 <= args.epsilon <= 1:
        parser.error("episodes must be positive and epsilon must be in [0, 1]")
    if not args.binary.is_file():
        parser.error("build with cargo build --release --bin ptcg-headless --example event_split")
    path = args.model or ROOT / f".cache/{args.region}-mc.json"
    split = executable(args.binary.resolve().parent / "examples/event_split")
    if not split.is_file():
        parser.error("build --example event_split alongside the engine")
    pool = json.loads(subprocess.check_output(
        [split, args.region, "--training"], cwd=ROOT
    ))
    if len(pool) < 2 or pool[0] == pool[1]:
        parser.error("expected two distinct tournament training lists")
    decks = [json.loads(file.read_bytes()) for file in args.decks] if args.decks else pool[:2]
    snapshot = args.cards or ROOT / "data/catalog/manifest.json"
    command = [args.binary.resolve(), "serve", args.region]
    if args.cards:
        command.extend(["--cards", snapshot.resolve()])
    if args.env:
        command.extend(["--env", args.env.resolve()])
    def digest(file):
        return hashlib.sha256(file.read_bytes()).hexdigest()
    meta = dict(version=3, region=args.region, catalog=digest(snapshot), decks=decks,
                env=digest(args.env) if args.env else None, binary=digest(args.binary),
                learner=args.learner, opponent=args.opponent,
                weights=digest(ROOT / "models/battle.json") if args.opponent == "trained" else None)
    model = dict(**meta, seed=42 if args.seed is None else args.seed, agents=[{}, {}], episodes=0)
    if path.exists():
        model = json.loads(path.read_bytes())
        if any(model.get(k) != v for k, v in meta.items()) or args.seed not in (None, model["seed"]):
            parser.error("model version, region, card data, decks or seed changed. Use another --model")
    stats = dict(seat0=0, seat1=0, draw=0, truncated=0)
    previous = model.get("ai_timeout_count", 0)
    with subprocess.Popen(command, cwd=ROOT, text=True,
                          encoding="utf-8", stdin=subprocess.PIPE, stdout=subprocess.PIPE) as proc:
        # Compare rules IDs so that a different printing of the same card is fine.
        for seat, deck in enumerate(decks):
            canonical = request(proc, "validate", deck=deck)["deck"]
            if canonical not in pool:
                parser.error(f"seat {seat} is outside the {args.region} tournament training split")
        cards = request(proc, "pool")["cards"]
        for _ in range(args.episodes):
            stats[episode(proc, decks, cards, model, args.epsilon)] += 1
    path.parent.mkdir(parents=True, exist_ok=True)
    temp = path.with_suffix(path.suffix + ".tmp")
    temp.write_text(json.dumps(model, ensure_ascii=False), encoding="utf-8")
    temp.replace(path)
    report = dict(run=stats, total_episodes=model["episodes"], model=str(path))
    if model.get("ai_timeout_count", 0) > previous:
        report["ai_timeout_count"] = model["ai_timeout_count"] - previous
    print(json.dumps(report))


if __name__ == "__main__":
    main()
