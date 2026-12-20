# 无头选牌与对局回放

`local-client` 使用与桌面客户端相同的 `cardlab::client`。在项目根目录运行下列命令即可用脚本或终端操作英文套牌。简中请把 `en` 改为 `zh-CN`，省略参数时默认简中。

```sh
cargo run --locked --bin local-client -- en
```

标准输入每行读入一个 JSON 对象，标准输出每行返回一个 JSON 对象。无效请求返回 `{"error":"…"}`，可以直接继续输入。一个进程只载入一种语言。座位、套牌、帧、槽位和动作的下标都从 0 开始。

桌面端和无头客户端默认依名次选择两副不同的赛事牌表。简中来自福州公开组，英文来自拉斯维加斯大师组。下标 0、1 仍为换图测试用的火系、水系示例。以下操作显式切换到火系示例。[训练入口](../experiments/registered.md)单独核对训练名单。

## 查卡与换图

```jsonl
{"op":"search","query":"JTG-30","group":"pokemon","element":"火","limit":10}
{"op":"card","id":"en:JTG-30"}
{"op":"versions","id":"en:SVE-2"}
{"op":"decks"}
{"op":"choose","seat":0,"index":0}
{"op":"groups","seat":0,"order":"set"}
{"op":"replace_print","seat":0,"from":"en:SVE-2","to":"en:SVE-10","count":1}
```

- `search` 返回匹配数 `total` 和 `cards`。可省略查询词，也可传 `group`（`pokemon`、`trainer`、`energy`）、`element` 和 `subtype`。后两项使用结果中的分类值。默认从 `offset=0` 起返回至多 50 项。
- `card` 返回印刷信息、卡文 `rules` 和对战引擎使用的 `compiled`。卡图路径 `image` 相对项目根目录，生成方法见[卡图管理](../cards/art.md)。卡牌参数接受 `key`、当前语言的 `official_id` 或本次会话中的数字 `index`。长期保存请使用带语言前缀的 `key`。
- `versions` 列出同地区、同规则、可在当前环境使用的所有印刷，包含所查版本。`replace_print` 默认替换一张。两名对战方各自持有一份套牌副本，换图不影响原套牌和已经开始的对局。
- `decks` 中的 `entries` 是套牌列表，可按 `query` 搜索套牌名称，按 `custom` 筛选自定义或内置套牌。`selected` 是双方选用的套牌下标，`lineups` 是双方下次开局使用的实际牌表。`choose` 重新载入选定套牌，并返回按编号排列的 `cards` 和按宝可梦、训练家、能量统计的 `totals`。
- `groups` 指定 `seat` 时分组该座位的牌表，省略时分组草稿。`order` 可选 `category`（默认）、`element`、`set`，分别按类别、属性或系列分组。无属性的卡按子类归组。各组返回名称 `name`、总张数 `count` 和按编号排列的 `cards`。系列按编号自然排序，例如 CSV9C 排在 CSV10C 之前。

## 编辑草稿

```jsonl
{"op":"draft","seat":0}
{"op":"remove","id":"en:SVE-2"}
{"op":"add","id":"en:SVE-10"}
{"op":"validate"}
{"op":"save","name":"火系测试"}
```

`draft` 不带参数时清空草稿。指定 `seat` 复制对应座位当前的牌表，指定 `index` 复制套牌库中的牌表。两者只能选一项。`add` 和 `remove` 每次操作一张卡，`replace_print` 省略 `seat` 时修改草稿。保存时自动验证整副套牌，结果写入 `decks/custom/<region>/`。覆盖已有文件需显式传 `"overwrite":true`。使用返回的 `index` 调用 `choose` 即可选用新套牌。覆盖已选用的自定义套牌后，对应座位的牌表会重新载入，未保存的换图选择也会重置。

## 对局和检查

```jsonl
{"op":"start","seed":42,"policies":[null,"greedy"]}
{"op":"observe"}
{"op":"step"}
{"op":"zone","zone":"hand"}
```

`start` 按当前两副牌新开一局，替换本进程的旧对局和回放。种子默认 42。策略可用 `trained`、`greedy`、`random` 或 [`zero`](../experiments/zero.md)。默认 `[null,"trained"]` 由操作者控制座位 0。传 `["trained","greedy"]` 可观看两名模型对局。座位 1 必须由本地模型控制。可通过进程环境变量 `PTCG_AI_TIMEOUT_MS` 指定模型每回合的累计思考预算，单位为毫秒。

| 操作 | 用法 |
| --- | --- |
| 查看当前帧 | `observe` 返回可见信息 `view`、操作名 `labels`、拖放目标 `routes`、已选动作 `selected` 和截至当前帧的 `log`。 |
| 前进 | `can_advance` 为真时发送 `{"op":"step"}`，实时对局执行一次模型决策，回放前进一帧。 |
| 手动选择 | 在实时人机对局中使用 `{"op":"step","index":0}` 选择第一个合法动作。可附加 `frame` 检查当前帧。 |
| 拖放 | 从当前帧的 `routes` 取出一项，把 `source` 和 `target` 原样传给 `drop`，并把 `cursor` 作为 `frame`。若返回多个 `choices`，再传入所选动作的 `index`。 |
| 检查区域 | `zone` 返回分组后的可见卡牌编号。参数可用 `"hand"`、`"search"`、`"inspect"`、`"visible"`、`{"discard":0}`、`{"public":1}`、`{"prizes":0}` 或 `{"unit":[0,0]}`。 |
| 回看 | `{"op":"seek","index":0}` 回到初始帧。用 `latest` 返回最新帧，`live` 为真后才可继续操作。 |
| 认输 | `{"op":"concede"}` 仅用于实时人机对局。 |

例如，当 `cursor` 为 1 且 `routes` 列出从第 0 张手牌放到我方战斗位的动作时，可发送下列请求。

```json
{"op":"drop","frame":1,"source":{"hand":0},"target":{"active":0}}
```

每次调用 `step` 或 `drop` 后请读取返回的新帧。回看时的区域检查只依据该帧的可见内容。双模型观战跟随当前行动者，不能代选动作或提交认输。
