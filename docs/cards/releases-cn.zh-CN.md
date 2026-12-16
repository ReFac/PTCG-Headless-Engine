# 中国大陆简体中文发行日

[English](releases-cn.md) · **简体中文** · [文档目录](../README.zh-CN.md)

`data/releases/zh-CN.json` 记录 2026-12-14 简中快照中 80 个系列键与 5,986 个印刷编号。5,982 条有日级记录，其中 5,886 条取自[商品数据](https://github.com/duanxr/PTCG-CHS-Datasets)的 `salesDate`，46 条取自官方公告，50 条取自[神奇宝贝百科](https://wiki.52poke.com/zh-hans/SV-P简体中文版特典卡（TCG）)单卡的简体中文版收录行。每个印刷提供 `source` 和 `basis` 供复核。清单按日期升序排列，同日按编号排序，日期未知的印刷置后。

## 读取与筛选

- 系列键取印刷编号最后一个 `-` 之前的内容。例子为 `PROMOSVML02-SV-P-Y89` 对应 `PROMOSVML02-SV-P`。`sets` 的日期是本次收录印刷中最早已知日期。跨批发售的系列和合并特典必须查 `printings`。
- 每条记录的 `product_code` 指向来源商品。一个编号出现在多个商品时取有据可查的最早日期。`PROMO21` 是合并的特典清单，禁止把整批商品的日期套给每个编号。
- `release_date` 表示发售、发放或开始兑换日期，按中国大陆日历记录。官方明确了首日的兑换活动以兑换首日为准。先按单个印刷检查日期和 `regulation_mark`，再合并同一张卡。241 个印刷的赛制标记与合并后代表卡的标记不同。
- `legal_from` 是模拟器有证据允许该印刷用于标准赛的起始日。一般取发行日与标记准入日中的较晚者。见官方 [G](https://www.pokemon.cn/tcg/other/17144.html)、[H](https://www.pokemon.cn/tcg/other/19843.html)、[I](https://www.pokemon.cn/tcg/other/22563.html) 和[现行标准](https://www.pokemon.cn/tcg-rules-regulation)。J 采用当前可核实的 2026-11-06 标准页面日期。[最初的伙伴第一弹](https://www.pokemon.cn/tcg/product/20725.html)和[北上乡的四张厄诡椪](https://www.pokemon.cn/tcg/product/19697.html)有明确提前准用说明，按商品发行日准入。`legal_source` 指向依据。
- **历史回放限制**。这份清单只覆盖当前简中快照。更早的例外许可和独立赛事规则没有完全收录，尤其是 2026 年 11 月前的 J 标记。保守准入日可能晚于历史上首次允许比赛的日期。不能用本表单独还原历史赛制。
- 2026-12-14 时，[上海盛典三张特典](https://www.pokemon.cn/tcg/event/24869.html)的兑换要到 2026-12-28 才开始，[庆祝开场乐](https://www.pokemon.cn/tcg/event/24951.html)到 2027-01-05 才开始。按日期需要排除这四个印刷。
- 另有四个编号的日期为 `null`，应跳过该印刷。[30thP-034、035](https://www.pokemon.cn/tcg/event/23993.html)需要个人完成多场任务。[30thP-040](https://www.pokemon.cn/tcg/event/24711.html)仅公布预计发券日期。[SVP-496](https://www.pokemon.cn/tcg/event/24622.html)需要等待决赛发放。四张都有其他已发行印刷。

## 离线重建与复核

使用与 `data/zh-CN.meta.json` 中 `upstream_sha256` 同一份原始文本快照。命令仅需 Python 3.10 及以上标准库，不联网。重新抓取时请同时刷新简中卡表、元数据和此清单，保留所用的上游 JSON 供日后复核。

```sh
python3 tools/releases_cn.py /path/to/ptcg_chs_infos.json --out /tmp/zh-CN-releases.json
cmp data/releases/zh-CN.json /tmp/zh-CN-releases.json
python3 -m unittest discover -s tests -p 'test_releases_cn.py'
```

更新时逐个核实新增特典和提前准用公告，把例外加入 `tools/releases_cn.py`。脚本拒绝与上游摘要不符的输入、缺失编号及同编号赛制标记冲突。新出现的合并特典缺少证据时日期留空。确认后去掉 `--out` 即可更新项目内的发行清单。
