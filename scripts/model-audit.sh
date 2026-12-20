#!/bin/sh
# Fixed field, then fresh deals for the leading two and a search-budget ablation.
set -eu
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
export PTCG_AI_TIMEOUT_MS=10000
cargo build --locked --release --example transfer_duel --example league_meta --example hand_check --example opening_check --example event_split --bin ptcg-headless
target="$CARGO_TARGET_DIR/release"
bin="$target/examples"
dir=$(mktemp -d "$CARGO_TARGET_DIR/model-audit.XXXXXXXX")
echo "Reports $dir" >&2
cp reports/training/model-audit/protocol.json "$dir/"
python3 tools/fuzhou_export.py --check >&2
for tool in en_event expand_cn expand_en; do
    python3 "tools/$tool.py" --check --bin "$target/ptcg-headless" >&2
done
for lang in zh-CN en; do
    "$bin/event_split" "$lang" --check >&2
    "$bin/transfer_duel" --audit "$lang" 64 0 301 > "$dir/$lang-raw.json"
    "$bin/transfer_duel" --audit "$lang" 32 32 302 > "$dir/$lang-main.json"
    leaders=$(python3 tools/model_audit.py "$dir" --finalists "$lang")
    # The Python validator only emits two identifiers from the frozen field.
    set -- $leaders
    test "$#" = 2
    "$bin/transfer_duel" --audit "$lang" 128 32 303 "$1" "$2" > "$dir/$lang-confirm.json"
    "$bin/transfer_duel" --audit "$lang" 64 32 304 "$1@0" "$1@32" "$1@128" > "$dir/$lang-budgets.json"
    field=$(python3 tools/model_audit.py "$dir" --lineage "$lang")
    set -- $field
    "$bin/transfer_duel" --audit "$lang" 128 32 306 "$@" > "$dir/$lang-lineage.json"
    "$bin/transfer_duel" --audit "$lang" 64 128 307 "$1" "$2" > "$dir/$lang-deep.json"
    "$bin/hand_check" "$lang" > "$dir/hand-$lang.json"
done
PTCG_LEAGUE_MODEL=models/league.json "$bin/league_meta" 128 --compare 17 models/specialist-17.json > "$dir/specialist-17.json"
"$bin/opening_check" > "$dir/opening.json"
python3 tools/model_audit.py "$dir" > "$dir/summary.json"
python3 tools/model_audit_html.py "$dir"
echo "$dir"
