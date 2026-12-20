# 双语新构筑评测

> 以下为历史实验，部分牌表由程序生成。旧命令和权重仅供查阅。当前流程见[仅使用赛事登记牌表](registered.md)。

[迁移模型](../../models/transfer.bin)保留了 [Master](master.md) 的全部 4,074,497 个参数和 3,170 张规则卡的向量。新训练的 16,897 个参数在英文和简中间共享。模型文件包含推理所需的两套权重。旧模型保持独立，原有对局入口的默认设置没有变化。

## 运行

在项目根目录运行。以下命令将新模型与原 Master 交换座位，在同一批发牌上对战。两副牌都必须符合所选地区的规则。

```sh
cargo run --release --locked --example neural_match -- --transfer en decks/en-fire.json decks/en-water.json 2 42 master 32 --paired
cargo run --release --locked --example neural_match -- --transfer zh-CN decks/fuzhou/05.json decks/fuzhou/08.json 2 42 master 32 --paired
```

库调用可使用 `Master::load_transfer`、`Master::value` 和 `Master::choose`。如果卡库更新后出现没有专属向量的卡，迁移模型可以基于通用特征对其决策。命令行报告中的 `master_unembedded_catalog_ids_by_policy` 会列出这些地区编号。只有已关联到规则身份且引擎支持的卡才能参加对局。标准加载、训练和正式评测仍严格要求整张卡表有对应向量。

## 模型学到了什么

共享网络输入包含进化条件、能量缺口、弱点与抵抗、剩余奖赏、场上威胁、牌组内的张数与优先级。它还接收冻结模型的动作概率和局面价值，以及对局策略给出的战术评分。它没有自己的卡号向量表，但会间接使用旧模型掌握的单卡知识。威胁估计只用于排序，实际效果由引擎结算。

双方牌表公开。网络只接收当前行动方的视图，搜索通过抽样构造可能的暗牌。新模型将共享估值用于多回合模拟和 PUCT 树内的叶节点。它还根据模拟预算限制根节点候选数，并提前淘汰低分候选。对战结果包含这两项搜索变化的影响。

[训练记录](../../reports/training/transfer/training.json)来自 11,379 场冻结 Master 的机器人示范，双方都提供标签。每步有三分之一机会使用 32 次模拟，其余使用战术评分和旧网络的联合排序。训练器在更新前逐步核对回放、库存、可见状态、合法动作和终局，重复训练三轮，每轮 1,320,954 次决策。

- 简中 2,472 张和英文 2,187 张规则卡各作为一次构筑目标，组成 4,659 局跨牌组练习。目标卡未必上手。整轮训练中实际打出或登场的卡分别为 2,444 张和 2,157 张。
- 两个地区各增加 336 副训练构筑，每副作为起始牌表打 10 场。简中在 21 副福州训练牌表上调整训练家配比，英文用同属性的两条进化链组牌。
- 另设每区 64 副开发牌表，供选择搜索参数。最终的[简中](../../reports/training/transfer/zh-CN-decks.json)和[英文](../../reports/training/transfer/en-decks.json)测试各用 64 副不同的双进化链构筑。报告中的编号从 1 开始。按跨语言规则身份合并异画后检查重复和接近程度。测试构筑的基础进化家族与新增的训练及开发构筑隔离，全卡池训练仍可能在其他牌组里用过相同单卡。
- 福州第 2、3、9、19、20、21、23、32 名牌表单独保留。生成新示范时不使用这 8 副牌。它们只代表两种牌型。

## 评测结果

每组固定两副牌和发牌，再交换策略座位。半数发牌为镜像，半数使用不同牌表。胜率按胜局除以有效局数计算，平局不计胜。超时、非法操作、库存错误和步数截断会排除整对。下表各组发牌复用，不能把不同设置当成独立样本合计。全部结果和配对置信区间见[逐局报告](../../reports/training/transfer/)。

| 对原 Master 的设置 | 每个地区局数 | 简中胜率 | 英文胜率 |
|---|---:|---:|---:|
| 直接使用策略输出，预算 0 | 4,096 | 52.00% | 51.03% |
| 双方使用联合战术排序，预算 1 | 4,096 | 49.34% | 50.02% |
| 双方各 32 次模拟 | 1,024 | 51.07% | 48.73% |
| 双方屏蔽全部单卡向量，预算 0 | 4,096 | 58.84% | 59.96% |
| 双方屏蔽全部单卡向量，预算 1 | 4,096 | 50.46% | 49.58% |

预算 0 时，迁移模型仍接收战术特征。预算 1 时双方都使用联合排序，不展开搜索树。屏蔽向量只改变推理时的输入，不能模拟从未训练过这些卡的情形。加上相同的战术排序后，胜率优势基本消失。英文屏蔽向量、预算 0 的对局中，防循环保护分别介入 23 次和 785 次。

两个模型对每个回合开始时同一个行动方的可见局面预测终局回报。胜、平、负的目标分别为 1、0、−1。表中均方误差越低越好。同一局内的预测彼此相关，样本量按回合列出。

| 双方各 32 次模拟 | 回合数 | 原 Master | 迁移模型 | 误差降幅 |
|---|---:|---:|---:|---:|
| [简中新组合](../../reports/training/transfer/zh-CN-novel-32.json) | 23,514 | 0.70504 | 0.63775 | 9.54% |
| [英文新组合](../../reports/training/transfer/en-novel-32.json) | 24,388 | 0.73533 | 0.67207 | 8.60% |
| [福州留出](../../reports/training/transfer/zh-CN-holdout-32.json) | 9,383 | 0.81982 | 0.79755 | 2.72% |

新模型的局面估值更准确，等预算下的对战优势尚未得到验证。福州留出组直接对原 Master 的结果为 239 胜、273 负，胜率 46.68%。

## 对旧版 v1 的独立复测

福州留出组使用两个互不重叠的发牌批次。迁移模型与原 Master 各用 256 次模拟，分别挑战用 128 次模拟的 v1。对照的牌表、双方座位和发牌种子一致。没有排除对局。

| 对 v1 的模型 | 第一批 | 第二批 | 1,024 局合计 | 胜率 |
|---|---:|---:|---:|---:|
| 原 Master | [358 胜](../../reports/training/transfer/master-holdout-256-b0.json) | [351 胜](../../reports/training/transfer/master-holdout-256-b1.json) | 709 胜 3 平 312 负 | 69.24% |
| 迁移模型 | [359 胜](../../reports/training/transfer/transfer-holdout-256-b0.json) | [355 胜](../../reports/training/transfer/transfer-holdout-256-b1.json) | 714 胜 1 平 309 负 | 69.73% |

迁移模型比原 Master 多赢了 5 局，差距为 0.49 个百分点。本次没有达到 70% 的目标。此前使用其他发牌和全部 29 副牌表测得的结果不可直接比较。模型、数据和报告的 SHA-256 见[运行记录](../../reports/training/transfer/run.json)。

## 复现

使用 Rust 稳定版。发布记录采用 Linux x86_64 和 `RUSTFLAGS="-C target-cpu=native"`。浮点运算和运行时间可能随平台变化。下面的命令把输出写到本地构建目录。

```sh
cargo build --release --locked --example master --example transfer_duel
bin="${CARGO_TARGET_DIR:-target}/release/examples"
out=$(mktemp -d "${CARGO_TARGET_DIR:-target}/transfer.XXXXXXXX")
gzip -dc reports/training/transfer/teachers.jsonl.gz > "$out/teachers.jsonl"
"$bin/master" adapt "$out/teachers.jsonl" 3 "$out/transfer.bin" > "$out/training.json"
"$bin/master" variants en novel > "$out/decks.json"
"$bin/transfer_duel" "$out/transfer.bin" en novel 512 32 master > "$out/duel.json"
```

从头生成机器人示范时，将上面的解压命令替换为以下两行。若自行添加回放，需重新检查留出组是否泄漏。内置生成器和本次保存的回放均有独立的隔离测试。

```sh
"$bin/master" mix pool 1 > "$out/teachers.jsonl"
"$bin/master" mix variants 10 >> "$out/teachers.jsonl"
```

`transfer_duel` 参数依次为模型、地区、牌组集合、发牌对数、模拟预算、对手、可选发牌批次。对手 `masked` 会同时屏蔽双方专属向量。使用 `master` 时双方预算相同。使用 `neural` 且预算大于 0 时，v1 固定为 128 次模拟。复测福州对照可按下列方式运行。

```sh
for m in master transfer; do
    for b in 0 1; do
        "$bin/transfer_duel" "models/$m.bin" zh-CN holdout 256 256 neural "$b" > "$out/$m-holdout-256-b$b.json"
    done
done
```
