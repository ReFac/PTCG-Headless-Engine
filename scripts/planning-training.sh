#!/bin/sh
# Start with the frozen registered parent and the archived training-only field.
set -eu
cd "$(dirname "$0")/.."
case "$*" in
    '') evaluate=no ;;
    --evaluate) evaluate=yes ;;
    *) echo "Usage: $0 [--evaluate]" >&2; exit 2 ;;
esac
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
export PTCG_AI_TIMEOUT_MS=10000
PYTHON=${PYTHON:-python3}
"$PYTHON" -c 'import torch, numpy'
cargo build --locked --release --bin ptcg-headless --example league_games \
    --example transfer_duel --example event_split --example neural_match --example registered_field
bin="$CARGO_TARGET_DIR/release"
python3 tools/fuzhou_export.py --check >&2
for tool in en_event expand_cn expand_en; do
    python3 "tools/$tool.py" --check --bin "$bin/ptcg-headless" >&2
done
run=$(mktemp -d "$CARGO_TARGET_DIR/planning.XXXXXXXX")
echo "Experiment directory $run" >&2
mkdir "$run/models"
cp models/registered/transfer.bin models/registered/hand-*.json "$run/models/"
cp reports/training/planning/protocol.json "$run/"
for region in zh-CN en; do
    "$bin/examples/event_split" "$region" --check >&2
    cp "reports/training/planning/field-$region.json" "$run/"
    "$PYTHON" tools/planning.py "$region" "$run/$region" >&2
    cp "$run/$region/general.json" "$run/models/general-$region.json"
    cp "$run/$region/specialist.json" "$run/models/planning-$region.json"
    cp "$run/$region/training.json" "$run/training-$region.json"
done
if [ "$evaluate" = yes ]; then
    PTCG_PLANNING_MODELS="$run/models" ./scripts/planning-eval.sh "$run" >&2
fi
echo "$run"
