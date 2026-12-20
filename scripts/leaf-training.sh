#!/bin/sh
# Always use a new output directory. Leave published checkpoints untouched.
set -eu
cd "$(dirname "$0")/.."
case "$*" in
    ''|--evaluate|--eval-only) ;;
    *) echo "Usage: $0 [--evaluate|--eval-only]" >&2; exit 2 ;;
esac
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
export PYTHON="${PYTHON:-python3}"
export PTCG_AI_TIMEOUT_MS=10000
cargo build --locked --release --example leaf_samples --example leaf_bench \
    --example transfer_duel --example neural_match --example event_split
bin="$CARGO_TARGET_DIR/release/examples"
run=$(mktemp -d "$CARGO_TARGET_DIR/leaf.XXXXXXXX")
echo "Experiment directory $run" >&2
cp reports/training/leaf/protocol.json "$run/"
mkdir "$run/models"
cp models/registered/transfer.bin models/registered/hand-*.json models/registered/planning-*.json "$run/models/"
python3 - "$bin" "$run" "${1:-}" <<'PY' >&2
import json
import os
from pathlib import Path
from shutil import copyfile
import subprocess
import sys

bin, run = map(Path, sys.argv[1:3])
mode = sys.argv[3]
cfg = json.loads((run / "protocol.json").read_bytes())
params = cfg["training"]
env = dict(os.environ, PTCG_PLANNING_MODELS=str((run / "models").resolve()))

def capture(name, example, *args):
    print(name, flush=True)
    data = subprocess.check_output([bin / example, *map(str, args)], env=env)
    (run / name).write_bytes(data)

for region in cfg["datasets"]:
    subprocess.run([bin / "event_split", region, "--check"], check=True)
    if mode == "--eval-only":
        for stage in ("training", "verify"):
            name = f"{stage}-{region}.json"
            copyfile(Path("reports/training/leaf") / name, run / name)
        name = f"leaf-{region}.json"
        copyfile(Path("models/registered") / name, run / "models" / name)
    else:
        samples = run / f"{region}.bin"
        capture(f"samples-{region}.json", "leaf_samples", region, params["train_games"],
                params["validation_games"], samples)
        subprocess.run([os.environ["PYTHON"], "tools/leaf_train.py", region, run], check=True)
        capture(f"verify-{region}.json", "leaf_samples", region, "--verify",
                params["validation_games"], run)
        samples.unlink()
        (run / f"pred-{region}.bin").unlink()

if mode:
    bench = cfg["bench"]
    for region in cfg["datasets"]:
        capture(f"bench-{region}.json", "leaf_bench", region, bench["positions"], bench["sims"])
    for stage, spec in cfg["evaluation"].items():
        for region in cfg["datasets"]:
            if region == spec.get("region",region):
                capture(f"{stage}-{region}.json", "transfer_duel", "--audit", region,
                        spec["pairs_per_pool"], spec["sims"], spec["block"], *spec["policies"])
    (run / "summary.json").write_bytes(subprocess.check_output(
        [sys.executable, "tools/leaf_report.py", run, "--models", run / "models"]
    ))
PY
echo "$run"
