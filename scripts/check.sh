#!/bin/sh
# Run from any directory on Linux or macOS. Requires stable Rust with clippy
# and rustfmt, plus Python 3.10+ with tools/requirements.txt installed.
set -eu
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR="$PWD/target"
export PTCG_HEADLESS_ROOT="$PWD"

cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo build --locked --release --bins --examples
./target/release/card-images

# The tools use the built binaries and card faces. They can run alongside
# Rust tests, including the full stress suite. Propagate failure from either.
(
    ./target/release/card-images --check
    ./target/release/ptcg-headless run en decks/en-event/01.json decks/en-event/02.json 1 42
    ./target/release/ptcg-headless run zh-CN decks/fuzhou/01.json decks/fuzhou/02.json 1 42
    ./target/release/examples/trace replay reports/engine/trace.jsonl
    python3 tools/catalog.py --check
    python3 tools/fuzhou_export.py --check
    python3 tools/en_event.py --check
    python3 tools/expand_cn.py --check
    python3 tools/expand_en.py --check
    for lang in en zh-CN; do
        ./target/release/examples/event_split "$lang" --check
        ./target/release/examples/expert_matrix "$lang" --check "reports/training/registered/matrix-$lang.json" --events
    done
    python3 tools/environment_report.py --require-complete --out target/environment.json
    python3 tools/pool_delta.py --check
) &
tools=$!
python3 -m unittest discover -s tests -p 'test_*.py' > target/unittest.log 2>&1 &
tests=$!
status=0
cargo test --locked --release --all-targets -- --include-ignored || status=$?
wait "$tools" || status=$?
wait "$tests" || status=$?
cat target/unittest.log
exit "$status"
