# 项目导航

[English](README.md) · **简体中文**

[项目首页](../README.zh-CN.md)　[快速开始](getting-started.zh-CN.md)　[按系列查卡](../data/sets/README.zh-CN.md)　[对战接口](engine/api.zh-CN.md)

## 从任务出发

| 想做什么 | 先读这里 | 打开相关文件 |
|---|---|---|
| 双人直连与录像校验 | [配对、联机和导出](engine/pair.zh-CN.md) | [独立服务器](../net/) · [启动脚本](../scripts/server.sh) |
| 在 macOS 上构建和打包 | [macOS 使用说明](macos.zh-CN.md) | [打包脚本](../scripts/package_macos.py) |
| 在 Windows x64 上构建与打包 | [Windows 使用说明](windows.zh-CN.md) | [原生检查](../scripts/check.cmd) · [便携包](../scripts/package_windows.py) |
| 本地人机对战、观战和组牌 | [桌面端使用说明](engine/desktop.zh-CN.md) | [启动脚本](../scripts/gui.sh) · [GPUI 源码](../gui/src/) |
| 无窗口组牌、换图、检视和回看 | [本地 JSONL 接口](engine/local-client.zh-CN.md) | [共享逻辑](../src/client/) · [命令行入口](../src/bin/local-client.rs) |
| 选择印刷版本与生成卡图 | [卡图管理](cards/art.zh-CN.md) | [无头卡图生成器](../src/bin/card-images.rs) |
| 设置电脑对手的回合时限 | [本地 AI 回合超时](engine/ai-timeout.zh-CN.md) | [无头对战与组牌](../src/client/) |
| 运行对战、调整赛制 | [对战规则](engine/rules.zh-CN.md) · [环境配置](engine/environment.zh-CN.md) | [示例牌组](../decks/) · [配置](../configs/) |
| 查一张卡的印刷编号和准用日期 | [双语目录与去重](cards/catalog.zh-CN.md) | [分弹卡库](../data/sets/README.zh-CN.md) · [发行记录](../data/releases/) |
| 更新卡库 | [简中卡池](cards/cn.zh-CN.md) · [英文卡池](cards/en.zh-CN.md) · [简中发行表](cards/releases-cn.zh-CN.md) · [英文发行表](cards/releases-en.zh-CN.md) | [简中抓取](../tools/cn_cards.py) · [英文抓取](../tools/en.py) · [重建目录](../tools/catalog.py) |
| 检查卡牌效果和覆盖范围 | [效果实现](cards/effects.zh-CN.md) · [卡牌分类](cards/classify.zh-CN.md) · [卡池变化](cards/pool_delta.zh-CN.md) | [效果表](../data/effects/) · [对照基线](../data/baselines/) · [卡池报告](../reports/cards/) |
| 复现对局、排查规则 | [逐步接口](engine/api.zh-CN.md) · [回放方法](engine/trace.zh-CN.md) | [回放样例](../reports/engine/trace.jsonl) · [规则检查记录](../reports/engine/rules-validation.zh-CN.md) |
| 比较两地赛事牌表 | [赛事档案与使用方式](events/decks.zh-CN.md) | [拉斯维加斯](../decks/en-event/) · [福州](../decks/fuzhou/) · [更多登记牌表](../data/events/) |
| 分析赛事牌表 | [福州超级赛](events/recent.zh-CN.md) · [起手与奖赏分布](events/openings.zh-CN.md) | [原始牌表](../data/recent/) · [可用牌组](../decks/fuzhou/) · [统计表](../reports/fuzhou/) |

## 阅读代码

- **对局流程**从 [命令行入口](../src/main.rs) 进入 [对局状态和合法动作](../src/game.rs)。开局见 [setup.rs](../src/game/setup.rs)，回合间的结算见 [checkup.rs](../src/game/checkup.rs)，昏厥和拿奖见 [knockout.rs](../src/game/knockout.rs)。
- **卡牌处理**从 [双语加载](../src/library.rs) 和 [分弹合并](../src/library/sets.rs) 进入 [卡牌编译](../src/cards.rs)。对局中的效果按 [特性](../src/game/abilities/)、[招式](../src/game/techniques/)、[物品](../src/game/items/) 和 [宝可梦道具](../src/game/equipment.rs) 查找。
- **测试**按范围划分。[对局场景](../src/game/tests/) 直接验证引擎内部状态，[Rust 集成测试](../tests/) 覆盖命令行与卡库，[Python 测试](../tests/python/) 检查数据处理和分析工具。

## 本地检查

无头引擎需要稳定版 Rust、Clippy、rustfmt 和 Python 3.10 以上版本。在项目根目录运行以下命令。

```sh
rustup component add clippy rustfmt
python3 -m venv .venv
. .venv/bin/activate
python3 -m pip install -r tools/requirements.txt
./scripts/check.sh
```

[检查脚本](../scripts/check.sh)会构建引擎、验证卡库与回放，并运行 Rust 压力测试、Python 测试和双人联机测试。[桌面端](engine/desktop.zh-CN.md)有独立依赖，可用 `cargo test --locked --manifest-path gui/Cargo.toml` 单独检查。
