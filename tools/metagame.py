"""Score deck proposals against a weighted local Fuzhou field using cardlab serve."""
import argparse
from collections import Counter
from contextlib import contextmanager
from hashlib import sha256
import json
import math
import os
from pathlib import Path
import subprocess
import sys
import warnings

if __package__:
    from .rust_bins import executable, release_binary
    from . import card_sets
else:
    from rust_bins import executable, release_binary
    import card_sets

ROOT = Path(__file__).resolve().parents[1]
CONFIG = ROOT / "configs/fuzhou.json"
BINARY = release_binary("cardlab")
KEYS = set("""region engine_env regulation_marks banned limits opponents mode weights
              archetype_weights exclude_ineligible_opponents candidates policies
              limit train holdout""".split())


def _unique(items):
    result = {}
    for k, v in items:
        if k in result:
            raise ValueError(f"duplicate JSON key {k!r}")
        result[k] = v
    return result


def read_json(path):
    return json.loads(Path(path).read_text(encoding="utf-8-sig"), object_pairs_hook=_unique)


def fingerprint(value):
    data = json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
    return sha256(data.encode()).hexdigest()


def model_fingerprint(policies):
    # Resolve relative paths from the child engine's cwd, including overrides.
    base = ROOT / os.environ.get("PTCG_HEADLESS_ROOT", "")
    models = {}
    if "trained" in policies:
        models["trained"] = fingerprint(read_json(base / "models/battle.json"))
    if "zero" in policies:
        path = ROOT / os.environ.get("PTCG_ZERO_MODEL", base / "models/zero.json")
        models["zero"] = fingerprint(read_json(path))
    if len(models) <= 1:
        return next(iter(models.values()), None)
    return fingerprint(models)


def load_deck(ref):
    """An integer is a Fuzhou placement. File references are relative to the project."""
    if type(ref) is int and 1 <= ref <= 32:
        return read_json(ROOT / f"decks/fuzhou/{ref:02}.json")
    if isinstance(ref, str) and ref:
        return read_json(ROOT / ref)
    raise ValueError(f"expected placement 1..32 or deck path, got {ref!r}")


def integer(x, lo, hi):
    return type(x) is int and lo <= x <= hi


def check_config(cfg, archetypes):
    if cfg.keys() != KEYS:
        raise ValueError(f"missing or unexpected keys: {sorted(cfg.keys() ^ KEYS)}")
    if cfg["region"] != "zh-CN" or cfg["mode"] not in ("placements", "unique"):
        raise ValueError("expected zh-CN and placements or unique mode")
    if type(cfg["exclude_ineligible_opponents"]) is not bool:
        raise ValueError("exclude_ineligible_opponents must be boolean")
    if not integer(cfg["limit"], 1, 2**32 - 1):
        raise ValueError("limit must be a positive u32")
    if (not isinstance(cfg["policies"], list) or len(cfg["policies"]) != 2
            or set(cfg["policies"]) - {"greedy", "random", "trained", "zero"}):
        raise ValueError("expected candidate and opponent policies")
    ends = []
    for split in ("train", "holdout"):
        if not isinstance(cfg[split], dict) or set(cfg[split]) != {"seed", "pairs"}:
            raise ValueError(f"{split}: expected seed and pairs")
        seed, pairs = cfg[split]["seed"], cfg[split]["pairs"]
        if not integer(pairs, 1, 2**32 - 1) or not integer(seed, 0, 2**64 - pairs):
            raise ValueError(f"invalid {split} seed range")
        ends.append((seed, seed + pairs))
    if max(a for a, _ in ends) < min(b for _, b in ends):
        raise ValueError("training and holdout seeds overlap")
    for key in ("opponents", "candidates"):
        refs = cfg[key]
        if (not isinstance(refs, list) or not refs or len(set(map(str, refs))) != len(refs)
                or any(not (integer(r, 1, 32) or isinstance(r, str) and r) for r in refs)):
            raise ValueError(f"{key}: expected distinct placements or file paths")
    labels = set(map(str, cfg["opponents"]))
    names = {archetypes[r] for r in cfg["opponents"] if type(r) is int and r in archetypes}
    for key, choices in (("weights", labels), ("archetype_weights", names)):
        if not isinstance(cfg[key], dict):
            raise ValueError(f"{key}: expected a mapping")
        for ref, weight in cfg[key].items():
            if (ref not in choices or type(weight) not in (int, float)
                    or not math.isfinite(weight) or weight < 0):
                raise ValueError(f"invalid {key} entry {ref!r}")


class Rules:
    """Additional research constraints on top of the engine's deck validation."""
    def __init__(self, cfg, cards, aliases=None):
        self.cards = cards
        self.aliases = aliases or {}
        self.marks = set(cfg["regulation_marks"])
        if (not isinstance(cfg["regulation_marks"], list) or not self.marks
                or self.marks - {c["regulation_mark"] for c in cards.values()}):
            raise ValueError("unknown or empty regulation mark list")
        if not isinstance(cfg["banned"], list) or not isinstance(cfg["limits"], dict):
            raise ValueError("banned should be a list and limits a mapping")
        self.limits = {}
        keys = cards.keys() | {c["name"] for c in cards.values()}
        for key, cap in {**cfg["limits"], **dict.fromkeys(cfg["banned"], 0)}.items():
            if key not in keys or not integer(cap, 0, 60):
                raise ValueError(f"unknown card or invalid limit {key!r}")
            key = self.aliases.get(key, key)
            self.limits[key] = min(cap, self.limits.get(key, cap))

    def check(self, deck):
        counts = Counter()
        for key, n in deck.items():
            key = self.aliases.get(key, key)
            c = self.cards[key]
            if c["regulation_mark"] not in self.marks and "基本能量" not in c["subtypes"]:
                raise ValueError(f"{key} ({c['name']}) outside configured regulation marks")
            counts[key] += n
            counts[c["name"]] += n
        for key, cap in self.limits.items():
            if counts[key] > cap:
                raise ValueError(f"{key} exceeds limit {cap}")


@contextmanager
def serve(cfg, binary):
    args = [binary, "serve", cfg["region"]]
    if cfg["engine_env"] is not None:
        args += ["--env", ROOT / cfg["engine_env"]]
    with subprocess.Popen(args, cwd=ROOT, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          text=True, encoding="utf-8") as proc:
        def request(op, **params):
            print(json.dumps(dict(op=op, **params)), file=proc.stdin, flush=True)
            line = proc.stdout.readline()
            if not line:
                raise RuntimeError("cardlab closed its output")
            response = json.loads(line)
            if "error" in response:
                raise ValueError(response["error"])
            return response
        yield request


def paired(request, deck, opponent, cfg, split):
    """Preserve candidate identity when reversing both seat order and policies."""
    seed, pairs = cfg[split]["seed"], cfg[split]["pairs"]
    result = Counter(wins=0, losses=0, draws=0, truncated=0)
    for seat, order in enumerate((1, -1)):
        s = request("batch", decks=[deck, opponent][::order], games=pairs, seed=seed,
                    limit=cfg["limit"], policies=cfg["policies"][::order])
        if s["games"] != pairs or sum(s["wins"]) + s["draws"] + s["truncated"] != pairs:
            raise RuntimeError("inconsistent batch counts")
        result.update(wins=s["wins"][seat], losses=s["wins"][1-seat],
                      draws=s["draws"], truncated=s["truncated"])
        count = sum(s.get("ai_timeouts", ()))
        if count:
            warnings.warn("AI timeout fallback used. Check PTCG_AI_TIMEOUT_MS before comparing results.",
                          RuntimeWarning)
            result["ai_timeout_count"] += count
    return dict(result)


class Metagame:
    """A reusable evaluator. Use open_field() to own a cardlab subprocess."""
    def __init__(self, cfg, request):
        self.cfg, self.request = cfg, request
        rows = list(map(json.loads, (ROOT / "data/recent/decks.jsonl").read_bytes().splitlines()))
        if sorted(r["rank"] for r in rows) != list(range(1, 33)) or any(
                r["tournament_id"] != 3859 for r in rows):
            raise ValueError("expected all 32 Fuzhou placements")
        self.event = {k: rows[0][k] for k in ("tournament_id", "event", "date")}
        archetypes = {r["rank"]: r["archetype"] for r in rows}
        check_config(cfg, archetypes)
        source = card_sets.read_snapshot(ROOT / "data/zh-CN.jsonl")
        cards = {c["id"]: c for c in map(json.loads, source.splitlines())}
        # Rust resolves every regional reprint to the first local record.
        # Apply that same mapping to bans and caps, keeping name limits separate.
        aliases = {}
        if cfg["banned"] or cfg["limits"]:
            with (ROOT / "data/catalog/cards.jsonl").open(encoding="utf8") as index:
                for entry in map(json.loads, index):
                    ids = entry["versions"].get(cfg["region"], [])
                    aliases.update((alias, ids[0]) for alias in ids[1:])
        self.rules = Rules(cfg, cards, aliases)
        self.model_hash = model_fingerprint(cfg["policies"])
        pool = request("pool")
        self.engine_env = pool.get("env")
        if cfg["engine_env"] is not None and self.engine_env is None:
            raise RuntimeError("cardlab did not acknowledge --env, rebuild the local binary")
        self.pool = {}
        for c in pool["cards"]:
            if c["id"] in cards:
                try:
                    self.rules.check({c["id"]: 1})
                except ValueError:
                    continue
                self.pool[c["id"]] = c

        # Reuse games for identical functional decks without discarding their mass.
        groups, self.excluded = {}, []
        for ref in cfg["opponents"]:
            archetype = archetypes.get(ref)
            w = cfg["weights"].get(str(ref), 1) * cfg["archetype_weights"].get(archetype, 1)
            if not w:
                self.excluded.append(dict(ref=ref, reason="zero weight"))
                continue
            deck = load_deck(ref)
            try:
                deck = self.validate(deck)
            except ValueError as exc:
                if not cfg["exclude_ineligible_opponents"]:
                    raise ValueError(f"opponent {ref}: {exc}") from exc
                self.excluded.append(dict(ref=ref, reason=str(exc)))
                continue
            group = groups.setdefault(fingerprint(deck), dict(deck=deck, refs=[], mass=0))
            group["refs"].append(ref)
            group["mass"] += w
        if cfg["mode"] == "unique":
            for g in groups.values():
                g["mass"] /= len(g["refs"])
        total = sum(g["mass"] for g in groups.values())
        if not total or not math.isfinite(total):
            raise ValueError("no positive finite opponent mass")
        self.opponents = list(groups.values())
        for g in self.opponents:
            g["weight"] = g.pop("mass") / total

    def validate(self, deck):
        """Return the regional rules deck used for limits, grouping and simulation."""
        if (not isinstance(deck, dict) or not all(isinstance(k, str) for k in deck)
                or any(not integer(n, 1, 60) for n in deck.values()) or sum(deck.values()) != 60):
            raise ValueError("expected 60 cards with string IDs and positive counts")
        # The engine checks each physical printing against the active region
        # and merges its copies before the experiment's additional limits apply.
        result = self.request("validate", deck=deck)
        local = result.get("deck")
        if (result.get("valid") is not True or not isinstance(local, dict)
                or set(local) - self.rules.cards.keys()
                or any(not integer(n, 1, 60) for n in local.values()) or sum(local.values()) != 60):
            raise RuntimeError("engine did not return a valid normalized Chinese deck")
        self.rules.check(local)
        return local

    def evaluate(self, deck, split="train"):
        if split not in ("train", "holdout"):
            raise ValueError("expected train or holdout")
        deck = self.validate(deck)
        n = 2 * self.cfg[split]["pairs"]
        rows = [paired(self.request, deck, g["deck"], self.cfg, split) for g in self.opponents]
        if self.model_hash != model_fingerprint(self.cfg["policies"]):
            raise RuntimeError("policy model changed while scoring, reopen the environment")
        rates = {key: math.fsum(r[key] * g["weight"] for r, g in zip(rows, self.opponents)) / n
                 for key in ("wins", "losses", "draws", "truncated")}
        result = dict(deck_sha256=fingerprint(deck), games=n * len(rows), rates=rates,
                      score=rates["wins"] + rates["draws"] / 2, by_opponent=rows)
        timeouts = sum(r.get("ai_timeout_count", 0) for r in rows)
        if timeouts:
            result["ai_timeout_count"] = timeouts
        return result

    def score(self, deck, split="train"):
        return self.evaluate(deck, split)["score"]

    def experiment(self):
        candidates = {r: load_deck(r) for r in self.cfg["candidates"]}
        train = [dict(ref=r, **self.evaluate(deck)) for r, deck in candidates.items()]
        best = max(train, key=lambda row: row["score"])
        holdout = self.evaluate(candidates[best["ref"]], "holdout")
        opponents = [dict(refs=g["refs"], weight=g["weight"], deck_sha256=fingerprint(g["deck"]))
                     for g in self.opponents]
        return dict(event=self.event, config=self.cfg, engine_env=self.engine_env,
                    policy_model_sha256=self.model_hash, opponents=opponents,
                    excluded=self.excluded, train=train, selected=best["ref"], holdout=holdout)


@contextmanager
def open_field(config=CONFIG, binary=BINARY):
    """Accept an editable config dictionary or path and reuse one local engine."""
    cfg = read_json(config) if not isinstance(config, dict) else json.loads(json.dumps(config))
    if not isinstance(cfg, dict) or cfg.keys() != KEYS:
        raise ValueError("invalid configuration, start from configs/fuzhou.json")
    if cfg["engine_env"] is not None and not isinstance(cfg["engine_env"], str):
        raise ValueError("engine_env must be a path or null")
    with serve(cfg, binary) as request:
        yield Metagame(cfg, request)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--config", type=Path, default=CONFIG)
    parser.add_argument("--binary", type=executable, default=BINARY)
    parser.add_argument("--engine-env", help="override engine_env with a local Rust profile")
    parser.add_argument("--candidate", action="append", help="rank or local deck file, repeatable")
    parser.add_argument("--unique", action="store_true", help="one weight per functional deck")
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    try:
        if args.out:
            card_sets.protect_sources(ROOT / "data", args.out)
        cfg = read_json(args.config)
        if args.engine_env:
            cfg["engine_env"] = args.engine_env
        if args.candidate:
            cfg["candidates"] = [int(r) if r.isdecimal() else r for r in args.candidate]
        if args.unique:
            cfg["mode"] = "unique"
        with open_field(cfg, args.binary) as env:
            report = env.experiment()
        if args.out:
            args.out.parent.mkdir(parents=True, exist_ok=True)
            args.out.write_text(json.dumps(report, indent=2, ensure_ascii=False)+"\n", encoding="utf-8")
    except (OSError, RuntimeError, ValueError) as error:
        parser.error(str(error))
    summary = dict(selected=report["selected"], opponents=len(report["opponents"]),
                   train=[(r["ref"], r["score"]) for r in report["train"]],
                   holdout=report["holdout"]["score"], rates=report["holdout"]["rates"])
    timeouts = sum(r.get("ai_timeout_count", 0) for r in [*report["train"], report["holdout"]])
    if timeouts:
        summary["ai_timeout_count"] = timeouts
    print(json.dumps(summary, ensure_ascii=sys.stdout.encoding != "utf-8"))


if __name__ == "__main__":
    main()
