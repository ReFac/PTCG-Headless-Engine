# 简中 20.0「超群划空」预览

截至 2026 年 12 月 20 日，[对战地铁](https://battle-subway.easygod.net/lobby)已开放[第 5 赛季预览规则](https://assets.edge.easygod.net/battle-subway/standard-environments/season-5/revisions/18-15-6cc629057337e59d.json)。[宝可梦中国公告](https://www.pokemon.cn/tcg/product/23283.html)列出的发售日为 2027 年 1 月 15 日。预览牌表单独保存，默认简中环境、英文环境和赛事档案均保持原样。

## 按来源计数

下表中的训练和留验列记录 V24 实验的历史划分。[V25](../../../../docs/experiments/v25.md) 已将全部 125 套用于训练，通过保留对阵组合及发牌种子独立验收。

| 来源 | 原始发布 | 同时适用其他版本，排除 | 仅 20.0 | 重复发布 | 独立牌表 | 训练 | 留验 |
|---|---:|---:|---:|---:|---:|---:|---:|
| 对战地铁公开社区 | 944 | 809 | 135 | 10 | 125 | 100 | 25 |
| 其他简中社区 | 未统计 | — | — | — | 0 | 0 | 0 |
| 简中正式赛事 | 未统计 | — | — | — | 0 | 0 | 0 |

其他渠道暂未核实到能确认版本和全部 60 张卡的牌表。表中 0 指本次入库数。站内社区构筑没有比赛名次。对战地铁的版本标签来自发布记录，未通过卡池兼容性推断。全部 125 套均由引擎验证通过。

- [按来源和构筑分类统计](counts.tsv)有 36 个站内构筑标签。每份独立牌表按发布数最多的标签归类，标签不参与策略推理。
- [独立牌表](subway.jsonl)每行包含来源、稳定摘要、发布份数、构筑标签、数据分组和逻辑卡张数。先按逻辑卡合并异画、闪卡等版本，再按排序后的卡名键和张数去重。同名不同效果保留不同键。保留摘要对应的完整内容，摘要碰撞时中止导入。
- 60 张中重叠至少 56 张的两套牌连同所有传递匹配都归入同一组。按组摘要排序，选择合计 25 套留验。训练和留验可以有相同构筑类型，不会交叉使用这些近似牌表。
- [来源与校验摘要](manifest.json)提供卡池、规则版本、日期和文件摘要。归档中不含卡图、用户名、个人套牌、登录凭证或会话数据。

## 卡池

[卡牌映射](pool.tsv)每行以站内逻辑键开头。2,463 条指向简中规则，292 条复用已核对同一卡牌身份的双语规则，另外 20 条由[预览模块](../../../../src/library/subway.rs)单独定义。后两类追加简中名称、进化来源、标记及招式名。第二列为 `-` 表示独立定义。外文印刷编号不能加入简中牌表。

引擎加载了 2,460 张宝可梦、293 张训练家和 22 张能量。校验涵盖类别、HP、进化阶段、弱点、抵抗力及数值、撤退费用、奖赏数、特性有无、招式数量、能量要求和固定伤害。润水鸭的弱点及噗隆隆的抵抗数值使用该预览快照。所有卡可加载，仍需通过专项测试核实复杂效果组合。

## 使用

从项目根目录运行。序号按本次归档的摘要顺序排列，跨快照引用时优先使用 16 位摘要。文件名位置可传入 `subway20:序号` 或 `subway20:摘要`，命令行和神经网络对局程序均可识别。

```sh
cargo run --locked --release --bin ptcg-headless -- check zh-CN subway20:1 --env configs/subway-20.json
cargo run --locked --release --bin ptcg-headless -- pool zh-CN --env configs/subway-20.json > target/preview-pool.json
cargo test --locked --lib subway
python3 -B -m unittest discover -s tests/python -p test_subway20.py
```

归档可离线使用。[转换器](../../../../tools/subway20.py)可用本次原始快照重建映射。输入目录应有 `season5.json`、`s5meta.json`、`battlemanifest.json`、清单中的核心卡表和简中语言包，以及脱敏的 `subway20.json`。后者是公开、合法的 60 张牌表数组，每条仅保留 `versions`、`archetype` 和 `cards`。转换器拒绝不同的赛季版本或摘要。原始快照未随仓库发布。

```sh
python3 -B -m tools.subway20 "$SNAPSHOT" --check --pool target/preview-pool.json
```

[20.0 训练与换边测试](../../../../reports/training/v24/zh-CN/subway-20/)
