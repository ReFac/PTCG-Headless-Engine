# PTCG Headless Engine

用 Rust 编写的宝可梦集换式卡牌游戏（PTCG）无头对战引擎。**无需安装或启动图形界面**，即可在 Linux 或 macOS 终端离线运行单局对战、批量模拟和回放。项目附简中与英文卡库和示例牌组，也可通过 JSONL 接入自己的客户端。

A headless Pokémon Trading Card Game (PTCG) battle engine written in Rust. **No GUI required.** Run offline matches, batch simulations and replays from a Linux or macOS terminal. Use the bundled English and Simplified Chinese decks or connect your own client over JSONL.

## 运行第一局 · First match

安装 [Rust 稳定版](https://rustup.rs/)，在仓库根目录任选一条命令。首次构建需要下载依赖。

With stable Rust installed, run either command from the repository root. The first build downloads dependencies.

```sh
cargo run --release --locked -- run zh-CN decks/zh-CN-fire.json decks/zh-CN-water.json 1 42
cargo run --release --locked -- run en decks/en-fire.json decks/en-water.json 1 42
```

最后两个参数是对局数和起始种子。把 `1 42` 改为 `100 42` 即可连续模拟 100 局。命令输出一行 JSON，包含双方胜场、平局数、回合数和截断局数。

The last two arguments set the game count and starting seed. Change `1 42` to `100 42` to simulate 100 games. The JSON summary includes wins, draws, turns and truncated games.

## 项目入口 · Explore

| 任务 · Task | 文档 · Guide | 代码与数据 · Files |
| --- | --- | --- |
| 命令行对战 · Headless matches | [运行说明](docs/getting-started.md) · [环境配置](docs/engine/environment.md) | [src/main.rs](src/main.rs) · [configs/](configs/) |
| 接入客户端 · Client integration | [JSONL](docs/engine/local-client.md) · [API](docs/engine/api.md) | [src/client/](src/client/) |
| 查卡与选牌 · Cards and decks | [按系列查卡](data/sets/README.md) | [decks/](decks/) |
| 回放与规则 · Replay and rules | [录制与核验](docs/engine/trace.md) · [规则范围](docs/engine/rules.md) | [示例对局](reports/engine/trace.txt) · [src/game/](src/game/) |
| 可选桌面端 · Optional desktop | [桌面环境与启动](docs/engine/desktop.md) | [gui/](gui/) · [scripts/gui.sh](scripts/gui.sh) |

[安装说明 · Setup](docs/getting-started.md) · [完整导航 · All guides](docs/README.md) · [运行检查 · Checks](scripts/check.sh)

本项目为非官方作品。卡库采用随仓库提供的快照，规则覆盖范围见[效果说明](docs/cards/effects.md)。

This unofficial project uses bundled card snapshots. The [regression notes](reports/engine/rules-validation.md) describe the interactions tested.
