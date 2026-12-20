@echo off
rem Native Windows verification. Keep the three Cargo target directories separate.
setlocal
chcp 65001 >nul
cd /d "%~dp0.." || exit /b 1
set "PTCG_HEADLESS_ROOT=%CD%"
set "PYTHONUTF8=1"
set "CARGO_TARGET_DIR="
set "RUST_MIN_STACK=16777216"

for %%M in (Cargo.toml net\Cargo.toml gui\Cargo.toml) do (
    cargo fmt --manifest-path %%M --all --check || exit /b 1
    cargo clippy --locked --manifest-path %%M --all-targets -- -D warnings || exit /b 1
)
cargo build --locked --release --bins --examples || exit /b 1
target\release\card-images.exe || exit /b 1
target\release\card-images.exe --check || exit /b 1
target\release\ptcg-headless.exe run en decks\en-event\01.json decks\en-event\02.json 1 42 || exit /b 1
target\release\ptcg-headless.exe run zh-CN decks\fuzhou\01.json decks\fuzhou\02.json 1 42 || exit /b 1
target\release\examples\trace.exe replay reports\engine\trace.jsonl || exit /b 1
cargo test --locked --release --all-targets -- --include-ignored || exit /b 1

for %%M in (net\Cargo.toml gui\Cargo.toml) do (
    cargo build --locked --release --manifest-path %%M || exit /b 1
    cargo test --locked --release --manifest-path %%M || exit /b 1
)
for %%T in (catalog fuzhou_export en_event expand_cn expand_en pool_delta) do (
    python tools\%%T.py --check || exit /b 1
)
for %%L in (en zh-CN) do (
    target\release\examples\event_split.exe %%L --check || exit /b 1
    target\release\examples\expert_matrix.exe %%L --check reports\training\registered\matrix-%%L.json --events || exit /b 1
)
python tools\environment_report.py --require-complete --out target\environment.json || exit /b 1
python -m unittest discover -s tests -p "test_*.py" || exit /b 1
python scripts\package_windows.py || exit /b 1
echo All Windows checks passed.
