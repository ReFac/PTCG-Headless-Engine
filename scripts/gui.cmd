@echo off
setlocal
chcp 65001 >nul
pushd "%~dp0.." || exit /b 1
set "PTCG_HEADLESS_ROOT=%CD%"
cargo run --quiet --locked --bin card-images || goto failed
cargo run --locked --manifest-path gui\Cargo.toml -- %* || goto failed
popd
exit /b 0

:failed
popd
echo Desktop launch failed. See docs\windows.md for the build requirements.
pause
exit /b 1
