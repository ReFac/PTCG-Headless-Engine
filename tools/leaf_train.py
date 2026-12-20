"""Train a compact value head on public turn-boundary observations from Rust."""

import argparse
import json
from pathlib import Path

import numpy as np
import torch
from torch import nn

if __package__:
    from .model_audit import ROOT, fingerprint, read, require
else:
    from model_audit import ROOT, fingerprint, read, require

INPUTS = 513
RUN = ROOT / "reports/training/leaf"


def fit(region, directory, device):
    cfg = read(RUN / "protocol.json")["training"]
    log = read(directory / f"samples-{region}.json")
    teacher = ROOT / f"models/registered/planning-{region}.json"
    split = read(ROOT / f"data/events/{region}/split.json")
    require(
        log["region"] == region
        and log["training_fnv1a64"] == split["training_fnv1a64"]
        and log["teacher_fnv1a64"] == fingerprint(teacher.read_bytes()),
        "different teacher or registrations",
    )
    train, valid = log["splits"]
    require(
        sorted(train["training_indices"] + valid["training_indices"])
        == list(range(split["real_training_total"])),
        "invalid deck split",
    )
    for part, count in zip(
        log["splits"], [cfg["train_games"], cfg["validation_games"]], strict=True
    ):
        require(
            part["games"] == count == len(part["turns_per_game"])
            and sum(part["turns_per_game"]) == part["samples"]
            and part["turns_per_game"].count(0) == part["skipped"],
            "invalid samples",
        )
    raw = np.fromfile(directory / f"{region}.bin", dtype="<f4").reshape(-1, INPUTS + 2)
    require(
        len(raw) == train["samples"] + valid["samples"]
        and np.isfinite(raw).all()
        and np.isin(raw[:, 0], [-1, 0, 1]).all()
        and np.abs(raw[:, 1:3]).max() <= 1.0,
        "bad row data",
    )
    torch.set_num_threads(4)
    torch.manual_seed(cfg["seed"])
    torch.backends.cuda.matmul.allow_tf32 = False
    rows = torch.from_numpy(raw).to(device)
    n = train["samples"]
    x = rows[:, 2:]
    y = rows[:, 0].lerp(rows[:, 1], cfg["teacher_weight"])
    model = nn.Sequential(
        nn.Linear(INPUTS, 64),
        nn.ReLU(),
        nn.Linear(64, 32),
        nn.ReLU(),
        nn.Linear(32, 1),
        nn.Tanh(),
    ).to(device)
    opt = torch.optim.AdamW(model.parameters(), lr=0.002, weight_decay=0.01)
    decay = torch.optim.lr_scheduler.CosineAnnealingLR(
        opt, cfg["epochs"], eta_min=0.00015
    )
    losses = []
    for _ in range(cfg["epochs"]):
        total = torch.zeros((), device=device)
        for idx in torch.randperm(n, device=device).split(1024):
            pred = model(x[idx]).flatten()
            loss = (pred - y[idx]).square().mean()
            opt.zero_grad(set_to_none=True)
            loss.backward()
            opt.step()
            total += loss.detach() * len(idx)
        decay.step()
        losses.append(float(total / n))

    @torch.no_grad()
    def metrics():
        pred = model(x[n:]).flatten()
        return {
            key: dict(
                outcome_mse=float((v - rows[n:, 0]).square().mean()),
                teacher_mse=float((v - rows[n:, 1]).square().mean()),
                mean_value=float(v.mean()),
            )
            for key, v in (
                ("legacy", x[n:, 0]),
                ("planning", rows[n:, 1]),
                ("distilled", pred),
            )
        }

    def export(layer):
        return (
            torch.cat([layer.weight.T, layer.bias[None, :]]).detach().flatten().tolist()
        )

    weights = dict(
        format="planning-leaf-v1",
        region=region,
        teacher_fnv1a64=log["teacher_fnv1a64"],
        training_fnv1a64=log["training_fnv1a64"],
        layers=[export(m) for m in model if isinstance(m, nn.Linear)],
    )
    data = json.dumps(weights, allow_nan=False, separators=(",", ":")).encode()
    (directory / "models").mkdir(exist_ok=True)
    (directory / f"models/leaf-{region}.json").write_bytes(data)
    log.update(
        config=cfg,
        device=device,
        torch=torch.__version__,
        parameters=sum(p.numel() for p in model.parameters()),
        train_mse=losses,
        validation=metrics(),
        leaf_fnv1a64=fingerprint(data),
    )
    # Write reference values for every validation turn for the independent CPU check.
    with torch.no_grad():
        model(x[n:]).cpu().numpy().astype("<f4").tofile(
            directory / f"pred-{region}.bin"
        )
    (directory / f"training-{region}.json").write_text(
        json.dumps(log, allow_nan=False, separators=(",", ":")) + "\n"
    )
    print(region, log["validation"], flush=True)


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("region", choices=("zh-CN", "en"))
    p.add_argument("directory", type=Path)
    p.add_argument("--device", default="cuda" if torch.cuda.is_available() else "cpu")
    a = p.parse_args()
    fit(a.region, a.directory, a.device)
