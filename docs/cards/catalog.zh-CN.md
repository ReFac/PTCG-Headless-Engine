# 双语卡牌目录与地区筛选

[English](catalog.md) · **简体中文** · [文档目录](../README.zh-CN.md)

对战默认同时加载简中与英文的分弹卡库。一个 `canonical_id` 代表一个卡牌身份，同一身份可包含多个简中、英文原始记录和各自的多个印刷编号。一次对局只选择一个地区。当前索引覆盖项目内 2026-12-14 的两份标准赛制快照，保留各地独有的卡和旧数据中的全部编号。

## 分弹存储

打开[系列索引](../../data/sets/README.zh-CN.md)，可按发行日期和名称查找每弹卡牌。运行 `python3 tools/catalog.py` 时会同步更新这份索引。

[简中卡库](../../data/sets/zh-CN/)有 80 个系列，[英文卡库](../../data/sets/en/)有 21 个系列，含扩展包、特典及其他产品系列。每个系列独立保存为 `data/sets/<地区>/<系列代码>.jsonl`，例如 [CSV1C](../../data/sets/zh-CN/CSV1C.jsonl) 和 [TEF](../../data/sets/en/TEF.jsonl)。系列代码取印刷编号最后一个连字符之前的部分，保留原大小写、小数点和内部连字符。发行日和准用日继续按编号查 [简中发行表](../../data/releases/zh-CN.json) 或 [英文发行表](../../data/releases/en.json)。

单弹文件按收藏编号 `number` 自然排序，每个印刷编号独占一行，保留完整卡文。同弹异图和跨弹再版都保留自己的编号。排序时数字按数值比较，保留原有前导零、大小写和字母后缀。缺号不补造卡牌。

例如同一张卡收录于 [Temporal Forces](../../data/sets/en/TEF.jsonl) 和 [Prismatic Evolutions](../../data/sets/en/PRE.jsonl)，两行记录的对应关系如下。

| 字段 | 首次收录 | 再版 | 用途 |
|---|---|---|---|
| `region` | en | en | 语言分区 |
| `set_code`、`number` | TEF、14 | PRE、7 | 系列缩写和收藏编号 |
| `official_id` | TEF-14 | PRE-7 | 客户端显示的印刷编号，结合地区定位一个版本 |
| `set`、`printing_id` | sv5、sv5-14 | sv8pt5、sv8pt5-7 | 上游系列标识和发行表的查询键 |
| `id` | sv5-14 | sv5-14 | 供引擎归并相同规则的本地记录 ID |

英文系列缩写来自 [en.meta.json](../../data/en.meta.json) 的 `set_codes`。简中保留来源的系列和编号。`number_kind` 为 `collector` 时使用收藏编号。简中另有 15 个无印刷编号的特典使用来源标识（`unprinted`），97 个基本能量版本使用属性代码（`energy_code`）。这两种情况的 `official_id` 保留可查的来源键，无对应的官方数字编号。具体归一化见[简中数据说明](cn.zh-CN.md)。

各地区的 `index.json` 使用版本 2，记录每弹的系列缩写、卡种数、印刷数和校验值。`order` 保留原始记录和印刷顺序，使对局回放中的索引保持稳定。加载时校验地区、自然顺序、编号归属和同一记录的卡文，随后将相同 `id` 的版本组装为含 `printings` 的记录，供双语身份关联、勘误和日期筛选使用。

```sh
# 仅检查单弹原始卡文
cargo run --locked --release -- card en sv5-14 --cards data/sets/en/PRE.jsonl
# 同一张卡在标准环境下的完整身份、有效印刷及日期
cargo run --locked --release -- card en sv5-14
# 给仍需实际单文件的外部工具导出合并快照
python3 tools/card_sets.py zh-CN --export target/snapshots/zh-CN.jsonl
python3 tools/card_sets.py en --export target/snapshots/en.jsonl
```

`--cards` 指向单弹时进入原始模式，可能缺少其他弹的进化前身。标准对局省略该参数以使用完整卡池。项目 CLI 和 `Catalog::load` 仍识别旧路径 `data/en.jsonl` 和 `data/zh-CN.jsonl`。Python 的 `tools.card_sets.read_snapshot` 和 `--export` 可按原始字节顺序合并。Rust 的 `library::read_snapshot` 保持卡牌及印刷顺序，JSON 对象字段顺序可能不同。

## 查询和组牌

在项目根目录运行以下命令。

```sh
cargo build --locked --release --bin cardlab
target/release/cardlab card 中文 card:sv8pt5-28
target/release/cardlab card en cn-91c01398bb186f79
target/release/cardlab card 简中 30thP-037
target/release/cardlab pool zh-CN --env configs/baseline.json
target/release/cardlab coverage en --as-of 2026-11-20
python3 tools/environment_report.py
```

- `中文`、`简中`、`简体中文`、`zh-Hans`、`zh-CN`、`zh` 和 `cn` 均指向中国大陆简中目录。`en` 和 `英文` 指向英文目录。繁中赛制未接入。
- `card` 的 `catalog.identity` 包含名称、匹配依据和各语言的原始 ID。`catalog.sources` 保留未改写原文，`catalog.printings` 按日期列出所有印刷和本次筛选的 `eligible`。`source` 是当地应用可审计勘误后的记录，只列当地有效印刷。`compiled` 为空时查看 `excluded`。例如两种语言的皮卡丘 ex 关联到 `card:sv8pt5-28`，英文来源里的太晶标记根据 [PRE 28 卡表](https://limitlesstcg.com/cards/PRE/28)修正。
- 每副套牌限定一个地区。双语关联用于查询，不能用另一地区的原始记录或印刷替代本地卡。旧套牌中本地原始 ID 和统一规则 ID 继续有效。明确指定的印刷必须已经在本地准用。
- 保存套牌时使用带语言的印刷键，如 `en:TEF-14` 和 `zh-CN:30thC-012`。两个地区有 97 个相同的卡面编号。无前缀的卡面编号按当前地区解析，旧版来源记录 ID 仍可用。例如 `SVP-105` 在英文和简中对应不同的卡，跨区查询和持久化请使用地区前缀。
- `Catalog::standard` 按规则归并，供对战和历史回放使用。`Catalog::standard(...)?.with_printings()?` 额外区分本地不同印刷，供[无头客户端](../engine/local-client.zh-CN.md)与桌面端共用。`versions` 只列同规则且合法的版本。同名异效的卡无法互换。`printed_deck` 保存所选版本，`normalize_deck` 合并为规则记录。牌面索引仅在当次加载中有效。
- 本地客户端的内置策略通过[对战引擎](../../src/game/policy_view.rs)按规则身份选择，再将动作对应到场上、手牌或检索区的实际印刷。玩家仍可逐张选择。若合并后的多张检索必须按版本分步执行，策略会在剩余时间内从实际可用的操作中选择。外部程序可使用 [`serve` 接口](../engine/api.zh-CN.md)直接获取按规则身份归并的动作。
- 套牌、禁卡、限卡及环境条件中的 ID 会先转成本地区 ID。相同卡的张数先相加，再检查限卡、同名、ACE SPEC 和 60 张等约束。禁止以另一种语言或另一个印刷编号绕过限额。`validate` 响应中的 `deck` 可直接交给 Python 构筑搜索。
- Rust 使用 `Catalog::standard("zh-CN", env)`。独立数据根目录使用 `Catalog::from_library(root, region, env)`。`Catalog::load`、`parse` 和 `with_environment` 支持原始卡牌输入。命令行显式传入独立的 `--cards` 文件会启用 `raw` 实验模式，缺少发行筛选和双语关联，不能配合日期使用。命令行使用项目内置的两个旧路径时仍走标准入口。通过 `scope.mode` 区分两种口径。

## 去重与证据

| 文件 | 用途 |
|---|---|
| [cards.jsonl](../../data/catalog/cards.jsonl) | 3,170 个身份，含 1,490 个双语身份。按已知印刷的最早顺序存放 |
| [printings.jsonl](../../data/catalog/printings.jsonl) | 9,386 个印刷。按发行日期、地区、系列、自然编号排序，未知日期置后 |
| [manifest.json](../../data/catalog/manifest.json) | 输入摘要、输出校验、版本、匹配方法计数和没有合并的冲突或相似项 |
| [reviewed-links.json](../../data/reviewed-links.json) | 复核过的旧号再版、缺少英文编号的同卡、化石文本格式和同地区错字，附双方规则摘要 |
| [errata.json](../../data/errata.json) | 皮卡丘 ex 的太晶标记、[小火龙的能量费用用字](https://pennysleeve.app/sets/zh-hans/30th-anniversary-chinese-promos/002)、[Adventure Lantern 的物品分类](https://www.pokemon.com/us/pokemon-tcg/pokemon-cards/series/me06/126/)及[捷克罗姆的英文拼写](https://tcg.directory/card/716456/zekrom)。有逐张出处和修改前规则摘要 |

[生成器](../../tools/catalog.py)按英文系列映射表反查全部再版编号，再对照规范化名称、类别、子类、特性数量、属性、阶段、HP、弱抗、撤退、每招费用、伤害和有无附加效果。基本能量单独按属性映射。仅名称或数值相似的卡保持分开，卡牌介绍、插画差异和罕贵度不影响身份。5 个同数值候选的招式效果不同，3 张简中记录另有 `review_fields`，都保留于清单供复核。中文的两组同区记录分别涉及铁荆棘和普隆隆姆，合并后旧 ID 仍可查询。

既有索引在重建时用于保留统一 ID。已关联记录的规则正文或人工关联摘要改变、同一旧身份拆分或两个旧身份将要合并时停止生成。复核来源并显式迁移受影响 ID 与牌表后再发布，保留旧版以供回放。序号 `sequence` 随新增印刷重排，禁止用作构筑主键。

## 发行和准入

[简中发行表](releases-cn.zh-CN.md)和[英文发行表](releases-en.zh-CN.md)逐印刷记录发行日 `release_date`、准用日 `legal_from`、标记和来源。9,376 条有发行日，10 条日期待核。8 个受影响的身份标有 `incomplete_release_history`。`first_known_release` 仅指两份快照中最早有日期的印刷，可能晚于未核实日期的版本。

先逐印刷检查地区、官方标记、场景标记、日期与禁用条件，再对合格印刷取并集。基本能量不受标记限制。至少一个本地印刷合格，身份即可进入当地分母。例如 [上海盛典特典](https://www.pokemon.cn/tcg/event/24869.html)尚未开始兑换，但对应普通版已可用。[庆祝开场乐](https://www.pokemon.cn/tcg/event/24951.html)简中 2027-01-05 才能兑换，当前只在英文环境计入。简中 4 个日期未知的印刷不单独放行。英文当前已获准的特典若缺少历史准用日，仅在英文快照当天使用该资格，另有官方准用日的按该日期判断。

`--as-of YYYY-MM-DD` 或配置 `as_of` 只对现存快照做截面筛选，不能恢复已轮换的历史卡，也不接受晚于快照的日期。早期简中 J 标记例外及英文特典历史准用日存在资料缺口。默认日期来自快照，和机器时钟无关。

## 更新和验收

```sh
# 只重建已有两份发行表的离线目录
python3 tools/catalog.py
python3 tools/catalog.py --check
python3 tools/environment_report.py
# 只要求简中全覆盖，仍会生成两地的明细
python3 tools/environment_report.py --require-region zh-CN
# 两地同时达标才通过。任何一地缺卡时返回 1
python3 tools/environment_report.py --require-complete
```

[简中抓取脚本](cn.zh-CN.md)和[英文抓取脚本](en.zh-CN.md)默认先在临时目录按印刷编号拆分，验证合并结果与输入完全一致后，再更新对应地区的文件和元数据。显式指定 `--out` 则只导出单文件和配套元数据。已有旧版整库快照也可用 `python3 tools/card_sets.py en --data target/import --import-file /tmp/en.jsonl` 转换。该命令替换目标目录下该地区的全部分弹文件，输入应为完整地区快照。它只转换卡牌存储，元数据和发行表需另外同步。

更新原始快照时，先按两份发行表文档同步系列、印刷、准用和来源，再重建双语目录。新编号不继承整个特典合集的日期。生成时核对原始 SHA-256，运行时核对两份文字库、元数据、发行表、勘误、人工映射和目录文件的 FNV-1a 摘要。此校验用于发现过期文件，不提供文件来源认证。发布时将快照、索引、配置和引擎作为一组保存。

[环境报告](../../reports/cards/environment.json)按实际地区逐张记录未完成项。分母包括所有有资格但暂缺效果、上游字段仍待核对、进化链暂不可用的卡。全库 3,170 个不同身份均能在其全部准用地区进入对战。两地都合规的 1,489 个身份均可执行。两地均可执行仅代表两地的编译和前置检查都通过。需要另行验证规则语义、所有可选分支和交互。当前福州赛 32 份构筑覆盖率单列在[赛事报告](../../reports/fuzhou/coverage.csv)。
