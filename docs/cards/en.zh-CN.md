# 英文国际标准赛制卡池

[English](en.md) · **简体中文** · [文档目录](../README.zh-CN.md)

[英文分弹卡库](../../data/sets/en/)是 2026-12-14 的英文卡牌快照。共 2,187 种可区分的卡牌，包含 1,919 种宝可梦、243 种训练家和 25 种能量。3,400 个来源编号已按对战效果合并。每条都含有规则或招式文本，另有 831 条包含图鉴介绍 `flavor`。部分卡本身没有图鉴文字，部分来源未收录。是否可用于当前引擎对战由 Rust 的效果支持范围决定。

## 赛制核验

- [官方登记表](https://www.pokemon.com/static-assets/content-assets/cms2/pdf/play-pokemon/rules/play-pokemon-deck-list-85x11.pdf)列出 H、I、J。[官方规则页面](https://play.pokemon.com/en-us/resources/rules/)说明旧版本再版的适用条件。本表仅输出当前标记的版本，并保留八种基本能量。基本能量的 `regulation_mark` 为空字符串。
- [赛事手册 §4](https://www.pokemon.com/static-assets/content-assets/cms2/pdf/play-pokemon/rules/play-pokemon-tcg-tournament-handbook-en.pdf)规定扩展包在美国上市后的第二个星期五取得比赛资格。[Delta Reign](https://www.pokemon.com/us/news/the-pokemon-tcg-mega-evolution-delta-reign-expansion-is-available-now) 于 2026-11-06 发售，11 月 20 日生效。[官方禁卡表](https://www.pokemon.com/us/play-pokemon/about/pokemon-tcg-banned-card-list/)核验时标准赛制没有禁卡。
- 特典卡有单独的生效日。本次按[官方特典卡表](https://www.pokemon.com/us/pokemon-tcg-promo-card-legality-status)核对至 SVP 225 和 MEP 118，并过滤退环境标记。未枚举每种赠品、套装内同效重印和基础能量画面。

## 双卡竞技场

[Delta Reign 编号表](https://www.pokemon.com/static-assets/content-assets/cms2/pdf/trading-card-game/checklist/dlr_web_cardlist_en.pdf)中的三组传说竞技场按左右两张实体卡保存。参照[官方配对图解](https://www.pokemon-card.com/ex/m6/?slide=modal)，同名两半合计最多 4 张，允许不等量构筑。只检索到其中一半时不能单独打出。在手牌中同时持有匹配的左右两半时，可以打出这一对，占用本回合的一次竞技场机会。替换或弃掉时两张分别进入持有者的弃牌区。

| 竞技场 | 左 / 右 | 主要效果 |
|---|---|---|
| Legendary Pyroduct | `me6-94` / `me6-95` | 双方场上进化宝可梦的特性消失 |
| Legendary Summit | `me6-96` / `me6-97` | 无色宝可梦因对手招式伤害昏厥时，对手少拿 1 张奖赏卡 |
| Legendary Trench | `me6-98` / `me6-99` | 宝可梦的回复量翻倍 |

去重时保留 `stadium_half`。沿用旧版牌组时，请检查早先被合并到左半编号的卡，按实际投入恢复右半张数。引擎无法从旧数量推断左右比例。

## 对战可用性

默认的 `cardlab coverage en` 从双语目录加载英文规则，应用[地区勘误](../../data/errata.json)，再检查印刷资格和进化链。2026-12-14 快照可执行 **2,187 / 2,187**。[原先受限的 322 张](../../reports/cards/en-322.tsv)按卡牌 ID 保留旧阻塞字段。

- 单独编译原始 JSONL 会跳过目录勘误，捷克罗姆 `me55-56` 的招式用字会阻止编译该卡，得到 2,186 张。
- Adventure Lantern 的原始代表编号 `me6-90` 被误标成道具。[同卡印刷 126](https://www.pokemon.com/us/pokemon-tcg/pokemon-cards/series/me06/126/)和[印刷 90](https://limitlesstcg.com/cards/en/DLR/90)均将其列作物品。保留原文和原始子类型，在目录里更正分类，使用时分步检索基本火能量和基本雷能量。原始版本与勘误版本分别校验规则指纹。
- 执行覆盖率检查卡牌能否进入引擎。触发与结算的测试范围和局限见[效果说明](effects.zh-CN.md)。

## 来源与去重

1. [Pokémon TCG Data](https://github.com/PokemonTCG/pokemon-tcg-data) 提供从 Temporal Forces 至 Delta Reign 的 18 个扩展包、基础能量和部分特典的结构化数据。[Limitless](https://limitlesstcg.com/cards) 提供现行英文 Standard 资格、规则标记、缺失特典和不含插画信息的规则文本。两边的扩展包编号必须一致。上游的部分 `legalities` 标记已过时。脚本用英文 Standard 栏及规则标记双重过滤，例如剔除错标 H 的 TEF 022、140、149，TWM 161、226 及 SSP 252。
2. 去重键取自 Limitless 规则区的各段文字，包括名称、属性、HP、进化、特性、招式费用、伤害、效果及弱抗撤退，排除画师、编号、罕贵度和图鉴文字。例如 DLR 084、138、141 合并，MEG 008 与 MEP 046 虽同名同招式，因费用和伤害不同保留两条。`id` 是首个代表版本，单弹的 `printings` 含本弹来源编号，合并后包含全部来源编号，`data/en.meta.json` 的 `set_codes` 可将 `me6-84` 对应为 DLR 084。卡组四张上限仍按卡名计算。
3. [TCGdex](https://github.com/tcgdex/cards-database) 补齐 SVP 213 至 215、部分图鉴介绍，以及 30C [093](https://api.tcgdex.net/v2/en/cards/30th-093) 和 [102](https://api.tcgdex.net/v2/en/cards/30th-102) 的抵抗数值。脚本也修正了个别缺失的进化来源、阶段和重复的超级进化奖赏规则。Limitless 未列出的 [SVP 190、225 与 MEP 093](https://bulbapedia.bulbagarden.net/wiki/Pikachu_%28SVP_Promo_101%29) 共用 Scrappy Spark 规则，剔除原 G 标记的 SVP 101。[MEP 118](https://www.pokemon.com/us/pokemon-tcg/pokemon-cards/series/mep/118/) 归入 DLR 084。
4. 数据只存文字和结构化字段。刷新会读入临时网页和文本数据，未下载卡图或保存图片地址。第三方资料可能存在漏项和转录错误，快照不保证涵盖所有独立特典，官方勘误和当场裁判裁定优先。

## 刷新和验证

在项目根目录运行。离线对战可直接使用已提交的快照，无需运行抓取脚本。

```sh
python -m pip install requests beautifulsoup4
python tools/en.py
python3 -m unittest discover -s tests -p 'test_en.py'
```

脚本默认更新[各弹文件与索引](catalog.zh-CN.md#分弹存储)，从在线集合目录发现新扩展包，使用运行当天计算生效日。`--out` 可以指定另一份 JSONL 文件，`--as-of 2026-12-14` 仅指定扩展包资格日期，无法回放历史版本的在线数据库、禁卡表或特典表。写入前检查扩展包完整性和编号唯一性，地区元数据 `data/en.meta.json` 记录集合名称、数量及 SHA-256。刷新后应按官方链接复核轮换和特典日期，更新 `tools/en.py` 的 `MARKS`、`PROMOS` 以及对应回归测试。若特典编号出现空档，需按具体生效日核对，不能直接把上限调到最大编号。
