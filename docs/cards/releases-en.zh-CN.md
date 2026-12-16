# 英文印刷时间表

[English](releases-en.md) · **简体中文** · [文档目录](../README.zh-CN.md)

`data/releases/en.json` 随仓库离线分发。2026-12-14 的英文快照含 21 个系列、3,400 个印刷编号，按发行日、系列和编号排列，日期不详者置后。该索引只覆盖 [英文分弹卡库](../../data/sets/en/)已收录的编号，不能重建已轮换出环境的历史牌池。

## 日期与标记

- 18 个常规或特殊扩展包采用 [Pokémon TCG Data](https://raw.githubusercontent.com/PokemonTCG/pokemon-tcg-data/master/sets/en.json) 的美国发行日。依照 [赛事手册](https://www.pokemon.com/static-assets/content-assets/cms2/pdf/play-pokemon/rules/play-pokemon-tcg-tournament-handbook-en.pdf)，扩展包的 `legal_from` 取发行日后第二个星期五。日期均为当地日历日。
- [SVE 基本能量](https://bulbapedia.bulbagarden.net/wiki/SVE) 1–8 随 Scarlet & Violet 发行，9–16 随 Stellar Crown 发行。它们的标记为空，基本能量资格独立判断。
- [SVP](https://bulbapedia.bulbagarden.net/wiki/SVP_Black_Star_Promos_%28TCG%29) 和 [MEP](https://bulbapedia.bulbagarden.net/wiki/MEP_Black_Star_Promos_%28TCG%29) 按编号查找对应商品或活动，再查阅 [Scarlet & Violet 商品记录](https://bulbapedia.bulbagarden.net/wiki/Scarlet_%26_Violet_TCG_Series_merchandise) 和 [Mega Evolution 商品记录](https://bulbapedia.bulbagarden.net/wiki/Mega_Evolution_TCG_Series_merchandise)。售前活动特典采用活动起始日。部分特典另有独立来源，见各自的 `source`。
- [官方特典资格表](https://www.pokemon.com/us/pokemon-tcg-promo-card-legality-status) 对已可使用的旧编号通常不列具体准用日。对这些编号保留 `null`，不要将缺少历史日期解读为当前禁用。MEP 118 有明确准用日，商品发行日仍待核实。
- 按印刷编号从 [Limitless](https://limitlesstcg.com/cards) 比对标记。缺少的三个插画大赛编号用 [TCGdex](https://api.tcgdex.net/v2/en/cards/svp-213) 补充，三张历年皮卡丘与 MEP 118 沿用英文抓取器的逐张核对结果。同规则文字的再版可能跨标记，例如 SVP 190、SVP 225、MEP 93 对应 H、I、J。

已确认 3,394 个发行日，3,163 个准用日。未确认发行日的编号为 SVP 150、224、225 和 MEP 28、92、118。两个字段分别处理，缺失项不借用同名卡或抓取日期。

## 复核和更新

在仓库根目录离线运行以下命令。

```sh
python tools/releases_en.py --check
python3 -m unittest discover -s tests -p 'test_releases_en.py'
```

如保留了 `tools/en.py` 的原始文本缓存，可独立比对各印刷编号与系列日期。

```sh
python tools/releases_en.py --cache /tmp/enfetch --check
```

更新快照时，先检查新系列的发售公告和特典编号，维护脚本中的日期和例外。用同批次缓存运行 `python tools/releases_en.py --cache <缓存目录>` 生成清单。复核代表卡与各印刷编号的标记差异后，更新 `MARKS` 及 `REVIEWED_SHA256`，重新执行离线与缓存两种复核。摘要不符时禁用旧快照的标记补丁。
