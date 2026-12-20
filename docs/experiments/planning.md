# 公开信息下的分区规划模型

[原始对局](../../reports/training/planning/) · [分区得分](../../reports/training/planning/summary.json) · [实验设置](../../reports/training/planning/protocol.json) · [构筑评估](registered-field.md) · [历史模型横评](model-audit.md)

当前保留原有默认策略。若只接受赛事登记牌表训练的权重，基线仍用 `--experts`。新模型可用 `--plan-gumbel` 试跑较长搜索，或用 `--planning` 测试到下次己方回合为止的搜索。两个开关用的是同一份分区权重。

## 运行

```sh
cargo build --release --locked --example neural_match
bin=target/release/examples/neural_match
"$bin" --plan-gumbel zh-CN event:33 event:35 2 42 experts 32 --paired
"$bin" --plan-gumbel en event:33 event:35 2 42 experts 32 --paired
"$bin" --planning zh-CN event:33 event:35 2 42 plan-puct 32 --paired
```

每次发牌先打一局，双方交换座位再打一局。两区的 `event:名次` 分别指福州预赛和拉斯维加斯大师组。命令行的 `experts` 对应报告中的 `real-event`。报告里的 `event` 指旧混合训练模型。默认新权重为 [planning-zh-CN.json](../../models/registered/planning-zh-CN.json) 和 [planning-en.json](../../models/registered/planning-en.json)，同目录的手牌估计和共享编码器须匹配。可在搜索次数后指定同目录的 `general-地区.json`，使用专精前的权重。

| 命令行 | 根节点选择 | 搜索停止点 |
|---|---|---|
| `--planning` | Gumbel 采样并逐轮减半 | 下次己方回合开始抽牌后 |
| `--plan-short` | PUCT | 下次己方回合开始抽牌后 |
| `--plan-gumbel` | Gumbel 采样并逐轮减半 | 原有四个回合的上限 |
| `--plan-puct` | PUCT | 原有四个回合的上限 |

搜索次数为 0 时只用策略。Gumbel 仅作用于根节点，各轮候选动作共享同一批假想手牌和牌序。每条模拟最多走 64 步。策略和价值网络都读取手牌推断，价值头用于训练及直接估值。为控制开销，模拟末端仍采用冻结编码器的估值和场面分数。各配置按模拟次数比较，耗时不一定相等。

## 评测结果

主比较在看成绩前固定为 `planning` 对 `real-event`，每步最多 32 次模拟。完整配置在两区都落后。增加模拟次数也未能弥补差距。追加试验里的长搜索是在看过部分结果后选定，独立发牌只检验同一批赛事牌表上的稳定性。

| 与本区原赛事模型对战 | 简中得分率 | 英文得分率 |
|---|---:|---:|
| 关闭搜索 | 49.22% | 49.02% |
| 主比较，Gumbel 短搜索 | 43.75% | 40.33% |
| Gumbel 短搜索，128 次模拟 | 40.04% | 41.80% |
| 追加，PUCT 长搜索 | 50.78% | 48.44% |
| 追加，Gumbel 长搜索 | 55.37% | 47.94% |
| 独立复测，Gumbel 长搜索 | 53.42% | 50.88% |

**复测与历史对手。** 长搜索 Gumbel 在新发牌中对简中赛事模型 273 胜、1 平、238 负，得分率 95% 区间为 49.65% 至 57.18%。英文 260 胜、1 平、251 负，区间为 47.17% 至 54.59%。对上次 32 次模拟横评第一名，简中对 `master` 得分率为 49.41%，英文对 `event` 为 49.61%。本次没有证据支持直接替换两区基线。

**简中对旧版 v1 的 70% 目标。** 固定 32 次模拟。这里的胜率只计胜局，分母包括平局。短搜索 512 局胜率为 59.38%。长搜索在[首批 512 局](../../reports/training/planning/long-reference-zh-CN.json)中 362 胜、1 平、149 负，胜率为 70.70%。保持模型和搜索设置不变后，又用[新发牌验证 2,048 局](../../reports/training/planning/confirm-zh-CN.json)，1,449 胜、2 平、597 负，胜率 **70.75%**，得分率 70.80%。常规组胜率 71.68%，相似构筑组 69.82%。合并两组的胜率 95% 近似区间为 68.82% 至 72.69%。两批点估计超过 70%，尚不能断言真实胜率稳定高于该阈值。

**单独改变权重或搜索。** 关闭搜索后，专精版对通用版得分率为简中 49.02%、英文 49.41%。对屏蔽直接手牌推断特征的同一模型分别为 50.20%、50.00%。这两项对照没有显示可靠提升。固定最终权重，32 次模拟下四种配置循环赛中，长搜索 Gumbel 和长搜索 PUCT 分列前两位。两者在新一批直接交手时，Gumbel 得分率分别为 50.78% 和 49.32%，无法确定搜索算法本身有优势。

**计分。** 共安排 22,016 局模型对照，英文有 5 局达到步数上限，连同对应换座共排除 10 局，计分 22,006 局。构筑评估的 30,144 局单独统计。每个比较同时用[常规和相似构筑留出组](registered.md)，简中各 8 和 10 副，英文各 32 和 32 副。每组一半发牌使用同一报名名次，另一半使用不同名次。每次发牌双方换座。单局胜计 1，平计 0.5，负计 0，两组等权。每回合 10 秒，每局 1,024 步，任一座位失败则剔除整对。95% 近似区间按发牌成对计算，未校正多重比较。`registration_scores` 另列同名次、不同名次、按对手名次统计的胜平负，以及逐一剔除某个名次涉及的所有发牌后得分的范围。名次不作为网络输入。牌表来自同一时期，尚未用新赛季、独立赛事或多个训练种子确认泛化。

## 训练和复核

1. 仅在[真实赛事训练池](registered.md)抽取完整的 60 张牌表。两区分开训练。通用阶段每轮轮遍简中 117 副或英文 296 副牌。专精阶段每区用[八组代表](registered-field.md)，各组每轮 64 局。另一方从同区训练池抽取镜像、相似或其他真实构筑。对手按当前策略、历史快照、冻结的联赛策略、赛事专家和迁移模型轮换。
2. [状态编码](../../src/neural/tokens.rs)将己方手牌、双方公开牌表、弃牌、场面、威胁、对手手牌估计和最近四次公开声明组成 16 个向量。每个 32 维。按用途和属性汇总预计张数、组内最高单卡在手概率和最高单卡不确定度。多种卡可承担相同用途，最高单卡概率不能解释为整类卡至少有一张的概率。历史不记录抽牌内容、手牌下标或隐蔽检索结果。
3. [训练器](../../tools/planning.py)冻结原赛事专家。新增的四头注意力层在状态间交换信息，再让合法动作查询状态。先做 16 轮通用 PPO，更新 53,122 个参数。再做 8 轮专精，仅更新 1,040 个参数的八组输出。每轮 512 局，按公开套牌特征混合各组输出。专精前后各保留一个版本。没有用留出得分挑选训练轮次。
4. [简中记录](../../reports/training/planning/training-zh-CN.json)和[英文记录](../../reports/training/planning/training-en.json)合计 24,576 局，分别采集 794,454 和 735,031 个学习方决策。每次更新前逐条核对 Rust 和 PyTorch 输出，价值与所选动作对数概率的最大绝对误差小于 0.000009。训练没有截断或防循环接管。同机按相同设置重新训练，两区四份权重和两份训练日志均逐字节一致。

从仓库根目录运行。推理只需 Rust，复核存档使用 Python 3.10 以上。重新训练还需 NumPy 和 PyTorch，可通过 `PYTHON` 指定环境。脚本将新结果放在独立目录中。

```sh
mkdir -p target
python3 tools/planning_report.py > target/planning-check.json
python3 -m unittest tests.python.test_planning tests.python.test_registered_field
./scripts/planning-eval.sh "$(mktemp -d target/planning-eval.XXXXXXXX)"
./scripts/planning-training.sh --evaluate
```

只训练时省略 `--evaluate`。归档训练和对战使用 Linux、Rust release、`RUSTFLAGS="-C target-cpu=native"` 及 PyTorch 2.11 CUDA。跨设备、编译选项或库版本的浮点差异可能改变后续对局。复核程序检查训练名单、权重和组件指纹、冻结层、种子范围、双方牌表出场数、对手轮换和每次换座的计分。
