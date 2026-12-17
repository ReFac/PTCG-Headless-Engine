# PTCG Headless Engine

[English](README.md) · **简体中文**

用 Rust 编写的宝可梦集换式卡牌游戏（PTCG）对战引擎。**无需图形界面**，即可在终端离线运行对战、批量比较牌组表现，或通过脚本控制每一步操作。

支持 Linux、[macOS](docs/macos.zh-CN.md) 和 [Windows x64](docs/windows.zh-CN.md)。

## 主要功能

- **批量对战**　多核并行模拟，汇总双方胜场、平局和总回合数，输出 JSON。
- **卡库与组牌**　内置简中和英文卡库，可校验自定义牌组，也可直接使用[赛事牌表](docs/events/decks.zh-CN.md)。
- **脚本控制**　通过 [JSONL 接口](docs/engine/api.zh-CN.md)读取当前局面、查询合法动作并推进对局。
- **联机与回放**　支持[双人直连](docs/engine/pair.zh-CN.md)，可保存对局记录并[逐步回放](docs/engine/trace.zh-CN.md)。

[可选桌面端](docs/engine/desktop.zh-CN.md)提供拖放组牌、人机对战和观战功能。

[快速开始](docs/getting-started.zh-CN.md) · [卡牌系列](data/sets/README.zh-CN.md) · [规则说明](docs/engine/rules.zh-CN.md) · [全部文档](docs/README.zh-CN.md)

本项目为非官方作品。
