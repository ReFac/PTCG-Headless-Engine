# PTCG Headless Engine

**无需 GUI，直接在终端批量运行宝可梦卡牌对战。** 一条命令模拟 100 局，输出一行 JSON 汇总。

**Run Pokémon TCG battles in batches without a GUI.** Simulate 100 games from the terminal and get one JSON summary.

[简体中文](#简体中文) · [English](#english) · [卡库 / Card sets](data/sets/README.md) · [JSONL API](docs/engine/api.md)

## 简体中文

### 无界面运行 100 局

引擎用 Rust 编写，支持 Linux、macOS 和 [Windows x64](docs/windows.md)。只需编译命令行程序，无需安装桌面端、启动显示服务或生成卡图。首次构建需要下载依赖，之后可使用仓库自带的卡库离线对战。

在 Linux 或 macOS 上安装 [稳定版 Rust](https://rustup.rs/)，在仓库根目录运行以下命令，让简中火系和水系示例牌组对战 100 局。

```sh
cargo build --release --locked --bin ptcg-headless
./target/release/ptcg-headless run zh-CN decks/zh-CN-fire.json decks/zh-CN-water.json 100 42
```

引擎根据可用 CPU 并行运行多局对战，整批完成后向标准输出写入一行 JSON。上面这组牌的实测结果如下。

```json
{"draws":0,"games":100,"steps":8589,"truncated":0,"turns":2055,"wins":[44,56]}
```

`wins` 按牌组输入顺序排列，火系赢了 44 局，水系赢了 56 局。`draws` 是平局数，`truncated` 是达到每局 1,024 步上限而中止的局数，两者分开统计。`turns` 和 `steps` 分别是整批的总回合数和总动作数。

### 调整批量对战

| 参数 | 示例 | 用法 |
| --- | --- | --- |
| 卡库 | `zh-CN` | 也可用 `en`，两副牌都要匹配所选卡库 |
| 对局数 | `100` | 改成 `1` 可试跑单局，改成 `1000` 可扩大批次 |
| 起始种子 | `42` | 每局递增 1，上例使用 42 至 141 |
| 双方策略 | `greedy random` | 按牌组顺序指定贪心或随机策略，默认双方均为 `greedy` |

例如，让火系使用贪心策略、水系使用随机策略，运行 1,000 局并将汇总保存到文件。

```sh
./target/release/ptcg-headless run zh-CN decks/zh-CN-fire.json decks/zh-CN-water.json \
  1000 42 greedy random > results-zh.json
```

如果要用脚本连续比较多组牌表，可启动 `./target/release/ptcg-headless serve zh-CN`。同一进程只需加载一次卡库。每行发送一条 [`batch` 请求](docs/engine/api.md)，即可逐行读取各组结果。

### 赛事牌表与双人联机

- **换一组牌表**。仓库附带[福州公开组](decks/fuzhou/)和[拉斯维加斯大师组](decks/en-event/)各 32 份牌表。将上面的两条牌组路径换为 `decks/fuzhou/01.json` 和 `decks/fuzhou/02.json` 就能模拟福州前两名的对局。另有 [611 份赛事登记牌表](docs/events/decks.md)可供比较。
- **无界面联机**。在 Linux 或 macOS 运行 `./scripts/server.sh --help`，即可查看如何从终端创建或加入对局。Windows 使用 `.\scripts\server.cmd --help`。双方需要能直接建立 TCP 连接。房主会保存双方牌表和操作，配对码与录像请勿公开。详见[联机与回放](docs/engine/pair.md)。
- **可选桌面端**。支持配对、拖放、逐步回看和可关闭的对战动画。批量对战和独立联机服务均可单独编译。

[安装说明](docs/getting-started.md) · [示例牌组](decks/) · [赛制配置](docs/engine/environment.md) · [录制与回放](docs/engine/trace.md) · [可选桌面端](docs/engine/desktop.md) · [完整导航](docs/README.md)

本项目为非官方作品。卡库使用随仓库发布的快照，规则覆盖范围见[效果说明](docs/cards/effects.md)和[回归测试记录](reports/engine/rules-validation.md)。

## English

### Run 100 games without a GUI

This Rust engine runs on Linux, macOS and [Windows x64](docs/windows.md). Build only the command-line binary. It needs no desktop client, display server or card images. The first build downloads dependencies. After that, matches run offline using the bundled card data.

On Linux or macOS, install [stable Rust](https://rustup.rs/) and run these commands from the repository root to play 100 games between the English Fire and Water decks.

```sh
cargo build --release --locked --bin ptcg-headless
./target/release/ptcg-headless run en decks/en-fire.json decks/en-water.json 100 42
```

The engine runs games in parallel across available CPU cores and writes one JSON line to standard output when the batch finishes. Here is the result from the English decks above.

```json
{"draws":2,"games":100,"steps":8372,"truncated":0,"turns":1994,"wins":[65,33]}
```

`wins` follows deck order. Fire won 65 games and Water won 33. The engine counts ties (`draws`) separately from games that hit the 1,024-step limit (`truncated`). The `turns` and `steps` fields count turns and actions across the entire batch.

### Configure a batch

| Argument | Example | How it works |
| --- | --- | --- |
| Card pool | `en` | Use `en` or `zh-CN`. Both decks must match the selected pool. |
| Games | `100` | Use `1` for a single game or `1000` for a larger batch. |
| Starting seed | `42` | The seed increases by one per game. The example uses 42 through 141. |
| Policies | `greedy random` | Choose `greedy` or `random` for each deck in order. Both default to `greedy`. |

Run 1,000 games with a greedy Fire player and a random Water player, then save the summary to a file.

```sh
./target/release/ptcg-headless run en decks/en-fire.json decks/en-water.json \
  1000 42 greedy random > results-en.json
```

To compare several matchups from a script, start `./target/release/ptcg-headless serve en`. The process loads the card pool once. Send one [`batch` request](docs/engine/api.md) per line and read one summary per matchup.

### Tournament decks and two-player matches

- **Tournament decks.** The [Las Vegas Masters](decks/en-event/) and [Fuzhou Open](decks/fuzhou/) folders each contain 32 lists. Replace the English deck paths above with `decks/en-event/01.json` and `decks/en-event/02.json` to simulate a matchup between the top two Las Vegas lists. The [event archive](docs/events/decks.md) contains 611 additional registrations.
- **Headless multiplayer.** Run `./scripts/server.sh --help` on Linux or macOS, or `.\scripts\server.cmd --help` on Windows, to host or join a match from the terminal. Both players need a direct TCP connection. The host records both decks and all moves. Keep invitations and recordings private. See the [pairing guide](docs/engine/pair.md).
- **Optional desktop.** Pair with another player, drag cards onto the board and replay each turn with animations on or off. The batch engine and multiplayer server build independently of the desktop.

[Setup](docs/getting-started.md) · [Sample decks](decks/) · [Rules configuration](docs/engine/environment.md) · [Record and replay](docs/engine/trace.md) · [Optional desktop](docs/engine/desktop.md) · [All guides](docs/README.md)

This unofficial project uses bundled card snapshots. See the [effect coverage guide](docs/cards/effects.md) and [regression notes](reports/engine/rules-validation.md) for the rules and interactions tested.
