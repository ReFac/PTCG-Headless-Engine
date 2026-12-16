# 赛事牌表

[English](decks.md) · **简体中文** · [文档目录](../README.zh-CN.md)

## 直接运行

从仓库根目录执行。以下命令分别使用两场赛事的前两份牌表进行模拟。名次只用于定位牌表。

```sh
cargo build --locked --release --bin ptcg-headless
./target/release/ptcg-headless run zh-CN decks/fuzhou/01.json decks/fuzhou/02.json 8 42
./target/release/ptcg-headless run en decks/en-event/01.json decks/en-event/02.json 8 42
```

| 赛事 | 前 32 名 | 额外登记 | 资料 |
| --- | --- | --- | --- |
| 福州公开组 | [正赛](../../decks/fuzhou/) | [预赛](../../data/events/zh-CN/decks.jsonl) · 127 | [正赛说明](recent.zh-CN.md) · [预赛来源](../../data/events/zh-CN/event.json) |
| 拉斯维加斯大师组 | [前 32 名](../../decks/en-event/) | [33–516](../../data/events/en/decks.jsonl) · 484 | [前 32 名来源](../../data/recent/en/event.json) · [档案](../../data/events/en/event.json) |

福州预赛与正赛名次分别计算。预赛第 33 至 176 名中，17 个名次有两份登记，未纳入整理后的牌表。英文档案保留了部分特典卡首次准用日期尚未核实的牌表。条目数按名次统计，相同构筑可重复出现。

## 从档案选牌

每条 JSONL 记录的 `deck` 字段是命令行需要的牌表。下例用 Python 3 提取英文第 33 名的牌表并校验。若用于简中，请同时更换目录与命令中的地区。

```sh
python3 - <<'PY'
import json
from pathlib import Path

with open("data/events/en/decks.jsonl", encoding="utf-8") as stream:
    deck = next(row["deck"] for row in map(json.loads, stream) if row["rank"] == 33)
Path("target/en-33.json").write_text(json.dumps(deck), encoding="utf-8")
PY
./target/release/ptcg-headless check en target/en-33.json
```

[简中导入工具](../../tools/expand_cn.py) · [英文导入工具](../../tools/expand_en.py) · [本地检查](../../scripts/check.sh)
