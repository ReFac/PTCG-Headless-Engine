# Tournament decks

**English** · [简体中文](decks.zh-CN.md) · [All guides](../README.md)

## Ready to play

Run from the repository root. Each command pairs the top two lists from one event. Simulated outcomes are independent of the actual standings.

```sh
cargo build --locked --release --bin ptcg-headless
./target/release/ptcg-headless run zh-CN decks/fuzhou/01.json decks/fuzhou/02.json 8 42
./target/release/ptcg-headless run en decks/en-event/01.json decks/en-event/02.json 8 42
```

| Event | Top 32 | Additional lists | Sources |
| --- | --- | --- | --- |
| Fuzhou Open | [Finals](../../decks/fuzhou/) | [Qualifier](../../data/events/zh-CN/decks.jsonl) · 127 | [Finals guide](recent.md) · [Qualifier](../../data/events/zh-CN/event.json) |
| Las Vegas Masters | [Top 32](../../decks/en-event/) | [33–516](../../data/events/en/decks.jsonl) · 484 | [Top 32](../../data/recent/en/event.json) · [Archive](../../data/events/en/event.json) |

Fuzhou qualifier ranks are separate from the finals. Of places 33–176, 17 had two registrations and were omitted. Some English lists include promotional cards with unconfirmed eligibility dates. Counts include identical lists registered at different ranks.

## Use an archived list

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

[Chinese importer](../../tools/expand_cn.py) · [English importer](../../tools/expand_en.py) · [Local checks](../../scripts/check.sh)
