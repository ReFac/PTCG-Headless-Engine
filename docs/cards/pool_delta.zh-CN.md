# 验证可执行卡池的变化

[English](pool_delta.md) · **简体中文** · [文档目录](../README.zh-CN.md)

[对比脚本](../../tools/pool_delta.py)核对同一批卡牌在两版引擎中的可用性。两种语言分别统计，合并各弹文件后分别编译两个地区的原始卡库，整个过程离线。此处用于确认同一批输入上的引擎变化，地区筛选和勘误后的可用数见[环境报告](../../reports/cards/environment.json)。执行前需构建待测版本。

```sh
cargo build --locked --release --bin cardlab
python3 tools/pool_delta.py --check
python3 -m unittest discover -s tests -p 'test_pool_delta.py'
```

命令行按语言显示新增与移除的 ID 数量，各项数字采用“原可用数 → 现可用数 / 卡库总数”。脚本将完整报告写入 `target/reports/cards/pool_delta.json`，可用 `--out` 指定其他路径。报告保留新增、移除卡的名称、ID 和特性名，以及当前仍在卡池外的全部 ID。脚本用本地 `cardlab pool` 读取候选版本的编译结果，再通过 `cardlab serve` 的 `card` 请求逐张核实排除原因。

## 原始快照上的累计变化

| 类别 | 简中，最初 → 当前 | 英文，最初 → 当前 |
|---|---:|---:|
| 可执行卡 | 982 → 2,473 | 737 → 2,186 |
| 带特性的宝可梦 | 55 → 349 | 9 → 311 |
| ex | 49 → 242 | 26 → 228 |
| 特殊能量 | 5 → 14 | 3 → 17 |
| 道具 | 11 → 50 | 0 → 38 |
| 竞技场 | 8 → 30 | 0 → 37 |

[简中环境逐卡对照](../../reports/cards/zh-CN-909.tsv)保留扩展前的 909 个受阻身份及字段。其中 895 个缺规则或结构支持，11 个没有可用的进化前置，3 个存在[地区数值差异](cn.zh-CN.md)。[回归测试](../../tests/library.rs)核对每个统一 ID、地区 ID 和名称，并检查 2026-12-14 的环境分母仍为 2,472。

按[英文补齐前的原始编译基线](../../data/baselines/pool-before-english.json)对比，英文从 1,861 张增至 2,186 张，新增 325 张，其中 322 张为原有受阻项，3 张来自传说竞技场左右半卡拆分。简中维持 2,473 张。两地均未移除任何卡。原始行把 Adventure Lantern 标为道具，因此表中按原始字段统计为 38 张道具，标准入口应用勘误后实际为 37 张。

[英文环境逐卡对照](../../reports/cards/en-322.tsv)保留原先受阻的 256 张宝可梦和 66 张训练家。标准入口读取地区勘误后，英文从 1,862 张增至 2,187 张。测试核对每个原 ID、统一 ID 和名称，固定快照分母与分类总数。

按[简中扩展前的基线](../../data/baselines/pool-before-expansion.json)对比，简中从 1,563 张增加 910 张，英文从 1,323 张增加 863 张，两地均未移除任何卡。以下命令用三份历史基线分别生成 `target/reports/cards/` 下的 `catalog-delta.json`、`expansion-delta.json` 和 `english-delta.json`。

```sh
python3 tools/pool_delta.py --baseline data/baselines/pool-before-catalog.json --out target/reports/cards/catalog-delta.json --check
python3 tools/pool_delta.py --baseline data/baselines/pool-before-expansion.json --out target/reports/cards/expansion-delta.json --check
python3 tools/pool_delta.py --baseline data/baselines/pool-before-english.json --out target/reports/cards/english-delta.json --check
python3 tools/environment_report.py --require-complete
cargo test --locked --test library
```

按[早期基线](../../data/baselines/pool-before-catalog.json)对比，简中从 1,224 张增加 1,249 张，英文从 1,079 张增加 1,107 张，两地均未移除任何卡。地区目录另修正英文捷克罗姆及简中小火龙的用字，排除尚未准用的简中庆祝开场乐。逐项比较新增清单，原始快照多出的 1 条为铁荆棘 `cn-7599fb689a0f76a2`。它与另一条记录共用 `card:sv5-62`，在简中环境只计一次。按地区资格和身份计数，本轮简中净增 909 张，达到 2,472 张。英文标准入口有 2,187 张。

[新增卡牌测试](../../tests/new_pool.rs)为每个新增 ID 构造包含进化链、基础宝可梦和能量的合法牌组，在定向开局中使目标牌实际进场或使用。另一项测试更换种子和对手，让随机和贪心策略操作同一批构筑，逐步检查区域内卡牌是否守恒。运行全部检查需包含默认跳过的压力测试。

```sh
cargo test --locked --test new_pool -- --include-ignored
cargo test --locked --lib game::tests::link::
cargo test --locked --lib game::tests::factor::
cargo test --locked --lib game::tests::english::
```

定向开局只用于测试。它不表示实战的起手概率，也无法保证每个可选特性都在交叉对战时触发。

## 如何看报告

[本次基线](../../data/baselines/pool-baseline.json)来自扩展联动前的双语索引，仅保存当时 `in_pool=true` 的 ID、卡库记录数和源文件 SHA-256。基线与索引分开保存，后续刷新[分类索引](classify.zh-CN.md)不改变对比起点。

| 基线指标 | 简中 | 英文 |
|---|---:|---:|
| 全部卡牌 | 982 / 2,475 | 737 / 2,184 |
| 带特性的宝可梦 | 55 / 350 | 9 / 311 |
| 无特性的宝可梦 | 844 / 1,841 | 687 / 1,608 |
| 全部特性条目，含训练家 | 55 / 353 | 9 / 318 |
| ex | 49 / 242 | 26 / 228 |
| 道具 | 11 / 50 | 0 / 38 |
| 竞技场 | 8 / 30 | 0 / 34 |
| 特殊能量 | 5 / 14 | 3 / 17 |

- `regions` 下分 `zh-CN` 和 `en`。各自的 `groups` 中，`before` 和 `after` 为两版可用数，`added` 与 `removed` 分开计数，`total` 为该组的全部记录数。
- `ability_entries` 按原始卡上的每条特性计数，含化石训练家的特性。同名特性出现在多张卡上会分别计算。其他项均按卡牌 ID 统计。例如 `pokemon_with_ability` 仅计带特性的宝可梦，每张只计一次。`ex`、`ace_spec` 等组与其他类别可能重叠，不能将所有行相加。
- 每种语言的 `added` 和 `removed` 数组列出具体变化。`exclusion_counts` 给出各排除原因的数量，`excluded_ids` 按相同原因列出 ID。每张卡只记编译器返回的首个原因。可以用 `target/release/cardlab card zh-CN cn-001381e4696d1629` 检查单卡原始字段和编译结果。
- `--check` 发现任意原有 ID 退出时保留报告并返回状态码 1，即使卡池总数增加也会提示。输入文件不一致、子进程失败等错误返回 2。成功返回 0。

**这份报告衡量整卡能否进入可执行池。** 某张进化卡可能因进化前置进入卡池而被解锁。可用卡增加多少张，不能直接换算为实现了多少种新效果。保留同一 ID 也不能证明行为完全不变。结算、触发和隐藏信息仍需用局面测试与[回放](../engine/trace.zh-CN.md)核验。

## 在下一次改动前冻结基线

为区分程序变化与卡库更新，脚本核对 JSONL 的原始字节，连行序变化也会拒绝比较。换用新的卡库时，应分别用两版引擎加载同一份新快照。若要独立测量下次增量，先用当前版本保存一份新基线，再编译下一版执行比较。

```sh
work=$(mktemp -d)
python3 tools/pool_delta.py --save-baseline "$work/before.json"
# 修改引擎后执行
cargo build --locked --release --bin cardlab
python3 tools/pool_delta.py --baseline "$work/before.json" --out "$work/after.json" --check
```

`--save-baseline` 要求新路径，避免覆盖已有基线。两步都支持 `--binary` 指定程序，`--data-dir` 指定[分弹数据目录](catalog.zh-CN.md#分弹存储)或包含 `zh-CN.jsonl` 和 `en.jsonl` 的旧快照目录。保存的基线只记录卡池成员和源数据摘要。复现实验时还需保留当时的程序或源码版本。
