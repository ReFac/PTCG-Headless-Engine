# Battle rules regression results

**English** · [简体中文](rules-validation.zh-CN.md) · [All guides](../../docs/README.md)

## Scope

The Chinese runs use the 32 original lists from the [Fuzhou Open finals](../../docs/events/recent.md). English runs use local examples and test decks with Legendary Stadiums.

| Test | Games | Actions audited | Observations |
|---|---:|---:|---|
| Fuzhou top 32, automated | 9,920 | 1,842,462 | Both sides met the same number of win conditions in 18 games. Technical Machines stayed attached under Jamming Tower in 912 games. |
| Fuzhou top 32, player API | 1,024 | 187,904 | Scripts made 3,253 Prize or Checkup ordering decisions. |
| English player API | 1,000 | 116,405 | Scripts made 2,121 Prize or Checkup ordering decisions and played 864 two-card Stadiums. |
| English two-card scenarios | 128 | 9,412 | Pyroduct, Summit and Trench entered play 170, 166 and 175 times respectively, with 437 pair replacements. |

All 12,072 games finished within the step limit. The audit checked 2,156,183 actions for decision phase, legality and conservation of each seat's 60 cards. Overlapping decks and seeds make these samples unsuitable for independent win-rate estimates. Automated play excludes clocks and concessions. The Fuzhou automated run covered all 32 × 31 ordered pairs of distinct ranks with `greedy` on both sides and seeds 42 through 51. In the separate interactive runs a script picked legal actions without timeouts or concessions.

## Targeted checks

- [Setup tests](../../src/game/tests/setup.rs) examined 4,662 records in the two local text pools, then checked legal starter placement and mulligans. The Chinese region has 1,293 printed Basics among 2,472 identities plus Snorlax Doll as an optional Active or Bench starter. English has 1,133 printed Basics among 2,187 identities plus Cinderace as an optional Active. Shared cards count once per region.
- [Turn timing](../../src/game/tests/timing.rs) verifies attack Knock Outs, promotion and Prizes precede Amarys's hand-size check. Prizes taken during Checkup cannot trigger it retroactively. When a Benched Pokémon pays Energy, Boomerang Energy and Nitro Energy check the actual attacker. Shedinja's Prize value uses its identity at attack time.
- [Player choices](../../src/game/player.rs) cover hidden and face-up Prize positions, extra Prizes from Chansey, the order of conditions and healing during Checkup, and time rulings. [Direct Prize attacks](../../src/game/techniques/commands/tests.rs) test Chansey with Umbreon ex and Gholdengo.
- [Single-game formats](../../src/tournament.rs) check time calls, extra turns, remaining-Prize thresholds, tiebreak instructions and the international hard cutoff. The caller supplies manual clock time. Automated play excludes match scores, judge intervention and actual tiebreak games.

## Simultaneous effects and hidden information

| Check | Behavior covered | Official reference |
|---|---|---|
| [Mutual Ability suppression](../../src/game/tests/link.rs) | Starting order breaks the tie when Klefki and Flutter Mane turn face up together. Later switches distinguish the incumbent Ability from the new one. Face-down setup and pending promotions grant no Active effects to Benched Pokémon. | [Klefki Q&A](https://www.pokemon-card.com/rules/faq/search.php?freeword=%E3%82%AF%E3%83%AC%E3%83%83%E3%83%95%E3%82%A3&regulation_faq_main_item1=all) |
| [Scope of protection](../../src/game/abilities/rules.rs) | Distinguish opposing and friendly Abilities. Lunatone and Solrock protect Pokémon while Stadium effects on players and Tools can still apply. The user of Cursed Blast still gets Knocked Out against a protected target. | [Lunatone](https://www.pokemon-card.com/rules/faq/search.php?freeword=%E3%83%AB%E3%83%8A%E3%83%88%E3%83%BC%E3%83%B3&regulation_faq_main_item1=all), [Ability protection](https://www.pokemon-card.com/rules/faq/search.php?sc_group_id=913), [Cursed Blast](https://www.pokemon-card.com/rules/faq/search.php?sc_group_id=917) |
| [Simultaneous Knock Outs](../../src/game/knockout.rs) | Determine all Prize modifiers before removing either side's Pokémon. Recheck HP after removing auras, promoting or disabling Tools. All 16 win-condition combinations ran with seats swapped, including double promotion. | [Chinese advanced guide I D–F](https://image.pokemon.com.cn/wp-content/uploads/2025/12/20251204153741105.pdf#page=14) |
| [Damage source](../../src/game/knockout.rs) | When Claydol hits Toucannon, Trumbeak is Knocked Out after devolution leaves insufficient HP. Neither Legendary Summit nor Legacy Energy reduces the Prize count. Tests also combine bonuses and reductions on one target and separate multiple targets. | [Summit](https://www.pokemon-card.com/rules/faq/search.php?freeword=%E4%BC%9D%E8%AA%AC%E3%81%AE%E5%B1%B1%E9%A0%82&regulation_faq_main_item1=all), [Legacy Energy](https://www.pokemon-card.com/rules/faq/search.php?freeword=%E3%83%AC%E3%82%AC%E3%82%B7%E3%83%BC%E3%82%A8%E3%83%8D%E3%83%AB%E3%82%AE%E3%83%BC&regulation_faq_main_item1=all) |
| [Calamity Storm](../../src/game/techniques/commands/tests.rs) | With Lively Stadium raising Pikachu ex to 230 HP, 220 damage leaves the Ability unused and removing the Stadium causes a Knock Out. At 230 damage the Ability activates and Pikachu ex keeps 10 HP after removal. Jamming Tower still suppresses Vitality Band until discarded. | [Two Pikachu ex rulings](https://www.pokemon-card.com/rules/faq/search.php?freeword=%E3%81%8C%E3%82%93%E3%81%B0%E3%82%8A%E3%83%8F%E3%83%BC%E3%83%88&regulation_faq_main_item1=all) |
| [Attacker and defense](../../src/game/tests/expansion.rs) | When Alakazam ex attacks from the Bench, retaliation targets it while Active Abilities stay unchanged. Psyduck checks who flipped tails. Apply Berry reductions before damage thresholds. The owner orders competing Survival Brace and survival Ability effects. | [Alakazam ex](https://www.pokemon-card.com/rules/faq/search.php?page=177), [Psyduck](https://www.pokemon-card.com/card-search/details.php/card/43960/regu/all), [Drednaw](https://www.pokemon-card.com/rules/faq/search.php?sc_group_id=919), [Survival Brace](https://www.pokemon-card.com/rules/faq/search.php?freeword=%E3%82%B5%E3%83%90%E3%82%A4%E3%83%96%E3%82%AE%E3%83%97%E3%82%B9&regulation_faq_main_item1=all) |
| [English ordering](../../src/game/tests/ability_english.rs) | The turn player orders Miraidon and Pecharunt Knock Out Abilities. Owners choose transfer targets and searched cards. Teal Mask Ogerpon ex finishes drawing before Magearna's healing and two Gengar ex attachment triggers. Pachirisu places eight counters without an intermediate Knock Out check. | [February 2026 international update](https://professorprogram.pokemon.com/news/11473085) |
| [Private choices and minimum counts](../../src/game/techniques/commands/tests.rs) | Banette's Cursed Words hides the returned cards. Twelve optional searches including Shinobi Blade ask first. Unrestricted and filtered searches differ. Mandatory Abilities moving visible Energy, such as Miraidon and Veluza, move at least one if possible. | [Banette](https://www.pokemon-card.com/card-search/details.php/card/47044/regu/all), [Chinese guide D-05](https://image.pokemon.com.cn/wp-content/uploads/2025/12/20251204153741105.pdf#page=44), [international update](https://professorprogram.pokemon.com/news/11473085) |

### Limits of bulk checks

- [Seat swaps](../../src/game/tests/interaction.rs) used 354 Chinese and 317 English identities with implemented in-play effects. All ordered Active pairs within each region, including mirrors, gave 225,805 pairs. The tests compared 451,610 Checkup and simultaneous Knock Out scenarios for HP, Abilities, flips, zones and promotion. To reproduce swapped games with the same seed, the simulator assigns the shared random sequence to the turn player first.
- The same file covers 20,300 Chinese and 21,386 English combinations of Stadiums, Tools and Special Energy on a fixed defender. Paired Stadiums count as one. After forcing a hit, the tests follow the next turn and check that Tools remain attached but inactive under Jamming Tower. Some constructed boards may be unreachable from legal setup. Restricted Energy uses the holder's conditions.
- [Per-card differential tests](../../src/game/tests/core.rs) replaced hidden cards in main-phase examples for 4,659 regional identities. [Live checks](../../src/game/tests/stress.rs) made 169,501 Chinese and 105,674 English comparisons with actual changes during player API games. They preserved face-up Prizes, permitted hand views and search sets, comparing serialized observations and action order. Separate cases cover setup and temporary deck-top or Prize views.
- Official answers cover specific scenarios in the table. Other combinations follow general rules and card text. After [Pikachu ex](https://www.pokemon-card.com/card-search/details.php/card/47157/regu/all) survives with 10 HP, damage history retains the pre-survival amount. Its interaction with [Tremendous Bomb](https://www.pokemon-card.com/card-search/details.php/card/50292) lacks a direct ruling. The engine still orders some automatic triggers such as simultaneous immediate responses and Prize modifiers. English ordering choices cover pending Knock Out Abilities and competing attachment healing and counters on one target. Multi-party trigger chains have further possible orders.

## December 15, 2026 release review

When both players take Prizes, wait for all positions before awarding both batches so hand size cannot reveal Chansey early. Extra Prizes never award the opponent's batch again. [Hidden information tests](../../src/game/player.rs) and [full game checks](../../src/game/tests/stress.rs) passed with both seat assignments.

## December 16, 2026 review of names and Abilities

The [example replay](trace.jsonl) uses Fuzhou lists 05 and 08, two greedy players and seed 43 for 139 steps.

| Check | Findings and cases |
|---|---|
| [Deck construction](../../tests/library.rs) | [Chinese basic rules](https://www.pokemon.cn/tcg-rules-howtoplay?pageName=basic_rules01%2F) and [official answers](https://www.pokemon-card.com/howtoplay/index.html) count full names. Excluding Basic Energy and the stricter ACE SPEC cap, tests covered 2,224 Chinese and 1,558 English pairs of same-name records. Two copies of each pass. A fifth fails. |
| [Printings and lookup](../../tests/editions.rs) | Official, source and language-prefixed IDs resolve to the selected print. Equivalent artwork variants of Mew ex and Gengar ex can swap. Different Abilities prevent swapping. |
| [Same name, different effects](../../src/game/tests/editions.rs) | [Love Ball](https://www.pokemon-card.com/card-search/details.php/card/45632) finds Pikachu ex with different Abilities but excludes ordinary Pikachu. Two art variants of [Gengar ex](https://www.pokemon-card.com/card-search/details.php/card/45531/regu/all) trigger once each. A third with a different Ability places no extra counters. |
| [Activation and stacking](../../src/game/tests/power.rs) | Each [Iron Valiant ex](https://www.pokemon-card.com/rules/faq/search.php?freeword=テツノブジンex&regulation_faq_main_item1=all) tracks its own uses. Returning from the Bench preserves the count. Declining costs no use. Two [Bouffalant](https://www.pokemon-card.com/rules/faq/search.php?freeword=バッフロン&regulation_faq_main_item1=all) Abilities can reduce damage by 80 together. Duplicate 60-point reductions do not stack. |
| [Return to hand](../../src/game/tests/trainer_choices.rs) | Under the [Milotic ruling](https://www.pokemon-card.com/rules/faq/search.php?freeword=ミロカロス&regulation_faq_main_item1=all), its Ability blocks returning cards from play to hand. Professor Turo and Giovanni may still consume the Supporter action if otherwise legal. Without a return, skip Giovanni's follow-up attachment. [Huntail and Fire Energy](https://asia.pokemon-card.com/hk/rules/search/?keyword=美納斯) distinguish sources in play from discards. |
| [Leaving play](../../src/game/techniques/commands/tests.rs) | [Chimecho](https://asia.pokemon-card.com/sg/card-search/detail/12568/) shuffles the Pokémon, previous stages and attachments into the deck. Only [Swoobat's](https://asia.pokemon-card.com/hk-en/card-search/detail/21326/) return to hand is subject to the return restriction. |
| [Knock Outs and reactions](../../src/game/tests/ability_english.rs) | The [Gengar and Turtonator Q&A](https://asia.pokemon-card.com/tw/rules/search/?pageNo=2&tag=46) confirms that Gengar returns previous stages, discards attachments and awards normal Prizes. A direct Knock Out by attack effect does not trigger it. Turtonator cannot discard Energy already returned by Meowth ex. |

With [Gengar](https://asia.pokemon-card.com/sg/card-search/detail/25020/) and [Milotic](https://asia.pokemon-card.com/sg/card-search/detail/12533/) together, the engine checks the return restriction before resolving the Knock Out based on their text. No dedicated answer has been identified for this combination. These tests cover the stated conditions. Check later regional errata separately.

## Reproduce the checks

These commands include long tests ignored by default. To narrow the run, substitute `calamity_storm`, `simultaneous_reactions`, `attachment_order` or `cursed_words` as the test filter.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo build --release --locked --bins --examples
cargo test --release --locked --all-targets --no-fail-fast -- --include-ignored --show-output
python3 -m unittest discover -s tests -p 'test_*.py'
python3 tools/environment_report.py --require-complete
target/release/examples/trace replay reports/engine/trace.jsonl
```

The [environment report](../cards/environment.json) measures which cards compile. [Game checks](../../src/game/tests/stress.rs) and [two-card tests](../../tests/new_pool.rs) cover branches actually reached. The checks do not exhaust every matchup, interaction or judge ruling.
