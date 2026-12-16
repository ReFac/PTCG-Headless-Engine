# Match environments and rule updates

**English** · [简体中文](environment.zh-CN.md) · [All guides](../README.md)

[Set files](../cards/catalog.md#storage-by-set) preserve source fields. Environment settings determine card eligibility and active conditions. Hold decks, policies and starting seed fixed when comparing environments and record each result separately.

## Try the examples

```sh
cargo build --release --locked
target/release/cardlab card zh-CN cn-0c021ace735cf0fd
target/release/cardlab check zh-CN decks/fuzhou/08.json --env configs/formation.json
target/release/cardlab run zh-CN decks/fuzhou/05.json decks/fuzhou/08.json 8 42 greedy greedy --env configs/baseline.json
target/release/cardlab run zh-CN decks/fuzhou/05.json decks/fuzhou/08.json 8 42 greedy greedy --env configs/synergy.json
```

The [baseline](../../configs/baseline.json) restricts regulation marks without adding effects. The [formation gate](../../configs/formation.json) requires at least two Lightning Pokémon and two different names across the user's field to activate a particular Ability. Two same-name Lightning Pokémon and a differently named non-Lightning Pokémon qualify. The [synergy example](../../configs/synergy.json) uses Bench types, active Abilities, draws, plays and damage counters. Both experiments are off by default and leave printed text unchanged.

## File format

Set `version` to 1 and provide a nonempty `label`. Other fields are optional. Unknown fields fail validation. See [Rust definitions](../../src/environment.rs) for enums and bounds.

| Field | Meaning |
|---|---|
| `region` | `zh-CN` or `en`, checked against the CLI |
| `as_of` | `YYYY-MM-DD`, defaulting to the regional snapshot date. See [per-print eligibility](../cards/catalog.md). |
| `marks` | Allowed regulation marks. An empty list adds no restriction. Basic Energy is exempt. |
| `banned_ids` | Excluded IDs. Evolutions losing every viable path also leave the pool. |
| `limits` | ID to copy limit, 1–60. Same-name and other deck limits still apply. |
| `ability_gates` | Available card IDs mapped to nonempty condition arrays. These add prerequisites for activated Abilities while preserving suppression, usage and target restrictions. |
| `modifiers` | Up to 32 numeric modifiers. Each requires a unique `key`, an `op` and a positive integer `amount`. |

### Conditions, filters and multipliers

If the user drew a Pokémon and played an Item from hand this turn, each friendly Benched Basic adds 10 to positive damage against the Active Pokémon, up to 30.

```json
{
  "key": "draw_and_play",
  "op": "attack_bonus",
  "amount": 10,
  "cap": 30,
  "when": [
    {"count": {"zone": "drawn", "filter": {"category": "pokemon"}}},
    {"count": {"zone": "played", "filter": {"category": "item"}}}
  ],
  "per": {"zone": "bench", "filter": {"category": "basic"}}
}
```

Every condition in `when` and `ability_gates` must hold. Each takes the form `{"count": {...}, "min": 1, "max": 3}` with inclusive bounds. The default minimum is 1 with no upper limit. For exactly zero set `"min":0,"max":0`. Omit `when` for unconditional effects. Multiply `amount` by the `per` count (default 1), apply the individual `cap`, then sum like operations.

`count` and `per` share these fields.

- Required `zone` accepts `field`, `active`, `bench`, `hand`, `drawn`, `played`, `discard`, `stadium`, `tools`, `active_tool`, `attached` or `active_energy`. Count only the top of each stack, effective Tools and physical Energy cards. Turn history resets when a new turn starts.
- `side` defaults to `own` and also accepts `opponent`. Omit it for the shared Stadium. Hand and draw history are own-side only, for activated Ability conditions, attack bonuses, Colorless discounts and end draws.
- `measure` defaults to `cards` or can be `distinct_names`. Only field, Active and Bench support `distinct_types`, `damage_counters`, `damaged` and `energy_units` for type count, total counters, damaged Pokémon and effective Energy units.
- All `filter` fields must match. Within `ids` or `names`, any listed value suffices. `tag` matches regional `subtypes`. `element` matches Pokémon or Basic Energy types such as `Lightning`. Field-only `has_power` checks effective Abilities.
- `filter.category` accepts `pokemon`, `basic`, `evolution`, `basic_energy`, `special_energy`, `item`, `supporter`, `tool` and `stadium`.

### Operations and timing

| `op` | Effect | Individual maximum and default cap |
|---|---|---|
| `attack_bonus`, `defense` | Attack bonus or Active defense in HP. Direct counters resolve separately. | 500 in multiples of 10 |
| `colorless_discount`, `retreat_discount` | Reduce Colorless attack costs or retreat costs | 20 units |
| `counter_on_hit` | After a hit to the Active, place counters on the attacking Active before Knock Outs | 20 counters |
| `checkup_heal`, `checkup_counters` | Evaluate both Active Pokémon from one snapshot. Heal before placing counters, then resolve inherent effects and conditions. | 500 HP in multiples of 10 or 20 counters |
| `end_draw` | Extra draws for the turn player at turn end | 20 cards |

## Update and check the pool

1. Follow the [Chinese](../cards/cn.md) or [English](../cards/en.md) importer guides and save new JSONL separately. Playing requires no scraping. Try a standalone file with `--cards PATH`. Before updating, verify release tables and [rebuild the catalog](../cards/catalog.md).
2. Run `python3 tools/classify.py --data-dir SNAPSHOT --out-dir NEW_INDEX --pool target/release/cardlab` for both languages. Review [unclassified items](../cards/classify.md) and out-of-pool clues. Classification only assists review.
3. Inspect an ID with `cardlab card`. Address the first reported reason and recheck. Reasons include `review_fields`, `unsupported_effect_or_shape`, `revision_mismatch`, `outside_environment` and `unreachable_evolution`.
4. [General formulas](../../src/formula.rs) support some parameterized full-text matches. New semantics require Rust compilation, legal actions, resolution and tests. Review registered changes before updating bindings. JSON modifiers cannot implement missing cards.
5. In a fresh process run `pool` and `check` in the same environment. Record configuration, versions, seed and policies. Check inventories with [replay](trace.md) before increasing the batch size.
