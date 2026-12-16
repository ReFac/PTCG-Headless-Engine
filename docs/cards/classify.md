# Bilingual card research index

**English** · [简体中文](classify.zh-CN.md) · [All guides](../README.md)

Find attacks, Abilities and rules with similar wording to choose test cases, plan implementations and audit omissions. The index reads local snapshots only. **A tag indicates a text match.** Check the engine separately for effect support and deck legality.

## Generate and verify

Run from the repository root. By default only the Python standard library is required.

```sh
python3 tools/classify.py
python3 -m unittest discover -s tests -p 'test_classify.py'
```

To compare with the Rust pool, build a fresh executable and pass its path.

```sh
cargo build --locked --release --bin cardlab
python3 tools/classify.py --pool target/release/cardlab
```

Use `--data-dir` for another [set directory](catalog.md#storage-by-set) or a legacy snapshot with `zh-CN.jsonl` and `en.jsonl`. Use `--out-dir` for separate output. Preserve the original card schema. With `--pool` the script runs `cardlab pool` on the same bytes in a local temporary directory and checks counts and IDs. Otherwise it omits pool flags. Both modes overwrite the corresponding indexes and summary.

The default output is `target/reports/cards/classify/`. Use the `--pool` command above to retain the comparison.

| File | Contents |
|---|---|
| `zh-CN.jsonl` | Chinese index, one card per line in ID order |
| `en.jsonl` | English index with the same schema |
| `summary.json` | Snapshot SHA-256 digests, card and component counts, unmatched counts, tag frequencies by dimension and optional pool comparison |

## Snapshot results

| Language | Cards | Attacks | Abilities | Trainers | Energy | Pokémon rules | Components | Unclassified |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Chinese | 2,475 | 3,355 | 353 | 262 | 22 | 292 | 4,284 | 0 |
| English | 2,187 | 2,851 | 318 | 243 | 25 | 262 | 3,699 | 0 |

Every Trainer and Energy has its own effect record. Fossil Abilities and Tool-granted attacks count separately. Six Chinese Technical Machines store attacks in rule paragraphs. The script extracts symbols, names and adjacent effects. Solid dots indicate Colorless costs and parenthesized costs use the specified type. A dedicated attack array takes priority to avoid duplicates.

The first scan left 65 unmatched components, 27 Chinese and 38 English. Review added patterns for counters based on remaining HP, direct wins, alternative attack costs, unusual evolution timing and attacks from the Bench. Each current component matches at least one effect tag. **This count measures neither semantic accuracy nor complete condition coverage.** New unknown effects retain `unclassified`. Three [Chinese regional differences](cn.md) retain `review_fields`.

The raw single-file comparison matched 2,473 Chinese and 2,186 English cards. For dates, print deduplication and errata see the [environment report](../../reports/cards/environment.json). Inspect [changes by ID](pool_delta.md) or regenerate the summary after engine or data updates.

## Data conventions

- Identify a source by file language and `id`. Same-name cards may differ and names alone cannot connect languages. Keep `name`, `category`, `regulation_mark` and available `types`, `tags`, `stage`, `evolves_from`, `pokedex`, `hp`, `weaknesses`, `resistances` and `retreat`. Types and categories use lowercase English tags.
- `components` groups attacks, Abilities and other rules. `kind` is `attack`, `ability`, `trainer`, `energy` or `rule`. The containing card normally identifies the attacker. For Tool-granted attacks the index records the Tool while the attached Pokémon attacks.
- `ref` uses zero-based source indexes. `attacks/0` is the first attack and `rules/1,2` combines two paragraphs. Basic Energy without separate rules references `subtypes`. Standard play and deck restrictions appear in card-level `limits`. The index omits original prose and flavor text.
- Attack `cost` preserves each unit. An empty array means free and `null` means unavailable. Printed `damage` retains arithmetic signs and uses an empty string when unspecified. `formula` is `fixed`, `plus`, `minus` or `times`. Other factors affect final damage.
- `quantities` stores explicit values in arrays by unit. `remaining_prizes` counts Prizes left, `remaining_hp` indicates target HP after placing counters, `damage_counters` counts specified counters and `counter_multiplier` scales them. Check targets and timing against the card.
- For rules text, `hash` holds the first 16 hexadecimal characters of normalized text's SHA-256. It helps find identical text but excludes name, cost and printed damage, so cannot establish equivalence.
- `unclassified` means no effect vocabulary matched, including extra descriptions on attacks with printed damage. Fixed damage alone gets `damage`. A match may miss other effects in the same sentence.
- `in_pool` records whether Rust returned the ID. `outside_pool_effect_hints` counts hints on excluded cards. A missing evolution or another unsupported effect can exclude an entire card. Individual tags may still be implemented.

### Tag dimensions

The script normalizes Unicode and matches bilingual phrases. Each dimension can have multiple tags. Empty dimensions are omitted. See `PATTERNS` in [tools/classify.py](../../tools/classify.py). Frequencies count matching components and can overlap.

| Field | Meaning | Examples |
|---|---|---|
| `effects` | Action or condition | `search`, `move_energy`, `discard`, `poison` |
| `triggers` | Timing | `on_play`, `on_ko`, `on_attach`, `checkup` |
| `gates` | Limits, prerequisites, optionality | `once_per_turn`, `discard_cost`, `up_to` |
| `board` | Position, eligibility and board state | `active`, `behind_prizes`, `has_tool`, `tera` |
| `targets` | Player, slot or card type | `opponent`, `bench`, `basic_energy` |
| `sources` | Possible origin | `hand`, `deck`, `discard`, `attached` |
| `counts` | Possible basis for counts or multipliers | `heads`, `energy`, `damage_counters`, `bench` |

Phrase matching cannot infer negation, subject, object, cost order or branching. For example, `poison` may mean inflicting, curing or preventing Poison. A multi-part effect may mention several zones. Confirm legal actions with card text, game state and engine tests.

## Offline filtering example

Find Chinese attacks involving Basic Energy discard and multiplied damage, and list possible Energy sources.

```python
import json

with open("target/reports/cards/classify/zh-CN.jsonl", encoding="utf8") as rows:
    for card in map(json.loads, rows):
        for part in card["components"]:
            if (part.get("formula") == "times"
                    and "discard" in part["effects"]
                    and "basic_energy" in part.get("targets", [])):
                print(card["id"], card["name"], part["name"], part.get("sources", []))
```
