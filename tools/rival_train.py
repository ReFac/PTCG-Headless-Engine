"""Train a rollout policy on whole-game samples from examples/rival_samples.rs."""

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


def fit(directory, device):
    log = read(directory / "samples.json")
    r = log["region"]
    require(r in ("zh-CN", "en"), "unknown region")
    split = read(ROOT / f"data/events/{r}/split.json")
    teacher = ROOT / f"models/registered/planning-{r}.json"
    train, valid = log["splits"]
    require(
        log["training_fnv1a64"] == split["training_fnv1a64"]
        and log["teacher_fnv1a64"] == fingerprint(teacher.read_bytes())
        and sorted(train["training_indices"] + valid["training_indices"])
        == list(range(split["real_training_total"])),
        "different teacher or invalid student split",
    )
    raw = np.fromfile(directory / "samples.bin", dtype="<f4").reshape(-1, 482)
    n = train["rows"]
    require(
        n + valid["rows"] == len(raw)
        and np.isfinite(raw).all()
        and np.all(
            (raw[:, 0] >= 2)
            & (raw[:, 0] <= 5)
            & (raw[:, 1] >= 0)
            & (raw[:, 1] < raw[:, 0])
        ),
        "invalid decision samples",
    )
    log.update(seed=20261218, epochs=24, device=device, torch=torch.__version__)
    torch.set_num_threads(4)
    torch.manual_seed(log["seed"])
    torch.backends.cuda.matmul.allow_tf32 = False
    batch = torch.from_numpy(raw).to(device)
    x = batch[:, 2:].reshape(-1, 5, 96)
    y = batch[:, 1].long()
    mask = torch.arange(5, device=device)[None, :] >= batch[:, 0:1]
    model = nn.Sequential(nn.Linear(96, 16), nn.ReLU(), nn.Linear(16, 1)).to(device)
    opt = torch.optim.AdamW(model.parameters(), lr=0.005, weight_decay=0.002)
    sched = torch.optim.lr_scheduler.CosineAnnealingLR(
        opt, log["epochs"], eta_min=0.00015
    )

    def logits(idx):
        features = x[idx]
        return (model(features).squeeze(-1) + 2.8 * features[:, :, 80]).masked_fill(
            mask[idx], -torch.inf
        )

    for _ in range(log["epochs"]):
        for idx in torch.randperm(n, device=device).split(1536):
            loss = nn.functional.cross_entropy(logits(idx), y[idx])
            opt.zero_grad(set_to_none=True)
            loss.backward()
            opt.step()
        sched.step()
    with torch.no_grad():
        score = logits(slice(n, None))
        top1 = int(score.argmax(1).eq(y[n:]).sum())
        log["validation"] = dict(
            matches=top1,
            agreement=(top1 + valid["unambiguous"]) / valid["decisions"],
            tactical_agreement=(valid["top1"] + valid["unambiguous"])
            / valid["decisions"],
            loss=float(nn.functional.cross_entropy(score, y[n:])),
        )
        layers = [
            torch.cat([m.weight.T, m.bias[None, :]]).flatten().tolist()
            for m in model
            if isinstance(m, nn.Linear)
        ]
    weights = json.dumps(
        dict(format="rival-v1", region=r, layers=layers),
        allow_nan=False,
        separators=(",", ":"),
    ).encode()
    log["model_fnv1a64"] = fingerprint(weights)
    (directory / f"rival-{r}.json").write_bytes(weights)
    (directory / "training.json").write_text(
        json.dumps(log, allow_nan=False, indent=2) + "\n"
    )
    print(r, log["validation"])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument(
        "--device", default="cuda" if torch.cuda.is_available() else "cpu"
    )
    args = parser.parse_args()
    fit(args.directory, args.device)
