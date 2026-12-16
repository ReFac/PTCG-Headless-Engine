# Effect coverage and rule limitations

**English** · [简体中文](effects.zh-CN.md) · [All guides](../README.md)

The engine uses all 32 original lists from the [Fuzhou Open finals](../events/recent.md) for full-game regression tests. Reading card text, passing deck checks or finishing a game alone cannot establish that every ruling is correct.

## Simplified Chinese Standard

All 2,472 eligible Chinese identities in the December 14, 2026 snapshot have executable definitions. Compare regional IDs, canonical IDs and previous blocking fields against the [909 former gaps](../../reports/cards/zh-CN-909.tsv). These modules translate card data into decisions and effects.

- [Conditional attacks](../../src/game/calculation.rs) distinguish Energy cards, units supplied and types. Multi-step payments preserve attachment relationships through selection, then resolve returns such as Boomerang Energy. Damage, recovery, equipment and attack history follow the Pokémon in play.
- [Attack sources](../../src/game/borrow.rs) distinguish using a previous stage's attack, attacking from the Bench, choosing an opponent's attack and making choices after revealing the deck top. Copied Supporters use [Trainer resolution](../../src/game/items/program.rs). The original card keeps its owner.
- [Ability triggers](../../src/game/abilities/events.rs) distinguish attack damage, direct counter placement and Checkup. Resolution may require a target or pass control temporarily to another seat. Multiple Tools are reevaluated as Abilities and Stadiums change.
- [Fossils, dolls and Tools](../../src/game/equipment.rs) preserve physical card IDs. Fossils count as Items in the deck and hand and can evolve in play. Snorlax Doll may enter only during setup. Tools can trigger on damage, Knock Out or turn end.

## English Standard

The [322 listed identities](../../reports/cards/en-322.tsv) are in the Standard pool. The counts below use cards with Abilities, attacks or Trainers as indicated. Some Pokémon have both new Abilities and attacks.

- [English Abilities](../../src/game/abilities/english.rs) and related passive effects cover 88 cards. Cinderace's [setup Ability](https://bulbapedia.bulbagarden.net/wiki/Cinderace_%28Mega_Brave_17%29) gives a hand without a Basic the choice of starting Active or revealing and redrawing. When Goodra impedes retreat, the [official answer](https://professorprogram.pokemon.com/news/11518400) specifies that tails costs no Energy and prevents another retreat that turn.
- [Conditional attacks](../../src/game/calculation.rs) add 55 variable-damage attacks. [Multi-step attacks](../../src/game/techniques/commands/international.rs) and existing commands add 143 attacks with fixed or no printed damage. Public counts, hidden zones, optional costs and deferred switches resolve separately.
- [Trainers](../../src/game/items/program/expanded.rs) and [Stadiums and Tools](../../src/game/arena.rs) cover 25 Supporters, 18 ordinary Items, four Fossil Items, 14 Stadiums and five Pokémon Tools. Battle Cage prevents only counters placed on the Bench by opposing Pokémon's attack effects and Abilities.
- For repeatable Energy transfers the greedy player prioritizes the Active, then Bench order, avoiding endless transfers between two Pokémon. External players retain every legal direction.

## Shared mechanics

- [Continuous effects](../../src/game/field_modifiers.rs) recalculate HP, attack costs, Retreat Costs, damage bonuses and defense per slot. Tool activation is checked separately. Damage to an opposing Bench and direct counters resolve separately. An HP change from replacing a Stadium can interrupt a turn for Knock Outs.
- [Energy supply](../../src/special.rs) and [attachment resolution](../../src/game/energy.rs) cover current Special Energy in both regions. Evolution, both Prize counts, affiliation and turn end can change supply. Each physical ID pays once. Team Rocket's Energy supplies a Psychic and Darkness combination. Reversal Energy checks evolution, Rule Boxes and the Prize difference.
- [Multi-step attacks](../../src/game/techniques.rs) handle damage modifiers across turns, temporary attack locks, choosing a Basic after seeing a hand, switching with the Bench, retaliation, healing and searches. Optional steps can be skipped. Only the authorized player sees a hand inspection.
- Team Rocket's Factory requires playing a Team Rocket Supporter from hand that turn. Team Rocket's Ariana draws to five or eight depending on the Pokémon in play. Community Center checks Supporter use and healing targets. In English, Celebratory Fanfare requires actual healing and ends the user's turn.

The [regional report](../../reports/cards/environment.json) lists missing cards. The next section focuses on Fuzhou.

## Tournament deck coverage

The [per-card index](../../reports/fuzhou/effects.csv) gives one row per functional ID for 159 cards, including total copies, placements and Rust handlers. Of 87 Pokémon, 43 have Abilities with 42 distinct names. Two stages can use one Ability name with different values. The rest include 40 Items or Supporters, 11 Tools, eight Stadiums, five Special Energy and eight Basic Energy.

| Mechanic | Behavior | Code |
|---|---|---|
| Activated Abilities | Per-Pokémon limits, shared name limits, repeatable actions, searches, attaching from discard and moving damage counters | [powers.rs](../../src/game/powers.rs) |
| Passive and triggered effects | Suppression, entry and evolution triggers, condition protection, dynamic HP and retreat, counters between turns | [field.rs](../../src/game/field.rs) |
| Special Energy | Jet, Enriching, Luminous, Mist and Neo Upper. Distinguish hand attachments from transfers. Supply changes with evolution and other Special Energy. | [special.rs](../../src/special.rs) |
| Stadiums | Replacement, ownership, per-turn use, searches, Bench reduction, Tool and Ability suppression | [field.rs](../../src/game/field.rs) |
| Tools | Attachment slots, offense, defense, costs, Energy transfer after Knock Out, Technical Machines and turn cleanup | [machines.rs](../../src/game/machines.rs) |
| Trainers | Discard costs, filtered searches, ordering cards on the deck, recovery, extra Prizes and removing Tools | [trainer_choices.rs](../../src/game/trainer_choices.rs) and [items.rs](../../src/game/items.rs) |
| Multi-step actions | The deciding player chooses targets, Energy discards, switches, promotions, attachments and search follow-ups. Reveal cards only after commitment. | [resolution.rs](../../src/game/resolution.rs) and [extra.rs](../../src/game/extra.rs) |

## Interactions across the two pools

These mechanics load with the cards in the default environment. [Pool changes](pool_delta.md) are counted by region. Inspect each example's source fields and executable definition locally.

```sh
target/release/cardlab card zh-CN cn-070131aab6387648
target/release/cardlab card en sv10-145
target/release/cardlab card en sv6-167
```

| Implementation | Resolution |
|---|---|
| [Continuous effects and action conditions](../../src/game/links.rs) | Evaluate current form, affiliation, type, attached Energy and Ability suppression. Conditions include two specific teammates in play, ally bonuses, shared turn limits, early evolution and blocked healing. |
| [Multiple choices](../../src/game/link_choices.rs) | Distinguish entry from hand and other zones. Confirm optional searches before revealing cards. Deck-top choices remain within the original window. Put leftovers on the bottom, shuffle back or discard as specified. |
| [Multipliers](../../src/game/scenario.rs) | Count specified attacks in play or discard, Bench combinations, damaged units, effective typed Energy, Supporters played this turn and last turn's Knock Outs by attack damage. |
| [Attack parsing](../../src/attacks.rs) | Handle repeated flips, separate Active and Bench damage, targets, Energy discards after flips and searches with first-turn exceptions. Distinguish Bench damage from counter placement. |
| [Knock Outs and Prizes](../../src/game.rs) | Determine all Knock Outs against the same board per batch. Recheck HP after bonus sources leave. Losing maximum HP in a chain cannot grant direct-damage bonuses again. |
| [Special Energy](../../src/special.rs) | Legacy Energy pays at most one unit and reduces Prizes once per side per game on Knock Out by opposing attack damage. Spiky Energy places counters when hit. Boomerang Energy returns only for the holder's own attack discard. Chinese cards also include Medical Energy healing and Therapeutic Energy protection against three conditions. |

[Focused tests](../../src/game/tests/link.rs) check concurrent healing and other effects, hit triggers before Knock Outs, non-stacking Weakness multipliers and hand versus discard attachments. Some simultaneous effects still resolve in fixed order. For instance, Medical Energy heals before reactions to its attachment from hand.

## General effects beyond tournament decks

[Parameterized effects](../../src/formula.rs) match whole sentences in both languages. Multipliers can use counters, Energy and Bench counts on either side. Some damage reductions, retaliation and fixed healing are supported. Inspect actual costs and multipliers in the [observation](../engine/api.md). Use [experiment configuration](../engine/environment.md) for custom draw, play, lineup and Stadium conditions while preserving source records.

## Simultaneous effects

- [Ability suppression](../../src/game/field.rs) checks both Active Spots and remembers which Ability was active before mutual suppression. During a pending promotion the first Benched card remains on the Bench.
- [Damage resolution](../../src/game/equipment.rs) records actual damage and final counters. Bench attacks retain the true attacker. Check lethal damage before Knock Outs due to discarded Stadiums, devolution or lost HP bonuses.
- [Knock Outs](../../src/game/knockout.rs) resolve in batches. Calculate all Prizes and leaving-play effects before removing any Pokémon. Recheck further Knock Outs caused by lost HP bonuses. Finish the batch before promotions or Checkup.
- [International attachment effects](../../src/game/energy.rs) and [Knock Out Abilities](../../src/game/abilities/reactions.rs) distinguish who orders effects from who resolves them. See the [API](../engine/api.md#simultaneous-effects) for actions and visibility and the [regression report](../../reports/engine/rules-validation.md#simultaneous-effects-and-hidden-information) for official references and test limits.

## Deck and effect validation

1. During JSONL loading the compiler excludes unresolved cards that fail [regional review](cn.md), unparsed Abilities or attacks, unsupported costs or values and unreachable evolutions. Deck building also checks counts, Basics, name limits and ACE SPEC totals.
2. [bindings.tsv](../../data/effects/bindings.tsv) lists these 159 cards and other named effects. The [English mapping](../../data/effects/english.tsv) includes cards reusing handlers. Column four of the [interaction mapping](../../data/effects/abilities.tsv) identifies the [Ability type](../../src/links.rs). Each ID belongs to only one table. A version fingerprint covers name, type, stage, values, Abilities, attacks and rules. New print IDs and flavor text leave it unchanged. A mismatched rules fingerprint removes a registered card from the executable pool even if its name matches. FNV-1a detects data drift without validating rulings.
3. The [coverage tool](../../tools/coverage.py) compares JSON decks card by card with original third-party submissions and lists missing support. Multi-game tests first validate all required lists and stop on failure. Unsupported cards cannot silently become blank or substitute cards.
4. [Multi-game tests](../../src/game/tests/stress.rs) choose actions through the public interface. After each choice they account for all 60 cards per seat, including evolution stacks, Tools and Stadiums owned by either player. They cover 32 × 32 seat pairings and four rounds of random and greedy combinations. Constructed scenarios check hidden views, effect order and interactions.

## Known limitations

- Compilation confirms an implementation exists. Coverage measures admission of identities and evolution chains. Mutual suppression, continuous effects starting or ending together and simultaneous Knock Out order can still differ from rulings. Some triggers resolve in fixed order.
- Storm Emerald counts Fire or Lightning units in play. A unit supplying both counts once. The [official example](https://www.pokemon-card.com/rules/faq/search.php?freeword=%E3%83%A1%E3%82%AC%E3%83%AC%E3%83%83%E3%82%AF%E3%82%A6%E3%82%B6ex) has only Mega Rayquaza ex with three Prism Energy and deals 150 damage. The [regression test](../../src/game/arena.rs) checks cost, estimate and actual damage.
- Automated players take Knock Out Prizes automatically, resolve Checkup in fixed order and record equal win conditions as a draw. [Player debugging](../engine/api.md#single-player-debugging) supports positional Prize choices, Checkup ordering, judge-assisted mulligans, single-game timing and concession. Tiebreaks return only the required Prize count. Step budgets are independent of the format.
- Built-in players see only their seat's information and may miss legal combinations. Record opponent, policies and seed when comparing win rates.

## Adding attacks

Prefer whole-sentence parsing and reusable rules. For individual bindings the [conditional attack table](../../data/effects/calculations.tsv) columns are example card ID, zero-based attack index, 64-bit FNV-1a checksum of the complete attack object and JSON rule parameters. The fingerprint includes name, cost, damage and text. Identical attacks can share a rule. The [attack command table](../../data/effects/techniques.jsonl) uses the same verification for more complex commands. After editing, run `cargo test --locked --lib expansion_tests` and `cargo test --locked --lib technique_tests`, then audit the full pool and complete games.

## Refresh and reproduce

Run from the repository root. These commands verify local lists offline, rebuild and generate reports. The last command includes the long all-pairs check.

```sh
python3 tools/recent.py --check
cargo build --release --locked
python3 tools/coverage.py
cargo test --locked --all-targets -- --include-ignored
```

When rules change, review text and implementation before adding a test distinguishing old and new behavior. Print a candidate fingerprint with `python3 tools/binding.py zh-CN cn-0fa80709deb4896a`. After review, update the TSV row and rebuild. A new fingerprint by itself cannot implement an effect.
