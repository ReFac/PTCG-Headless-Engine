# 本地实验环境与规则更新

[English](environment.md) · **简体中文** · [文档目录](../README.zh-CN.md)

[按系列拆分的卡库](../cards/catalog.zh-CN.md#分弹存储)保存原始字段。环境配置决定哪些卡能用、哪些条件生效。比较不同配置时，请固定牌组、策略和起始种子，并分别记录结果。

## 试跑

```sh
cargo build --release --locked
target/release/cardlab card zh-CN cn-0c021ace735cf0fd
target/release/cardlab check zh-CN decks/fuzhou/08.json --env configs/formation.json
target/release/cardlab run zh-CN decks/fuzhou/05.json decks/fuzhou/08.json 8 42 greedy greedy --env configs/baseline.json
target/release/cardlab run zh-CN decks/fuzhou/05.json decks/fuzhou/08.json 8 42 greedy greedy --env configs/synergy.json
```

[基线](../../configs/baseline.json)只限制快照标记，不添加效果。[阵容限制](../../configs/formation.json)要求某个主动特性使用方场上至少有两只雷属性单位，且全场己方单位至少有两个不同名称。两项分别计数，同名雷属性单位加一只不同名非雷属性单位也可满足。[联动实验](../../configs/synergy.json)以备战属性种类、有效特性、抽到或打出的牌与伤害指示物为条件。后两份是人为设计的实验，默认关闭，没有更改原卡文字。

## 文件约定

`version` 固定为 1，`label` 必须非空。其他字段可以省略。未知字段会报错。[Rust 定义](../../src/environment.rs)列出所有枚举和范围。

| 字段 | 说明 |
|---|---|
| `region` | 可指定 `zh-CN` 或 `en`，命令行会核对环境 |
| `as_of` | 日期格式为 `YYYY-MM-DD`。默认取地区快照日期，参见[逐印刷准入](../cards/catalog.zh-CN.md) |
| `marks` | 允许的赛制标记数组，空数组不额外筛选。基本能量不受该项限制 |
| `banned_ids` | 禁用卡牌 ID 数组。失去所有可达路径的进化牌也会退出池 |
| `limits` | ID 到数量上限的映射，范围 1 至 60。仍受同名张数和其他构筑限制约束 |
| `ability_gates` | 可用卡牌 ID 到非空条件数组的映射。只对主动特性追加使用前提，不解除压制、次数或目标限制 |
| `modifiers` | 最多 32 个数值修饰器。每项需要唯一的 `key`、操作 `op` 与正整数 `amount` |

### 条件、过滤与倍率

以下是一条完整的修饰器。使用方本回合抽到过宝可梦、从手牌打出过物品时，每只己方备战基础宝可梦让对战斗位的正伤害增加 10，最多增加 30。

```json
{
  "key": "draw_and_play",
  "op": "attack_bonus",
  "amount": 10,
  "cap": 30,
  "when": [
    {"count": {"zone": "drawn", "filter": {"category": "pokemon"}}},
    {"count": {"zone": "played", "filter": {"category": "item"}}}
  ],
  "per": {"zone": "bench", "filter": {"category": "basic"}}
}
```

`when` 与 `ability_gates` 的条件数组要求各项同时满足。每项为 `{"count": {...}, "min": 1, "max": 3}`，上下界均包含，默认至少 1、上限不限。若要表达恰好为零，需同时填入 `"min":0,"max":0`。省略 `when` 表示始终生效。每条先按 `amount × per 的计数` 计算并用 `cap` 截断，再合计同种操作。未填 `per` 时倍率为 1。

`count` 和 `per` 的查询字段相同。

- `zone` 必填。可用 `field`、`active`、`bench`、`hand`、`drawn`、`played`、`discard`、`stadium`、`tools`、`active_tool`、`attached`、`active_energy`。场上取进化叠牌最上层。道具区只算有效道具，附能区按卡片张数计。回合历史在新回合开始时重置。
- `side` 默认 `own`，可选 `opponent`。场地为共享区域，省略该字段。手牌和抽牌历史只允许己方在主动特性条件、攻击加成、无色减免或回合末抽牌中查询。
- `measure` 默认为 `cards`，另可用 `distinct_names`。仅场上三个区域可用 `distinct_types`、`damage_counters`、`damaged` 或 `energy_units`，分别统计不同属性数、指示物总数、受伤单位数和有效能量单位总数。
- `filter` 字段间取交集。可用 `ids`、`names` 数组，数组内部命中任意一个即可。`tag` 匹配原卡 `subtypes`，按当前语言填写。`element` 匹配宝可梦或基本能量属性，例如 `Lightning`。`has_power` 只用于场上，按当前有效特性判断。
- `filter.category` 可用 `pokemon`、`basic`、`evolution`、`basic_energy`、`special_energy`、`item`、`supporter`、`tool`、`stadium`。

### 操作和结算

| `op` | 实验行为 | 单条上限和默认封顶 |
|---|---|---|
| `attack_bonus`、`defense` | 攻击加成、战斗位防御，按 HP 计算。直接放置指示物独立结算 | 500，数值须为 10 的倍数 |
| `colorless_discount`、`retreat_discount` | 分别减少无色招式费用、撤退费用 | 20 个单位 |
| `counter_on_hit` | 战斗位受击后，在攻击方战斗位放置指示物，先于昏厥处理 | 20 个 |
| `checkup_heal`、`checkup_counters` | 回合间按同一快照计算双方战斗位，先恢复再放指示物，随后处理固有效果和状态 | 500 HP，须为 10 的倍数，或 20 个指示物 |
| `end_draw` | 行动方在回合末额外抽牌 | 20 张 |

## 更新卡库并检查

1. 从[简中](../cards/cn.zh-CN.md)或[英文](../cards/en.zh-CN.md)导入说明选择来源，将新版 JSONL 存在独立路径。对战不需要运行抓取脚本。临时验证独立单文件可用 `--cards 路径`。更新卡库前应按[更新说明](../cards/catalog.zh-CN.md)核实发行表并重建双语目录。
2. 用 `python3 tools/classify.py --data-dir 快照目录 --out-dir 新索引目录 --pool target/release/cardlab` 扫描两个语言文件。查看 [分类汇总](../cards/classify.zh-CN.md) 中的未分类项目以及池外线索。分类只辅助检查。
3. 用 `cardlab card` 查看单卡。排除原因包括待核验字段 `review_fields`、不支持的结构或效果 `unsupported_effect_or_shape`、绑定校验失败 `revision_mismatch`、环境禁用 `outside_environment`、缺少可达进化路径 `unreachable_evolution`。先处理报告的首个原因，再重新检查。
4. 已有[通用公式](../../src/formula.rs)可以处理部分全文匹配的参数化效果。新增语义还需在 Rust 中补齐编译、合法动作、结算和测试。只有复核已登记卡的变更后才更新绑定。JSON 修饰器无法把未实现的卡加入卡池。
5. 新建进程，在同一环境下完成 `pool` 和 `check`。保存实验配置、版本、种子与策略。用[回放](trace.zh-CN.md)检查卡牌守恒，再增加对局数。
