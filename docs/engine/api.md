# 逐步对战协议

从仓库根目录运行 `target/release/cardlab serve en` 或 `target/release/cardlab serve zh-CN`。一个进程同时加载两地文字库，再选定一个地区环境，保存一局进行中的对战。标准输入和输出各用每行一条 UTF-8 JSON，写入后刷新缓冲区。读到 EOF 正常退出。可并行启动多个进程。训练驱动负责把当前观测只交给 `actor` 指定的代理，不能把整段交互历史同时发给两个代理。

可追加 `--env configs/baseline.json` 或 `--as-of YYYY-MM-DD` 筛选地区和日期。指定独立 `--cards` 文件的单语实验模式见[目录说明](../cards/catalog.md)。进程不监听网络端口。

## 一个最小会话

以下英文牌组故意只有一种基础宝可梦和基本能量，便于测试协议。实际实验建议读入 [示例牌组](../../decks/)。

```sh
target/release/cardlab serve en <<'JSONL'
{"op":"reset","decks":[{"sv5-44":4,"sve-3":56},{"sv9-30":4,"sve-2":56}],"seed":42}
{"op":"step","index":0}
{"op":"observe"}
{"op":"batch","decks":[{"sv5-44":4,"sve-3":56},{"sv9-30":4,"sve-2":56}],"seed":7,"games":100,"policies":["random","greedy"]}
{"op":"learner_reset","decks":[{"sv5-44":4,"sve-3":56},{"sv9-30":4,"sve-2":56}],"learner":0,"opponent":"greedy","seed":42}
JSONL
```

| 请求 | 响应和边界 |
|---|---|
| `{"op":"pool"}` | 本地身份数 `records`、合规数 `eligible`、可用数 `playable`、卡牌定义 `cards` 和生效环境 `env`。每个进程只需取一次 |
| `{"op":"coverage"}` | 地区、日期、各类合规及可执行数量、未接入 ID、排除原因与待处理字段 `fields` |
| `{"op":"card","id":"sv5-44"}` | 统一 ID、双语原始记录和印刷列表 `catalog`、本地生效字段 `source`、可执行定义 `compiled` 及排除原因 `excluded`。未知 ID 返回错误 |
| `{"op":"validate","deck":{"sv5-44":4,"sve-3":56}}` | 成功时返回 `valid=true` 和已归一化的 `deck`。失败给出原因，不创建新对局 |
| `learner_reset` | 在 `reset` 字段上增加 `learner` 座位和 `opponent` 策略。自动执行对手的所有决策，直到需要学习者选择或已终局 |
| `reset` | 两套 ID 到数量的映射和无符号 64 位种子。可传正整数 `limit`，默认 1024 次动作。返回选先后的观察。失败保留上一局 |
| `observe` | 再次读取当前观察，不消耗随机数 |
| `step` | `index` 是上一条响应中 `actions` 数组的零基位置。返回结算后的下一观察，可能仍是同一座位行动 |
| `batch` | 除 `reset` 的字段外需要正整数 `games`。可传 `policies`，默认为两个 greedy。各局并行统计，不影响当前逐步对局 |
| 非法请求 | `{"error":"..."}`。错误动作、终局后的继续操作、未知字段或不支持的卡牌都会报错 |

策略名可用 `random`、`greedy`、`trained` 或 [`zero`](../experiments/zero.md)。在 `learner_reset` 模式，一个 `step` 可跨越多个内部动作。终局和截断只返回 `phase`、`actor`、空 `actions`、`outcome`、`reward`、`terminated`、`truncated`、`steps` 和 `turn`。不要读取终局手牌。可信的训练驱动负责保管种子、对手牌表和[完整诊断日志](trace.md)，这些信息不能作为策略输入。

`batch` 和 `run` 从 `seed` 开始逐局加一，超过 64 位无符号整数上限后从 0 继续。并发数由系统可用并行度决定，最多 16 路。每局独立计时，比较复现实验时请核对 `ai_timeouts`。

Rust 调用方可用 `Game::prepare` 校验一次牌组组合，随后按种子创建独立对局。逐步核对实体卡时，用同一份 `Catalog` 为每副牌调用一次 `inventory`，再把结果传给 `Game::audit_inventory`。清单包含双方完整牌表，只供对局管理程序使用。

## 单人调试

`player_reset` 只连接本地一个玩家席位和一个固定 Bot。座位为 0 或 1。`step` 的参数仍为 `actions` 中的下标。程序会代跑对手，停在下一次玩家决策或终局。玩家与 Bot 各自只收到允许查看的信息。`reset`、`learner_reset`、`batch` 和 `run` 不计比赛时间，策略动作表中也没有认输。

在项目根目录运行以下示例。第三个请求尝试查看暗置的奖赏卡，会返回错误，局面保持不变。

```sh
target/release/cardlab serve en <<'JSONL'
{"op":"player_reset","player":0,"opponent":"greedy","decks":[{"sv5-44":4,"sve-3":56},{"sv9-30":4,"sve-2":56}],"seed":42,"options":{"clock":{"format":"international_swiss","round_minutes":30},"mulligan_judge":"international"}}
{"op":"inspect","target":{"zone":"hand","index":0}}
{"op":"inspect","target":{"zone":"prize","seat":0,"index":0}}
{"op":"clock","elapsed_ms":1800000}
{"op":"concede"}
JSONL
```

| 操作 | 可见范围或效果 |
|---|---|
| `inspect` | 返回所选位置对应的 `card` 详情，不消耗步数或随机数。`hand` 和 `visible_top` 取 `index`，`discard` 和 `prize` 取 `seat` 与 `index`，`field` 取 `seat` 与 `slot` 查看当前形态。`stadium` 可传 `right:true` 检查右半。仅能看到公开牌、自己的手牌和当前效果允许看的位置 |
| `concede` | 有效玩家对局中主动结束，`outcome.reason` 为 `conceded`，对手胜。玩家终局只保留结果和控制状态 |
| `clock` | 仅在配置 `options.clock` 后接受调用。由宿主在决策边界传入扣除裁判延时后的累计毫秒 `elapsed_ms`。输入须单调不减。时钟不会自行运行，未启用时返回 `null` |
| `options.mulligan_judge` | 默认不干预。显式传 `mainland` 或 `international` 会在首次满足当地门槛后启用裁判重抽程序。`boards[].judge_reveal` 记录该流程中合法展示的牌 |

### 三类可选择的结算

1. 当 `pending.Claim` 存在，`remaining` 是还需拿的张数，`selected` 是本批已选位置的位掩码。用 `resolve.index` 指向奖赏区的零基位置。每步从返回的 `actions` 里选，向 `step` 传动作在数组中的下标。选满前不揭示暗牌。结算后未领取的牌按原顺序紧凑编号。`face_up_prizes` 同步更新。玩家使用「奈奈美的协助」查看时，`visible_top` 按原奖赏位置返回。窗口关闭后不能再通过 `inspect` 查看暗牌。
2. 当 `pending` 为 `"CheckOrder"`，`resolve.index` 对应 `check_effects` 内要先执行的效果。`conditions` 表示整组特殊状态，`frost`、`sand_stream`、`forest_miasma`、`blessing` 各自按来源结算。`slots` 和 `targets` 使用场上位置的位掩码。只剩一个效果时自动完成，[决定权随地区变化](rules.md)。
3. 当 `pending.Equipment.EndOrder` 存在，`resolve.index` 为 0 时先处理「纳莉」，为 1 时先处理「力之沙漏」。两种顺序都要等攻击造成的昏厥、领奖和补位完成后才可选。

### 单局计时配置

| `options.clock` | 到时后如何处理 |
|---|---|
| `{"format":"fuzhou2026"}` | [2026 福州超级赛正赛](https://www.pokemon.cn/tcg/event/24745.html)为 35 分钟。完成当前回合，若是先攻方，后攻方再行动一次。最终回合判定前不进行宝可梦检查。若较少方剩余奖赏至多 2 张且双方不同，该方胜。否则继续至满足上述条件或正常决胜 |
| `{"format":"international_swiss","round_minutes":30}` | 时长按活动填写。当前回合后再进行 3 回合。若在宝可梦检查时叫时，从下一回合算第 1 回合。仍未决出胜负按和局处理 |
| `{"format":"international_elimination","round_minutes":30}` | 同样追加 3 回合，之后剩余奖赏较少者胜，张数相同继续至出现领先或正常决胜 |

国际规则见[赛事手册 §7.4](https://www.pokemon.com/static-assets/content-assets/cms2/pdf/play-pokemon/rules/play-pokemon-tcg-tournament-handbook-en.pdf#page=21)。国际赛额外计时上限为 15 分钟。硬截止时瑞士轮未决记和，淘汰赛未决返回 `judge_required`，避免用未结算完的奖赏判胜。`clock.last_turn` 给出第一次判定的回合号，`playing_for_lead` 表示进入比较剩余奖赏的延长阶段。`outcome.reason` 中 `time` 表示计时裁决，`tiebreak_required` 表示宿主需要另行组织加赛，`clock.ruling.tiebreak.prizes` 返回 1 或 6。正常胜负优先。双方同时满足同等胜利条件时，国际规则指示进行 6 奖加赛。瑞士轮未在限时内决胜则按超时和局处理。`step_limit` 始终是计算预算截断。

[独立 Rust 接口](../../src/tournament.rs)可由宿主按回合和结算节点调用。这里实现单局判定，不负责迟到处罚、裁判认定的循环、三局两胜的跨局比分和自动开设加赛。

## 观测与动作

- `actor` 是这一步的决策者。先后攻由随机获得选择权的人决定。`first` 选定后给出先攻座位，`turn` 是双方合计回合号，准备阶段为 0。不要按回合号猜测动作方，补位可能让另一座位临时做选择。
- `boards[0]` 和 `boards[1]` 顺序始终固定。`hand` 是当前决策者自己的手牌。各座位公开牌库、手牌和奖赏数量、弃牌、可见场面、已展示的重抽手牌 `reveals` 和曾公开检索到手的卡牌历史 `public_picks`。后者不会随手牌变化而删除，不能当作对手当前持牌。开局盖放时隐藏对手场面。
- `field[0]` 通常是战斗位，后面是备战位。当 `needs_promotion` 为真，场上的单位均待选。单位的 `stack` 末尾是当前形态，`energy` 保存附着的能量，`damage` 按 HP 点数计。`status` 的 `*_until` 表示最后生效的回合号，0 表示未设置。
- 区域内卡牌用 `pool.cards` 的零基索引作紧凑表示，持久化模型和构筑请使用对应的 `id`。更新快照后索引可能改变。组牌用字符串 ID，打出动作使用当前合法表的索引，二者不可混用。
- `actions` 已排除非法操作，长度可变。固定维度模型可对候选逐个评分，批处理时屏蔽填充位置。`place`、`attach`、`evolve`、`play` 的 `hand` 指向手牌位置。通常 `slot` 指向己方场上单位，结算阶段按效果区分。`retreat.pay` 和 `attack.discard` 指向战斗位附着能量位置。`ultra.discard` 指向打出前的两张手牌。
- `play.target` 随效果指向己方、对方场面或己方弃牌区。`source` 与 `energy` 用于能量转移等动作。不参与该效果的字段为 0。抛币型抓人和弃能先选目标再抛币。
- `search` 阶段只在承诺搜牌后进入。`searchable` 为打乱前按索引排序的牌库多重集，不含原始顺序。`pick.card` 指向卡池索引。`stop_search` 表示停止检索并洗牌。结算阶段的私有视野依照当前效果开放。
- `terminated` 表示规则终局，`truncated` 表示超过决策预算。此时 `actions` 为空。`outcome` 给出赢家座位和原因，平局或截断的赢家为 null。`reward` 始终按座位排列，胜方 +1、败方 −1，其他为 0。使用各自座位的回报，不能按每一步简单翻转正负号。

## 新增选择和公开信息

- `pool` 和 `card` 均返回 `opening_role`。`basic` 是印刷基础，`optional_active` 只可选战斗，`optional_active_or_bench` 可选战斗或备战，`ineligible` 不能用于初始放置。准备阶段的 `skip` 表示放弃这次不含基础的手牌并重抽。`mulligan_announced` 仅表示已告知对手无基础，具体手牌及额外次数待合法展示。
- [双卡竞技场](../cards/en.md#双卡竞技场)的 `pair_stadium` 动作同时给出 `left`、`right` 两个手牌下标。在场时 `stadium` 保留持有者和左半的卡池索引，`stadium_partner` 为右半的卡池索引。普通竞技场沿用 `stadium` 动作。


- `borrow` 的 `slot` 是实际使用招式的位置，`source` 为招式来源的卡池索引，`attack` 指向该来源的招式。支付和受击反应按实际使用者结算。只在来源合法且费用满足时出现。
- `dismiss` 指定可自行弃置的场上物品。化石和卡比兽娃娃仍使用原卡池 ID。场上首件道具在 `tool`，其余道具依次在 `extra_tools`。
- `pending.Borrow.Source` 需要选择招式时，合法动作的 `slot` 是来源卡池索引，`index` 是招式位置。后续支付组合由 `energy_choices` 列出，`resolve.index` 选择一组。条件招式逐张选择能量时，动作指向原附着位置，已选下标不能重选。
- `boards[i].face_up_prizes` 只列出已公开的 `[位置, 卡池索引]`。其余奖赏牌只计数量。单位的 `history` 记录装备、回复、上次受击回合与伤害等公开事件，放置指示物不会写成招式伤害。

## 费用与回合内信息

- `boards[i].counters` 按场上位置列出伤害指示物数量，一个对应 10 点伤害。盖放时对手看不到。直接放指示物和造成伤害的结算不同。
- `drawn_this_turn` 和 `played_this_turn` 是决策者本回合抽到和从手牌打出的卡池索引，保留重复。前者不把检索入手、领取奖赏算作抽牌。后者含常规附能、放置、进化、打出训练家和场地等，不含开局盖放。
- `coins` 按顺序列出上一次引擎动作的抛币结果，正面为 `true`。无效动作不改变结果。跨过多个动作时，用离线回放查看中间步骤。
- 主阶段的 `attack_info` 按当前战斗位的招式编号 `attack` 列出攻击者属性 `element`、调整后的费用列表 `cost`、另计的任意属性减免 `any_discount`、已附能量单位数 `attached_units` 和缺少单位数 `missing`。费用满足时，仍可能受先攻、特殊状态或其他限制。
- 对计数倍率招式，`factor` 是当前计数，`scaled_damage` 是基础值按牌面加减计数乘倍率的结果，最低为 0，尚未结算加成、弱抗或防御。其他招式这两个值为 null。始终用 `actions` 判断合法性。

## 复杂效果的选择

- `boards[i].legacy_used` 记录该方本局是否用过遗赠能量的减奖赏效果。非空的 `revealed_returns` 记录因特定招式或进化效果公开后被洗回该方牌库的卡。历史信息不能用于确定当前牌序。
- 在 `active_powers` 中，新增联动以 `{"Link":"Trio"}` 等结构表示。是否可以发动、合法目标、可用的手牌或弃牌区位置都由 `actions` 确定。连续发动的附能特性不会消耗常规附能机会。
- `pending.Ability` 是二元数组，第一项为特性类型。后一个数字对牌顶选择代表剩余可看张数，对双属性检索表示已选属性的位掩码，对其他效果可以代表剩余次数或确认阶段。不要让 Bot 自行递增这个字段。
- `resolve.index` 在牌顶选择时指向 `visible_top` 偏移，在全库检索时是 `searchable` 中的卡池编号。进化、登场和弃能等情况可能指向对方附能的位置。以当前合法动作表为准。

## 场面与多步决策

- 每个 `board` 的 `active_powers` 和 `active_tools` 按场上位置给出当前生效的特性和道具。开局盖放时两个数组均为空。被压制的道具仍在 `field[i].tool`，对应的 `active_tools[i]` 为 null。`field_limit` 包含战斗位。`retreat_cost` 是计算减免后的费用，能否撤退还要看 `actions`。
- `prize_turn` 和 `taken_in_turn` 记录该座位最近一个实际拿奖的己方回合和该回合累计拿到的张数。判断上一回合时要先比较回合号。`hop_lost` 记录己方赫普的宝可梦因对手招式伤害昏厥的最近回合。
- `pending.Arena` 表示场地、物品或道具效果的后续选择。检索窗口的 `resolve.index` 为卡池索引，弃手牌窗口使用手牌下标。`Retry` 和 `TargetRetry` 允许依据 `coins` 选择保留原结果（`skip`）或重新抛币（`resolve`），已选目标不变。
- `item_lock_until`、`last_ko`、`last_damage_ko` 使用双方合计回合号。`stadium` 为空或形如 `[持有者座位,卡池索引]`。`stadium_played` 对应本回合打出的限制，`stadium_used` 记录现有场地能力的使用。`briar`、`karate` 是本回合支援加成，换回合清除。
- `power`、`equip`、`stadium`、`use_stadium`、`machine`、`copy` 等动作都从当前 `actions` 里选。`used_powers` 记录共用使用次数的特性，单张卡的使用情况见 `field[i].used`。`copy.attack` 对应对手战斗位的招式。
- `phase=resolve` 时，`pending` 给出等待处理的效果。每次只能在 `resolve` 和出现时的 `skip` 中选择。动作的 `slot` 可能指向对方场上位置，`index` 可能是卡池编号、弃牌位置、手牌位置、装备持有者、支付组合编号或允许查看的牌顶偏移。不能直接按己方场上索引解释所有动作。查阅 [resolution.rs](../../src/game/resolution.rs)、[items.rs](../../src/game/items.rs) 和 [extra.rs](../../src/game/extra.rs) 中的动作生成。
- `visible_top` 在侦察等效果下按下一张抽到的牌优先排列。部分训练家的全库检索使用该字段返回按卡池索引排序的可查集合，其他搜牌使用 `searchable`。二者只供当前决策者使用，历史日志分座位保存。结算中的控制权可以短暂交给对方。

内置 Rust 示例见 [policy.rs](../../src/policy.rs)，Python 循环见 [train.py](../../examples/train.py)。同一引擎版本、数据、牌组、种子与动作序列可复现一局。若用外部策略，另保存策略的随机数种子与选出的动作索引。


### 多个效果同时发生

动作仍使用 `resolve`。每一步重新读取 `actor`、`pending` 和 `actions`，只提交当步合法动作的序号。选择效果顺序的人和选择具体目标的人可能分属两个座位。

| 决策窗口 | 操作和可见范围 |
|---|---|
| `pending == "KnockoutOrder"` | 国际规则下，多项等待选择的昏厥特性同时触发，回合玩家用 `index` 选择 `knockout_effects` 的一项。每项为 `[持有者座位, 特性代号, 昏厥位置]`。选定后由特性持有者执行，牌库内容仅在其获准检索时给出。再次选序前会排除已经无法处理的项目 |
| `pending.AttachmentOrder` | 国际规则下，同一只宝可梦从手牌附能，回复和放置指示物同时触发。目标为 `owner` 和 `slot`。`remaining` 的三个数依次是放 2 个指示物、放 8 个指示物、回复 90 HP 的剩余次数。`index` 选对应项，每次处理一次。剩余操作仅有一种结果时自动结算。`ending` 标明之后是否继续结束回合 |
| `pending.Equipment.SurvivalOrder` | 保留 10 HP 的特性与生存护具竞争时，由持有者选择。用给出的 `slot`，`index=0` 先处理特性，`index=1` 先处理道具 |
| `pending.Process.Execute.MaySearch` | `resolve` 表示决定检索，`skip` 放弃且不洗牌。确认前不发出可查牌。确认后，任意卡检索在有牌时至少选一张。检索指定种类的暗牌仍可找不到 |

例见[同时昏厥和附能测试](../../src/game/tests/ability_english.rs)与[检索测试](../../src/game/techniques/commands/tests.rs)。仅在上述窗口提供相应字段。训练时不要把另一个座位的观测、完整回放或固定种子提供给策略。

## 招式选择和可见信息

在 `Resolve` 阶段，`inspected_hand` 仅在已发动、允许查看对方手牌的招式窗口中提供对手手牌的排序副本。其他时候为空。`energy_choices` 在选择己方或对方能量支付组合时提供实体卡下标组合。由当前的 `actor` 从合法动作中选择，不能根据行动前的潜在检索结果提前推测手牌。跨回合状态保留招式封锁、换位及伤害修正的到期回合。目录的 `sequence`、卡牌 ID 和对局中的临时数字索引互不通用。
