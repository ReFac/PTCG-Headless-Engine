# 双语卡牌研究索引

[English](classify.md) · **简体中文** · [文档目录](../README.zh-CN.md)

这份索引用于查找具有相似描述的招式、特性和卡牌规则，帮助挑选测试用例、安排规则实现和审计遗漏。它只读取本地快照。**标签命中不代表引擎已经实现该效果**，也不能据此判定一套牌是否合法。

## 生成与验证

在项目根目录执行下列命令。默认只依赖 Python 标准库。

```sh
python3 tools/classify.py
python3 -m unittest discover -s tests -p 'test_classify.py'
```

需要对照 Rust 卡池时，先生成最新可执行文件，再传入路径。

```sh
cargo build --locked --release --bin cardlab
python3 tools/classify.py --pool target/release/cardlab
```

可用 `--data-dir` 指向另一份[分弹数据目录](catalog.zh-CN.md#分弹存储)或包含 `zh-CN.jsonl`、`en.jsonl` 的旧快照，用 `--out-dir` 指向独立的结果目录。输入沿用原始卡库的字段结构。指定 `--pool` 后，脚本在本地临时目录用同一批输入字节调用 `cardlab pool`，核对记录数和 ID。没有指定时，结果省略卡池标记。两种运行方式都会重写目标目录内对应的索引与汇总。

脚本在本地生成 `target/reports/cards/classify/`。需要保留卡池对照时，请使用上面的 `--pool` 命令。

| 文件 | 内容 |
| --- | --- |
| `zh-CN.jsonl` | 简中索引，按 ID 排序，每张卡一行 |
| `en.jsonl` | 英文索引，同一字段约定 |
| `summary.json` | 各快照的 SHA-256、卡牌与组件数量、未归类数量、各维度标签频次及可选卡池对照 |

## 本次快照

| 语言 | 卡牌 | 招式 | 特性 | 训练家 | 能量 | 宝可梦规则 | 组件总计 | 未归类组件 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 简中 | 2,475 | 3,355 | 353 | 262 | 22 | 292 | 4,284 | 0 |
| 英文 | 2,187 | 2,851 | 318 | 243 | 25 | 262 | 3,699 | 0 |

每张训练家卡、能量卡都有一条自身效果记录。化石附带的特性、道具授予的招式另计。简中原始快照有 6 张招式学习器把招式保存在规则段落里，脚本把其符号、名称和相邻效果段提取成招式。连续的实心圆按无色费用记录，括号内费用按属性记录。若来源已有独立招式数组，则优先读数组，避免重复记录。

初次扫描有 65 个组件未归类，其中简中 27 个，英文 38 个。逐条检查后，补入了按剩余 HP 放置伤害指示物、直接胜利、替代招式费用、特殊进化时机、从备战区使用招式等描述模式。当前快照每个组件都至少命中一个效果标签。**这项计数不衡量语义准确率，也不代表完整覆盖每个条件。** 新快照中不认识的效果仍保留 `unclassified` 标记。原始快照中的 3 张[简中地区差异卡](cn.zh-CN.md)保留 `review_fields`。

本次单文件原始快照的编译比对命中简中 2,473 张、英文 2,186 张。日期、印刷去重与勘误生效后的可用性请查询[环境报告](../../reports/cards/environment.json)。可按 ID 查看[前后差异](pool_delta.zh-CN.md)。更新引擎或卡库后以重新生成的汇总为准。

## 数据约定

- 以文件语言和 `id` 联合定位原卡。同名卡可有不同效果，两种语言之间也不能直接按名称合并。保留 `name`、`category`、`regulation_mark`，以及来源提供的 `types`、`tags`、`stage`、`evolves_from`、`pokedex`、`hp`、`weaknesses`、`resistances` 和 `retreat`。属性和分类统一为英文小写标签。
- `components` 按招式、特性和其余规则组织。组件的 `kind` 为 `attack`、`ability`、`trainer`、`energy` 或 `rule`。招式所在卡记录给出通常的出招者。道具授予的招式由附带该道具的宝可梦使用，索引保存道具的身份。
- `ref` 用从零开始的原始数组下标定位，例如 `attacks/0` 指第一条招式，`rules/1,2` 指两段共同构成的效果。无独立规则的基本能量用 `subtypes` 标明依据。常规出牌与构筑限制记入卡级 `limits`。未收录原文和背景故事。
- 招式 `cost` 保留每个费用单位，空数组表示零费用，`null` 表示来源未提供。印刷伤害 `damage` 保留加减或乘号，空字符串表示未标数值。`formula` 有 `fixed`、`plus`、`minus`、`times` 四种。这个字段不能单独推算最终伤害。
- `quantities` 按单位保存部分明确数值，取值为数组。例如 `remaining_prizes` 表示剩余奖赏卡张数，`remaining_hp` 表示放置指示物后目标剩余的 HP，`damage_counters` 表示明确要求的指示物个数，`counter_multiplier` 表示指示物数量的倍率。具体对象与生效时机需结合原卡核对。
- 有规则描述时，`hash` 是规范化描述的 SHA-256 前 16 个十六进制字符，便于检索同文组件。它不包括卡名、费用和印刷伤害，无法单独判定两张卡是否等效。
- `unclassified` 为真表示该组件没有明确命中效果词表，或虽有印刷伤害，其附加描述没有命中。仅有固定伤害的招式记为 `damage`。命中一个标签也可能漏掉同一句中的其他效果。
- `in_pool` 记录该卡 ID 是否出现在本次 Rust 输出中。汇总的 `outside_pool_effect_hints` 统计未进入卡池的卡牌所含效果线索。某张卡可能因进化链不完整或另一条效果缺失而未进入卡池，不能据此把该卡的每个标签都判作未实现。

### 线索维度

脚本对组件文本做 Unicode 规范化，再用双语词组匹配。每个维度可命中多个标签，空维度省略。完整词表与模式见 [tools/classify.py](../../tools/classify.py) 的 `PATTERNS`。汇总按命中该标签的组件数计数，多个标签的频次不可直接相加。

| 字段 | 含义 | 示例 |
| --- | --- | --- |
| `effects` | 效果动作或涉及的状态 | `search`、`move_energy`、`discard`、`poison` |
| `triggers` | 文本中出现的时机 | `on_play`、`on_ko`、`on_attach`、`checkup` |
| `gates` | 次数、先决条件、可选性 | `once_per_turn`、`discard_cost`、`up_to` |
| `board` | 位置、属性资格和场面条件 | `active`、`behind_prizes`、`has_tool`、`tera` |
| `targets` | 涉及的玩家、位置或卡类 | `opponent`、`bench`、`basic_energy` |
| `sources` | 可能的来源区域 | `hand`、`deck`、`discard`、`attached` |
| `counts` | 数量或倍率描述涉及的候选计数依据 | `heads`、`energy`、`damage_counters`、`bench` |

词组匹配不推断否定、主客体、支付顺序或条件分支。例如 `poison` 可能指造成中毒、解除中毒或免疫中毒。多段描述也可能同时提及多个区域。需要判断实际可用动作时，应结合原卡、对局状态和引擎测试。

## 离线筛选示例

以下代码从简中索引筛选涉及弃置基本能量和倍率伤害的招式，并列出可能的能量来源。

```python
import json

with open("target/reports/cards/classify/zh-CN.jsonl", encoding="utf8") as rows:
    for card in map(json.loads, rows):
        for part in card["components"]:
            if (part.get("formula") == "times"
                    and "discard" in part["effects"]
                    and "basic_energy" in part.get("targets", [])):
                print(card["id"], card["name"], part["name"], part.get("sources", []))
```
