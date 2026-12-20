# 联赛训练、手牌推断与套牌专精

> 以下为历史实验，部分牌表由程序生成。旧命令和权重仅供查阅。当前流程见[仅使用赛事登记牌表](registered.md)。

新模型用 `--league` 启用。旧入口和默认策略保持原样。运行对局只需要 Rust 及本地权重，两方使用同一地区的规则，双方牌表公开，手牌、牌库顺序和奖赏仍需推断。

```sh
cargo run --locked --release --example neural_match -- --league zh-CN decks/fuzhou/17.json decks/fuzhou/04.json 2 42 transfer 32 --paired
cargo run --locked --release --example neural_match -- --league en decks/en-fire.json decks/en-water.json 2 42 transfer 32 --paired
```

`--paired` 在同一副发牌上交换策略。最后的 32 是每次决策的搜索预算。库接口为 `Master::load_league(catalog, base, actor, hand)`，依次传入卡库和三个权重文件的路径。底座用 [transfer.bin](../../models/transfer.bin)，策略用 [league.json](../../models/league.json) 或 [specialist-17.json](../../models/specialist-17.json)，手牌推断用 [hand.json](../../models/hand.json)。评估专精效果时需固定模型所用的套牌，使用下文的 `league_meta --compare`。

## 检视一条决策

可用本地示范记录复现行动方的视角。下例选第 0 条回放的第 17 步，两个索引都从零开始。

```sh
mkdir -p target
gzip -dc reports/training/transfer/teachers.jsonl.gz > target/league-teachers.jsonl
cargo run --release --locked --example master -- inspect target/league-teachers.jsonl 0 17 models/league.json
```

`hand` 和 `remembered_prizes` 分别给出自己的手牌与已知奖赏。对手的手牌以 `neural_opponent_estimate` 中的持有概率、期望张数及已确认张数表示。`teacher`、`policy` 和 `search` 可对照示范动作、策略首选和 192 次模拟预算下的选择。`proven_win` 为验证到的获胜首步，空值仅表示没有在预算内找到。

## 模型如何决策

1. **奖赏记忆**。行动方完整检视牌库后，可据自己的牌表和已知区域推断剩余奖赏构成。拿奖和明确的交换逐张更新，无法追踪的交换清空记忆。`Game::remembered_prizes()` 不提供排列，部分检视也不会补全未知牌。
2. **回合内取胜**。开启搜索时先调用 [Game::proven_win](../../src/game/lethal.rs)，在屏蔽暗牌的副本上验证最多五步的确定性行动，并交给原规则引擎结算。它只处理能安全证明的部分行动，涉及随机结果、未知抽牌或对手选择时放弃该分支。未找到路径时照常决策。
3. **动作比较**。在冻结的 [Transfer](transfer.md) 上增加一层四头 Transformer，隐藏维度 64，前馈维度 128，新增 43,650 个参数。每步比较最多 12 个合法动作，每个动作有 160 个输入。对同一份假想暗牌，分别模拟候选动作和最多两层自己的连带选择。每层最多取前三个后续选项。伤害、奖赏、场上数量等变化的极值来自不同分支，不能拼成一条承诺可执行的路线。
4. **手牌推断**。用 32 个公开特征和 24 个隐藏单元估计持牌权重。已展示的牌固定保留，剩余部分按未知手牌张数和实际副本数做无放回条件抽样。整手重置或证据不足时回退到均匀抽样。只有离线训练和评估可读取对手真值作为标签。
5. **搜索**。预算 0 仍使用动作特征和浅层试算，跳过取胜验证和树搜索。正预算启用取胜验证，预算至少 2 时可展开搜索。根节点用手牌网络抽取可能的局面，最后两个候选共用样本做配对比较。树内叶节点继续用冻结的 Transfer 估值。PPO 的价值头用于训练和单独评估。

[420 局回放](../../reports/training/upgrade/proofs.json)使用 21 副训练牌表，在 5,488 个回合里只统计每回合第一次可验证且有选择的机会。共找到 255 次，141 次需要多步。直接用通用策略漏掉 10 次，Transfer 漏掉 8 次。开启验证的 League 在这些局面中 255 次均于本回合获胜。这个实验只衡量已发现的机会，无法测量所有可能路线的召回率。

[手牌验证](../../reports/training/upgrade/hand.json)每区使用 64 副开发牌表、128 局，每个局面两种方法各抽样 128 次。只统计有留牌证据、仍有未知手牌的回合首个主要决策。下表衡量已确认副本之外再有至少一张的预测误差，越低越好。

| 地区 | 局面 | 原方法 Brier 分数 | 手牌网络 | 相对降幅 |
|---|---:|---:|---:|---:|
| 简中 | 1,610 | 0.12516 | 0.11701 | 6.52% |
| 英文 | 2,264 | 0.13075 | 0.10920 | 16.48% |

## 训练与选牌

在项目根目录执行。需安装 Rust、gzip、Python 3.10+、NumPy 和 PyTorch。脚本使用仓库内的示范记录，无需联网拉取牌表。每次输出到 `CARGO_TARGET_DIR` 下的新目录，默认在 `target/`，最后一行打印路径。不会覆盖现有模型。

```sh
PYTHON=python3 ./scripts/league-training.sh
```

- [手牌训练](../../examples/hand_train.rs)逐局验证 11,379 场机器人示范，用 187,563 个手牌样本训练四轮。
- [通用策略](../../reports/training/upgrade/league.json)训练 16 轮，每轮 512 局，简中和英文各半。各区使用 336 副训练构筑，简中另含 21 副原始训练牌表。学习方随机分配座位，对手按 40%、40%、20% 分别从当前贪心策略、冻结的 Transfer 和历史策略中选取。约五分之一主动安排镜像。仅用真实终局的胜平负回报 +1、0、−1，忽略被防循环保护替换的动作。每轮更新三遍，PPO 裁剪范围为 0.82 至 1.18。
- [环境矩阵](../../reports/training/upgrade/metagame.json)固定通用策略与预算 0，21 副简中牌表两两换座，每组 32 个种子，合计 13,440 局。平局计半分，同一牌表对自身计 50%。对矩阵做 50,000 轮遗憾匹配，按均匀对手、指定环境和近似纳什分布三个得分中的最低值排序。可向脚本传入一个 JSON 文件，例如 `{"17":3,"4":2}`。键为训练牌表的赛事名次，未列出者权重为零，权重会归一化。
- 本次选到第 17 名牌表。它与第 4 名牌表在均匀环境的得分分别为 66.18% 和 66.07%。排序取决于所测牌表和控制策略，无法据此判定真实赛事的最强套牌。
- [专精策略](../../reports/training/upgrade/specialist-17.json)从通用权重出发，固定学习方牌表再训练 12 轮，每轮 512 局。两次训练合计 14,336 局，793,079 条决策，零截断。每次更新前逐条核对 Rust 和 PyTorch 的价值及动作对数概率，两次训练最大绝对误差均小于 0.000002。

[专精复测](../../reports/training/upgrade/specialist-eval.json)用新种子让两种策略各控制第 17 名牌表，对其余 20 副牌表各打 48 对。每种策略 1,920 局，胜局从 1,239 增至 1,265，计入半分平局后得分从 64.74% 到 66.15%。按种子配对的差值为 +1.41 个百分点，正态近似 95% 区间为 −0.24 至 +3.05 个百分点，仍包含零。

默认由 Rust 并行执行规则和策略推理，PyTorch 优先用 CUDA 更新，否则使用 CPU。可另外启用学习方的批量推理。下例在新目录从已有权重继续一轮，使用新发牌序号，优化器和对手历史重新开始。重复执行需更换输出路径及未使用的序号。

```sh
cargo build --release --locked --example league_games
python3 tools/league.py target/league-batch --start models/league.json --offset 256 --games 128 --rounds 1 --batch-policy
```

[批处理验证](../../reports/training/upgrade/batch-check.json)共处理 7,115 次决策，375 个批次，最大一批 60 次。最多 64 个本地环境通过标准输入输出和 PyTorch 交换数据。规则仍在 CPU 结算。本次验证的权重未并入通用模型。

## 留出评测

所有对局使用公开牌表。每个种子互换两个座位，一半镜像，一半为不同构筑。每回合每个策略有 10 秒，超时、非法行动、库存错误或截断会排除整对。胜率只计胜局。福州第 2、3、9、19、20、21、23、32 名的 8 副留出牌表只覆盖两种牌型。新构筑沿用 [Transfer 的划分](transfer.md)，每区 64 副，训练时可能见过其中的单卡。

| 对局 | 搜索预算 | 胜局 / 有效局 | 胜率 |
|---|---:|---:|---:|
| [Transfer 对 v1](../../reports/training/upgrade/transfer-v1.json) | 256 / 128 | 343 / 512 | 66.99% |
| [League 对 v1](../../reports/training/upgrade/league-v1.json) | 256 / 128 | 397 / 512 | 77.54% |
| [Transfer 对 v1，独立发牌](../../reports/training/upgrade/transfer-v1-equal.json) | 128 / 128 | 703 / 1,024 | 68.65% |
| [League 对 v1，独立发牌](../../reports/training/upgrade/league-v1-equal.json) | 128 / 128 | 697 / 1,024 | 68.07% |
| [League 对 Transfer，福州留出](../../reports/training/upgrade/zh-CN-holdout-32.json) | 32 / 32 | 252 / 512 | 49.22% |
| [League 对 Transfer，简中新构筑](../../reports/training/upgrade/zh-CN-novel-32.json) | 32 / 32 | 523 / 1,024 | 51.07% |
| [League 对 Transfer，英文新构筑](../../reports/training/upgrade/en-novel-32.json) | 32 / 32 | 507 / 1,024 | 49.51% |
| [League 对 Transfer，简中新构筑](../../reports/training/upgrade/zh-CN-novel-0.json) | 0 / 0 | 523 / 1,024 | 51.07% |
| [League 对 Transfer，英文新构筑](../../reports/training/upgrade/en-novel-0.json) | 0 / 0 | 536 / 1,024 | 52.34% |

前两行同用第 12 批发牌和同一版规则引擎。新旧候选模型都可使用更新后的奖赏记忆。按相邻的镜像、异构发牌及换座组成 128 组，胜率差 +10.55 个百分点，配对正态近似 95% 区间为 +5.67 至 +15.43 个百分点。初次[并发运行](../../reports/training/upgrade/concurrent/)时，League、Transfer 分别有 15、11 对出现超时，整批仅用于诊断。表中前两行使用原种子、原时限串行重跑的完整结果。

双方各 128 次模拟时使用第 13 批独立发牌。League 取得 697 胜、1 平、326 负，胜率 68.07%，未达到 70% 目标。按发牌组计算的经验 Bernstein 95% 区间为 59.81% 至 76.33%。同一模拟次数也不保证推理耗时相等。两批发牌不同，不能把跨批差值完全归因于搜索次数。同批发牌下，League 相对 Transfer 的胜率差为 −0.59 个百分点，按 256 组配对的正态近似 95% 区间为 −4.23 至 +3.06 个百分点。

双语新构筑双方各 32 次模拟时，League 合计 1,030 胜、2 平、1,016 负，胜率 50.29%。两种预算复用了相同发牌，不合并计算。按回合预测终局回报的均方误差，简中为 0.7746 对 0.7074，英文为 0.7145 对 0.6573，League 的误差都更大。现有证据不足以证明它稳定强于 Transfer，因而保留原默认设置。

## 复测命令

[运行环境、权重与报告摘要](../../reports/training/upgrade/run.json)记录了本次文件的 SHA-256。训练脚本复跑后三个权重文件逐字节一致。不同平台、编译参数和 PyTorch 版本可能产生浮点差异。旧对手 v1 固定为 `models/neural.json`。下列命令依次执行，各自向标准输出写一份 JSON。

```sh
export RUSTFLAGS="-C target-cpu=native"
cargo build --release --locked --example transfer_duel --example league_proofs --example league_meta
bin="${CARGO_TARGET_DIR:-target}/release/examples"
"$bin/league_proofs"
"$bin/league_meta" 32
"$bin/league_meta" 48 --compare 17 models/specialist-17.json
"$bin/transfer_duel" models/league.json zh-CN holdout 256 256 neural 12
"$bin/transfer_duel" models/transfer.bin zh-CN holdout 256 256 neural 12
"$bin/transfer_duel" models/league.json zh-CN holdout 512 128 neural 13
"$bin/transfer_duel" models/transfer.bin zh-CN holdout 512 128 neural 13
"$bin/transfer_duel" models/league.json zh-CN holdout 256 32 transfer 12
for region in zh-CN en; do
    for sims in 0 32; do
        "$bin/transfer_duel" models/league.json "$region" novel 512 "$sims" transfer 12
    done
done
```
