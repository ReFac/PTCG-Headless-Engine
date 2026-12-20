"""Clipped PPO on Rust self-play. Only this trainer needs PyTorch and NumPy."""

import argparse
import json
import os
import random
import struct
import subprocess
import tempfile
from pathlib import Path

import numpy as np
import torch
from torch import nn
from torch.nn import functional as F

if __package__:
    from .rust_bins import executable, release_binary
else:
    from rust_bins import executable, release_binary

ROOT = Path(__file__).resolve().parents[1]
WIDTH, FEATURES, D = 12, 160, 64
K, H, CONTEXT = 8, 16, 33


def fingerprint(path):
    h = 0xCBF29CE484222325
    for byte in path.read_bytes():
        h = ((h ^ byte) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return f"{h:016x}"


class ActorCritic(nn.Module):
    def __init__(self, region=None, matrix=None, control=False):
        super().__init__()
        self.region = region
        self.registered = None
        self.layers = nn.ModuleList(
            [
                nn.Linear(FEATURES, D),
                nn.Linear(D, D * 3),
                nn.Linear(D, D),
                nn.Linear(D, 2 * D),
                nn.Linear(2 * D, D),
                nn.Linear(D, 2),
            ]
        )
        nn.init.zeros_(self.layers[-1].weight)
        nn.init.zeros_(self.layers[-1].bias)
        self.experts = None
        self.context = 0
        self.planner = None
        if matrix:
            data = json.loads(matrix.read_bytes())
            if (
                data["region"] != region
                or data["invalid_pairs"]
                or len(data["labels"]) != K
            ):
                raise ValueError("incompatible matchup matrix")
            self.layers.requires_grad_(False)
            self.context = CONTEXT
            self.experts = dict(
                router=data["router"], matrix=data["matrix"], control=control
            )
            self.hidden = nn.Linear(D + CONTEXT, K * H)
            self.output = nn.Linear(H, K * 2)
            # Begin with exactly the frozen regional policy. Every branch
            # learns only the change relative to that common reference.
            nn.init.zeros_(self.output.weight)
            nn.init.zeros_(self.output.bias)

    def forward(self, x, lengths, route=None):
        embed, qkv, project, up, down, output = self.layers
        valid = torch.arange(WIDTH, device=x.device)[None, :] < lengths[:, None]
        h = F.layer_norm(embed(x), (D,))
        q, k, v = qkv(h).reshape(-1, WIDTH, 3, 4, 16).permute(2, 0, 3, 1, 4)
        weights = (
            ((q @ k.transpose(-1, -2)) * 0.25)
            .masked_fill(~valid[:, None, None, :], -torch.inf)
            .softmax(dim=-1)
        )
        context = (weights @ v).transpose(1, 2).reshape(-1, WIDTH, D)
        h = F.layer_norm(h + project(context), (D,))
        h = F.layer_norm(h + down(F.relu(up(h))), (D,))
        pred = output(h)
        if self.planner is not None:
            pred = pred + self.planner(h, route)
            route = route[:, :CONTEXT]
        if self.experts is not None:
            joined = torch.cat((h, route[:, None, :].expand(-1, WIDTH, -1)), dim=-1)
            z = self.hidden(joined).relu().reshape(-1, WIDTH, K, H)
            residual = torch.einsum(
                "bnkh,kph->bnkp", z, self.output.weight.view(K, 2, H)
            )
            residual = residual + self.output.bias.view(K, 2)
            pred = pred + (residual * route[:, None, :K, None]).sum(2)
        delta, v = pred.unbind(-1)
        logits = (x[:, :, 159] + delta).masked_fill(~valid, -torch.inf)
        value = (x[:, 0, 158] + (v * valid).sum(1) / lengths).tanh()
        return logits, value

    def save(self, file):
        def encode(layer):
            return (
                torch.cat([layer.weight.T, layer.bias[None, :]])
                .detach()
                .flatten()
                .tolist()
            )

        rows = [encode(layer) for layer in self.layers]
        obj = dict(format="league-v1", layers=rows)
        if self.registered:
            obj["registered"] = self.registered
        if self.region:
            obj["region"] = self.region
        if self.experts is not None:
            obj["format"] = "league-experts-v1"
            obj["experts"] = dict(
                self.experts, hidden=encode(self.hidden), output=encode(self.output)
            )
        if self.planner is not None:
            obj["format"] = "league-planning-v1"
            obj["planning"] = dict(
                positions=self.planner.positions.detach().flatten().tolist(),
                layers=[encode(layer) for layer in self.planner.layers],
            )
        file.write_text(
            json.dumps(
                obj,
                allow_nan=False,
                separators=(",", ":"),
            )
        )

    @torch.no_grad()
    def restore(self, file):
        obj = json.loads(file.read_bytes())
        if obj.get("registered") != self.registered:
            raise ValueError("incompatible registration pool or frozen models")
        if obj["format"] not in ("league-v1", "league-experts-v1"):
            raise ValueError("wrong model format")
        if obj.get("region") is not None and obj["region"] != self.region:
            raise ValueError("incompatible policy region")

        def decode(layer, row):
            w = torch.tensor(row).reshape(layer.in_features + 1, layer.out_features)
            layer.weight.copy_(w[:-1].T)
            layer.bias.copy_(w[-1])

        for layer, row in zip(self.layers, obj["layers"], strict=True):
            decode(layer, row)
        if self.experts is not None and obj.get("region") != self.region:
            raise ValueError("expected regional parent for experts")
        if obj["format"] == "league-experts-v1":
            experts = obj["experts"]
            decode_hidden = experts.pop("hidden")
            decode_output = experts.pop("output")
            if experts != self.experts:
                raise ValueError("different expert routing or control settings")
            decode(self.hidden, decode_hidden)
            decode(self.output, decode_output)


def update(model, optimizer, file, device, *, entropy_weight=0.004):
    records = np.fromfile(file, dtype="<f4").reshape(
        -1, WIDTH * FEATURES + 5 + model.context
    )
    if not len(records) or not np.isfinite(records).all():
        raise ValueError("bad training batch")
    data = torch.from_numpy(records).to(device)
    n, actions, old, predicted, reward = data[:, :5].T
    x = data[:, 5 : 5 + WIDTH * FEATURES].reshape(-1, WIDTH, FEATURES)
    route = data[:, 5 + WIDTH * FEATURES :]
    adv = reward - predicted
    adv = (adv - adv.mean()) / (adv.std(unbiased=False) + 1.0e-6)
    # Check behaviour-policy parity on every row before the first update.
    gap = torch.zeros(2, device=device)
    clipped = torch.zeros((), device=device)
    with torch.no_grad():
        for idx in torch.arange(len(x), device=device).split(1024):
            logits, value = model(x[idx], n[idx], route[idx])
            log_p = (
                logits.log_softmax(1).gather(1, actions[idx].long()[:, None]).squeeze(1)
            )
            gap = torch.maximum(
                gap,
                torch.stack(
                    [
                        (value - predicted[idx]).abs().max(),
                        (log_p - old[idx]).abs().max(),
                    ]
                ),
            )
        if not (gap < 0.0005).all():
            raise ValueError(f"Rust / PyTorch mismatch {gap.tolist()}")
    for _ in range(3):
        for idx in torch.randperm(len(x), device=device).split(512):
            logits, value = model(x[idx], n[idx], route[idx])
            log_p = logits.log_softmax(1)
            ratio = (
                log_p.gather(1, actions[idx].long()[:, None]).squeeze(1) - old[idx]
            ).exp()
            clipped += (ratio.detach().sub(1).abs() > 0.18).sum()
            policy = torch.minimum(ratio * adv[idx], ratio.clamp(0.82, 1.18) * adv[idx])
            entropy = -(log_p.clamp(min=-60) * logits.softmax(1)).sum(1)
            loss = (
                0.35 * (value - reward[idx]).square() - policy - entropy_weight * entropy
            ).mean()
            optimizer.zero_grad(set_to_none=True)
            loss.backward()
            nn.utils.clip_grad_norm_(model.parameters(), 0.5, error_if_nonfinite=True)
            optimizer.step()
    metrics = dict(
        rows=len(x),
        max_value_logp_error=gap.tolist(),
        clip_fraction=clipped.item() / (3 * len(x)),
        value_mse=(predicted - reward).square().mean().item(),
    )
    if model.context:
        metrics["mean_routing"] = route[:, :K].mean(0).tolist()
        metrics["mean_abs_matchup"] = route[:, CONTEXT - 1].abs().mean().item()
    return metrics


@torch.inference_mode()
def rollouts(command, model, device):
    """Batch the learning seats of up to 64 local Rust environments."""
    calls = peak = decisions = 0
    with subprocess.Popen(
        [*command, "--batch"], cwd=ROOT, stdin=subprocess.PIPE, stdout=subprocess.PIPE
    ) as proc:
        try:
            while True:
                header = proc.stdout.read(4)
                if len(header) != 4:
                    raise RuntimeError("incomplete rollout stream")
                (count,) = struct.unpack("<I", header)
                if count == 0:
                    break
                if count > 64:
                    raise ValueError("invalid environment batch")
                step = (WIDTH * FEATURES + 1 + model.context) * 4
                buf = bytearray(proc.stdout.read(count * step))
                if len(buf) != count * step:
                    raise RuntimeError("incomplete token buffer")
                data = torch.from_numpy(
                    np.frombuffer(buf, "<f4").reshape(count, -1)
                ).to(device)
                logits, value = model(
                    data[:, 1 : 1 + WIDTH * FEATURES].reshape(-1, WIDTH, FEATURES),
                    data[:, 0],
                    data[:, 1 + WIDTH * FEATURES :],
                )
                reply = (
                    torch.cat([logits.softmax(1), value[:, None]], dim=1).cpu().numpy()
                )
                proc.stdin.write(reply.astype("<f4", copy=False).tobytes())
                proc.stdin.flush()
                peak = max(count, peak)
                decisions += count
                calls += 1
            report = json.loads(proc.stdout.read())
            if proc.wait():
                raise RuntimeError("environment process failed")
        finally:
            if proc.poll() is None:
                proc.kill()
    return report, dict(calls=calls, decisions=decisions, peak=peak)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("out", type=Path, help="new run directory")
    p.add_argument(
        "--models",
        type=Path,
        default=ROOT / "models/registered",
        help="verified tournament-only models directory",
    )
    p.add_argument("--games", type=int, default=512)
    p.add_argument("--rounds", type=int, default=16)
    p.add_argument(
        "--seed", type=int, help="model initialization and history sampling seed"
    )
    p.add_argument(
        "--region",
        choices=("en", "zh-CN"),
        help="use only this region for policy and value updates",
    )
    p.add_argument(
        "--rank", type=int, default=0, help="Fuzhou training rank for specialist"
    )
    p.add_argument("--start", type=Path, help="initialize from a generalist checkpoint")
    p.add_argument(
        "--matrix", type=Path, help="train a mixture on a frozen regional checkpoint"
    )
    p.add_argument(
        "--control",
        action="store_true",
        help="same extra layers with uniform routing and no matchup features",
    )
    p.add_argument(
        "--batch-policy",
        action="store_true",
        help="also batch learner decisions during play",
    )
    p.add_argument(
        "--offset",
        type=int,
        default=0,
        help="fresh rollout index for additional training",
    )
    p.add_argument("--device", default="cuda" if torch.cuda.is_available() else "cpu")
    p.add_argument(
        "--bin",
        type=executable,
        default=release_binary("examples/league_games"),
    )
    args = p.parse_args()
    if args.rank:
        if args.region:
            p.error("use either --region or --rank")
        args.region = "zh-CN"
    if not args.region:
        p.error("select --region en or --region zh-CN for registered training")
    if args.matrix and not (args.region and args.start and args.offset):
        p.error("expert training requires --region, --start and a fresh --offset")
    if args.control and not args.matrix:
        p.error("--control requires --matrix")
    if args.rank and not args.start:
        p.error("a specialist requires --start")
    if args.offset < 0 or args.offset + args.rounds > 65536:
        p.error("iteration numbers must fit in 16 bits")
    if args.games < 2 or args.games % 2 or not 1 <= args.rounds <= 65535:
        p.error("use an even number of games and 1..65535 rounds")
    models = args.models.resolve()
    os.environ["PTCG_REGISTERED_MODELS"] = str(models)
    base = json.loads((models / "base.json").read_bytes())
    if (
        base["teacher"] != "bot:registered-tactics"
        or base["parent"] != "models/neural.json"
    ):
        p.error("expected a registered teacher run")
    pools = {row["region"]: row for row in base["regions"]}
    pool = pools[args.region]
    registered = dict(
        transfer_fnv1a64=base["transfer_fnv1a64"],
        hand_fnv1a64=fingerprint(models / f"hand-{args.region}.json"),
        training_fnv1a64=pool["training_fnv1a64"],
    )
    if args.matrix:
        meta = json.loads(args.matrix.read_bytes())
        if (
            not meta.get("event_ranks")
            or meta["variants"]
            or meta["training_fnv1a64"] != pool["training_fnv1a64"]
        ):
            p.error("expert matrix must use the same registered training pool")
        checker = executable(args.bin.resolve().with_name("expert_matrix"))
        subprocess.run(
            [checker, args.region, "--check", args.matrix.resolve(), "--events"],
            cwd=ROOT,
            check=True,
        )
        parent = models / f"league-{args.region}.json"
        if (
            json.loads(args.start.read_bytes())["layers"]
            != json.loads(parent.read_bytes())["layers"]
        ):
            p.error("the frozen policy differs from the matrix parent")
    args.out.mkdir(parents=True, exist_ok=False)
    seed = 813207 + args.rank if args.seed is None else args.seed
    torch.manual_seed(seed)
    torch.set_num_threads(6)
    torch.backends.cuda.matmul.allow_tf32 = False
    history = random.Random(seed)
    model = ActorCritic(args.region, args.matrix, args.control)
    model.registered = registered
    if args.start:
        model.restore(args.start)
        if (
            args.region
            and not args.offset
            and json.loads(args.start.read_bytes()).get("region")
        ):
            p.error("use --offset for fresh seeds when resuming a regional run")
    model.to(args.device)
    opt = torch.optim.AdamW(model.parameters(), lr=0.001 if args.matrix else 0.00035)
    report = dict(
        seed=seed,
        device=args.device,
        rank=args.rank,
        torch=torch.__version__,
        parent=args.start.name if args.start else None,
        parameters=sum(p.numel() for p in model.parameters()),
        rounds=[],
    )

    if args.region:
        report["region"] = args.region
    if args.matrix:
        report.update(
            matrix=args.matrix.name,
            control=args.control,
            trainable=sum(p.numel() for p in model.parameters() if p.requires_grad),
        )

    report["registered"] = registered
    report["event_pool"] = dict(
        real=pool["training_decks"],
        training_fnv1a64=pool["training_fnv1a64"],
        real_probability=1.0,
        mirror_probability=0.2,
        peer_probability=0.2,
        peer_max_edits=6,
    )

    def checkpoint(i):
        suffix = f"-{args.region}" if args.region else ""
        return args.out / f"policy{suffix}-{i:03d}.json"

    model.save(checkpoint(0))
    for i in range(args.rounds):
        past = history.randrange(max(1, i))
        with tempfile.TemporaryDirectory(dir=args.out) as tmp:
            log = Path(tmp) / "steps.bin"
            command = [
                args.bin.resolve(),
                checkpoint(i).resolve(),
                checkpoint(past).resolve(),
                str(i + args.offset),
                str(args.games),
                log.resolve(),
                str(args.rank),
            ]
            if not args.rank:
                command.append(args.region)
            command.append("--events")
            if args.batch_policy:
                stats, batching = rollouts(command, model, args.device)
            else:
                stats = json.loads(subprocess.check_output(command, cwd=ROOT))
            if args.region and [row["region"] for row in stats] != [args.region]:
                raise ValueError("rollouts contain the wrong region")
            row = stats[0]
            if (
                row["training_fnv1a64"] != registered["training_fnv1a64"]
                or len(row["learner_opponent_counts"]) != pool["training_decks"]
            ):
                raise ValueError("rollout used a different registration pool")
            metrics = update(model, opt, log, args.device)
            if args.batch_policy:
                metrics["policy_batches"] = batching
            if sum(row["examples"] for row in stats) != metrics["rows"]:
                raise ValueError("incorrect rollout length")
        model.save(checkpoint(i + 1))
        report["rounds"].append(
            dict(iteration=i + args.offset, past=past, regions=stats, **metrics)
        )
        (args.out / "training.json").write_text(
            json.dumps(report, indent=2, allow_nan=False) + "\n"
        )
        print(i + 1, metrics, flush=True)


if __name__ == "__main__":
    main()
