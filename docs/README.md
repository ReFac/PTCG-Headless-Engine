# 项目导航 · Project guide

[运行第一局 · Quick start](getting-started.md)　[按系列查卡 · Card sets](../data/sets/README.md)　[对战接口 · API](engine/api.md)

## 从任务出发

| 想做什么 | 先读这里 | 打开相关文件 |
|---|---|---|
| macOS 安装与离线打包 | [macOS 通用版](macos.md) | [打包脚本](../scripts/package_macos.py) |
| Windows 安装、打包和原生检查 | [Windows x64](windows.md) | [桌面启动](../scripts/gui.cmd) · [服务器](../scripts/server.cmd) · [检查脚本](../scripts/check.cmd) |
| 本地人机对战、观战和组牌 | [桌面端使用说明](engine/desktop.md) | [启动脚本](../scripts/gui.sh) · [GPUI 源码](../gui/src/) |
| 双人联机、独立服务器和训练样本导出 | [配对与操作记录](engine/pair.md) | [Rust 服务端](../net/src/) · [启动脚本](../scripts/server.sh) |
| 无窗口组牌、换图、检视和回看 | [本地 JSONL 接口](engine/local-client.md) | [共享逻辑](../src/client/) · [命令行入口](../src/bin/local-client.rs) |
| 选择印刷版本与生成卡图 | [卡图管理](cards/art.md) | [无头卡图生成器](../src/bin/card-images.rs) |
| 监督模型与管理超时 | [本地 AI 回合超时](engine/ai-timeout.md) | [无头对战与组牌](../src/client/) |
| 运行对战、调整赛制 | [对战规则](engine/rules.md) · [环境配置](engine/environment.md) | [示例牌组](../decks/) · [配置](../configs/) |
| 查一张卡的印刷编号和准用日期 | [双语目录与去重](cards/catalog.md) | [分弹卡库](../data/sets/README.md) · [发行记录](../data/releases/) |
| 更新卡库 | [简中卡池](cards/cn.md) · [英文卡池](cards/en.md) · [简中发行表](cards/releases-cn.md) · [英文发行表](cards/releases-en.md) | [简中抓取](../tools/cn_cards.py) · [英文抓取](../tools/en.py) · [重建目录](../tools/catalog.py) |
| 检查卡牌效果和覆盖范围 | [效果实现](cards/effects.md) · [卡牌分类](cards/classify.md) · [卡池变化](cards/pool_delta.md) | [效果表](../data/effects/) · [对照基线](../data/baselines/) · [卡池报告](../reports/cards/) |
| 复现对局、排查规则 | [逐步接口](engine/api.md) · [回放方法](engine/trace.md) | [回放样例](../reports/engine/trace.jsonl) · [规则检查记录](../reports/engine/rules-validation.md) |
| 分析赛事牌表 | [福州超级赛](experiments/recent.md) · [起手与奖赏分布](experiments/openings.md) | [原始牌表](../data/recent/) · [可用牌组](../decks/fuzhou/) · [统计表](../reports/fuzhou/) |
| 对手建模与搜索预算 | [分区训练和换座对照](experiments/response.md) | [逐组胜率](../reports/training/response/summary.json) · [复现实验](../scripts/response-training.sh) |
| 搜索末端估值 | [完整网络与蒸馏对照](experiments/leaf.md) | [训练及计时记录](../reports/training/leaf/) · [复现实验](../scripts/leaf-training.sh) |
| 规划模型与真实构筑 | [训练及搜索对照](experiments/planning.md) · [构筑评估](experiments/registered-field.md) | [分区成绩](../reports/training/planning/summary.json) · [复现脚本](../scripts/planning-training.sh) |
| 比较全部模型 | [双语横评与论文对照](experiments/model-audit.md) | [交互排名](../reports/training/model-audit/index.html) · [逐对成绩](../reports/training/model-audit/summary.json) · [复测脚本](../scripts/model-audit.sh) |
| 仅使用赛事登记牌表 | [训练、选牌与复测](experiments/registered.md) | [简中牌表](../data/events/zh-CN/) · [英文牌表](../data/events/en/) · [分区权重](../models/registered/) · [对阵矩阵](../reports/training/registered/matchups.html) · [训练脚本](../scripts/event-training.sh) |
| 历史训练记录 | [混合训练](experiments/events.md) · [专家模型](experiments/experts.md) · [分区训练](experiments/regional.md) | [联赛](experiments/league.md) · [迁移](experiments/transfer.md) · [全卡池](experiments/master.md) |
| 神经网络与蒙特卡洛树搜索 | [公开牌表训练、对战与复测](experiments/neural.md) | [模型](../models/neural.json) · [训练器](../examples/neural_train.rs) · [对战](../examples/neural_match.rs) · [验收](../examples/neural_duel.rs) |
| 从零训练与复测 | [Zero 训练说明](experiments/zero.md) | [训练器](../examples/zero.rs) · [留出评估](../examples/zero_eval.rs) |
| 运行策略和构筑实验 | [开局选择](experiments/opener-ai.md) · [对战策略](experiments/learn.md) · [构筑评估](experiments/metagame.md) | [示例](../examples/) · [模型](../models/) · [实验报告](../reports/training/) |

## 阅读代码

- **对局流程**从 [命令行入口](../src/main.rs) 进入 [对局状态和合法动作](../src/game.rs)。开局见 [setup.rs](../src/game/setup.rs)，回合间的结算见 [checkup.rs](../src/game/checkup.rs)，昏厥和拿奖见 [knockout.rs](../src/game/knockout.rs)。
- **卡牌处理**从 [双语加载](../src/library.rs) 和 [分弹合并](../src/library/sets.rs) 进入 [卡牌编译](../src/cards.rs)。对局中的效果按 [特性](../src/game/abilities/)、[招式](../src/game/techniques/)、[物品](../src/game/items/) 和 [宝可梦道具](../src/game/equipment.rs) 查找。
- **测试**按范围划分。[对局场景](../src/game/tests/) 直接验证引擎内部状态，[Rust 集成测试](../tests/) 覆盖命令行与卡库，[Python 测试](../tests/python/) 检查数据处理和分析工具。

在项目根目录运行 `./scripts/check.sh` 做完整检查。依赖和检查顺序见[检查脚本](../scripts/check.sh)。
