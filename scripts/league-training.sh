#!/bin/sh
# Local training, selection and specialist validation, leaving published weights intact.
set -eu
if [ "$#" -gt 1 ]; then
    echo "Usage: $0 [rank-weights.json]" >&2
    exit 2
fi
cd "$(dirname "$0")/.."
python_bin=${PYTHON:-python3}
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
mkdir -p "$CARGO_TARGET_DIR"
cargo build --locked --release --example league_meta
bin="$CARGO_TARGET_DIR/release/examples"
run=$(./scripts/regional-training.sh zh-CN)
export PTCG_LEAGUE_MODEL="$run/league-zh-CN.json"
"$bin/league_meta" 32 "$@" > "$run/metagame.json"
rank=$("$python_bin" -c 'import json,sys; print(json.load(open(sys.argv[1]))["ranking"][0]["rank"])' "$run/metagame.json")
"$python_bin" tools/league.py "$run/specialist" --games 512 --rounds 12 --models "$run" --offset 20480 --rank "$rank" --start "$PTCG_LEAGUE_MODEL"
cp "$run/specialist/policy-zh-CN-012.json" "$run/specialist.json"
"$bin/league_meta" 48 --compare "$rank" "$run/specialist.json" > "$run/specialist-eval.json"
echo "$run"
