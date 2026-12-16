# Mainland Chinese Standard pool

**English** · [简体中文](cn.zh-CN.md) · [All guides](../README.md)

The [Simplified Chinese sets](../../data/sets/zh-CN/) are a December 14, 2026 snapshot. The 5,986 normalized source IDs merge into 2,475 cards, including 2,191 Pokémon, 262 Trainers and 22 Energy. Every record contains attack or rules text. Another `flavor` field holds Pokédex text for 1,949 Pokémon. The source omits it for Pokémon ex. The Rust engine checks effect support separately.

## Format and sources

The [mainland format page](https://www.pokemon.cn/tcg-rules-regulation) updated November 16, 2026 lists G, H, I, J and eight Basic Energy types. Every permitted older name has a current counterpart. The script retains representatives with current marks. Expanded bans apply only to Expanded.

- `ptcg_chs_infos.json` from [PTCG-CHS-Datasets](https://github.com/duanxr/PTCG-CHS-Datasets) supplies card text, product dates, flavor text and values. The importer filters unreleased products by Shanghai date and never requests artwork. The 247 products include the [December 4 Pikachu gift box](https://www.pokemon.cn/tcg/product/22846.html) and [Celebratory Fanfare with vouchers from December 7 and redemption from January 5, 2027](https://www.pokemon.cn/tcg/event/24951.html). Promo collections may predate individual distributions. Check official event announcements for additions.
- [PokéAPI](https://github.com/PokeAPI/pokeapi/tree/master/data/v2/csv) species and Chinese names help infer evolution sources while retaining Trainer prefixes and handling regional forms and Fossils. All 897 inferred `evolves_from` values resolve within the pool. Physical cards have yet to be checked individually.
- [Cryst's Cards Database](https://tcg.mik.moe/) set lists and product details supply optional `name_en` and `en_id` links for 2,470 records. For example, `TEF-41` points to [Temporal Forces 41](https://limitlesstcg.com/cards/TEF/41). Links may reference early printings and establish neither English legality nor a local English ID. Build English decks from the [English pool](en.md).

## Merging and checks

Trainers and Energy merge by category and normalized name, including different characters on Professor's Research and Boss's Orders. Pokémon group by name, HP, type, stage, attack names and Ability names. Within each group the importer checks costs, damage, text, Abilities, Weakness, Resistance and retreat. New numeric conflicts stop the refresh and preserve existing files. Reviewed transcription issues favor the complete equivalent record, for example Pikachu ex 489/SV-P merges with CSV9C 054. Rarity, art and flavor text do not affect `id`. Deck limits use `name`.

`printings` retains source IDs for art and reprint tracking. Unnumbered SV promos append a source name code. Letter-coded Basic Energy uses a normalized type code. `text` combines Abilities, attacks and rules. `rules` includes reminders such as Tera Bench protection and the ACE SPEC cap. This snapshot uses English counterparts to supplement [Pineco's damage](https://limitlesstcg.com/cards/TEF/2), [Pikachu's retreat](https://limitlesstcg.com/cards/SVP/27), [Magnemite's Energy symbol](https://limitlesstcg.com/cards/PAL/65) and [Magcargo ex's Tera tag](https://limitlesstcg.com/cards/TWM/29).

Two Chinese sources agree on three cards that differ from English data. On December 14, 2026 the project also checked PennySleeve's text and tags by Chinese ID using the links below. Battles use the Chinese values with original `review_fields` and separate regional identities. The sources may share upstream data. Physical prints remain unverified.

The [regional review list](../../data/effects/regional-review.json) pins IDs, prints, fields and rules fingerprints. Only exact matches pass. Recheck any changed snapshots before applying these exceptions.

| Chinese ID | Chinese data | English counterpart |
|---|---|---|
| [30thP-017 Fennekin](https://pennysleeve.app/sets/zh-hans/30th-anniversary-chinese-promos/017) | Scratch costs one Colorless | [MEP 59](https://limitlesstcg.com/cards/MEP/59) costs Fire and Colorless |
| [SVP-120 Quaxly](https://pennysleeve.app/sets/zh-hans/sv-chinese-promos/120) | Fire Weakness | [SVP 3](https://limitlesstcg.com/cards/SVP/3) Lightning Weakness |
| [SVP-046](https://pennysleeve.app/sets/zh-hans/sv-chinese-promos/046) and [049 Varoom](https://pennysleeve.app/sets/zh-hans/sv-chinese-promos/049) | Grass Resistance −20 | [PAF 64](https://bulbapedia.bulbagarden.net/wiki/Varoom_%28Paldean_Fates_64%29) Grass Resistance −30 |

Third-party data can omit or mistranscribe details, particularly gifts, flavor text and promos. Official notices and errata take precedence.

## Refresh and verify

For offline games use the bundled snapshot. Refreshing needs only the Python 3.10+ standard library. The script reads official and upstream sources, waiting at least one second between English mapping queries. It updates [set files and indexes](catalog.md#storage-by-set) with `data/zh-CN.meta.json`, which records sources, counts, IDs pending review and SHA-256.

```sh
python tools/cn_cards.py
python3 -m unittest discover -s tests -p 'test_cn.py'
```

Use `python tools/cn_cards.py --no-bridge --out /tmp/zh-CN.jsonl` to export Chinese text without English mapping requests. With `--input-dir` provide `tcg-rules-regulation`, `ptcg_chs_infos.json`, `pokemon_species.csv` and `pokemon_species_names.csv` locally. Optional `m_*.json` files hold the data objects from Cryst product details. After rotation or new restrictions, verify the official page before updating `check_rules` and its tests.
