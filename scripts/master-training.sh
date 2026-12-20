#!/bin/sh
# Rebuild the bilingual encoder from the Fuzhou-only v1 and registered games.
set -eu
cd "$(dirname "$0")/.."
case "${1:-generate}" in
    replay|generate) mode=${1:-generate} ;;
    *) echo "Usage: $0 [generate|replay]" >&2; exit 2 ;;
esac
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
cargo build --locked --release --bin ptcg-headless --example registered_base --example event_split
bin="$CARGO_TARGET_DIR/release/examples"
python3 tools/fuzhou_export.py --check >&2
for tool in en_event expand_cn expand_en; do
    python3 "tools/$tool.py" --check --bin "$CARGO_TARGET_DIR/release/ptcg-headless" >&2
done
for region in zh-CN en; do
    "$bin/event_split" "$region" --check >&2
done
dir=$(mktemp -d "$CARGO_TARGET_DIR/registered.XXXXXXXX")
echo "Experiment directory $dir/models" >&2
"$bin/registered_base" "$dir/models" 1024 2 >&2
if [ "$mode" = replay ]; then
    gzip -dc reports/training/registered/teachers.jsonl.gz | cmp - "$dir/models/teachers.jsonl"
fi
echo "$dir/models"
