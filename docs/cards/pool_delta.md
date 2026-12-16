# Verify changes to the executable pool

**English** · [简体中文](pool_delta.zh-CN.md) · [All guides](../README.md)

The [comparison script](../../tools/pool_delta.py) checks two engine versions on the same data. It merges sets and compiles each region's raw pool separately, fully offline. For counts after regional filters and errata see the [environment report](../../reports/cards/environment.json). Build the version under test first.

```sh
cargo build --locked --release --bin cardlab
python3 tools/pool_delta.py --check
python3 -m unittest discover -s tests -p 'test_pool_delta.py'
```

The CLI lists added and removed ID counts by language, showing previous → current / total. The full report goes to `target/reports/cards/pool_delta.json` or the path supplied to `--out`. It preserves names, IDs and Ability names for changes and lists all currently excluded IDs. It queries local `cardlab pool` for candidate results and checks each exclusion with a `card` request to `cardlab serve`.

## Cumulative raw snapshot changes

| Category | Chinese, initial → current | English, initial → current |
|---|---:|---:|
| Executable cards | 982 → 2,473 | 737 → 2,186 |
| Pokémon with Abilities | 55 → 349 | 9 → 311 |
| ex | 49 → 242 | 26 → 228 |
| Special Energy | 5 → 14 | 3 → 17 |
| Tools | 11 → 50 | 0 → 38 |
| Stadiums | 8 → 30 | 0 → 37 |

The [Chinese comparison](../../reports/cards/zh-CN-909.tsv) preserves 909 previously blocked identities and their fields. Of these, 895 lacked rules or structural support, 11 lacked eligible evolution sources and three had [regional values](cn.md). [Regression tests](../../tests/library.rs) check every canonical ID, regional ID and name and keep the December 14, 2026 denominator at 2,472.

Against the [raw baseline before English completion](../../data/baselines/pool-before-english.json), English rose from 1,861 to 2,186. The 325 additions include 322 previously blocked cards and three new IDs from splitting Legendary Stadium halves. Chinese stayed at 2,473. Neither region lost cards. The raw Adventure Lantern classification gives 38 Tools. Standard errata reduce that to 37.

The [English comparison](../../reports/cards/en-322.tsv) retains the previously blocked 256 Pokémon and 66 Trainers. With regional errata, Standard rose from 1,862 to 2,187. Tests check every original ID, canonical ID and name, the snapshot denominator and category totals.

Against the [pre-expansion Chinese baseline](../../data/baselines/pool-before-expansion.json), Chinese gained 910 from 1,563 and English gained 863 from 1,323, with no removals. Compare all three historical baselines to generate `catalog-delta.json`, `expansion-delta.json` and `english-delta.json` under `target/reports/cards/`.

```sh
python3 tools/pool_delta.py --baseline data/baselines/pool-before-catalog.json --out target/reports/cards/catalog-delta.json --check
python3 tools/pool_delta.py --baseline data/baselines/pool-before-expansion.json --out target/reports/cards/expansion-delta.json --check
python3 tools/pool_delta.py --baseline data/baselines/pool-before-english.json --out target/reports/cards/english-delta.json --check
python3 tools/environment_report.py --require-complete
cargo test --locked --test library
```

Against the [earlier baseline](../../data/baselines/pool-before-catalog.json), Chinese gained 1,249 from 1,224 and English gained 1,107 from 1,079, again with no removals. The regional catalog corrects English Zekrom and Chinese Charmander and excludes the unreleased Chinese print of Celebratory Fanfare. The extra raw addition is Iron Thorns `cn-7599fb689a0f76a2`. It shares `card:sv5-62` with another record, counting once in China. By regional eligibility and identity the Chinese expansion gained 909 to reach 2,472. English Standard has 2,187.

[New card tests](../../tests/new_pool.rs) construct legal decks with evolution chains, Basics and Energy for each new ID. Directed openings put the target into play or use it. Another test varies seeds and opponents, using random and greedy players with the same builds and checking card conservation after each action. Include normally ignored stress tests for a full run.

```sh
cargo test --locked --test new_pool -- --include-ignored
cargo test --locked --lib game::tests::link::
cargo test --locked --lib game::tests::factor::
cargo test --locked --lib game::tests::english::
```

Directed setups serve testing only. They cannot estimate opening odds or guarantee every optional Ability triggers in cross-play.

## Read the report

The [reference baseline](../../data/baselines/pool-baseline.json) came from the bilingual index before expanded interactions. It stores only IDs with `in_pool=true`, source record counts and SHA-256. It stays separate when refreshing the [classification index](classify.md).

| Baseline metric | Chinese | English |
|---|---:|---:|
| All cards | 982 / 2,475 | 737 / 2,184 |
| Pokémon with Abilities | 55 / 350 | 9 / 311 |
| Pokémon without Abilities | 844 / 1,841 | 687 / 1,608 |
| All Ability entries including Trainers | 55 / 353 | 9 / 318 |
| ex | 49 / 242 | 26 / 228 |
| Tools | 11 / 50 | 0 / 38 |
| Stadiums | 8 / 30 | 0 / 34 |
| Special Energy | 5 / 14 | 3 / 17 |

- `regions` contains `zh-CN` and `en`. Each entry in `groups` gives `before` and `after` counts, separate `added` and `removed` counts and the full group `total`.
- `ability_entries` counts each printed Ability, including those on Fossil Trainers and same-name Abilities on different cards. Other metrics count IDs. For example `pokemon_with_ability` counts each qualifying Pokémon once. Groups such as `ex` and `ace_spec` overlap other categories.
- Per-language `added` and `removed` arrays identify changes. `exclusion_counts` counts reasons and `excluded_ids` groups IDs by reason. Each card records only its first compiler error. Inspect source fields and results with `target/release/cardlab card zh-CN cn-001381e4696d1629`.
- `--check` saves the report and exits 1 if any old ID disappears, even when the pool grows. Input mismatches and subprocess errors return 2. Success returns 0.

**The report measures whole-card admission.** A newly available evolution source can unlock other cards. Added card counts cannot measure new effects, and retaining an ID cannot prove unchanged behavior. Use scenario tests and [replays](../engine/trace.md) for resolution, triggers and hidden information.

## Freeze the next baseline

The script checks raw JSONL bytes and rejects even reordered rows so data updates cannot obscure engine changes. For a new pool load the same new snapshot into both versions. To isolate the next change, save a baseline with the current engine before building its successor.

```sh
work=$(mktemp -d)
python3 tools/pool_delta.py --save-baseline "$work/before.json"
# Run after changing the engine.
cargo build --locked --release --bin cardlab
python3 tools/pool_delta.py --baseline "$work/before.json" --out "$work/after.json" --check
```

`--save-baseline` requires a new path. Both steps accept `--binary` for the executable and `--data-dir` for [set files](catalog.md#storage-by-set) or a legacy directory with `zh-CN.jsonl` and `en.jsonl`. The baseline stores membership and data digests only. Keep the corresponding binary or source revision for reproducibility.
