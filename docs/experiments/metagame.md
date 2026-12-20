# 新构筑在福州对手样本中的表现

[研究脚本](../../tools/metagame.py)把 2026 年 12 月 6 日福州超级赛公开组正赛的 [32 份提交牌表](../../data/recent/decks.jsonl)作为对手样本。它固定双方操作策略，为传入的 60 张牌计算加权得分率，供搜索程序或强化学习脚本调用。模拟结果依赖引擎已实现的规则、操作策略和对手权重。样本只涵盖本场 32 强，不能代表全部玩家的使用率。没有采用赛事实际逐局结果。

## 从登记牌表里选一副

```sh
cargo build --release --locked --bin ptcg-headless --example event_split
python3 examples/search.py --region zh-CN --arms 4 --rounds 8 --pairs 2 --holdout 4 --out target/tournament-picked.json
```

[搜索脚本](../../examples/search.py)在同地区[训练名单](registered.md)中按顺序选取前四副合规牌表，以第二副为默认对手。指定 `--base` 时，先按与参考牌表的差异张数排序。可用 `--opponent` 指定单独的测试对手。这两个参数都不会把新牌表加入候选池。自定义环境只能筛掉不合规的候选，候选不足时会报错。

输出文件保留获选牌表的全部规则编号和张数。终端输出的 `chosen_registration` 给出比赛、日期、名次和构筑名称。`training_indices` 和 `chosen_training_index` 对应 `event_split zh-CN --training` 返回的数组，下标从 0 开始。`changes` 描述获选牌表与参考牌表之间的差异。这里的复测只更换发牌种子，胜率仅对应指定对手。

## 两个小实验

从仓库根目录运行，使用 Python 3.10 或更高版本和标准库。默认双方用 [trained 模型](../../models/battle.json)。首条命令构建本地引擎。后两条命令比较第 5、8 名的原牌组，并只对训练阶段得分更高的一副换新种子复测。

```sh
cargo build --release
python3 tools/metagame.py --out reports/training/metagame.json
python3 tools/metagame.py --unique --out reports/training/metagame.unique.json
```

| 对手权重 | 第 5 名初筛 | 第 8 名初筛 | 入选牌表 | 新种子复测得分率 |
| --- | ---: | ---: | --- | ---: |
| [32 名次等权](../../reports/training/metagame.json) | 59.77% | 57.62% | 第 5 名，多龙巴鲁托与黑夜魔灵 | 64.53% |
| [29 构筑等权](../../reports/training/metagame.unique.json) | 61.42% | 62.28% | 第 8 名，密勒顿 | 66.49% |

改变重复构筑的权重会改变候选排序。两次复测使用不同对手分布，得分率无法直接比较。第二次初筛相差不到一个百分点，抽样噪声也可能改变排序。两份候选都曾用于[训练操作策略](learn.md)。本实验只留出随机种子，对手和策略保持不变。结果不能推出新体系的泛化水平，也不能据此认定最强牌组。

## 保持牌表不变，切换引擎环境

```sh
python3 tools/metagame.py --engine-env configs/baseline.json
python3 tools/metagame.py --engine-env configs/synergy.json --out reports/training/metagame.synergy.json
```

`--engine-env` 覆盖配置中的 `engine_env`。两个示例都使用 32 个名次等权和同一批种子。[基线](../../configs/baseline.json)与省略参数时的对局计数一致。[自定义研究条件](../../configs/synergy.json)为双方加入四种实验效果，包括按备战属性和场上特性减费、按本回合抽牌与用牌增伤、按对方伤害指示物增伤、在回合间满足条件时恢复 HP。

在[实验报告](../../reports/training/metagame.synergy.json)中，第 5 名与第 8 名的初筛得分率分别为 68.36% 和 61.23%，入选的第 5 名复测为 64.75%。这些修改仅用于研究，四种效果一同启用，无法从这一次比较分离单项贡献。

## 作为训练脚本的评分函数

下面的例子在内存中用第 5 名的牌表构造候选。减少一张老大的指令，增加一张基本火能量。原文件保持不变。用一个 `open_field()` 上下文连续评估多个候选，可以复用同一个 Rust 进程。

```python
from tools.metagame import load_deck, open_field

base = load_deck(5)
trial = base.copy()
trial["cn-9dc86b9572e878e9"] -= 1
trial["cn-94510224c73d30c6"] += 1

with open_field() as field:
    field.validate(trial)
    winner = max((base, trial), key=field.score)
    print(field.evaluate(winner, split="holdout"))
```

- `field.pool` 用简中功能卡 ID 索引经过两层筛选、允许放入至少 1 张的可执行卡。它可供构筑生成器选择单卡。完整牌表还要经过数量、同名上限、ACE SPEC、基础宝可梦等校验。
- `field.validate(deck)` 对不合规的牌组抛出 `ValueError`，不会自动补牌或删卡。`field.score(deck)` 内部同样执行校验，返回 0 至 1 的浮点数。`field.evaluate(deck)` 额外返回实际对局数、胜负和截断比例与每个对手的原始计数。
- `open_field()` 可传入配置文件路径或读取并修改后的配置字典。搜索阶段固定用 `train`。定好候选后才使用 `holdout`，若根据复测结果继续调参，应另留新种子。

## 自定义对手和候选

复制并编辑 [configs/fuzhou.json](../../configs/fuzhou.json)，通过 `--config 路径` 使用。也可以在命令行重复传入 `--candidate` 覆盖全部候选，例如 `python3 tools/metagame.py --candidate 5 --candidate decks/fuzhou/08.json`。去掉 `--out` 只打印摘要。若可执行文件位于其他位置，可加 `--binary 路径`。

| 配置字段 | 含义 |
| --- | --- |
| `opponents`、`candidates` | 非空列表。整数 1 到 32 指本场名次，字符串指本地 JSON 牌表文件。文件内是功能卡 ID 到正整数张数的映射，可参考 [05.json](../../decks/fuzhou/05.json)。配置中的相对路径以仓库根目录为准 |
| `weights` | 名次字符串或文件路径对应的非负倍率。例如 `{"8": 2, "13": 0}` 表示第 8 名权重翻倍，排除第 13 名 |
| `archetype_weights` | 赛事牌表类型名称对应的非负倍率，例如 `{"沙奈朵": 1.5}`。自定义文件不推断体系。两种倍率相乘，未指定项默认为 1 |
| `mode` | `placements` 按名次合计倍率。第 13、16、24、28 名构筑相同，默认占 4/32。`unique` 取同一构筑所有非零倍率的平均值，默认占 1/29。两种模式最后都把权重归一化 |
| `regulation_marks` | 当前简中快照中的允许标记。基本能量不受此项影响，仍受禁限约束。此筛选只使用代表卡的标记，不能据此判定未来轮换或再版资格 |
| `banned`、`limits` | 实验禁用列表与张数上限。可用功能卡 ID 或完整卡名。同名按所有 ID 合计。例如 `"banned": ["神奇糖果"]`，`"limits": {"老大的指令": 2}`。实验仅收紧现有构筑要求 |
| `exclude_ineligible_opponents` | 默认 `false`，不合规对手使实验终止。开启后排除这些对手并记录原因，对剩余正权重重新归一化。没有合格对手时终止。候选始终必须合法 |
| `engine_env` | 默认 `null`。填写本地配置路径后传给 `cardlab serve zh-CN --env 路径`，Rust 环境限制与 Python 限制同时生效。报告保留引擎返回的环境信息 |
| `policies` | 依次为候选和对手使用的策略，可选 `trained`、`greedy`、`random`、[`zero`](zero.md)。调换席位时，策略跟随牌表 |
| `train`、`holdout`、`limit` | 每组指定开始种子 `seed` 与换座对数 `pairs`。区间不得重叠，种子不得超过无符号 64 位范围。默认每局至多 1,024 步 |

## 计分和复核

每个候选面对每种不同的对手构筑，调用两次 [batch 接口](../engine/api.md)，两次起始种子及局数相同，交换双方牌表和策略。全部候选共用相同种子。完全相同的功能构筑只需计算一次结果，再按配置折算权重。每个候选初筛实跑 29 × 8 × 2 = 464 局，胜出者另跑 29 × 32 × 2 = 1,856 局。初筛同分时沿用候选列表的先后顺序。

单个对手得分率为 `(胜 + 和 × 0.5) / 总局数`，其中截断单列且得 0 分。总分是各对手得分率的加权平均。报告中 `by_opponent` 各行与顶层 `opponents` 顺序一致。相同种子的换座局和重复名次相关，不能把重复加权视为增加了独立样本。出现截断时先查看 `rates.truncated`，并检查步数限制对排序的影响。

单元测试覆盖权重、换座、留出、过滤和配置错误。已构建 release 二进制时还会执行两个本地引擎集成测试，验证两种环境和改牌后的合法性。

```sh
python3 -m unittest discover -s tests -p 'test_metagame.py'
```
