# 中国大陆简中标准赛制卡池

[English](cn.md) · **简体中文** · [文档目录](../README.zh-CN.md)

[简中分弹卡库](../../data/sets/zh-CN/)是 2026-12-14 的简体中文快照。5,986 个归一化来源编号合并成 2,475 种卡，其中宝可梦 2,191 种、训练家 262 种、能量 22 种。全部记录都有招式或规则文字，1,949 种宝可梦另有图鉴介绍 `flavor`。宝可梦 ex 的来源没有图鉴介绍。卡牌文字是否能在对战中执行，由 Rust 引擎单独判断。

## 赛制与来源

[大陆官网赛制页](https://www.pokemon.cn/tcg-rules-regulation)于 2026-11-16 更新，列出的现行范围为 G、H、I、J 和八种基本能量。官网允许沿用的旧版卡名都已对应现行版本，脚本只保存当前标记的代表牌。开放赛制的禁卡表仅适用于开放赛制。

- [PTCG-CHS-Datasets](https://github.com/duanxr/PTCG-CHS-Datasets) 的 `ptcg_chs_infos.json` 提供卡面文字、商品日期、图鉴介绍及数值。脚本按上海日期过滤未发售商品，不请求卡图。源文件包含 247 个商品条目，最新商品为 [12 月 4 日发售的皮卡丘礼盒](https://www.pokemon.cn/tcg/product/22846.html)，另含 [12 月 7 日起发券、2027 年 1 月 5 日起兑换的「庆祝开场乐」](https://www.pokemon.cn/tcg/event/24951.html)。特典合集的日期可能早于单张实际发放日，后续上新需对照官方活动公告。
- [PokéAPI](https://github.com/PokeAPI/pokeapi/tree/master/data/v2/csv) 的物种和简中名称表用于推定进化前名称，保留训练家前缀，另处理地区形态和化石。897 条进化记录的 `evolves_from` 在池中均有对应卡名。这一字段由程序推导，未逐张核对实体卡。
- [Cryst's Cards Database](https://tcg.mik.moe/) 的系列清单和商品详情提供 2,470 条可选的 `name_en`、`en_id`。例如 `TEF-41` 指 [Temporal Forces 第 41 张](https://limitlesstcg.com/cards/TEF/41)。这是跨语言查找线索，可能指向早期印刷，不能据此判断英文标准合法性或直接作为本项目英文卡牌 ID。英文对战请从 [英文卡池](en.zh-CN.md) 组牌。

## 合并与检查

训练家和能量按类别与规范卡名合并，包括不同人物版本的「博士的研究」和「老大的指令」。宝可梦按卡名、HP、属性、进化阶段、招式名及特性名分组，再检查组内招式费用、伤害、效果文字、特性、弱抗和撤退。新出现的数值冲突会中止刷新，保留已有文件。已核对的个别转录冲突优先采用完整的同效版本，例如 489/SV-P 的皮卡丘 ex 与 CSV9C 054 合并。罕贵度、图案和图鉴介绍不参与计算 `id`。组牌时同名数量上限仍按 `name` 计算。

`printings` 保存来源编号，方便追溯插画版及重印。未印编号的 SV 特典追加源卡名代码，部分基本能量的字母代码按属性统一。`text` 汇总特性、招式和规则。`rules` 包括额外的对战规则提示，如太晶备战保护和 ACE SPEC 组牌上限。当前快照对照英文同卡补充了[榛果球的伤害](https://limitlesstcg.com/cards/TEF/2)、[皮卡丘的撤退](https://limitlesstcg.com/cards/SVP/27)、[小磁怪的能量符号](https://limitlesstcg.com/cards/PAL/65)及[熔岩蜗牛 ex 的太晶标记](https://limitlesstcg.com/cards/TWM/29)。

以下三张卡的两份简中资料相符，和对应英文版本有差异。2026-12-14 又对照了下表链接中 PennySleeve 按简中编号列出的牌文与属性标签。对战时使用简中值，保留原始 `review_fields` 和独立的地区身份。三份资料可能引用相同的上游记录，尚未核对实体卡面。

[地区复核清单](../../data/effects/regional-review.json)将编号、印刷列表、待核字段和规则指纹一起固定。只有完全匹配的版本可通过该项检查。新快照有变动时重新核验，避免把当前差异套用到其他卡。

| 简中编号 | 简中资料 | 对应英文资料 |
| --- | --- | --- |
| [30thP-017 火狐狸](https://pennysleeve.app/sets/zh-hans/30th-anniversary-chinese-promos/017) | 抓需 1 无色 | [MEP 59](https://limitlesstcg.com/cards/MEP/59) 需火和无色 |
| [SVP-120 润水鸭](https://pennysleeve.app/sets/zh-hans/sv-chinese-promos/120) | 弱点为火 | [SVP 3](https://limitlesstcg.com/cards/SVP/3) 弱点为雷 |
| [SVP-046](https://pennysleeve.app/sets/zh-hans/sv-chinese-promos/046)、[049 噗隆隆](https://pennysleeve.app/sets/zh-hans/sv-chinese-promos/049) | 草抗性 −20 | [PAF 64](https://bulbapedia.bulbagarden.net/wiki/Varoom_%28Paldean_Fates_64%29) 草抗性 −30 |

第三方数据可能存在遗漏或错字，尤其是个别赠品、卡面介绍和特典。赛制以官网最新公告及勘误为准。

## 刷新与验证

离线对战可直接使用快照。更新脚本仅需 Python 3.10 以上的标准库。默认读取官网及上游数据，并间隔至少一秒查询各系列的英文映射。[各弹文件与索引](catalog.zh-CN.md#分弹存储)和 `data/zh-CN.meta.json` 一起更新，后者记录来源、计数、待核实 ID 和 SHA-256。

```sh
python tools/cn_cards.py
python3 -m unittest discover -s tests -p 'test_cn.py'
```

只更新简中正文可用 `python tools/cn_cards.py --no-bridge --out /tmp/zh-CN.jsonl`，省略英文链接及相关网络请求。使用 `--input-dir` 时从本地目录读取 `tcg-rules-regulation`、`ptcg_chs_infos.json`、`pokemon_species.csv`、`pokemon_species_names.csv`，可选 `m_*.json` 为 Cryst 商品详情的 data 对象。规则页发生轮换或出现新的限制时，先核对官网，再更新 `check_rules` 和相应测试。
