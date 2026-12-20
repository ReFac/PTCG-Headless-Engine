# 本地 Bot 对局诊断与回放

[trace](../../examples/trace.rs) 记录一次自动对局，并逐步检查双方卡牌是否守恒。适合在训练后定位异常动作、奖励偏差或引擎升级带来的变化。整个过程离线运行。

**诊断日志只能交给离线分析程序。** 文件头包含双方的完整构筑与随机种子，结合动作索引就可以还原隐藏状态。不要把整份日志、摘要或动作序列发给 Bot。训练时请按[逐步对战协议](api.md)单独发送当前决策者的观察。

## 查看一局的中文记录

打开[已生成的文本](../../reports/engine/trace.txt)，或用[只读脚本](../../tools/inspect_trace.py)先核验[本次样例](../../reports/engine/trace.jsonl)再查看。需要 Python 3.10+，不依赖第三方包。

```sh
cargo build --locked --release --example trace
python3 tools/inspect_trace.py reports/engine/trace.jsonl --turn 10
python3 tools/inspect_trace.py reports/engine/trace.jsonl --step 139
```

不指定筛选项时显示整局。回合按发起动作时的回合号筛选，准备阶段为 0。位置从 0 开始，换位或补位会改变编号。区域变化取动作完成后的净差。第 139 步显示座位 1 有一只宝可梦昏厥，座位 0 领取最后一张奖赏。脚本不会接受出牌指令，也不打印实验种子、完整牌组和手牌内容。该文本仅供局后排查。

## 录制与核验

在仓库根目录执行下列命令。输出路径应尚不存在，避免覆盖旧实验。Unix 下文件仅向当前用户开放读写。

```sh
cargo run --release --example trace -- record zh-CN decks/fuzhou/05.json decks/fuzhou/08.json 42 /tmp/match.jsonl
cargo run --release --example trace -- replay /tmp/match.jsonl
```

两个座位默认均用 `greedy`。可以在输出路径后依次指定座位 0、1 的策略。可选 `greedy`、`random`、`trained` 和 [`zero`](../experiments/zero.md)。省略的座位用 `greedy`。`trained` 读取 `models/battle.json`，`zero` 默认读取 `models/zero.json`。回放会核对模型权重摘要。录制时若指定了 `PTCG_ZERO_MODEL`，回放时需要相同权重。

```sh
cargo run --release --example trace -- record zh-CN decks/fuzhou/05.json decks/fuzhou/08.json 43 /tmp/learned.jsonl trained random
cargo run --release --example trace -- replay /tmp/learned.jsonl
cargo run --release --example trace -- record en decks/en-fire.json decks/en-water.json 44 /tmp/en-match.jsonl random greedy
cargo run --release --example trace -- replay /tmp/en-match.jsonl
cargo test --example trace
```

座位编号与两份牌组的输入顺序一致。种子为无符号 64 位整数，策略随机流与 `cardlab run` 同步，每局最多 1024 个动作。回放成功时标准输出包含 `"verified":true` 和终局摘要。请同时检查 `truncated`，为真表示触及决策步数上限。核验成功仅说明记录可以复现。

## 复现实验环境

录制时可用 `--env` 指定本地 JSON 配置。使用[协同效果实验](../../configs/synergy.json)时，可以固定与基准对局相同的牌表、种子和策略，比较两次记录中最先出现不同效果的步骤。该配置会改变对局规则，分析时应把它和默认环境分开统计。

```sh
cargo run --release --example trace -- record zh-CN decks/fuzhou/05.json decks/fuzhou/08.json 42 /tmp/synergy.jsonl --env configs/synergy.json
cargo run --release --example trace -- replay /tmp/synergy.jsonl
```

也可以只调整构筑限制。下面的示例为简中环境设置夜间担架最多两张。05 号牌组使用两张，08 号牌组使用一张。把上限改为一张，05 号牌组会在录制前被拒绝。

```sh
work=$(mktemp -d)
cat > "$work/limit.json" <<'JSON'
{
  "version": 1,
  "region": "zh-CN",
  "label": "夜间担架限两张",
  "limits": {"cn-66f44bcbfce67bb4": 2}
}
JSON
cargo run --release --example trace -- record zh-CN decks/fuzhou/05.json decks/fuzhou/08.json 42 "$work/limit.jsonl" --env "$work/limit.json"
cargo run --release --example trace -- replay "$work/limit.jsonl"
```

配置中的 `region` 可以省略，填写时必须与命令指定的地区相同。解析后的完整配置保存在文件头的 `offline.environment` 中，并参与 `inputs_digest` 校验。回放直接使用内嵌配置，无需原始配置文件，也不接受额外的 `--env` 参数。省略配置时使用默认环境。各地区始终读取项目中的 `data/<region>.jsonl`。

## 阅读 JSONL

每行一个 JSON 对象。只有 `step` 行里的 `public` 用来描述公开变化。第 1 行是文件头，动作编号为 `n` 的记录在第 `n + 1` 行。

| 行类型 | 记录内容 |
|---|---|
| `header` | 格式版本、步数上限、`offline` 实验参数、构筑和配置摘要、可执行卡池摘要、模型摘要和初始观测摘要。构筑只保存卡牌 ID 与数量，原牌组文件可移动 |
| `step` | 选择前的 `turn`、`phase`、`actor`，当前合法动作中的零基 `index`、动作类别 `action`、完整动作摘要 `action_digest`，以及执行后的 `state_digest` 和 `public` |
| `end` | 胜者、结束原因、奖励、回合数、动作数、是否截断。每个座位的 `counts` 依次为累计抽牌数和己方昏厥次数 |

准备阶段双方场面都隐藏，`public` 为 `null`。进入第 1 回合时汇总起手、重抽、额外抽牌与首次回合抽牌。之后 `public.turn` 是动作结算后的回合号，可能与外层的选择回合不同。`coins` 依次给出这一步的抛币结果，`true` 为正面。`stadium` 给出场地所有者及卡牌 ID，空场地为 `null`。

`public.seats[0]` 和 `public.seats[1]` 分别报告双方变化。

- `drawn` 只统计实际抽取的牌。检索、回收和拿奖赏不会增加该数。手牌洗回牌库后可以再次抽到，因此累计抽牌数可能超过 60。
- `knocked_out` 统计本方昏厥次数。回收和缩减备战区造成的离场不计入。`prizes_taken` 和 `prizes_left` 分别表示本方这一步拿取的奖赏数与剩余数。
- `deck_delta`、`hand_count_delta` 和 `discard_delta` 是三个区域的张数净变化。它们不包含手牌内容、奖赏身份或牌库顺序。
- `field` 只列发生改变的位置，每个位置记录 `before` 和 `after`。通常 `slot=0` 为战斗位。`needs_promotion` 为真时，场上单位均待补位。交换和补位会导致多个位置一起改变。
- `counters` 以 10 点伤害为一个指示物。暂存的强制昏厥标记用 `null` 表示。该字段反映每步前后的可见场面，同一步内受到致命伤害并立即离场的单位不会留下中间快照。请用 `knocked_out` 核对昏厥次数。

以下命令仅输出发生昏厥的步骤及双方的计数，方便核对额外奖赏。

```sh
python3 - <<'PY'
import json
with open("/tmp/match.jsonl", encoding="utf-8") as log:
    for line in log:
        row = json.loads(line)
        if not row.get("public"):
            continue
        seats = row["public"]["seats"]
        ko = [s["knocked_out"] for s in seats]
        if any(ko):
            print(row["step"], ko, [s["prizes_taken"] for s in seats])
PY
```

## 定位首个偏差

创建对局时和每次 `step` 后，`Game::audit` 按座位核对牌库、手牌、奖赏、弃牌、进化叠放、能量、道具和场地的卡牌 ID 及数量，并检查结算阶段与合法动作。核验失败会以非零状态退出。

回放用文件头重建对局，并重算指定策略应该选择的动作。索引一致后执行记录的索引，再比对整行，包括动作与执行后当前决策者观测的摘要。摘要未保存完整内部状态，隐藏牌库顺序或随机数发生器的差异可能到影响观察时才被发现。

- `header: mismatch at record.catalog_digest` 表示可执行卡池发生变化。恢复同一代码、依赖、数据和模型版本后再回放。
- `step 12: index mismatch` 表示第 12 次选择已经不同。检查策略、随机流和合法动作顺序。
- `step 12: mismatch at record.public.seats[1].drawn` 指向第 12 步座位 1 的实际抽牌数。核查该动作的结算以及是否跨回合。
- 缺行、增行、次序变化、非法 JSON 和缺失结束行均会报错。记录按 JSON 内容比较，空白和对象键顺序无影响。

摘要采用与项目卡牌修订检查一致的 FNV-1a 64 位算法，可诊断误改或版本漂移。它不提供密码学认证，重新生成整份日志的人仍能构造自洽记录。
