#!/bin/sh
# Start the optional desktop client from any working directory.
set -eu
CDPATH='' cd -P "$(dirname "$0")/.."
export PTCG_HEADLESS_ROOT="$PWD"

if ! command -v cargo >/dev/null 2>&1; then
    export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
fi

# Keep the caller's search paths and system packages ahead of Conda.
if [ "$(uname -s)" = Linux ]; then
    pc=${PKG_CONFIG:-pkg-config}
    if command -v "$pc" >/dev/null 2>&1 &&
        ! "$pc" --exists fontconfig xkbcommon xkbcommon-x11 xcb; then
        system=${PKG_CONFIG_LIBDIR:-$("$pc" --variable=pc_path pkg-config || true)}
        for prefix in "${CONDA_PREFIX:-}" "$HOME/anaconda3" "$HOME/miniconda3"; do
            [ -n "$prefix" ] && [ -d "$prefix/lib/pkgconfig" ] || continue
            paths="${PKG_CONFIG_PATH:+$PKG_CONFIG_PATH:}${system:+$system:}$prefix/lib/pkgconfig:$prefix/share/pkgconfig"
            if PKG_CONFIG_PATH="$paths" "$pc" --exists fontconfig xkbcommon xkbcommon-x11 xcb; then
                export PKG_CONFIG_PATH="$paths"
                export LIBRARY_PATH="${LIBRARY_PATH:+$LIBRARY_PATH:}$prefix/lib"
                break
            fi
        done
    fi
fi

# Build missing faces and refresh changed printings before opening the picker.
cargo run --quiet --locked --bin card-images
exec cargo run --locked --manifest-path "$PTCG_HEADLESS_ROOT/gui/Cargo.toml" -- "$@"
