#!/bin/sh
# Evaluate both frozen stages. No checkpoint selection on the test pools.
set -eu
cd "$(dirname "$0")/.."
dir=${1:?Usage: planning-eval.sh NEW_REPORT_DIRECTORY}
mkdir -p "$dir"
bin="${CARGO_TARGET_DIR:-target}"/release/examples/transfer_duel
if [ -z "${PTCG_PLANNING_MODELS:-}" ]; then
    cargo build --locked --release --example transfer_duel
    for file in protocol field-zh-CN field-en training-zh-CN training-en; do
        test ! -e "$dir/$file.json" || { echo "Already exists: $dir/$file.json" >&2; exit 1; }
        cp "reports/training/planning/$file.json" "$dir/"
    done
fi
python3 - "$dir" "$bin" <<'PY'
import json
import subprocess
import sys
from pathlib import Path

directory = Path(sys.argv[1])
cfg = json.loads((directory / "protocol.json").read_bytes())
for stage, spec in cfg["evaluation"].items():
    for lang, old in cfg["historical"].items():
        if spec.get("region", lang) != lang:
            continue
        models = [old if m == "historical" else m for m in spec["policies"]]
        print(stage, lang, *models, flush=True)
        out = directory / f"{stage}-{lang}.json"
        if out.exists():
            raise FileExistsError(out)
        cmd = [sys.argv[2], "--audit", lang, str(spec["pairs_per_pool"]),
               str(spec["sims"]), str(spec["block"]), *models]
        result = subprocess.check_output(cmd)
        with out.open("xb") as f:
            f.write(result)
PY
python3 tools/planning_report.py "$dir" --models "${PTCG_PLANNING_MODELS:-models/registered}" > "$dir/summary.json"
