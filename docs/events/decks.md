# 赛事牌表 · Tournament decks

## 直接运行 · Ready to play

从仓库根目录执行。每行对战命令让对应赛事的前两份牌表对战 100 局，名次只用于定位牌表。

Run from the repository root. Each command simulates 100 games between the first two lists from one event. The results are simulations, independent of the actual tournament standings.

```sh
cargo build --locked --release --bin ptcg-headless
./target/release/ptcg-headless run zh-CN decks/fuzhou/01.json decks/fuzhou/02.json 100 42
./target/release/ptcg-headless run en decks/en-event/01.json decks/en-event/02.json 100 42
```

| 赛事 · Event | 前 32 名 · Top 32 | 额外登记 · Additional lists | 资料 · Sources |
| --- | --- | --- | --- |
| 福州公开组 · Fuzhou Open | [正赛 · Finals](../../decks/fuzhou/) | [预赛 · Qualifier](../../data/events/zh-CN/decks.jsonl) · 127 | [正赛说明](recent.md) · [预赛来源](../../data/events/zh-CN/event.json) |
| 拉斯维加斯大师组 · Las Vegas Masters | [前 32 名](../../decks/en-event/) | [33–516](../../data/events/en/decks.jsonl) · 484 | [Top 32](../../data/recent/en/event.json) · [Archive](../../data/events/en/event.json) |

福州预赛与正赛名次分别计算。预赛第 33 至 176 名中，17 个名次有两份登记，未纳入整理后的牌表。英文档案保留了部分特典卡首次准用日期尚未核实的牌表。条目数按名次统计，相同构筑可重复出现。

Fuzhou qualifier ranks are separate from the finals. Of places 33–176, 17 had two registrations and were omitted. Some English lists include promotional cards with unconfirmed eligibility dates. Counts include identical lists registered at different ranks.

## 从档案选牌 · Use an archived list

每条 JSONL 记录的 `deck` 字段是命令行需要的牌表。下例用 Python 3 提取英文第 33 名的牌表并校验。若用于简中，请同时更换目录与命令中的地区。

Each JSONL record contains the deck in its `deck` field. This Python 3 example extracts and validates the English list at rank 33. For Chinese lists, change the region in both commands.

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

[简中导入工具](../../tools/expand_cn.py) · [English importer](../../tools/expand_en.py) · [本地检查 · Checks](../../scripts/check.sh)
