# 2026 Fuzhou Open finals, top 32

**English** · [简体中文](recent.zh-CN.md) · [All guides](../README.md)

This snapshot covers the Open division finals on December 6, 2026. Under the [official event rules](https://www.pokemon.cn/tcg/event/24745.html) the top 32 qualifiers entered a single-elimination bracket with one game per round. Placements come from tournament 3859 in [Cryst's Cards Database](https://tcg.mik.moe/). The snapshot excludes player identities and images. See also the [qualifiers and English events](decks.md).

## Files

| File | Contents |
|---|---|
| `data/recent/decks.jsonl` | One submission per line, 32 in total. Includes rank, archetype, deck ID and each card's ID, category, name and quantity. |
| `data/recent/events.json` | Source, event ID, date, format, count and SHA-256 of the lists. |
| `decks/fuzhou/01.json` through `32.json` | Chinese card IDs mapped to counts by rank, ready for the engine or external tools. |
| `reports/fuzhou/fuzhou.csv` | Excel-compatible UTF-8 with BOM, one row per print ID per rank. The 911 rows cover 1,920 cards. |

Every list contains 60 cards and at least one Basic Pokémon. The lists span 159 functional cards and ten archetypes. For the 151 print IDs other than Basic Energy, the exporter checks the name and matches `printings` in the [merged Chinese sets](../../data/sets/zh-CN/). It matches eight Basic Energy types by name. Counts combine by ID. Same-name Pokémon with different attacks stay separate. An ID match alone says nothing about executable effects.

Ranks 13, 16, 24 and 28 share deck ID 711792. All 32 entries count toward representation, with 29 distinct builds by deck ID. Archetypes come from the provider. Placements cannot yield deck win rates because the data omits pairings, decisions, starting players and game histories.

## Refresh and verify

Use Python 3.10 or later from the repository root. The standard library suffices for offline verification and export.

```sh
python tools/recent.py --check
python tools/fuzhou_export.py
```

To fetch this event again, run `python tools/recent.py` before exporting. It sends read-only requests to `/api/v3/` on [Cryst's public API](https://tcg.mik.moe/). It checks the finals and field size with `tournament/detail`, reads placements from `tournament/rank-individual` and requests `deck/detail` once per unique deck ID. It validates all entries before writing. Add `--out /tmp/fuzhou` to review a separate copy.

## Engine coverage

After rebuilding the engine, compare the lists with current IDs from `cardlab pool zh-CN`.

```sh
cargo build --release
python tools/coverage.py
python3 -m unittest discover -s tests -p 'test_coverage.py'
```

`reports/fuzhou/coverage.csv` gives each deck's executable count, share of 60 and blocking cards. `reports/fuzhou/missing.csv` sorts missing cards by affected decks and then total copies, both descending. All 32 placements count. Multiple copies add one affected deck and their full quantity. Full pool coverage still requires separate checks for game rules and interactions.

The [per-card effect index](../../reports/fuzhou/effects.csv) maps each functional card in this event to handlers for Abilities and multi-stage attacks. The coverage tool first checks the 32 local JSON lists against downloaded submissions and stops on any mismatch. See the [effect guide](../cards/effects.md) for scope.
