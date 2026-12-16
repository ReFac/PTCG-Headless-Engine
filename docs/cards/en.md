# International English Standard pool

**English** · [简体中文](en.zh-CN.md) · [All guides](../README.md)

The [English sets](../../data/sets/en/) are a December 14, 2026 snapshot. The 3,400 source IDs merge by gameplay effect into 2,187 distinct cards, including 1,919 Pokémon, 243 Trainers and 25 Energy. Every record has rules or attack text. Another 831 include `flavor` text. Some cards lack that text, and some sources omit it. The Rust engine determines playable effects.

## Format checks

- The [official registration sheet](https://www.pokemon.com/static-assets/content-assets/cms2/pdf/play-pokemon/rules/play-pokemon-deck-list-85x11.pdf) lists H, I and J. The [rules page](https://play.pokemon.com/en-us/resources/rules/) explains older reprints. This snapshot retains current marks plus eight Basic Energy types, which have an empty `regulation_mark`.
- Under [tournament handbook `4](https://www.pokemon.com/static-assets/content-assets/cms2/pdf/play-pokemon/rules/play-pokemon-tcg-tournament-handbook-en.pdf) expansions become legal on the second Friday after US release. [Delta Reign](https://www.pokemon.com/us/news/the-pokemon-tcg-mega-evolution-delta-reign-expansion-is-available-now) launched November 6, 2026 and became legal November 20. The [official ban list](https://www.pokemon.com/us/play-pokemon/about/pokemon-tcg-banned-card-list/) had no Standard bans at review time.
- Promos have separate dates. This snapshot checks the [official promo list](https://www.pokemon.com/us/pokemon-tcg-promo-card-legality-status) through SVP 225 and MEP 118 and filters rotated marks. It omits some giveaways, equivalent reprints in boxed sets and Basic Energy artwork variants.

## Two-card Stadiums

The [Delta Reign checklist](https://www.pokemon.com/static-assets/content-assets/cms2/pdf/trading-card-game/checklist/dlr_web_cardlist_en.pdf) contains three Legendary Stadium pairs stored as separate physical left and right cards. Under the [official pairing guide](https://www.pokemon-card.com/ex/m6/?slide=modal) the halves share a four-copy name limit and can appear in unequal numbers. A lone half cannot be played. With matching halves in hand, play the pair as the turn's Stadium. Replacing or discarding it sends both cards to their owner's discard pile.

| Stadium | Left / right | Main effect |
|---|---|---|
| Legendary Pyroduct | `me6-94` / `me6-95` | Evolution Pokémon on both sides lose their Abilities. |
| Legendary Summit | `me6-96` / `me6-97` | An opponent takes one fewer Prize when their attack damage Knocks Out a Colorless Pokémon. |
| Legendary Trench | `me6-98` / `me6-99` | Double healing on Pokémon. |

Deduplication preserves `stadium_half`. For legacy decks that combined both halves under the left ID, restore the actual right-half counts manually. The old total cannot recover the split.

## Playability

By default `cardlab coverage en` loads English rules from the bilingual catalog, applies [regional errata](../../data/errata.json) and checks printing eligibility and evolution chains. The December 14 snapshot compiles **2,187 / 2,187**. The [322 previously blocked cards](../../reports/cards/en-322.tsv) retain their old blockers by ID.

- Compiling raw JSONL skips catalog errata. A typo in Zekrom `me55-56` blocks that card, leaving 2,186.
- The raw Adventure Lantern record `me6-90` incorrectly labels it a Tool. Both [printing 126](https://www.pokemon.com/us/pokemon-tcg/pokemon-cards/series/me06/126/) and [printing 90](https://limitlesstcg.com/cards/en/DLR/90) list it as an Item. The catalog preserves the raw text and subtype, corrects the classification and supports separate Basic Fire and Basic Lightning Energy searches. Raw and corrected versions have separate fingerprint checks.
- Execution coverage checks admission to the engine. See [effect coverage](effects.md) for trigger and resolution testing and limitations.

## Sources and deduplication

1. [Pokémon TCG Data](https://github.com/PokemonTCG/pokemon-tcg-data) supplies structured data for 18 expansions from Temporal Forces through Delta Reign, Basic Energy and some promos. [Limitless](https://limitlesstcg.com/cards) supplies English Standard eligibility, marks, missing promos and rules text without art metadata. Expansion numbers must agree. Some upstream `legalities` flags are stale. Filtering by both Standard and marks excludes incorrectly H-marked TEF 022, 140, 149, TWM 161, 226 and SSP 252.
2. The key uses Limitless rules sections for name, type, HP, evolution, Abilities, costs, damage, effects, Weakness, Resistance and retreat. It ignores artist, number, rarity and flavor text. DLR 084, 138 and 141 merge. MEG 008 and MEP 046 share a name and attack but differ in cost and damage. The first representative supplies `id`. Per-set `printings` contains local IDs and the merged record contains all IDs. `set_codes` in `data/en.meta.json` maps `me6-84` to DLR 084. The four-copy limit uses card names.
3. [TCGdex](https://github.com/tcgdex/cards-database) fills SVP 213–215, some flavor text and Resistance values for 30C [093](https://api.tcgdex.net/v2/en/cards/30th-093) and [102](https://api.tcgdex.net/v2/en/cards/30th-102). The importer also fixes missing evolution sources, stages and duplicate Mega Evolution Prize rules. [SVP 190, 225 and MEP 093](https://bulbapedia.bulbagarden.net/wiki/Pikachu_%28SVP_Promo_101%29), missing from Limitless, share Scrappy Spark rules. The original G-marked SVP 101 is excluded. [MEP 118](https://www.pokemon.com/us/pokemon-tcg/pokemon-cards/series/mep/118/) merges into DLR 084.
4. The dataset contains text and structured fields only. Refreshing reads temporary pages and text without saving images or image URLs. Third-party records may have omissions or typos, particularly standalone promos. Official errata and event judges take precedence.

## Refresh and verify

Run from the repository root. Offline play uses the committed snapshot without fetching.

```sh
python -m pip install requests beautifulsoup4
python tools/en.py
python3 -m unittest discover -s tests -p 'test_en.py'
```

By default the script updates [sets and indexes](catalog.md#storage-by-set), discovers expansions from online set lists and evaluates eligibility on the run date. `--out` selects another JSONL file. `--as-of 2026-12-14` sets only the expansion eligibility date. It cannot restore historical online databases, bans or promo tables. Before writing, the script checks completeness and unique IDs. `data/en.meta.json` records set names, counts and SHA-256. After refreshing, verify rotation and promo dates against official links and update `MARKS`, `PROMOS` in `tools/en.py` and the regression tests. For gaps in promo numbering check individual dates before raising the cutoff.
