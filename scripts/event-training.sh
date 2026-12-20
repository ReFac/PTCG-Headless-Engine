#!/bin/sh
# Only full registered lists participate in training, teacher and evaluation games.
set -eu
cd "$(dirname "$0")/.."
case "$*" in
    '') evaluate=no ;;
    --evaluate) evaluate=yes ;;
    *) echo "Usage: $0 [--evaluate]" >&2; exit 2 ;;
esac
export PYTHON="${PYTHON:-python3}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
export PTCG_AI_TIMEOUT_MS=10000
cargo build --locked --release --example expert_matrix --example transfer_duel
run=$(./scripts/regional-training.sh)
export PTCG_REGISTERED_MODELS="$run"
cp reports/training/registered/protocol.json "$run/"
bin="$CARGO_TARGET_DIR/release/examples"
for r in zh-CN en; do
    "$bin/expert_matrix" "$r" 96 --events > "$run/matrix-$r.json"
    "$PYTHON" tools/league.py "$run/experts-$r" --models "$run" --region "$r" --start "$run/league-$r.json" \
        --matrix "$run/matrix-$r.json" --offset 16384 --rounds 16 --games 512 >&2
    cp "$run/experts-$r/policy-$r-016.json" "$run/event-$r.json"
done
"$PYTHON" tools/expert_matrix_html.py "$run"
if [ "$evaluate" = yes ]; then
    ./scripts/expert-eval.sh "$run" "$run"
    "$PYTHON" tools/expert_report.py "$run" --inspect "$bin/expert_matrix" > "$run/profiles.json"
fi
echo "$run"
