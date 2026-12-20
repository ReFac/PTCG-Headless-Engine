"""Regional PPO with a frozen tournament parent and a public-state Transformer."""

import argparse
import json
import math
import os
from pathlib import Path
import random
import subprocess
import tempfile

import torch
from torch import nn
from torch.nn import functional as F

if __package__:
    from .rust_bins import executable, release_binary
    from .league import ActorCritic, CONTEXT, D, K, ROOT, fingerprint, update
else:
    from rust_bins import executable, release_binary
    from league import ActorCritic, CONTEXT, D, K, ROOT, fingerprint, update

TOKENS, DIM = 16, 32
MODELS = ROOT / "models/registered"
REPORTS = ROOT / "reports/training"
ROSTER = ("current", "history", "league", "event", "transfer")


class Planner(nn.Module):
    """State self-attention followed by action-to-state cross-attention."""

    def __init__(self):
        super().__init__()
        self.positions = nn.Parameter(torch.randn(TOKENS, D) * 0.05)
        self.layers = nn.ModuleList(
            [
                nn.Linear(DIM, D),
                nn.Linear(D, 3 * D),
                nn.Linear(D, D),
                nn.Linear(D, 2 * D),
                nn.Linear(D, D),
                nn.Linear(D, D),
                nn.Linear(D, 2 * D),
                nn.Linear(2 * D, D),
                nn.Linear(D, 2),
                nn.Linear(D, 2 * K),
            ]
        )
        for layer in self.layers[-2:]:
            nn.init.zeros_(layer.weight)
            nn.init.zeros_(layer.bias)
        self.layers[-1].requires_grad_(False)

    def specialize(self):
        self.requires_grad_(False)
        self.layers[-1].requires_grad_(True)

    def forward(self, actions, route):
        embed, qkv, project, kv, query, cross, up, down, output, experts = self.layers
        x = route[:, CONTEXT:].reshape(-1, TOKENS, DIM)
        state = F.layer_norm(embed(x) + self.positions, (D,))

        def heads(v):
            return v.reshape(len(x), -1, 4, D // 4).transpose(1, 2)

        def attention(q, k, v):
            y = F.scaled_dot_product_attention(heads(q), heads(k), heads(v))
            return y.transpose(1, 2).reshape(len(x), -1, D)

        state = F.layer_norm(state + project(attention(*qkv(state).chunk(3, -1))), (D,))
        z = attention(query(actions), *kv(state).chunk(2, -1))
        h = F.layer_norm(actions + cross(z), (D,))
        h = F.layer_norm(h + down(F.relu(up(h))), (D,))
        residual = experts(h).reshape(len(x), -1, K, 2)
        return (output(h) + (residual * route[:, None, :K, None]).sum(2)).tanh()


def read(file):
    return json.loads(file.read_bytes())


def train(args):
    region = args.region
    parent = MODELS / f"event-{region}.json"
    field = REPORTS / f"planning/field-{region}.json"
    data = read(field)
    base = read(parent)
    split = read(ROOT / f"data/events/{region}/split.json")
    check = base["registered"]
    if not (
        check["training_fnv1a64"]
        == data["training_fnv1a64"]
        == split["training_fnv1a64"]
        and data["region"] == split["region"] == base["region"] == region
        and data["training_decks"] == split["real_training_total"]
        and data["model_fnv1a64"]
        == {
            parent.name: fingerprint(parent),
            "transfer.bin": check["transfer_fnv1a64"],
            f"hand-{region}.json": check["hand_fnv1a64"],
        }
    ):
        raise ValueError("mismatched registration split")
    representatives = [r["training_index"] for r in data["representatives"]]
    if (
        len(representatives) != K
        or len(set(representatives)) != K
        or data["excluded_pairs"]
        or data["controller"] != parent.name
    ):
        raise ValueError("invalid field report")
    torch.manual_seed(args.seed)
    torch.set_num_threads(4)
    torch.backends.cuda.matmul.allow_tf32 = False
    rng = random.Random(args.seed)
    model = ActorCritic(region, REPORTS / f"registered/matrix-{region}.json")
    model.registered = check
    model.restore(parent)
    model.requires_grad_(False)
    model.planner = Planner()
    model.context += TOKENS * DIM
    model.to(args.device)
    args.out.mkdir(parents=True, exist_ok=False)
    checkpoints = [args.out / "initial.json"]
    model.save(checkpoints[0])
    log = dict(
        region=region,
        seed=args.seed,
        device=args.device,
        torch=torch.__version__,
        parent=parent.name,
        parent_fnv1a64=fingerprint(parent),
        field_fnv1a64=fingerprint(field),
        registered=check,
        representatives=representatives,
        opponent_order=ROSTER,
        rounds=[],
        parameters=sum(p.numel() for p in model.parameters()),
        games_per_round=args.games,
    )
    for stage, rounds, lr in (
        ("general", args.rounds, 0.00035),
        ("specialist", args.specialize, 0.0005),
    ):
        if stage == "specialist":
            model.planner.specialize()
        active = [p for p in model.parameters() if p.requires_grad]
        log[stage + "_parameters"] = sum(p.numel() for p in active)
        optimizer = torch.optim.AdamW(active, lr=lr)
        for i in range(rounds):
            step = len(log["rounds"])
            scale = 0.3 + 0.7 * (1 + math.cos(math.pi * i / max(1, rounds - 1))) / 2
            optimizer.param_groups[0]["lr"] = lr * scale
            # Preserve a mixture of early, recent, and previous-stage checkpoints.
            past = rng.randrange(len(checkpoints))
            with tempfile.TemporaryDirectory(dir=args.out) as tmp:
                buf = Path(tmp) / "batch.bin"
                command = [
                    args.bin.resolve(),
                    checkpoints[-1].resolve(),
                    checkpoints[past].resolve(),
                    str(args.offset + step),
                    str(args.games),
                    buf.resolve(),
                    "0",
                    region,
                    "--events",
                ]
                if stage == "specialist":
                    command.extend(["--field", field])
                (stats,) = json.loads(
                    subprocess.check_output(
                        command,
                        cwd=ROOT,
                        env=dict(os.environ, PTCG_REGISTERED_MODELS=str(MODELS)),
                    )
                )
                counts = stats["learner_opponent_counts"]
                valid = sum(stats["loss_draw_win"])
                if (
                    stats["training_fnv1a64"] != check["training_fnv1a64"]
                    or len(counts) != data["training_decks"]
                    or stats["region"] != region
                    or any(sum(side) != valid for side in zip(*counts))
                    or valid + stats["truncated"] != args.games
                    or sum(map(sum, stats["opponent_ldw"])) != valid
                ):
                    raise ValueError("inconsistent training counts")
                if stage == "specialist" and any(
                    n and j not in representatives for j, (n, _) in enumerate(counts)
                ):
                    raise ValueError("unexpected specialist list")
                metrics = update(
                    model, optimizer, buf, args.device, entropy_weight=0.004 * scale
                )
                if stats["examples"] != metrics["rows"]:
                    raise ValueError("wrong number of training examples")
            path = args.out / f"step-{step + 1:03}.json"
            model.save(path)
            checkpoints.append(path)
            log["rounds"].append(
                dict(
                    stage=stage,
                    iteration=args.offset + step,
                    history=past,
                    lr=lr * scale,
                    entropy=0.004 * scale,
                    stats=stats,
                    **metrics,
                )
            )
            print(
                region,
                stage,
                i + 1,
                valid,
                metrics["rows"],
                metrics["max_value_logp_error"],
                flush=True,
            )
        (args.out / f"{stage}.json").write_bytes(checkpoints[-1].read_bytes())
        log[stage + "_fnv1a64"] = fingerprint(checkpoints[-1])
        (args.out / "training.json").write_text(
            json.dumps(log, indent=2, allow_nan=False) + "\n"
        )


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("region", choices=("zh-CN", "en"))
    p.add_argument("out", type=Path)
    p.add_argument("--rounds", type=int, default=16)
    p.add_argument("--specialize", type=int, default=8)
    p.add_argument("--games", type=int, default=512)
    p.add_argument("--seed", type=int, default=20261216)
    p.add_argument("--offset", type=int, default=32768)
    p.add_argument("--device", default="cuda" if torch.cuda.is_available() else "cpu")
    p.add_argument(
        "--bin",
        type=executable,
        default=release_binary("examples/league_games"),
    )
    args = p.parse_args()
    if (
        min(args.rounds, args.specialize) < 1
        or args.games < 8
        or args.games % 8
        or args.offset < 0
        or args.offset + args.rounds + args.specialize > 65536
    ):
        p.error(
            "positive stages, games divisible by eight, and a fresh 16-bit iteration range required"
        )
    train(args)
