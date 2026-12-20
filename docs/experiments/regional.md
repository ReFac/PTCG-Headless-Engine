# 简中与英文分区训练

> 以下为历史实验，部分牌表由程序生成。旧命令和权重仅供查阅。当前流程见[仅使用赛事登记牌表](registered.md)。

`--regional` 按地区载入独立策略、局面价值和手牌推断权重。`--league` 仍使用原[双语通用模型](league.md)。入口的默认行为保持不变。全程公开起始牌表，双方手牌、奖赏和抽牌顺序仍是隐藏信息。

```sh
cargo run --release --locked --example neural_match -- --regional en decks/en-event/01.json decks/en-event/02.json 2 42 league 32 --paired
cargo run --release --locked --example neural_match -- --regional zh-CN decks/fuzhou/01.json decks/fuzhou/02.json 2 42 league 32 --paired
```

## 英文赛事

截至 2026 年 12 月 16 日，[Limitless 已完成赛事](https://limitlesstcg.com/tournaments)中最近一场有完整英文标准牌表的大型线下赛是[拉斯维加斯地区锦标赛大师组](https://limitlesstcg.com/tournaments/587)。[主办方](https://www.trainerchampionships.com/event/las-vegas-2027/)将活动列为 12 月 4 至 6 日。Limitless 的索引日期 12 月 3 日单独记录。该组共 2,876 人，卡池从 Temporal Forces 到 Delta Reign。

只保存了[赛事牌表页](https://limitlesstcg.com/tournaments/587/decklists)前 32 名的编号、牌型、卡名和数量，共 1,920 张，204 种印刷编号，15 种牌型。第 1 与第 9 名、第 14 与第 24 名的牌表分别相同，完整保留 32 个名次，共 30 种构筑。桌面版与本地无头客户端切换到英文环境后，可在套牌中搜索 `Las Vegas`。赛事牌表只用于评估。

- [原始记录](../../data/recent/en/decks.jsonl)保留赛事页的系列编号。[转换记录](../../data/recent/en/event.json)列出 8 种基础能量与两张旧版训练家卡对应的现行重印。其余按系列和编号精确匹配，全部核对英文名。没有依据同名猜测宝可梦的能力。
- [可执行牌表](../../decks/en-event/)按名次排列，文件名为 `01.json` 至 `32.json`。每份均通过 2026 年 12 月 5 日和本地当前英文快照的规则验证。官方登记与当前可用印刷存在差异时，应用按等效规则编号运行。
- 在根目录运行 `cargo build --release --locked --bin ptcg-headless` 后，`python3 tools/en_event.py --check` 会离线复核存档、编号和合法性。去掉 `--check` 可重新抓取同一场赛事。

## 训练范围

| 地区 | 策略与价值 | 手牌网络 | PPO 对局 | 学习方决策 | 手牌样本 |
|---|---|---|---:|---:|---:|
| 简中 | [league-zh-CN](../../models/league-zh-CN.json) | [hand-zh-CN](../../models/hand-zh-CN.json) | 8,192 | 533,142 | 86,819 |
| 英文 | [league-en](../../models/league-en.json) | [hand-en](../../models/hand-en.json) | 8,192 | 351,972 | 100,744 |

两个地区都在同一份冻结的 [Transfer 底座](../../models/transfer.bin)上初始化各自的 Transformer 策略和价值头，无共享的可训练参数。手牌网络独立拟合各自地区的示范。每区 16 轮，每轮 512 局，优化器、历史对手、发牌种子和训练样本分离。底座与搜索程序仍共享。原双语模型合计训练 8,192 局，每区 4,096 局，分区方案合计使用了两倍的训练局数。

简中使用 336 副训练构筑及福州 21 副训练牌表，保留 8 副福州牌表做对照。英文使用 336 副训练构筑。拉斯维加斯 32 份牌表没有进入 PPO 训练集，也未与英文手牌网络的 5,547 份示范对局中的任何一副牌完全重复。训练期间可能见过相同单卡。两区各使用 64 副新构筑做额外评估。

## 复测结果

每组固定 512 次发牌，半数同名次、半数不同名次，每次互换座位。胜率为分区模型胜局占全部有效对局的比例，平局不计胜。相同测试集的两档预算复用发牌，不合并统计。每方每回合限时 10 秒，所有报告均无无效配对、截断或防循环干预。

| 测试集 | 双方预算 0 | 双方预算 32 | 预算 32 胜平负 | 胜率 95% 区间 |
|---|---:|---:|---:|---:|
| [福州留出](../../reports/training/regional/zh-CN-holdout-32.json) | 47.46% | 48.44% | 496 / 0 / 528 | 40.28%–56.59% |
| [简中新构筑](../../reports/training/regional/zh-CN-novel-32.json) | 49.61% | 50.78% | 520 / 0 / 504 | 43.13%–58.43% |
| [拉斯维加斯 32 强](../../reports/training/regional/en-event-32.json) | 49.90% | 51.17% | 524 / 1 / 499 | 43.22%–59.13% |
| [英文新构筑](../../reports/training/regional/en-novel-32.json) | 50.49% | 48.83% | 500 / 0 / 524 | 41.16%–56.50% |

双方各 32 次模拟时，四组等权汇总为 2,040 胜、1 平、2,055 负，胜率 49.80%。按相邻的两次发牌及换座分组计算经验 Bernstein 区间，四组均包含 50%。英文赛事组的小幅领先尚不能证明分区策略更强。测试只反映这批模型与牌表的表现。

开发集上，手牌网络对未知副本是否存在的预测误差用 Brier 分数量化，越低越好。在相同的有效局面上，简中从 0.117006 降至 0.116612，英文从 0.109203 升至 0.109223。两者变化都很小。[原始训练与逐局结果](../../reports/training/regional/)包含种子、模型指纹和分组统计。

## 复现

在根目录使用带 NumPy 和 PyTorch 的 Python 3.10+，并安装 Rust 与 gzip。此次使用 Linux、Rust 1.100.1、PyTorch 2.11.0+cu128 和 RTX 4090。CUDA 可用于训练，推理只需要 Rust。脚本只写入新建的输出目录。最后一行给出目录路径，传入单个参数 `en` 或 `zh-CN` 可只训练一个地区。

```sh
export RUSTFLAGS="-C target-cpu=native"
PYTHON=python3 ./scripts/regional-training.sh
```

同机重复训练后，四份权重及训练报告均逐字节相同。用刚生成的模型时，将下面的 `models` 换成输出目录。评测器先在分区策略所在目录找同地区的手牌网络，找不到时使用项目模型目录里的同地区权重。地区标签冲突会拒绝加载。回放检视的 `master inspect` 同样支持分区权重，可通过 `hand_model_region` 核对地区。

```sh
cargo build --release --locked --example transfer_duel
duel="${CARGO_TARGET_DIR:-target}/release/examples/transfer_duel"
for budget in 0 32; do
    "$duel" models/league-zh-CN.json zh-CN holdout 512 "$budget" league 17
    "$duel" models/league-zh-CN.json zh-CN novel 512 "$budget" league 17
    "$duel" models/league-en.json en event 512 "$budget" league 17
    "$duel" models/league-en.json en novel 512 "$budget" league 17
done
```
