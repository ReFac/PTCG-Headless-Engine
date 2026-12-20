#!/bin/sh
# Compare a candidate pair to the frozen regional opponents on the same deals.
set -eu
cd "$(dirname "$0")/.."
if [ "$#" != 2 ]; then
    echo "Usage: $0 MODEL_PREFIX REPORT_DIR" >&2
    exit 2
fi
prefix=$1
out=$2
mkdir -p "$out"
duel="${CARGO_TARGET_DIR:-target}/release/examples/transfer_duel"
export PTCG_AI_TIMEOUT_MS=10000
for budget in 0 32; do
    for cohort in zh-CN-holdout en-event; do
        lang=${cohort%-*}
        split=${cohort##*-}
        echo "Evaluating $prefix $cohort $budget" >&2
        "$duel" "$prefix-$lang.json" "$lang" "$split" 512 "$budget" regional 26 > "$out/$cohort-$budget.tmp"
        mv "$out/$cohort-$budget.tmp" "$out/$cohort-$budget.json"
    done
done
for lang in zh-CN en; do
    "$duel" "$prefix-$lang.json" "$lang" siblings 128 32 regional 26 > "$out/$lang-siblings-32.tmp"
    mv "$out/$lang-siblings-32.tmp" "$out/$lang-siblings-32.json"
done
