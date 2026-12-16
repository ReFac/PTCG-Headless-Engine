@echo off
setlocal
chcp 65001 >nul
for %%I in ("%~dp0..") do set "PTCG_HEADLESS_ROOT=%%~fI"
cargo run --quiet --locked --manifest-path "%PTCG_HEADLESS_ROOT%\net\Cargo.toml" --bin ptcg-server -- %*
exit /b %ERRORLEVEL%
