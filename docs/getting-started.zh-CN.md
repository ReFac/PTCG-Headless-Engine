# 快速开始

[English](getting-started.md) · **简体中文** · [文档目录](README.zh-CN.md)

Windows x64 可直接解压便携版运行 `ptcg-desktop.exe`。从源码启动请使用 `.\scripts\gui.cmd`，详见 [Windows 构建、打包和联机](windows.zh-CN.md)。

## 从源码构建

使用 [rustup](https://rustup.rs/) 安装稳定版 Rust。macOS 如缺少编译工具，可执行 `xcode-select --install`。Linux 需要可用的 C 链接器。如果本地还没有项目，可以先用 Git 下载源码。

```sh
git clone https://github.com/ReFac/PTCG-Headless-Engine.git
cd PTCG-Headless-Engine
```

在仓库根目录执行以下命令，编译引擎并使用福州正赛前两名的牌组运行一局。

```sh
cargo build --release --locked
./target/release/ptcg-headless run zh-CN decks/fuzhou/01.json decks/fuzhou/02.json 1 42
```

最后两个参数分别为对局数和起始随机种子。命令会输出 JSON 格式的对局汇总。使用 `--help` 查看命令。引擎使用随项目提供的卡牌数据，可离线运行。如将可执行文件移出项目，可用 `PTCG_HEADLESS_ROOT` 指定项目根目录。相对牌组路径仍以当前工作目录为准。

## 批量对战

先用 `check` 校验牌组，再按席位顺序把两副牌组的路径传给 `run`。两副牌组应属于同一地区。下面用相同策略比较福州正赛前两名的牌组。

```sh
./target/release/ptcg-headless check zh-CN decks/fuzhou/01.json
./target/release/ptcg-headless run zh-CN decks/fuzhou/01.json decks/fuzhou/02.json 8 42 greedy greedy
```

`8` 表示对局数，`42` 是起始随机种子，之后每局种子加一。最后两个参数分别指定双方的出牌策略，可选 `greedy`（默认）或 `random`。引擎根据可用 CPU 资源调节并行度，最多同时运行 16 局。

| JSON 字段 | 含义 |
|---|---|
| `games`、`wins`、`draws` | 总局数、按牌组顺序排列的双方胜场和平局数 |
| `turns`、`steps` | 整批对局的总回合数和总决策步数 |
| `truncated`、`ai_timeouts` | 达到步数上限的局数，以及发生超时时按席位统计的[超时次数](engine/ai-timeout.zh-CN.md) |

要使用英文牌表，将地区改为 `en`，从 `decks/en-event/` 选择牌组。两地的牌表来源见[赛事牌组](events/decks.zh-CN.md)。比较牌组时，可以固定种子范围和策略，再交换双方席位复测。

## 其他玩法

Linux 和 macOS 上，本地人机对战、观战、组牌或[配对码联机](engine/pair.zh-CN.md)可使用[可选桌面端](engine/desktop.zh-CN.md)，运行 `./scripts/gui.sh` 启动。运行 `./scripts/server.sh --help` 可查看无界面联机服务的用法。

[接口说明](engine/api.zh-CN.md) · [对战规则](engine/rules.zh-CN.md) · [卡牌目录](cards/catalog.zh-CN.md) · [回放](engine/trace.zh-CN.md)
