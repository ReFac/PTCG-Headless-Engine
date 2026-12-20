# 双语全卡池训练与对战

> 以下为历史实验，部分牌表由程序生成。旧命令和权重仅供查阅。当前流程见[仅使用赛事登记牌表](registered.md)。

[下载模型](../../models/master.bin) · [逐卡训练记录](../../reports/training/master/coverage.json) · [训练回放](../../reports/training/master/teachers.jsonl.gz) · [独立操作测试](../../reports/training/master/exam.json)

## 对战

从仓库根目录执行。第一条使用简中牌表和搜索策略，第二条只使用蒸馏网络。两条命令都在同一发牌下交换策略座位。

```sh
cargo run --release --locked --example neural_match -- --master zh-CN decks/fuzhou/05.json decks/fuzhou/08.json 2 42 neural 192 --paired
cargo run --release --locked --example neural_match -- --master en decks/en-fire.json decks/en-water.json 2 42 greedy 0 --paired
```

`--master` 后选环境。每局的两副牌都要通过该环境的校验。两份牌表之后依次填写总局数、发牌种子、对手和模拟次数。可用 `master` 自对弈。此命令把同一预算传给双方。下文的历史基准有独立的对手预算。

## 每张卡如何进入训练

训练使用 [2026-12-14 环境快照](../../data/catalog/manifest.json)。遍历两地的可用规则记录，按 `Catalog::canonical_id` 共用向量。相同名称、不同效果的卡有各自的规则身份。异画与等效重印共用学习结果。两地有 1,489 个共同身份。

| 标准环境 | 目标条目 | 进入手牌 | 从手牌打出 | 经特性登场的其余条目 |
|---|---:|---:|---:|---:|
| 简中 | 2,472 | 2,472 | 2,471 | 1 |
| 英文 | 2,187 | 2,187 | 2,186 | 1 |

每个目标有一副合法的 60 张练习牌表。生成器配入进化线、能量、组合卡和常见触发条件。每轮用单独的随机种子尝试最多 64 次自然开局，优先保留实际打出目标卡的完整镜像局。不会强行发牌或指定动作。选取过程偏向展示目标卡，无法代表自然对局中的使用频率。海豚侠 ex 在两地都由特性换入场上。出现和登场不能证明每个招式、触发条件或复杂组合均已学会。

[上一代模型](../../models/neural.json)只为训练套牌中的 135 张卡建立了专属向量。新模型沿用旧网络和已学会的向量，为剩余身份从零初始化向量。每个身份具有一个共享向量和九个区域或动作角色向量，向量宽度 128。模型共 4,074,497 个参数。3,170 个身份均在 Adam 更新和权重衰减前产生过非零梯度，训练后的向量与初始向量均有差异。

训练集含 13,977 场练习回放和 4,096 场旧神经网络示范，共 2,196,100 个操作。示范在 21 副训练牌表上使用每步最多 32 次模拟。数据来源均为机器人。模型在同一批回放上学习三遍，每批 64 场。策略头学习示范动作，价值头学习对应决策方的终局回报。败局中的示范动作也参与模仿。训练不读取对手实际手牌、牌库顺序或发牌种子。

## 模仿效果

第 4 轮使用独立种子，沿用相同练习牌表和示范策略。三个模型在同一批局面中直接选动作，均不执行搜索。剔除只有一个合法动作的局面，动作、目标、支付选择均相同才计入命中。

| 测试范围 | 决策数 | 旧网络 | 新网络清零卡牌向量 | 新网络 |
|---|---:|---:|---:|---:|
| 简中 | 260,494 | 73.38% | 72.54% | 90.83% |
| 英文 | 232,482 | 60.50% | 73.33% | 90.97% |
| 合计 | 492,976 | 67.31% | 72.91% | 90.89% |
| 其中示范从手牌打出目标卡 | 21,744 | 80.60% | 92.53% | 95.38% |

最后一行只包括存在其他合法操作的目标卡出牌时刻，涉及简中 2,464 张、英文 2,183 张。该指标衡量操作一致性，实战胜率另行计量。

## 公开牌表与跨回合搜索

- 网络按张数编码自己的完整注册牌表，区分手牌、场上、弃牌和行动角色。`DeckPlan` 根据副本数、进化线、生命值、招式和基本能量适配性估算培养优先级。
- 搜索假设双方注册牌表公开。用可见区域和已公开检索的牌约束剩余副本。上一回合的贴能量、支援者、备战和进化机会会影响抽样权重。抽牌及拿奖赏会削弱这些线索。概率来自启发式抽样，不能视作确定信息。
- 候选动作在相同的假设手牌及牌序中比较，最多向前模拟四个回合边界，每条快速推演最多 64 个动作。使用终局结果，未终局时综合价值网络、剩余奖赏、场上资源和牌库风险。再用 PUCT 继续展开搜索。不同抽样只共用根节点统计。开局和无法安全重建隐藏区域的状态使用当前合法动作评分。
- 网络输入来自当前行动方的视角。诊断工具在回放中单独采样，不消耗实战随机数。

## 重训与更新卡池

运行以下脚本会在 Cargo 的目标目录下新建独立目录，原模型保持不变。需要稳定版 Rust、Python 3 和 gzip。归档使用 Linux 上的 `RUSTFLAGS="-C target-cpu=native"` 构建，其他平台可能产生浮点差异。

```sh
# 从已验证的训练记录重训
./scripts/master-training.sh replay

# 卡池更新后，重新生成三轮全卡池练习与旧网络示范
./scripts/master-training.sh generate
```

生成器为新卡尝试构造合法的同语言牌表。当前环境中没有前置进化、条件搭档或完整组合时，请检查 [构筑规则](../../examples/master/pool.rs) 和逐卡报告。旧网络示范要求福州训练牌表及其目录签名仍然匹配。轮换后需要在新环境中更新示范来源，或只用新课表自行训练。新环境遇到未注册的规则身份时，旧学生模型会拒绝加载。仅使用新课表的示例如下。

```sh
cargo build --locked --release --example master
bin=target/release/examples/master
"$bin" pool 0 > target/pool.jsonl
"$bin" train target/pool.jsonl 3 target/pool.bin > target/pool-coverage.json
"$bin" exam target/pool.bin 3 > target/pool-exam.json
```

`train` 也允许仅用某位高手的少量示范训练，因此可以产生不满足整池覆盖要求的研究模型。完整训练脚本还会检查是否有未登场、未更新或缺少梯度的卡。逐卡报告里的 `hand` 和 `legal` 统计决策时刻，`played` 统计出牌动作，`on_field` 统计双方场上可见的宝可梦顶层卡次数。梯度检查按共同规则身份汇总。

## 复盘和导入示范

```sh
gzip -dc reports/training/master/teachers.jsonl.gz > target/teachers.jsonl
bin=target/release/examples/master
"$bin" inspect target/teachers.jsonl 13977 17 models/master.bin
"$bin" import zh-CN reports/engine/trace.jsonl both > target/trace-teacher.jsonl
```

`inspect` 的行号和动作序号都从零开始，只能查看选中的示范方。输出原始牌表、自己的手牌、对手持有每张牌的概率及期望张数，并列出示范、纯策略和搜索的动作。没有安全抽样条件时，`opponent_estimate` 为空。

在上面的[第 2 回合样例](../../reports/training/master/decision.json)中，纯网络选中手牌序号 3 的愿增猿。搜索策略和示范方均选中序号 0 的友好宝芬。对手手里至少有一张基本恶能量的估计概率为 26.66%，已确认张数为 0。

引擎 trace 文件包含机器人策略，`import` 保留机器人标记。最后一个参数可选 `0`、`1` 或 `both`。

对于人工标注的可复现对局，保存一个包含以下字段的 JSON 对象，用 `annotate` 生成一条回放。当前没有真人高手数据或视频画面识别功能。只有比赛录像画面而没有完整发牌及动作信息时，无法用这个校验器恢复暗牌。

| 字段 | 含义 |
|---|---|
| `source` | `human:名称` 或 `bot:名称`。该标记由提供者声明，校验程序不认证身份 |
| `region` | `zh-CN` 或 `en` |
| `decks` | 两份套牌对象，键为本地卡牌编号，值为张数 |
| `seed` | 生成该局的引擎发牌种子 |
| `seats` | 两个布尔值，例如 `[true, false]` 只让座位 0 的动作参与训练 |
| `actions` | 双方从开局到终局的全部 `Action` 对象，按顺序排列，须包括所有选择、目标、费用与检索 |

```sh
"$bin" annotate zh-CN annotated-game.json > target/expert.jsonl
cat target/teachers.jsonl target/expert.jsonl > target/combined.jsonl
"$bin" train target/combined.jsonl 3 target/student.bin > target/combined-report.json
```

训练前完整重放所有记录，核对每一步的可见状态、动作、库存和终局。篡改、缺失、重复发牌和步数截断都会导致训练失败。回放中存有双方牌表和种子，分发给观众时应去掉离线复现信息。

## 全卡池实战检查

每张目标卡使用一副练习牌表、一次全新随机发牌。双方使用相同牌表，交换模型座位各打一局。该测试不按目标是否上手挑选发牌。两边都不执行搜索。旧模型只训练过简中牌表，使用英文牌表时没有本地卡号对应的专属向量。

| 环境 | 带循环保护的局数 | 新模型胜 | 平 | 负 | 新模型胜率 |
|---|---:|---:|---:|---:|---:|
| 简中 | 4,944 | 2,583 | 9 | 2,352 | 52.25% |
| 英文 | 4,374 | 2,868 | 10 | 1,496 | 65.57% |

[直接运行两个策略](../../reports/training/master/pool-duel-raw.json)时，3 组简中、7 组英文对局触及 1,024 步上限，整组不计分。典型情形是反复移动伤害指示物或能量。[使用循环保护](../../reports/training/master/pool-duel.json)后，9,318 局均完成。保护器只在同一回合、同一可见局面、再次选择同一个可重复特性时介入，改选合法攻击或结束回合。两边适用相同条件，简中介入 13 次、英文 107 次。规则引擎保留全部合法动作。

```sh
cargo run --release --locked --example master -- pool-duel models/master.bin --raw
cargo run --release --locked --example master -- pool-duel models/master.bin
```

`neural_match` 含 Master 的对局会自动给双方套用保护器。直接调用库的 `Master::policy` 和 `Master::choose` 保留原始决策。自定义训练循环可以为每局创建一个 `TurnGuard::default()`，在调用 `game.step` 前把模型的动作序号传给 `guard.check(&game, index)`。

## 福州牌表对战

官方比赛牌表在这里仅作为模拟输入。福州 32 强有 29 副不同牌表，21 副用于旧网络示范和开发测试，8 副未用于训练。全牌表组包含留出组，不合并计分。每个种子固定两副牌和发牌，交换策略座位各打一局。半数种子使用相同牌表，另半数使用两副不同牌表。胜率按胜局除以有效局数计算，平局不计胜。双方任何一方超时、非法动作或截断都会使整组退出计分。验收工具直接调用各模型，未启用防循环代打。

首次评测使用 192 次模拟，对旧神经网络两组均未达 70%。随后调整高预算下的次数分配，先让候选动作比较相同的隐藏区域样本，再逐批淘汰低分动作。第二次评测改用 256 次模拟和另一组随机种子。旧神经网络始终保持发布时的 128 次模拟。两次测试的预算和发牌不同，不能把胜率变化单独归因于某个改动。每个百分比都只描述该组实测对局。

| 对手 | 192 次，全部 | 192 次，留出 | 256 次，全部 | 256 次，留出 |
|---|---:|---:|---:|---:|
| neural | [69.66%](../../reports/training/master/all-neural.json) | [69.01%](../../reports/training/master/holdout-neural.json) | [72.46%](../../reports/training/master/all-neural-256.json) | [66.60%](../../reports/training/master/holdout-neural-256.json) |
| trained | [91.67%](../../reports/training/master/all-trained.json) | [96.88%](../../reports/training/master/holdout-trained.json) | [93.75%](../../reports/training/master/all-trained-256.json) | [93.75%](../../reports/training/master/holdout-trained-256.json) |
| zero | [98.96%](../../reports/training/master/all-zero.json) | [98.96%](../../reports/training/master/holdout-zero.json) | [97.40%](../../reports/training/master/all-zero-256.json) | [98.96%](../../reports/training/master/holdout-zero-256.json) |
| zero-latest | [97.40%](../../reports/training/master/all-zero-latest.json) | [98.96%](../../reports/training/master/holdout-zero-latest.json) | [97.40%](../../reports/training/master/all-zero-latest-256.json) | [98.96%](../../reports/training/master/holdout-zero-latest-256.json) |
| greedy | [96.35%](../../reports/training/master/all-greedy.json) | [98.96%](../../reports/training/master/holdout-greedy.json) | [96.88%](../../reports/training/master/all-greedy-256.json) | [98.96%](../../reports/training/master/holdout-greedy-256.json) |
| random | [100.00%](../../reports/training/master/all-random.json) | [98.44%](../../reports/training/master/holdout-random.json) | [100.00%](../../reports/training/master/all-random-256.json) | [100.00%](../../reports/training/master/holdout-random-256.json) |

旧神经网络的每组测试在 192 次预算下各打 768 局，在 256 次预算下各打 512 局。其余对手每组各打 192 局。两轮共 6,400 局，未出现超时、非法操作或截断。256 次预算下全牌表对旧神经网络 371 胜、1 平、140 负，留出组 341 胜、0 平、171 负。全牌表实测超过 70%，留出组未达到目标。两组的 95% 区间分别为 58.91% 至 86.01%、52.34% 至 80.87%。现有样本不足以确认长期胜率超过 70%。

每份报告保留逐对局结果、牌表排名、模型指纹、种子范围和置信区间。统计以一组镜像配对和一组异牌配对为一个独立区组，用经验 Bernstein 界避免把换座所得的两局当作互相独立的观测。模型文件和训练数据的 SHA-256 可在[运行记录](../../reports/training/master/run.json)查阅。

复测时分别指定牌表组、配对数量、新模型预算、对手和种子区段。例如对旧神经网络复测这两轮的全牌表组与留出组。

```sh
cargo build --locked --release --example master_duel
for split in all holdout; do
    target/release/examples/master_duel models/master.bin "$split" 384 192 neural 0 > "target/$split-192.json"
    target/release/examples/master_duel models/master.bin "$split" 256 256 neural 1 > "target/$split-256.json"
done
```
