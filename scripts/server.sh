#!/bin/sh
set -eu
PTCG_HEADLESS_ROOT=$(CDPATH='' cd -P "$(dirname "$0")/.." && pwd)
export PTCG_HEADLESS_ROOT
if ! command -v cargo >/dev/null 2>&1; then
    export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
fi
exec cargo run --quiet --locked --manifest-path "$PTCG_HEADLESS_ROOT/net/Cargo.toml" --bin ptcg-server -- "$@"
