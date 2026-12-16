# 2026 福州超级赛公开组正赛 32 强

[English](recent.md) · **简体中文** · [文档目录](../README.zh-CN.md)

本文仅介绍 2026 年 12 月 6 日福州超级赛公开组正赛。按 [官方赛事说明](https://www.pokemon.cn/tcg/event/24745.html)，预赛前 32 名进入单败淘汰赛，每轮一局一胜。下文名次来自 [Cryst's Cards Database](https://tcg.mik.moe/) 的赛事 3859。这份正赛快照不含选手身份和图片。另见[预赛与英文赛事牌表](decks.zh-CN.md)。

## 可用数据

| 文件 | 用途 |
| --- | --- |
| `data/recent/decks.jsonl` | 每行一份提交牌表，共 32 行。保留来源名次、牌型、牌组编号和逐卡编号、类别、名称与数量。 |
| `data/recent/events.json` | 来源、赛事编号、日期、赛制、数量、牌表 SHA-256。 |
| `decks/fuzhou/01.json` 至 `32.json` | 按名次生成的简中卡牌 ID 与张数映射，便于引擎或外部程序读取。 |
| `reports/fuzhou/fuzhou.csv` | Excel 可直接打开的 UTF-8 BOM 表。每个名次下每个印刷编号一行，共 911 行、1,920 张卡。 |

每副牌都通过了 60 张和至少一只基础宝可梦的检查。按对战功能去重后共 159 种卡，牌型标签共 10 种。151 个非基本能量印刷编号按 [简中分弹卡库](../../data/sets/zh-CN/)合并后的 `printings` 匹配并核对卡名。8 种基本能量按卡名匹配。同一 ID 的数量相加，卡名相同但招式不同的宝可梦保持分开。成功匹配卡牌 ID 不代表该卡的特性或招式已经在引擎中实现。

第 13、16、24、28 名共用牌组编号 711792。保留全部 32 个名次可用来统计入围占比，按牌组去重后有 29 种构筑。牌型来自第三方分类。数据不含逐局对阵、行动、先后手或比赛过程，不能仅由入围名次还原各牌组胜率。

## 刷新与校验

在项目根目录使用 Python 3.10 以上版本，无需第三方包。核验当前快照和重新生成导出均可离线执行。

```sh
python tools/recent.py --check
python tools/fuzhou_export.py
```

如需重新抓取这一场，先运行 `python tools/recent.py`，再运行导出。脚本仅向 [Cryst 公共接口](https://tcg.mik.moe/) 的 `/api/v3/` 发送只读查询。先用 `tournament/detail` 核对正赛身份和人数，随后从 `tournament/rank-individual` 读取所有名次，对不同的牌组编号分别请求一次 `deck/detail`。校验全部提交记录后才写文件。若要在临时目录复核，可追加 `--out /tmp/fuzhou`。

## 查看引擎覆盖率

重新编译引擎后可运行以下命令，按 `cardlab pool zh-CN` 当前返回的卡牌 ID 统计支持情况。

```sh
cargo build --release
python tools/coverage.py
python3 -m unittest discover -s tests -p 'test_coverage.py'
```

`reports/fuzhou/coverage.csv` 列出每副牌的可执行张数、占整副 60 张的比例和具体阻塞卡。`reports/fuzhou/missing.csv` 按涉及牌组数和总张数降序排列，便于选择下一批要实现的效果。统计以全部 32 个名次为样本，同一张卡在单副中有多张时只累加一次牌组数，分开累加张数。即使所有卡牌都已进入引擎卡池，完整对战规则和不同卡之间的交互仍需另外验证。

[逐卡效果索引](../../reports/fuzhou/effects.csv)把这场比赛出现的每种功能卡映射到处理器，便于查找特性与多段招式的实现。覆盖率工具会先核对 32 个本地 JSON 牌组与已下载的原始记录，发现差异就停止。具体覆盖范围见[效果说明](../cards/effects.zh-CN.md)。
