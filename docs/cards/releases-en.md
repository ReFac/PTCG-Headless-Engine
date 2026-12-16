# English printing dates

**English** · [简体中文](releases-en.zh-CN.md) · [All guides](../README.md)

The offline `data/releases/en.json` table covers 21 sets and 3,400 print IDs as of December 14, 2026. Entries sort by release date, set and number with unknown dates last. Only prints in the [English set files](../../data/sets/en/) are included. Rotated pools cannot be reconstructed from this index.

## Dates and marks

- The 18 regular or special expansions use US release dates from [Pokémon TCG Data](https://raw.githubusercontent.com/PokemonTCG/pokemon-tcg-data/master/sets/en.json). Under the [tournament handbook](https://www.pokemon.com/static-assets/content-assets/cms2/pdf/play-pokemon/rules/play-pokemon-tcg-tournament-handbook-en.pdf), `legal_from` is the second Friday after release. Dates use local calendars.
- [SVE Basic Energy](https://bulbapedia.bulbagarden.net/wiki/SVE) 1–8 came with Scarlet & Violet and 9–16 with Stellar Crown. Marks are empty. Basic Energy has independent eligibility.
- Match [SVP](https://bulbapedia.bulbagarden.net/wiki/SVP_Black_Star_Promos_%28TCG%29) and [MEP](https://bulbapedia.bulbagarden.net/wiki/MEP_Black_Star_Promos_%28TCG%29) numbers to products or events and check [Scarlet & Violet products](https://bulbapedia.bulbagarden.net/wiki/Scarlet_%26_Violet_TCG_Series_merchandise) and [Mega Evolution products](https://bulbapedia.bulbagarden.net/wiki/Mega_Evolution_TCG_Series_merchandise). Prerelease promos use the event start. See individual `source` entries for additional evidence.
- The [official promo eligibility list](https://www.pokemon.com/us/pokemon-tcg-promo-card-legality-status) usually omits historic dates for older legal IDs. Those dates stay `null` even if the card is currently legal. MEP 118 has a known legal date but an unconfirmed release date.
- Compare marks per print against [Limitless](https://limitlesstcg.com/cards). [TCGdex](https://api.tcgdex.net/v2/en/cards/svp-213) supplies three missing illustration contest IDs. Three earlier Pikachu cards and MEP 118 use individual checks from the English importer. Reprints can share rules across marks. SVP 190, SVP 225 and MEP 93 carry H, I and J respectively.

There are 3,394 verified release dates and 3,163 verified legal dates. SVP 150, 224, 225 and MEP 28, 92, 118 lack release dates. Keep both fields independent. Never substitute a same-name card's date or the retrieval date.

## Review and refresh

Run offline at the repository root.

```sh
python tools/releases_en.py --check
python3 -m unittest discover -s tests -p 'test_releases_en.py'
```

If you kept the raw text cache from `tools/en.py`, compare print IDs and set dates independently.

```sh
python tools/releases_en.py --cache /tmp/enfetch --check
```

Before refreshing, check new release announcements and promo IDs and update the script's dates and exceptions. Run `python tools/releases_en.py --cache <cache-directory>` with the matching cache. Review mark differences between representatives and their prints, update `MARKS` and `REVIEWED_SHA256`, then rerun both offline and cache checks. A digest mismatch disables mark overrides from the previous snapshot.
