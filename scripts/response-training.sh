#!/bin/sh
# Keep training artifacts and evaluation results separate from published models.
set -eu
cd "$(dirname "$0")/.."
case "$#" in
    0) mode=train ;;
    1) case "$1" in --evaluate|--eval-only) mode=$1 ;; *) mode=invalid ;; esac ;;
    *) mode=invalid ;;
esac
if [ "$mode" = invalid ]; then
    echo "Usage: $0 [--evaluate|--eval-only]" >&2
    exit 2
fi

export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
export PYTHON="${PYTHON:-python3}"
export PTCG_AI_TIMEOUT_MS=10000
set -- --example event_split
if [ "$mode" != --eval-only ]; then
    "$PYTHON" -c 'import numpy, torch'
    set -- "$@" --example rival_samples
fi
if [ "$mode" != train ]; then
    set -- "$@" --example transfer_duel --example leaf_bench
fi
cargo build --locked --release "$@"
run=$(mktemp -d "$CARGO_TARGET_DIR/response.XXXXXXXX")
echo "Experiment directory $run" >&2
cp reports/training/response/protocol.json "$run/"
mkdir "$run/models"
export PTCG_PLANNING_MODELS="$run/models"
python3 - "$CARGO_TARGET_DIR/release/examples" "$run" "$mode" <<'PY' >&2
import json
import os
from pathlib import Path
from shutil import copyfile
import subprocess
import sys
from tempfile import TemporaryDirectory

bin, run = map(Path, sys.argv[1:3])
mode = sys.argv[3]
cfg = json.loads((run / "protocol.json").read_bytes())
published = Path("models/registered")
models = run / "models"
copyfile(published / "transfer.bin", models / "transfer.bin")
for region in cfg["datasets"]:
    subprocess.run([bin / "event_split", region, "--check"], check=True)
    for component in ("hand", "planning", "leaf"):
        name = f"{component}-{region}.json"
        copyfile(published / name, models / name)
    name = f"rival-{region}.json"
    if mode == "--eval-only":
        copyfile(published / name, models / name)
        copyfile(Path("reports/training/response") / name, run / name)
    else:
        with TemporaryDirectory(dir=run) as tmp:
            samples = Path(tmp) / "samples"
            subprocess.run([bin / "rival_samples", region, samples], check=True)
            subprocess.run([os.environ["PYTHON"], "tools/rival_train.py", samples], check=True)
            copyfile(samples / name, models / name)
            copyfile(samples / "training.json", run / name)
        if (published / name).is_file():
            identical = (models / name).read_bytes() == (published / name).read_bytes()
            print(f"{region} weights match the published checkpoint: {identical}", flush=True)

if mode != "train":
    for region in cfg["datasets"]:
        for sims in cfg["benchmark"]["sims"]:
            timed = subprocess.check_output([
                bin / "leaf_bench", region, str(cfg["benchmark"]["positions"]),
                str(sims), "--response",
            ])
            (run / f"bench-{sims}-{region}.json").write_bytes(timed)
    for stage, spec in cfg["stages"].items():
        for region in cfg["datasets"]:
            if region != spec.get("region", region):
                continue
            print(stage, region, *spec["policies"], flush=True)
            result = subprocess.check_output([
                bin / "transfer_duel", "--audit", region, str(spec["pairs_per_pool"]),
                str(spec["sims"]), str(spec["block"]), *spec["policies"],
            ])
            (run / f"{stage}-{region}.json").write_bytes(result)
    result = subprocess.check_output([sys.executable, "tools/response_report.py", run, "--models", models])
    (run / "summary.json").write_bytes(result)
PY
echo "$run"
