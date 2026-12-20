# 2026-12-14 对局规则回归

## 执行范围

简中只用[福州超级赛公开组正赛](../../docs/experiments/recent.md)的 32 份原牌表。英文使用本地示例牌组与含传说竞技场的测试构筑。英文对局用于触发机制，未作为其他赛事样本加入训练。已保存的策略权重保持不变。

| 测试 | 局数 | 逐步审计动作数 | 观察结果 |
|---|---:|---:|---|
| 福州 32 强自动对战 | 9,920 | 1,550,552 | 双方同等满足胜利条件 23 局，711 局在阻碍之塔下保留了招式学习器 |
| 福州 32 强玩家决策接口 | 1,024 | 182,489 | 通过脚本完成 3,793 次领奖或检查排序决策 |
| 英文玩家决策接口 | 1,000 | 112,779 | 通过脚本完成 2,632 次领奖或检查排序决策，打出双卡竞技场 873 次 |
| 英文双卡专项 | 128 | 9,412 | 依次打出 Pyroduct 170 次、Summit 166 次、Trench 175 次，共替换 437 对 |

四组共完成 12,072 局、1,855,232 个动作，均未触发步数上限。逐步审计验证每个座位的 60 张牌守恒、决策阶段和合法动作。四组测试的构筑与种子有重叠，不能当作独立样本推断胜率。赛制时钟和认输不参与自动对战。福州自动组遍历不同名次的全部 32 × 31 个有序配对，双方均使用 `trained`，每组使用种子 42 到 51。玩家组另行测试交互流程，脚本从合法动作中代选，未启用超时或认输。

## 重点复查

- [开局测试](../../src/game/tests/setup.rs)核对两份本地文字库共 4,662 条记录，再验证合规身份的放置和重抽动作。简中 2,472 个身份中有 1,293 个印刷基础，另有卡比兽娃娃可选首发或备战。英文 2,187 个身份中有 1,133 个印刷基础，另有闪焰王牌可选首发。准用数采用地区口径，跨语言同卡会在各自地区分别测试。
- [回合时序](../../src/game/tests/timing.rs)检查攻击造成的昏厥、补位和领取奖赏先于纳莉的手牌张数判定。检查时取得的奖赏不回溯触发纳莉。备战宝可梦支付能量时，回力镖能量和 Nitro Energy 必须验证实际攻击者。脱壳忍者的判奖使用攻击发生时的身份。
- [玩家选择](../../src/game/player.rs)检查暗牌隐藏、明置牌位置、吉利蛋追加领奖、检查时的特殊状态与回复顺序、计时裁决。另验证[招式直接领取奖赏](../../src/game/techniques/commands/tests.rs)中的吉利蛋，覆盖月亮伊布ex 与赛富豪。
- [单局赛制](../../src/tournament.rs)检查叫时、追加回合、剩余奖赏阈值、加赛指示和国际硬截止。手动时钟要求调用方传入时间，跨局比分、裁判和实际加赛不在自动对局中执行。

## 同时生效与隐藏信息

| 复核项 | 本次回归覆盖的行为 | 官方依据 |
|---|---|---|
| [特性互相压制](../../src/game/tests/link.rs) | 钥圈儿和振翼发同时翻开时按先攻方判定。后续换位区分原本生效的特性与新登场的特性。盖放和等待补位期间，备战宝可梦不会提前获得战斗位效果 | [钥圈儿问答](https://www.pokemon-card.com/rules/faq/search.php?freeword=%E3%82%AF%E3%83%AC%E3%83%83%E3%83%95%E3%82%A3&regulation_faq_main_item1=all) |
| [免疫的作用范围](../../src/game/abilities/rules.rs) | 区分对方特性和己方特性。月石与太阳岩配合保护宝可梦，场地对玩家和道具的效果仍可生效。咒怨炸弹遇到受保护的目标时，使用者仍会昏厥 | [月石问答](https://www.pokemon-card.com/rules/faq/search.php?freeword=%E3%83%AB%E3%83%8A%E3%83%88%E3%83%BC%E3%83%B3&regulation_faq_main_item1=all)、[特性保护](https://www.pokemon-card.com/rules/faq/search.php?sc_group_id=913)、[咒怨炸弹](https://www.pokemon-card.com/rules/faq/search.php?sc_group_id=917) |
| [同时昏厥](../../src/game/knockout.rs) | 每批都在移除任何一方宝可梦之前确定所有奖赏修正。光环移除、补位或道具失效后再检查剩余 HP。双方同时满足胜利条件的 16 种组合都换座重测，包含双方都须补位的情形 | [简中进阶指南 Ⅰ D–F](https://image.pokemon.com.cn/wp-content/uploads/2025/12/20251204153741105.pdf#page=14) |
| [伤害来源](../../src/game/knockout.rs) | 念力土偶击中铳嘴大鸟后，喇叭啄鸟因退化后剩余 HP 不足而昏厥。传说山顶和遗赠能量均不减奖赏。另测同一目标上的加奖与多项减奖合算、不同目标分别结算 | [传说山顶问答](https://www.pokemon-card.com/rules/faq/search.php?freeword=%E4%BC%9D%E8%AA%AC%E3%81%AE%E5%B1%B1%E9%A0%82&regulation_faq_main_item1=all)、[遗赠能量问答](https://www.pokemon-card.com/rules/faq/search.php?freeword=%E3%83%AC%E3%82%AC%E3%82%B7%E3%83%BC%E3%82%A8%E3%83%8D%E3%83%AB%E3%82%AE%E3%83%BC&regulation_faq_main_item1=all) |
| [灾厄风暴](../../src/game/techniques/commands/tests.rs) | 振奋竞技场在场，满血皮卡丘 ex 的 HP 为 230。受到 220 点时未触发特性，弃掉竞技场后昏厥。受到 230 点时触发特性，移除场地后以 10 HP 留场。另测阻碍之塔被弃掉前仍压制活力头带 | [皮卡丘 ex 两条对照裁定](https://www.pokemon-card.com/rules/faq/search.php?freeword=%E3%81%8C%E3%82%93%E3%81%B0%E3%82%8A%E3%83%8F%E3%83%BC%E3%83%88&regulation_faq_main_item1=all) |
| [攻击者与防御](../../src/game/tests/expansion.rs) | 胡地 ex 从备战区攻击时，反击指向实际攻击者，战斗位特性保持原状。可达鸭的反面限制按投掷者判断。先处理树果减伤再检查伤害阈值。生存护具与保命特性竞争时由持有者选择 | [胡地 ex](https://www.pokemon-card.com/rules/faq/search.php?page=177)、[可达鸭](https://www.pokemon-card.com/card-search/details.php/card/43960/regu/all)、[暴噬龟](https://www.pokemon-card.com/rules/faq/search.php?sc_group_id=919)、[生存护具](https://www.pokemon-card.com/rules/faq/search.php?freeword=%E3%82%B5%E3%83%90%E3%82%A4%E3%83%96%E3%82%AE%E3%83%97%E3%82%B9&regulation_faq_main_item1=all) |
| [英文选序](../../src/game/tests/ability_english.rs) | 回合玩家可为密勒顿和桃歹郎的昏厥特性排序，持有者选择转附对象和检索卡。碧草面具厄诡椪 ex 完成特性抽牌后，再处理玛机雅娜的回复与两只耿鬼 ex 的附能触发。帕奇利兹一次放 8 个指示物，中途不判昏厥 | [国际规则 2026 年 2 月更新](https://professorprogram.pokemon.com/news/11473085) |
| [私密选择和数量下限](../../src/game/techniques/commands/tests.rs) | 诅咒娃娃的咒术言语不公开被洗回的牌。忍刃等 12 条可选检索先确认，任意卡检索和指定种类检索分开处理。公开附能的强制特性如密勒顿、轻身鳕有合法选择时至少转移一张 | [诅咒娃娃卡面](https://www.pokemon-card.com/card-search/details.php/card/47044/regu/all)、[简中进阶指南 D-05](https://image.pokemon.com.cn/wp-content/uploads/2025/12/20251204153741105.pdf#page=44)、[国际规则更新](https://professorprogram.pokemon.com/news/11473085) |

### 批量检查的边界

- [换座测试](../../src/game/tests/interaction.rs)在简中取 354 个带场上能力实现的卡牌身份，在英文取 317 个。每个地区各自按有序组合放置双方战斗宝可梦，包含同卡对同卡。共 225,805 组，在宝可梦检查和双方同时昏厥两个窗口进行 451,610 次换座比较。核对 HP、能力、抛币、各区域和补位。为使同种子换座可复现，共用随机序列按当前回合方再到另一方分配，这个分配约定由模拟器选定。
- 同一测试文件还在固定防守者上分别运行简中 20,300 组和英文 21,386 组竞技场、道具、特殊能量组合。成对竞技场合并计算。强制受击后跟踪到下一回合，并核对阻碍之塔下道具仍在、效果失效。测试允许构造未必能从合法开局抵达的场面，受限能量按持有者条件处理。
- [逐卡差分测试](../../src/game/tests/core.rs)在 4,659 个地区身份各自的主阶段样例中替换隐藏卡。[实战检查](../../src/game/tests/stress.rs)在上述玩家接口对局中另做简中 169,501 次、英文 105,674 次有实际变化的对照。保留明置奖赏、已获准查看的手牌和检索集合，比较序列化的完整观测及动作顺序。准备阶段与临时查看牌顶、奖赏的窗口由专项用例覆盖。
- 官方问答覆盖表内的特定情形，其他跨卡组合按通则和卡面推导。[皮卡丘 ex](https://www.pokemon-card.com/card-search/details.php/card/47157/regu/all) 保留 10 HP 后，伤害履历沿用保命前的伤害值。它与 [Tremendous Bomb](https://www.pokemon-card.com/card-search/details.php/card/50292) 联动的这一点仍缺直接问答。部分自动触发仍按引擎顺序结算，例如同时发生的即时反击和奖赏修正。英文的可选顺序目前覆盖等待选择的昏厥特性及同一目标的附能回复与指示物冲突。未穷举多方连续触发的所有排列。

## 2026-12-15 发布前复核

双方同时领奖时，先等玩家选定所有奖赏位置，随后结算双方本次奖赏，防止手牌数量提前泄露吉利蛋。追加领奖不会再次结算对方的奖赏。两种座位安排的[隐藏信息测试](../../src/game/player.rs)和[完整对局检查](../../src/game/tests/stress.rs)均通过。

从 Git 暂存文件在含中文和空格的独立目录进行 Linux 构建，462 项 Rust 测试、66 项 Python 测试通过。两个 macOS 架构都完成了 Rust 库交叉编译及全目标类型检查。可在 Linux 和 macOS 上使用[同一检查脚本](../../scripts/check.sh)进行原生验证。

## 2026-12-16 同名卡与特性复核

按 12 月 14 日的本地卡池，在 Linux 上运行 `./scripts/check.sh`。另行运行桌面端测试。复跑上表四组共 12,072 局，局数和逐步审计动作数均与原记录相同。修正风铃铃后，用原牌组、种子和权重重新录制[回放](trace.jsonl)，仅卡库摘要发生变化，139 步记录和终局均未变化。

| 检查 | 结论与用例 |
|---|---|
| [同名组牌](../../tests/library.rs) | [简中基本规则](https://www.pokemon.cn/tcg-rules-howtoplay?pageName=basic_rules01%2F)和[官方问答](https://www.pokemon-card.com/howtoplay/index.html)按完整卡名计数。排除基本能量和另有更严限制的 ACE SPEC 后，遍历简中 2,224 对、英文 1,558 对同名规则记录。每对各两张可用，增加到五张时拒绝。 |
| [印刷与检索](../../tests/editions.rs) | 官方号、来源号和带语言前缀的编号都映射到指定版本。梦幻ex 和 Gengar ex 的同效异画可互换，跨特性换印被拒绝。构筑工具的[禁限测试](../../tests/python/test_metagame.py)另覆盖铁荆棘、普隆隆姆的旧编号。 |
| [同名异效](../../src/game/tests/editions.rs) | [甜蜜球](https://www.pokemon-card.com/card-search/details.php/card/45632)可检索不同特性的皮卡丘ex，不能以普通皮卡丘代替。场上两张异画的[耿鬼ex](https://www.pokemon-card.com/card-search/details.php/card/45531/regu/all)各触发一次，另一种特性的同名卡不额外放置指示物。 |
| [发动与叠加](../../src/game/tests/power.rs) | [铁武者ex](https://www.pokemon-card.com/rules/faq/search.php?freeword=テツノブジンex&regulation_faq_main_item1=all)每只独立计次，回到备战区再上场不会刷新。放弃发动不消耗次数。[爆炸头水牛](https://www.pokemon-card.com/rules/faq/search.php?freeword=バッフロン&regulation_faq_main_item1=all)的两种特性可合计减免 80 点，同一项 60 点减免不重复叠加。 |
| [回手限制](../../src/game/tests/trainer_choices.rs) | 根据[美纳斯问答](https://www.pokemon-card.com/rules/faq/search.php?freeword=ミロカロス&regulation_faq_main_item1=all)，「平稳境地」阻止场上的卡回手。弗图博士和坂木仍可在满足通常条件时打出并消耗支援者次数，未回手时不处理坂木的后续附能。[猎斑鱼与燃料火能量](https://asia.pokemon-card.com/hk/rules/search/?keyword=美納斯)分开验证场上和弃牌区的来源。 |
| [离场去向](../../src/game/techniques/commands/tests.rs) | [风铃铃](https://asia.pokemon-card.com/sg/card-search/detail/12568/)将宝可梦、进化前卡和附属卡一起洗回牌库。对照[心蝙蝠](https://asia.pokemon-card.com/hk-en/card-search/detail/21326/)的回手效果，只有后者受回手限制。 |
| [昏厥与反应](../../src/game/tests/ability_english.rs) | [耿鬼与爆焰龟兽问答](https://asia.pokemon-card.com/tw/rules/search/?pageNo=2&tag=46)明确「无限之影」带回进化前卡牌，丢弃附属卡，照常取奖赏。招式效果直接造成的昏厥不触发。喵喵ex 已回手的能量不能再被「甲壳刺」丢弃。 |

耿鬼与美纳斯同时在场时，根据[耿鬼](https://asia.pokemon-card.com/sg/card-search/detail/25020/)和[美纳斯](https://asia.pokemon-card.com/sg/card-search/detail/12533/)的牌文，在昏厥结算前检查回手限制。尚未找到这一组合的专门问答。表内案例只覆盖所列条件，具体赛区的后续勘误仍需单独核对。

## 复核命令

以下命令包含默认忽略的长测。简中两份和英文一份对局回放均可逐步复现。单独复查时可以把测试过滤词换成 `calamity_storm`、`simultaneous_reactions`、`attachment_order` 或 `cursed_words`。

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo build --release --locked --bins --examples
cargo test --release --locked --all-targets --no-fail-fast -- --include-ignored --show-output
python3 -m unittest discover -s tests -p 'test_*.py'
python3 tools/environment_report.py --require-complete
target/release/examples/trace replay reports/engine/trace.jsonl
```

[环境报告](../cards/environment.json)统计卡牌可编译性。[对局检查](../../src/game/tests/stress.rs)与[双卡专项](../../tests/new_pool.rs)针对实际进入的分支。以上验证没有穷举所有对手、卡牌组合或裁判情形。
