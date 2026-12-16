# Bilingual catalog and regional filters

**English** · [简体中文](catalog.zh-CN.md) · [All guides](../README.md)

By default the engine loads both Simplified Chinese and English sets. Each `canonical_id` represents one functional identity, potentially with several source records and multiple printings per language. A game uses one region. The index covers the two December 14, 2026 Standard snapshots, including regional exclusives and all legacy IDs.

## Storage by set

Browse the [set index](../../data/sets/README.md) by release date and name. Running `python3 tools/catalog.py` also refreshes this index.

The [Chinese pool](../../data/sets/zh-CN/) has 80 sets and the [English pool](../../data/sets/en/) has 21, including expansions, promos and other product lines. Each has a `data/sets/<region>/<set_code>.jsonl` file, for example [CSV1C](../../data/sets/zh-CN/CSV1C.jsonl) or [TEF](../../data/sets/en/TEF.jsonl). The code is everything before the final hyphen in the print ID, preserving case, decimal points and internal hyphens. Look up release and legal dates by ID in the [Chinese](../../data/releases/zh-CN.json) or [English](../../data/releases/en.json) release table.

Set files use natural collector `number` order. Each printing keeps a full text row, including alternate art and reprints. Numeric parts sort by value while retaining leading zeros, case and letter suffixes. Gaps remain empty.

The same card in [Temporal Forces](../../data/sets/en/TEF.jsonl) and [Prismatic Evolutions](../../data/sets/en/PRE.jsonl) illustrates the distinction.

| Field | First printing | Reprint | Meaning |
|---|---|---|---|
| `region` | en | en | Language partition |
| `set_code`, `number` | TEF, 14 | PRE, 7 | Set abbreviation and collector number |
| `official_id` | TEF-14 | PRE-7 | Display ID, unique with the region |
| `set`, `printing_id` | sv5, sv5-14 | sv8pt5, sv8pt5-7 | Upstream set and release lookup key |
| `id` | sv5-14 | sv5-14 | Local ID for merging equivalent rules |

English abbreviations come from `set_codes` in [en.meta.json](../../data/en.meta.json). Chinese entries preserve source codes and numbers. `number_kind=collector` identifies collector numbers. In Chinese data 15 unnumbered promos use source identifiers (`unprinted`) and 97 Basic Energy printings use type codes (`energy_code`). Their `official_id` is a searchable source key without an official numeric counterpart. See [Chinese normalization](cn.md).

Each version 2 regional `index.json` records set codes, card counts, printing counts and checksums. `order` preserves original record and printing order to keep replay indexes stable. Loading verifies region, natural order, ID membership and consistent text, then groups rows by `id` into records with `printings` for matching, errata and date filtering.

```sh
# Inspect the raw text of a single set.
cargo run --locked --release -- card en sv5-14 --cards data/sets/en/PRE.jsonl
# Inspect the same card, its eligible prints and dates in Standard.
cargo run --locked --release -- card en sv5-14
# Export a merged snapshot for tools that require a single file.
python3 tools/card_sets.py zh-CN --export target/snapshots/zh-CN.jsonl
python3 tools/card_sets.py en --export target/snapshots/en.jsonl
```

Pointing `--cards` at a single set enables raw mode and may omit earlier evolution stages. Omit the flag for Standard. The CLI and `Catalog::load` still accept `data/en.jsonl` and `data/zh-CN.jsonl`. Python's `tools.card_sets.read_snapshot` and `--export` reconstruct the original byte order. Rust's `library::read_snapshot` preserves card and printing order but JSON field order may differ.

## Lookup and deck building

Run from the repository root.

```sh
cargo build --locked --release --bin cardlab
target/release/cardlab card 中文 card:sv8pt5-28
target/release/cardlab card en cn-91c01398bb186f79
target/release/cardlab card 简中 30thP-037
target/release/cardlab pool zh-CN --env configs/baseline.json
target/release/cardlab coverage en --as-of 2026-11-20
python3 tools/environment_report.py
```

- `中文`, `简中`, `简体中文`, `zh-Hans`, `zh-CN`, `zh` and `cn` select mainland China. `en` and `英文` select English. Traditional Chinese formats are unsupported.
- In `card` output, `catalog.identity` lists names, match evidence and original IDs by language. `catalog.sources` preserves raw text. `catalog.printings` lists all prints by date with `eligible` flags. `source` includes local errata and eligible local prints only. If `compiled` is empty, inspect `excluded`. Both Pikachu ex records link to `card:sv8pt5-28`. The English Tera tag follows the [PRE 28 listing](https://limitlesstcg.com/cards/PRE/28).
- A deck belongs to one region. Cross-language links support lookup only. Legacy local IDs and unified rules IDs remain valid. Explicit printings must be legal locally.
- Save decks with qualified keys such as `en:TEF-14` and `zh-CN:30thC-012`. The regions share 97 display IDs. Unqualified IDs resolve locally, and old record IDs still work. For example, `SVP-105` identifies different cards across regions. Include the prefix in stored data and cross-region queries.
- `Catalog::standard` groups cards by rules for battles and historical replays. `Catalog::standard(...)?.with_printings()?` distinguishes local prints for the [headless client](../engine/local-client.md) and desktop. `versions` lists only legal, equivalent prints. Same-name cards with different effects cannot swap. `printed_deck` saves selections and `normalize_deck` merges rules records. Numeric indexes last only for the current load.
- Built-in players use the [battle engine](../../src/game/policy_view.rs) to choose by identity and map decisions to actual prints in play, in hand or in searches. Players can still choose each card. When a grouped search must be split by print, the bot chooses from actual actions within its remaining time. External clients can request grouped actions via [`serve`](../engine/api.md).
- Decks, bans, limits and environment conditions first resolve to regional IDs. Copies combine before checking limits, names, ACE SPEC and the 60-card total. Different prints and languages cannot bypass a cap. Python deck search can use the `deck` returned by `validate`.
- In Rust use `Catalog::standard("zh-CN", env)` or `Catalog::from_library(root, region, env)` for a separate data root. `Catalog::load`, `parse` and `with_environment` accept raw cards. A standalone `--cards` file enables experimental `raw` mode without release filters or bilingual linking and cannot be combined with dates. The two built-in legacy paths still select Standard. Inspect `scope.mode` to tell them apart.

## Deduplication and evidence

| File | Contents |
|---|---|
| [cards.jsonl](../../data/catalog/cards.jsonl) | 3,170 identities including 1,490 bilingual identities, ordered by earliest known printing |
| [printings.jsonl](../../data/catalog/printings.jsonl) | 9,386 prints ordered by release date, region, set and natural number, unknown dates last |
| [manifest.json](../../data/catalog/manifest.json) | Input digests, output checksums, versions, counts by match method, unresolved conflicts and similar records |
| [reviewed-links.json](../../data/reviewed-links.json) | Reviewed legacy reprints, matches missing English numbers, Fossil formatting and regional typos, with rules digests for both sides |
| [errata.json](../../data/errata.json) | Pikachu ex's Tera tag, [Charmander's Energy cost wording](https://pennysleeve.app/sets/zh-hans/30th-anniversary-chinese-promos/002), [Adventure Lantern's Item classification](https://www.pokemon.com/us/pokemon-tcg/pokemon-cards/series/me06/126/) and [Zekrom's English spelling](https://tcg.directory/card/716456/zekrom), with sources and original rules digests |

The [builder](../../tools/catalog.py) reverse-maps reprints using English set codes. It compares normalized name, category, subtypes, Ability count, type, stage, HP, Weakness, Resistance, Retreat Cost, attack costs, damage and presence of additional effects. Basic Energy maps by type. Similar names or values alone cannot establish identity. Flavor text, art and rarity do not affect it. The manifest retains five candidates with matching values but different attack effects and three Chinese records with `review_fields`. Two regional merges involve Iron Thorns and Revavroom. Their old IDs remain searchable.

Rebuilds retain canonical IDs from the existing index. Changes to linked rules text or reviewed digests, splits of previous identities and merges of two old identities stop generation. Review sources, explicitly migrate affected IDs and decks, and retain old versions for replays. New printings can reorder `sequence`, so avoid it as a deck key.

## Release and eligibility

The [Chinese](releases-cn.md) and [English](releases-en.md) tables record `release_date`, `legal_from`, marks and sources by printing. There are 9,376 dated prints and ten pending verification. Eight identities carry `incomplete_release_history`. `first_known_release` is the earliest dated print in the two snapshots and may be later than an unverified print.

Check region, official and scenario marks, date and bans per printing, then take the union of eligible results. Basic Energy ignores marks. One eligible local print puts the identity in the regional denominator. For example, the regular version of the [Shanghai promo](https://www.pokemon.cn/tcg/event/24869.html) is legal before promo redemption begins. [Celebratory Fanfare](https://www.pokemon.cn/tcg/event/24951.html) becomes redeemable in China on January 5, 2027 and currently counts only in English. Four undated Chinese prints cannot qualify alone. Currently approved English promos without historical dates qualify on the snapshot date only. Explicit official dates apply where known.

`--as-of YYYY-MM-DD` or configuration `as_of` filters the current snapshot. It cannot recover rotated cards or accept later dates. Early Chinese J exceptions and historic English promo dates have gaps. The default comes from the snapshot, independent of the system clock.

## Updates and checks

```sh
# Rebuild the offline catalog from the existing release tables.
python3 tools/catalog.py
python3 tools/catalog.py --check
python3 tools/environment_report.py
# Require Chinese coverage and report both regions.
python3 tools/environment_report.py --require-region zh-CN
# Require both regions. Exit 1 for a gap in either pool.
python3 tools/environment_report.py --require-complete
```

The [Chinese](cn.md) and [English](en.md) importers first split print IDs in a temporary directory, verify a byte-for-byte round trip and then update regional files and metadata. An explicit `--out` exports one file with metadata. Convert a full legacy snapshot with `python3 tools/card_sets.py en --data target/import --import-file /tmp/en.jsonl`. This replaces all set files for that region in the target directory. Sync metadata and release tables separately.

When refreshing source snapshots, follow both release guides to sync sets, printings, eligibility and sources before rebuilding. New IDs never inherit an entire promo collection's date. Generation checks the source SHA-256. Runtime checks FNV-1a digests of both text pools, metadata, releases, errata, manual mappings and catalog files. These checks detect stale files without authenticating their origin. Archive snapshots, indexes, configuration and engine together.

The [environment report](../../reports/cards/environment.json) lists gaps per regional card. Its denominator includes eligible cards with missing effects, pending upstream fields or unavailable evolution chains. All 3,170 identities compile for play in every eligible region, including 1,489 legal in both. This verifies compilation and prerequisites. Rules, optional branches and interactions need separate tests. See the [event report](../../reports/fuzhou/coverage.csv) for the 32 Fuzhou lists.
