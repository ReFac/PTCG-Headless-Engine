# 仅使用赛事登记牌表

当前训练池有 **413 副**不同的赛事构筑。抽样决定双方各用哪一副牌，程序不会替换其中的卡。构筑搜索也从同一名单选出完整的 60 张。洗牌、掷硬币和策略探索仍有随机性。

## 牌表来源和隔离

| 环境 | 训练 | 常规留出 | 相似构筑留出 |
|---|---:|---:|---:|
| 简中，2026 年 12 月 6 日福州公开组 | [正赛](../../data/recent/decks.jsonl) 21 副、[预赛](../../data/events/zh-CN/event.json) 96 副 | 正赛 8 副 | 预赛 10 副 |
| 英文，2026 年 12 月 5 日拉斯维加斯大师组 | [第 33 名起](../../data/events/en/event.json) 296 副 | [前 32 名](../../decks/en-event/) | 第 33 名起 32 副 |

[简中名单](../../data/events/zh-CN/split.json)和[英文名单](../../data/events/en/split.json)分别记录来源文件指纹、训练名次、排除原因和完整训练池指纹。福州正赛和预赛各自排名。简中先排正赛，再排预赛。两区独立组牌。不同印刷按同一卡牌的规则编号合并数量，同名不同效果分别统计。

训练脚本先离线核对原始登记与转换后的牌表，再检查比赛当日和本地卡库快照下的合法性。注册信息不明确、无法确认比赛日合法性、重复的构筑都不加入训练。新增名单还排除了与常规留出牌表只差一张或完全相同的构筑。相似构筑组每副牌都来自独立登记，与最近的训练牌表相差 2 至 6 张。两个留出组均用于评测。它们来自同场赛事，结果无法证明对新赛季的泛化能力。

## 选牌和运行

从仓库根目录运行。使用已有权重只需要 Rust。两份示例中双方分别使用同场赛事的第 33 和第 35 名，交换座位各打一局。

```sh
cargo build --locked --release --bin ptcg-headless --example event_split --example neural_match
bin=target/release/examples
"$bin/neural_match" --experts zh-CN event:33 event:35 2 42 regional 32 --paired
"$bin/neural_match" --experts en event:33 event:35 2 42 regional 32 --paired
python3 examples/search.py --region zh-CN --arms 4 --rounds 8 --pairs 2 --holdout 4 --out target/picked.json
```

`--experts` 默认读取 [models/registered](../../models/registered/)，同时核对该地区的手牌估计模型和共享编码器。对手 `regional` 是固定的历史分区模型。对战时双方知道完整牌表，无法直接读取对手手牌、牌库顺序或未翻开奖赏。客户端仍可手动选牌、换图和自定义对局。

[选牌器](metagame.md)报告 `chosen_registration`，可据此按赛事和名次核对原表。`event_split en --training` 或 `event_split zh-CN --training` 导出完整训练数组。[教学脚本](../../examples/train.py)的 `--decks` 会检查两个座位，允许同一规则卡的不同印刷。仅作单卡诊断的 `master exam` 和 `master pool-duel` 与赛事训练分开。

## 训练与复现

```sh
python3 -m pip install -r tools/requirements.txt
PYTHON=python3 ./scripts/event-training.sh --evaluate
```

`PYTHON` 指向安装了 NumPy 和 PyTorch 的 Python 解释器。可省略 `--evaluate` 单独训练。脚本在目标目录中另建实验目录，最后输出路径，不覆盖发布的权重。仅复核示范可用 `./scripts/master-training.sh replay`。保存的训练记录使用 Linux、PyTorch 2.11.0 和 CUDA。硬件和软件版本变化可能影响数值。

1. 从仅在 21 副福州正赛牌表上训练过的 [v1](neural.md) 初始化。两个地区各生成 1,024 局[机器人操作示范](../../reports/training/registered/teachers.jsonl.gz)，每个座位都覆盖该区所有训练牌表。登记牌表来自比赛，动作来自模拟。示范中实际见到简中 266 种、英文 368 种卡，详见[覆盖记录](../../reports/training/registered/transfer.json)。
2. 用上述示范训练共享编码器，分区估计对手手牌。每个地区先训练策略和价值网络，再训练 8 组构筑专家。每阶段 16 轮，每轮 512 局，两个地区合计 32,768 局 PPO 自对战。
3. 学习方从训练名单抽取整副牌。对手有 20% 的机会使用相同牌表，另有 20% 的机会从只差 1 至 6 张的其他登记牌表中选择。没有合适的相似牌表时，从全部训练牌表中抽取。两个阶段分别记录了双方按牌表的出场次数。
4. 另用 10,752 局构建[构筑对阵矩阵](../../reports/training/registered/matchups.html)。[模型来源](../../reports/training/registered/base.json)、双方牌表、组件指纹和每轮出场记录由[回归测试](../../tests/python/test_registered_training.py)复核。旧混合训练权重仅用于对照。

## 固定对手评测

[评测方案](../../reports/training/registered/protocol.json)固定使用最后一轮。新旧模型分别对战相同的历史分区模型，用相同的牌表和发牌种子交换座位。胜率为胜局除以全部有效局，平局不计胜。下表均为模拟结果，每行的局数是每版各自的局数。

| 测试组 | 每版局数 | 仅登记牌表训练 | 上一版混合训练 |
|---|---:|---:|---:|
| 简中，32 次搜索 | 1,024 | 51.66% | 51.37% |
| 英文，32 次搜索 | 1,024 | 48.93% | 49.90% |
| [两区合计，32 次搜索](../../reports/training/registered/summary-32.json) | 2,048 | 50.29% | 50.63% |
| [两区合计，关闭搜索](../../reports/training/registered/summary-0.json) | 2,048 | 49.02% | 49.17% |
| [相似构筑，32 次搜索](../../reports/training/registered/summary-siblings.json) | 512 | 45.31% | 53.32% |

主评测 1,030 胜、1 平、1,017 负，差值为 −0.34 个百分点。按发牌区组计算的配对差值 95% 正态近似区间为 −3.12 至 +2.44 个百分点。相似构筑组低 8.01 个百分点，尤其需要改善英文相似构筑。编码器、手牌估计和策略都重新训练了，单靠这组对照不能确定是哪项改变导致了差异。两个搜索预算重复使用相同发牌，不能合并扩大样本。

另一项[简中对 v1 复测](../../reports/training/registered/registered-v1.json)在福州 8 副留出牌表上采用第 24 批发牌、128 次模拟，708 胜、1 平、315 负，胜率 **69.14%**，未达到 70%。该组对手和搜索预算均与主评测不同。
