"""Train and evaluate a contextual bandit on the 32 Fuzhou Open finalists."""
import argparse
import hashlib
import json
import random
from collections import defaultdict
from pathlib import Path
from typing import NamedTuple

if __package__:
    from . import card_sets
else:
    import card_sets

ROOT = Path(__file__).resolve().parents[1]
DECKS = ROOT / "data/recent/decks.jsonl"
CARDS = ROOT / "data/zh-CN.jsonl"
POLICIES = ("bandit", "random", "highest_hp")


class Card(NamedTuple):
    id: str
    basic_hp: int
    energy: str | None
    costs: tuple


def load_groups(card_data=None, deck_data=None):
    if card_data is None:
        card_data = card_sets.read_snapshot(CARDS)
    if deck_data is None:
        deck_data = DECKS.read_bytes()
    cards = [json.loads(line) for line in card_data.splitlines()]
    by_id = {p: c for c in cards for p in c["printings"]}
    energies = {c["name"]: c for c in cards if "基本能量" in c["subtypes"]}
    groups = defaultdict(list)
    rows = [json.loads(line) for line in deck_data.splitlines()]
    if sorted(d["rank"] for d in rows) != list(range(1, 33)):
        raise ValueError("expected 32 placements")
    for row in rows:
        if row["tournament_id"] != 3859 or row["date"] != "2026-12-06":
            raise ValueError("expected Fuzhou Open finals")
        deck = []
        for raw in row["cards"]:
            energy = raw["kind"] == "Basic Energy"
            card = energies[raw["name"]] if energy else by_id[raw["id"]]
            basic = card.get("stage") == "基础"
            if basic != (raw["kind"] == "Pokemon" and "Basic" in raw["tags"]):
                raise ValueError(f"Basic tag mismatch on {raw['id']}")
            costs = tuple(tuple(a["cost"]) for a in card["attacks"]) if basic else ()
            copy = Card(card["id"], card["hp"] if basic else 0,
                        card["types"][0] if energy else None, costs)
            if type(raw["count"]) is not int or not 1 <= raw["count"] <= 60:
                raise ValueError(f"invalid count on {raw['id']}")
            deck.extend([copy] * raw["count"])
        if len(deck) != 60 or not any(c.basic_hp for c in deck):
            raise ValueError(f"invalid deck at rank {row['rank']}")
        groups[tuple(sorted(deck))].append(row["rank"])
    return groups


def deal(deck, rng):
    # Uniform 14-card prefix of a fresh shuffle. Slots 7..12 are face-down prizes.
    while True:
        prefix = rng.sample(deck, 14)
        hand = prefix[:7]
        if any(c.basic_hp for c in hand):
            return hand, prefix[13]


def context(active, hand):
    """Share value estimates across cards. Only the seven visible cards are passed."""
    if () in active.costs:
        return "free"
    single = {cost[0] for cost in active.costs if len(cost) == 1}
    if not single:
        return "multi_or_none"
    visible = {c.energy for c in hand if c.energy}
    if "无色" in single:
        return "colorless_with_energy" if visible else "colorless_without_energy"
    return "typed_match" if visible & single else "typed_missing"


def reward(active, hand, draw):
    available = {c.energy for c in (*hand, draw) if c.energy}
    return int(any(not cost or (len(cost) == 1 and available and
                               (cost[0] == "无色" or cost[0] in available))
                   for cost in active.costs))


def choose(hand, model, rng, epsilon=0.0):
    """Return a zero-based hand index. A saved model is directly usable here."""
    options = [i for i, card in enumerate(hand) if card.basic_hp]
    if epsilon and rng.random() < epsilon:
        return rng.choice(options)

    def score(i):
        stats = model["arms"].get(context(hand[i], hand), {"success": 0, "visits": 0})
        return (stats["success"] + 1) / (stats["visits"] + 2), rng.random()

    return max(options, key=score)


def train(decks, samples, seed, epsilon):
    model = dict(version=1, seed=seed, samples_per_deck=samples, epsilon=epsilon, arms={})
    deals, policy = random.Random(f"{seed}/train"), random.Random(f"{seed}/explore")
    for _ in range(samples):
        for deck in decks:
            hand, draw = deal(deck, deals)
            card = hand[choose(hand, model, policy, epsilon)]
            key = context(card, hand)
            stats = model["arms"].setdefault(key, {"success": 0, "visits": 0})
            stats["visits"] += 1
            stats["success"] += reward(card, hand, draw)
    return model


def evaluate(deck, ranks, model, samples):
    stream = f"{model['seed']}/test/{min(ranks)}"
    deals = random.Random(stream)
    ai, random_policy, hp = (random.Random(stream + "/" + p) for p in POLICIES)
    counts = dict.fromkeys(POLICIES, 0)
    choices = dict.fromkeys(POLICIES, 0)
    n_choice = 0
    for _ in range(samples):
        hand, draw = deal(deck, deals)
        basics = [c for c in hand if c.basic_hp]
        can_choose = len(set(basics)) > 1
        n_choice += can_choose
        picks = (hand[choose(hand, model, ai)], random_policy.choice(basics),
                 max(basics, key=lambda c: (c.basic_hp, hp.random())))
        for policy, active in zip(POLICIES, picks):
            result = reward(active, hand, draw)
            counts[policy] += result
            if can_choose:
                choices[policy] += result
    return dict(ranks=ranks, starts=samples, success=counts, choice_starts=n_choice,
                choice_success=choices)


def rates(rows, key=""):
    total = sum(r[key + "starts"] for r in rows)
    counts = {p: sum(r[key + "success"][p] for r in rows) for p in POLICIES}
    return dict(starts=total, success=counts,
                rates={k: round(n / total, 6) if total else None for k, n in counts.items()})


def save(path, obj):
    path.parent.mkdir(parents=True, exist_ok=True)
    temp = path.with_suffix(".tmp")
    temp.write_text(json.dumps(obj, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    temp.replace(path)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--samples", type=int, default=5000, help="valid starts per unique list")
    parser.add_argument("--seed", type=int, default=42)
    parser.add_argument("--epsilon", type=float, default=0.15)
    args = parser.parse_args()
    if not 0 <= args.epsilon <= 1 or args.samples < 1:
        parser.error("expected 0 <= epsilon <= 1 and samples > 0")
    card_data = card_sets.read_snapshot(CARDS)
    deck_data = DECKS.read_bytes()
    groups = load_groups(card_data, deck_data)
    decks = sorted(groups)
    random.Random(f"{args.seed}/split").shuffle(decks)
    split = len(decks) * 4 // 5
    train_decks, test_decks = decks[:split], decks[split:]
    model = train(train_decks, args.samples, args.seed, args.epsilon)
    model["train_ranks"] = [groups[d] for d in train_decks]
    model["input_sha256"] = {DECKS.name: hashlib.sha256(deck_data).hexdigest(),
                             CARDS.name: hashlib.sha256(card_data).hexdigest()}
    save(ROOT / "models/opener.json", model)
    results = [evaluate(d, groups[d], model, args.samples) for d in test_decks]
    report = dict(seed=args.seed, tournament_id=3859, unique_lists=len(decks),
                  train_lists=split, test_lists=len(test_decks), train_starts=split * args.samples,
                  test=rates(results), test_with_choice=rates(results, "choice_"), by_list=results)
    save(ROOT / "reports/training/opener.json", report)
    print(json.dumps(report["test"]))


if __name__ == "__main__":
    main()
