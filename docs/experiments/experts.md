# 按构筑分类的策略与价值模型

> 以下为历史实验，部分牌表由程序生成。旧命令和权重仅供查阅。当前流程见[仅使用赛事登记牌表](registered.md)。

在四组留出牌表上，[简中](../../models/experts-zh-CN.json)与[英文](../../models/experts-en.json)模型对原[分区模型](regional.md)的总胜率为 **50.07%**。同等训练量下，关闭新增构筑信息的对照组为 **50.63%**。目前没有稳定增益，原入口的默认策略保持不变。使用 `--experts` 可显式选择本轮模型。

## 留出测试

[预设方案](../../reports/training/experts/protocol.json)固定使用最后一轮权重。两个候选方案各自与同一个地区的原分区模型对战，使用相同的 512 次发牌，每次交换策略座位。每组共 1,024 局，半数发牌为同一份登记牌表，半数为不同登记牌表。双方使用相同的搜索预算，胜率只计算获胜的占比。若一局超时、非法或截断，整对排除并报告上下界。本次所有组均无无效配对或防循环干预。

| 测试集 | 分类组胜平负 | 分类组胜率 | 对照组胜率 | 胜率差（百分点） |
|---|---:|---:|---:|---:|
| 福州 8 副留出牌表 | 512 / 2 / 510 | 50.00% | 48.34% | +1.66 |
| 简中 64 副新构筑 | 505 / 0 / 519 | 49.32% | 50.00% | −0.68 |
| 拉斯维加斯 32 强 | 510 / 4 / 510 | 49.80% | 51.66% | −1.86 |
| 英文 64 副新构筑 | 524 / 0 / 500 | 51.17% | 52.54% | −1.37 |
| 四组等权 | 2,051 / 6 / 2,039 | 50.07% | 50.63% | −0.56 |

- [主测试，每次决策搜索 32 次](../../reports/training/experts/summary-32.json)。两组胜率差的配对正态近似 95% 区间为 −1.73 至 +0.60 个百分点。每个统计块保留一组同牌表发牌、一组不同登记发牌以及对应的换座结果，按测试集分层估算方差。保守的 Hoeffding 区间为 −9.05 至 +7.93 个百分点。区间只反映固定模型在这批对局中的抽样波动，未覆盖不同训练种子的波动。
- [辅助测试，关闭搜索](../../reports/training/experts/summary-0.json)。分类组 2,060 胜、4 平、2,032 负，胜率 50.29%。[对照组](../../reports/training/experts/control/summary-0.json)为 50.22%。两档预算复用发牌，单独报告。两组、两档共运行 16,384 局。
- [分组明细](../../reports/training/experts/summary-32.json)的 `matched` 按赛事牌型、座位和发牌配对，平局计半分。英文赛事 32 份登记中有 30 种不同牌表。相同牌型即使核心相同也可能有不同调整卡，保留各自名次。牌型标签只用于事后统计。

## 旧版 v1 复测

主测试后另做[等预算验证](../../reports/training/experts/historical-protocol.json)，只用福州留出的 8 副牌表。双方各搜索 128 次，使用第 24 批发牌。每个模型分别与同一个 [v1](../../models/neural.json) 对战 1,024 局，全部有效。

| 对战 v1 的简中模型 | 胜 / 平 / 负 | 胜率 | 经验 Bernstein 95% 区间 |
|---|---:|---:|---:|
| [分类组](../../reports/training/experts/experts-v1.json) | 707 / 1 / 316 | 69.04% | 60.83%–77.26% |
| [原分区模型](../../reports/training/experts/league-v1.json) | 716 / 1 / 307 | 69.92% | 61.70%–78.14% |

[同批发牌配对胜率差](../../reports/training/experts/historical-delta.json)为 −0.88 个百分点，配对正态近似 95% 区间为 −3.26 至 +1.51 个百分点。两者的观测胜率都没有达到 70%。

## 构筑分类与训练

1. 每区各取 336 副训练构筑，简中另加福州 21 副训练牌表。相同规则卡的印刷版本归一，同名异效分开。拟合前按完整牌表去重。卡位按副本统计，至少 80% 的组内牌表都使用的副本记为核心。若一张卡在组内最多带一张且出现率不超过 20%，就标作备选针对卡，基础能量除外。其余为可调整卡位。频率只提供候选线索，不能确定单卡战术用途。
2. [分组器](../../src/neural/archetype.rs)使用逆文档频率、张数平方根、进化链等信息。相似度分别给规则卡、属性和打法分配 70%、18% 和 12% 的权重。每区用球面 K 均值聚成 8 组。每副牌得到 8 个连续权重，相似度低时逐步回到均匀混合。组名来自代表卡，仅供阅读。
3. 使用冻结的原分区模型且关闭搜索。每区 28 个不同组的组合，每个组合抽 96 对牌表并交换双方位置。两区共 10,752 局。平局计半分，加入等效 8 胜 8 负的中性先验，同组预设为 50%。[交互式矩阵](../../reports/training/experts/matchups.html)可下载后离线打开，切换地区、对阵方向与卡位类型。结果仅适用于训练牌表和该决策策略，不能直接当作真实赛事胜率。
4. 每区冻结原始 Transfer 编码器、分区 Transformer 和手牌模型，新增 8 个策略与价值专家，共 12,816 个可训练参数。新增 33 维输入由双方的 8 维分组权重、双方的 8 维打法与陌生度特征、按双方权重计算的对阵得分组成。己方权重决定各专家的贡献。对局使用公开的起始牌表，无法读取对手实时手牌、奖赏或抽牌顺序。策略影响根节点动作，价值头用于 PPO 和局面预测，搜索叶节点仍用原 Transfer 估值。
5. 每区各 16 轮 PPO，每轮 512 局，使用新发牌。分类组共 16,384 局，[简中](../../reports/training/experts/training-zh-CN.json) 530,779 条决策，[英文](../../reports/training/experts/training-en.json) 352,108 条。对照组另训练 16,384 局，使用相同初始化、参数量、发牌、训练计划和对手选择方式，将专家权重固定为各 1/8，其余新增输入清零。原模型已有的牌表信息保留。这项对照衡量整套新增功能，无法单独判定聚类或克制矩阵的贡献。

## 适用范围

[登记牌表分析](../../reports/training/experts/profiles.json)按名次等权。福州留出的沙奈朵、喷火龙大比鸟两类构筑，距最近组的平均余弦相似度为 0.303，最大专家权重平均只有 19.2%。英文赛事对应为 0.415 和 47.6%。英文训练牌表主要由程序生成，聚类更多反映属性，难以覆盖赛事的 15 种牌型。当前数据更适合分析未见体系的迁移表现。若要检验同一体系内少数卡位变化的收益，需要另留一批核心相同且卡位不同的构筑，并使用独立测试牌表。

## 运行与复现

Rust 推理可直接使用已保存的模型。下列命令依次运行对局、查看单副牌的分组和卡位、再计算配对统计。单卡字段 `unseen` 表示该副本数超出最近组的训练记录。

```sh
cargo run --release --locked --example neural_match -- --experts zh-CN decks/fuzhou/02.json decks/fuzhou/03.json 2 42 regional 32 --paired
cargo run --release --locked --example neural_match -- --experts en decks/en-event/01.json decks/en-event/02.json 2 42 regional 32 --paired
cargo run --release --locked --example expert_matrix -- --inspect reports/training/experts/matrix-zh-CN.json decks/fuzhou/05.json
python3 tools/expert_report.py reports/training/experts --budget 32 --control reports/training/experts/control
```

训练需要 Rust、Python 3.10+、NumPy 和 PyTorch。本次在 Linux 使用 PyTorch 2.11.0+cu128 和 RTX 4090。同机复训时四份模型、训练记录和两份矩阵均逐字节一致。不同平台或依赖版本可能存在浮点差异。脚本写入新的目录，最后一行输出路径。去掉 `--evaluate` 可仅训练。自定义矩阵在训练前核对地区、训练牌表、分组和父模型。

```sh
export RUSTFLAGS="-C target-cpu=native"
PYTHON=python3 ./scripts/expert-training.sh --evaluate
```

复测旧版基准时，在同一环境中执行以下命令。先测试构筑专家，再测试原分区模型。

```sh
cargo build --release --locked --example transfer_duel
for name in experts league; do
    "${CARGO_TARGET_DIR:-target}/release/examples/transfer_duel" "models/$name-zh-CN.json" zh-CN holdout 512 128 neural 24
done
```
