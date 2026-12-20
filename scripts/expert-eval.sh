#!/bin/sh
# Evaluate final policies only on archived registrations, with matched opponents.
set -eu
cd "$(dirname "$0")/.."
if [ "$#" -ne 2 ]; then
    echo "Usage: $0 MODEL_DIRECTORY REPORT_DIRECTORY" >&2
    exit 2
fi
models=$1
reports=$2
python_bin=${PYTHON:-python3}
prefix="$models/event"
if [ ! -f "$prefix-zh-CN.json" ] && [ -f "$models/experts-zh-CN.json" ]; then
    prefix="$models/experts"
fi
for lang in zh-CN en; do
    test -f "$prefix-$lang.json" || { echo "Missing $prefix-$lang.json" >&2; exit 1; }
done
mkdir -p "$reports"
protocol=reports/training/registered/protocol.json
if [ ! -f "$reports/protocol.json" ]; then
    cp "$protocol" "$reports/protocol.json"
else
    cmp "$protocol" "$reports/protocol.json"
fi
./scripts/event-eval.sh models/event "$reports/previous"
./scripts/event-eval.sh "$prefix" "$reports"
for budget in 0 32; do
    "$python_bin" tools/event_report.py "$reports" --budget "$budget" > "$reports/summary-$budget.json"
done
"$python_bin" tools/event_report.py "$reports" --siblings > "$reports/summary-siblings.json"
