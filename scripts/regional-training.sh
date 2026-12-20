#!/bin/sh
# Fit the regional hand sampler and policy on the same registered deals.
set -eu
cd "$(dirname "$0")/.."
case "$*" in
    '') set -- zh-CN en ;;
    en|zh-CN) ;;
    *) echo "Usage: $0 [en|zh-CN]" >&2; exit 2 ;;
esac
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
export PYTHON="${PYTHON:-python3}"
"$PYTHON" -c 'import numpy, torch'
cargo build --release --locked --example league_games --example hand_train
bin="$CARGO_TARGET_DIR/release/examples"
run=$(./scripts/master-training.sh)
for r do
    "$bin/hand_train" "$run/teachers.jsonl" "$run/hand-$r.json" "$r" > "$run/hand-report-$r.json"
    "$PYTHON" tools/league.py "$run/regional-$r" --models "$run" --region "$r" --offset 12288 --games 512 --rounds 16 >&2
    cp "$run/regional-$r/policy-$r-016.json" "$run/league-$r.json"
done
echo "$run"
