# PrizeSix

在本地组牌、对战，逐步回看每次行动。PrizeSix 是用 Rust 编写的宝可梦集换式卡牌游戏引擎，附简体中文和英文卡库、示例牌组，以及可选的桌面端。

PrizeSix is an offline Pokémon Trading Card Game engine for Linux and macOS. Run matches from the terminal, control a seat over JSONL, or build decks and replay turns in the optional desktop client.

## 运行第一局 · First match

安装 [Rust 稳定版](https://rustup.rs/)，在仓库根目录任选一条命令。首次构建需要下载依赖。

With stable Rust installed, run either command from the repository root. The first build downloads dependencies.

```sh
cargo run --release --locked -- run zh-CN decks/zh-CN-fire.json decks/zh-CN-water.json 1 42
cargo run --release --locked -- run en decks/en-fire.json decks/en-water.json 1 42
```

最后两个参数是对局数和起始种子。命令输出一行 JSON，包含双方胜场、平局数、回合数和截断局数。

The last two arguments set the game count and starting seed. The JSON summary includes wins, draws, turns and truncated games.

## 项目入口 · Explore

| 任务 · Task | 文档 · Guide | 代码与数据 · Files |
| --- | --- | --- |
| 组牌与对战 · Desktop play | [桌面环境与启动](docs/engine/desktop.md) | [gui/](gui/) · [scripts/gui.sh](scripts/gui.sh) |
| 接入客户端 · Client integration | [JSONL](docs/engine/local-client.md) · [API](docs/engine/api.md) | [src/client/](src/client/) |
| 查卡与选牌 · Cards and decks | [按系列查卡](data/sets/README.md) | [decks/](decks/) |
| 回放与规则 · Replay and rules | [录制与核验](docs/engine/trace.md) · [规则范围](docs/engine/rules.md) | [示例对局](reports/engine/trace.txt) · [src/game/](src/game/) |

[安装说明 · Setup](docs/getting-started.md) · [完整导航 · All guides](docs/README.md) · [运行检查 · Checks](scripts/check.sh)

本项目为非官方作品。卡库采用随仓库提供的快照，规则覆盖范围见[效果说明](docs/cards/effects.md)。

This unofficial project uses bundled card snapshots. The [regression notes](reports/engine/rules-validation.md) describe the interactions tested.
