# PTCG Headless Engine

## English

Install stable Rust with [rustup](https://rustup.rs/). On macOS, install the Xcode Command Line Tools with `xcode-select --install` if needed. On Linux, make sure a C linker is available. From the repository root, build the engine and run one local match with the English example decks.

```sh
cargo build --release --locked
./target/release/ptcg-headless run en decks/en-fire.json decks/en-water.json 1 42
```

The last two arguments set the number of games and the starting seed. The command prints one JSON summary. Use `--help` to list commands. The engine reads the bundled card data and runs offline. If you move the executable away from the project, set `PTCG_HEADLESS_ROOT` to the project directory. Deck paths remain relative to the working directory.

For the optional [GPUI desktop client](engine/desktop.md), run `./scripts/gui.sh`.

## 简体中文

使用 [rustup](https://rustup.rs/) 安装稳定版 Rust。macOS 如缺少编译工具，可执行 `xcode-select --install`。Linux 需要可用的 C 链接器。在仓库根目录执行以下命令，编译引擎并使用简中示例牌组运行一局。

```sh
cargo build --release --locked
./target/release/ptcg-headless run zh-CN decks/zh-CN-fire.json decks/zh-CN-water.json 1 42
```

最后两个参数分别为对局数和起始随机种子。命令会输出 JSON 格式的对局汇总。使用 `--help` 查看命令。引擎使用随项目提供的卡牌数据，可离线运行。如将可执行文件移出项目，可用 `PTCG_HEADLESS_ROOT` 指定项目根目录。相对牌组路径仍以当前工作目录为准。

[接口说明](engine/api.md) · [对战规则](engine/rules.md) · [卡牌目录](cards/catalog.md) · [回放](engine/trace.md)

本地人机对战、观战或组牌可使用[可选桌面端](engine/desktop.md)，运行 `./scripts/gui.sh` 启动。
