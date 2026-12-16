# Step-by-step battle API

**English** · [简体中文](api.zh-CN.md) · [All guides](../README.md)

From the repository root run `target/release/cardlab serve en` or `target/release/cardlab serve zh-CN`. A process loads both catalogs, selects one regional environment and holds one live game. Exchange one UTF-8 JSON object per line on stdin and stdout. Flush each write. EOF exits normally. You can run several processes. Send each observation only to the agent identified by `actor`. Keep the two seats' histories separate.

Append `--env configs/baseline.json` or `--as-of YYYY-MM-DD` for regional and date filtering. See the [catalog guide](../cards/catalog.md) for single-language experiments with `--cards`. This process opens no network port.

## Minimal session

The English example deliberately uses one Basic Pokémon species and Basic Energy for protocol testing. Use [sample decks](../../decks/) for match comparisons.

```sh
target/release/cardlab serve en <<'JSONL'
{"op":"reset","decks":[{"sv5-44":4,"sve-3":56},{"sv9-30":4,"sve-2":56}],"seed":42}
{"op":"step","index":0}
{"op":"observe"}
{"op":"batch","decks":[{"sv5-44":4,"sve-3":56},{"sv9-30":4,"sve-2":56}],"seed":7,"games":8,"policies":["random","greedy"]}
{"op":"learner_reset","decks":[{"sv5-44":4,"sve-3":56},{"sv9-30":4,"sve-2":56}],"learner":0,"opponent":"greedy","seed":42}
JSONL
```

| Request | Response and constraints |
|---|---|
| `{"op":"pool"}` | Regional identity count `records`, `eligible` and `playable` counts, card definitions `cards` and active `env`. Fetch once per process. |
| `{"op":"coverage"}` | Region, date, eligible and executable counts by category, missing IDs, exclusion reasons and outstanding `fields` |
| `{"op":"card","id":"sv5-44"}` | Unified ID, bilingual records and printings in `catalog`, effective regional `source`, `compiled` definition and `excluded` reason. Unknown IDs fail. |
| `{"op":"validate","deck":{"sv5-44":4,"sve-3":56}}` | Returns `valid=true` and normalized `deck` on success or the reason for failure. Starts no game. |
| `reset` | Pass two maps of IDs to counts and an unsigned 64-bit seed. Optional positive `limit` defaults to 1,024 actions. Returns the turn-order choice. Failure preserves the previous game. |
| `learner_reset` | Add a `learner` seat and `opponent` policy to the reset fields. The opponent plays automatically until the selected seat must choose or the game ends. |
| `observe` | Returns the current observation without advancing randomness. |
| `step` | `index` is a zero-based position in the last returned `actions`. The next observation may still require the same seat. |
| `batch` | Add positive `games` to the reset fields. Optional `policies` defaults to two greedy players. Parallel games leave the current step session intact. |
| Invalid request | `{"error":"..."}` for illegal moves, play after termination, unknown fields or unsupported cards. |

Policies are `random` and `greedy`. A `step` after `learner_reset` can span several internal moves. At termination or truncation expect `phase`, `actor`, empty `actions`, `outcome`, `reward`, `terminated`, `truncated`, `steps` and `turn`. Never read a terminal hand. Keep seeds, opposing lists and [full diagnostic logs](trace.md) with the trusted controller, outside policy inputs.

`batch` and `run` increment the seed per game, wrapping from the maximum unsigned 64-bit value to zero. Concurrency follows available parallelism up to 16 lanes. Each game has its own timer. Check `ai_timeouts` when comparing runs.

Rust callers can validate a matchup once with `Game::prepare` and create independent games by seed. To audit physical cards, call `inventory` once per deck on the same `Catalog`, then pass both inventories to `Game::audit_inventory`. Keep these complete lists private to the game controller.

## Single-player debugging

`player_reset` connects one local player, seat 0 or 1, to a fixed bot. Submit the position in `actions` to `step`. Automatic play stops at the next human decision or the end. Each side receives only its permitted view. `reset`, `learner_reset`, `batch` and `run` use no tournament clock and offer no concession action.

Run this from the root. The third request tries to inspect a face-down Prize and returns an error without changing the state.

```sh
target/release/cardlab serve en <<'JSONL'
{"op":"player_reset","player":0,"opponent":"greedy","decks":[{"sv5-44":4,"sve-3":56},{"sv9-30":4,"sve-2":56}],"seed":42,"options":{"clock":{"format":"international_swiss","round_minutes":30},"mulligan_judge":"international"}}
{"op":"inspect","target":{"zone":"hand","index":0}}
{"op":"inspect","target":{"zone":"prize","seat":0,"index":0}}
{"op":"clock","elapsed_ms":1800000}
{"op":"concede"}
JSONL
```

| Operation | Visibility and effect |
|---|---|
| `inspect` | Returns `card` without spending a step or randomness. Use `index` for `hand` and `visible_top`, `seat` and `index` for `discard` and `prize`, and `seat` and `slot` for the current `field` form. Use `right:true` for the right Stadium half. Only public cards, your hand and positions exposed by the current effect are visible. |
| `concede` | Ends a live player game with `outcome.reason` set to `conceded` and an opposing win. The terminal player view retains result and controls only. |
| `clock` | Requires `options.clock`. At decision boundaries the host submits nondecreasing cumulative `elapsed_ms` excluding judge extensions. The clock never advances itself. When disabled the clock state is `null`. |
| `options.mulligan_judge` | Defaults to no intervention. Set `mainland` or `international` to apply the regional judge procedure when its threshold is first reached. `boards[].judge_reveal` records legally revealed cards. |

### Three player choices

1. With `pending.Claim`, `remaining` counts Prizes still to choose and `selected` is the position bitmask for this batch. `resolve.index` identifies a zero-based Prize position. Pass the action's array position to `step` each time. Face-down selections stay hidden until all are chosen. Remaining positions compact in order and `face_up_prizes` updates. During Daisy's Help, `visible_top` follows original Prize order. Once the window closes, `inspect` cannot reveal hidden Prizes.
2. With `pending` equal to `"CheckOrder"`, `resolve.index` chooses the next entry of `check_effects`. `conditions` groups all Special Conditions. `frost`, `sand_stream`, `forest_miasma` and `blessing` resolve by source. `slots` and `targets` are field-position bitmasks. A sole remaining effect runs automatically. [The region determines who chooses.](rules.md)
3. With `pending.Equipment.EndOrder` use `resolve.index` 0 for Amarys or 1 for Powerglass. The choice follows all attack Knock Outs, Prize claims and promotions.

### Single-game clocks

| `options.clock` | At time |
|---|---|
| `{"format":"fuzhou2026"}` | [Fuzhou 2026 finals](https://www.pokemon.cn/tcg/event/24745.html) use 35 minutes. Finish the turn. If the starting player was active, the second player gets one more turn. Check the result before Checkup. A player with fewer remaining Prizes and at most two left wins. Otherwise continue until this holds or a normal win occurs. |
| `{"format":"international_swiss","round_minutes":30}` | Set the event duration. Play three more turns after the current turn. If time is called during Checkup, the next turn is extra turn one. Unresolved games tie. |
| `{"format":"international_elimination","round_minutes":30}` | Same three turns. Fewer remaining Prizes wins. If tied, play until a lead or normal victory. |

See [Tournament Handbook section 7.4](https://www.pokemon.com/static-assets/content-assets/cms2/pdf/play-pokemon/rules/play-pokemon-tcg-tournament-handbook-en.pdf#page=21). International overtime has a 15-minute hard stop. Unresolved Swiss games tie. Unresolved elimination games return `judge_required` to avoid ruling on unsettled Prizes. `clock.last_turn` identifies the first ruling turn. `playing_for_lead` marks the extension comparing Prizes. In `outcome.reason`, `time` denotes a clock ruling and `tiebreak_required` tells the host to run a separate game with `clock.ruling.tiebreak.prizes` equal to 1 or 6. Normal wins take precedence. Equal simultaneous wins under international rules call for six Prizes in the tiebreaker. Unresolved Swiss games at the deadline tie. `step_limit` always indicates computational truncation.

Hosts can call the [Rust interface](../../src/tournament.rs) at turn and resolution boundaries. It handles one game. The host handles lateness, judge-declared loops, best-of-three scores and starting tiebreakers.

## Observations and actions

- `actor` makes the current decision. A randomly selected player chooses turn order. `first` identifies the starter once chosen. `turn` counts both players' turns from setup at 0. Read `actor` each time because promotion can temporarily transfer control.
- `boards[0]` and `boards[1]` keep fixed order. `hand` belongs to the decision maker. Public data includes deck, hand and Prize counts, discard, visible field, exposed mulligans (`reveals`) and historical public searches into hand (`public_picks`). History persists after hand changes. The opposing field stays hidden during face-down setup.
- Normally `field[0]` is Active and the rest are Benched. When `needs_promotion` is true all remain candidates. The last `stack` entry is the current form. `energy` lists attachments, `damage` uses HP, and `status` fields ending in `*_until` give the last effective turn, with 0 meaning unset.
- Zones use zero-based `pool.cards` indices. Persist decks using string `id` values because snapshot updates may change indices. Play uses positions in the current legal-action list.
- The variable-length `actions` contains legal choices only. `hand` in `place`, `attach`, `evolve` and `play` indexes the hand. `slot` usually identifies your field position, except for effect-specific resolution. `retreat.pay` and `attack.discard` index Active Energy. `ultra.discard` identifies two pre-play hand positions.
- `play.target` selects your field, the opposing field or your discard according to the effect. `source` and `energy` support transfers. Unused fields are 0. Select targets before flipping for switches or Energy removal.
- `search` begins only after committing. `searchable` is the sorted pre-shuffle multiset of deck IDs by pool index, hiding original order. `pick.card` selects a pool index. `stop_search` ends the search and shuffles. Private views during resolution follow the current effect.
- `terminated` indicates a rules ending and `truncated` a decision limit. Both leave `actions` empty. `outcome` gives reason and winning seat, with a null winner on draws and truncation. `reward` stays in seat order, +1 for winning, −1 for losing and 0 otherwise. Read your own seat instead of alternating signs after each decision.

## Setup and public choices

- `pool` and `card` expose `opening_role`. A printed Basic is `basic`. Special starters can be `optional_active` or `optional_active_or_bench`. `ineligible` cannot start. Setup `skip` declines a hand without a Basic and redraws. `mulligan_announced` only confirms that the opponent knows the hand lacks a Basic. Reveal the cards and additional counts when permitted.
- For [two-card Stadiums](../cards/en.md#two-card-stadiums), `pair_stadium` takes hand indices `left` and `right`. In play `stadium` holds owner and left pool index, `stadium_partner` the right index. Single Stadiums retain the `stadium` action.
- For `borrow`, `slot` is the actual attacker, `source` the source card's pool index and `attack` its attack position. Costs and hit reactions follow the user. Only eligible, affordable attacks appear.
- `dismiss` removes a self-discardable Item in play. Fossils and Snorlax Doll keep their original IDs. The first Tool is `tool` and others are in `extra_tools`.
- Under `pending.Borrow.Source`, `slot` identifies the source pool index and `index` the attack. Later `resolve.index` selects a set in `energy_choices`. For sequential payments use original attachment positions without repeats.
- `boards[i].face_up_prizes` lists only public `[position, pool index]` pairs. Others contribute only to the count. Unit `history` records public equipment, healing, last hit turn and damage. Placing counters is distinct from attack damage.

## Costs and turn history

- `boards[i].counters` gives field damage counters, each worth 10 damage. Hidden during opposing setup. Direct counter placement resolves separately.
- `drawn_this_turn` and `played_this_turn` retain duplicate pool indices for the acting player's draws and plays from hand. Searches and Prizes are excluded from draws. Plays include manual attachments, placement, Evolution, Trainers and Stadiums, excluding face-down setup.
- `coins` preserves the latest engine action's flips in order, heads as `true`. Invalid actions preserve it. Use offline replay for skipped intermediate steps.
- Main-phase `attack_info` lists the Active Pokémon's `attack` index, `element`, adjusted `cost`, separate `any_discount`, `attached_units` and `missing` units. First-turn, condition or other restrictions may still apply.
- For count-based attacks, `factor` is the current count and `scaled_damage` applies the printed addition or subtraction multiplied by that count, floored at zero before bonuses, Weakness, Resistance or defense. Other attacks return null for both. Consult `actions` for legality.

## Complex effects

- `boards[i].legacy_used` records use of Legacy Energy's Prize reduction. `revealed_returns` records cards revealed and shuffled back by specific attacks or Evolutions. It cannot establish deck order.
- `active_powers` includes links such as `{"Link":"Trio"}`. Use `actions` for availability, targets and hand or discard positions. Repeatable Energy Abilities preserve the normal attachment.
- `pending.Ability` pairs an Ability type with a number. It may mean remaining top cards, a selected-type bitmask for dual-type searches, repetitions or confirmation stage. Clients must leave updates to the engine.
- `resolve.index` may be a `visible_top` offset, a pool ID in `searchable` for full-deck searches, or an opposing attachment position during Evolution, entry or discard effects. Follow current legal choices.

## Board and multi-step decisions

- Board arrays `active_powers` and `active_tools` report effective Abilities and Tools by slot. Both are empty during face-down setup. A suppressed `field[i].tool` has null `active_tools[i]`. `field_limit` includes Active. `retreat_cost` includes discounts but `actions` decides eligibility.
- `prize_turn` and `taken_in_turn` identify the last own turn on which the seat claimed Prizes and the total taken then. Compare turn numbers first. `hop_lost` records the last turn a friendly Hop's Pokémon was Knocked Out by opposing attack damage.
- `pending.Arena` covers Stadium, Item and Tool follow-ups. `resolve.index` is a pool index for searches or hand position for discards. `Retry` and `TargetRetry` let you keep `coins` with `skip` or flip again with `resolve`. Targets stay fixed.
- `item_lock_until`, `last_ko` and `last_damage_ko` use global turns. `stadium` is null or `[owner, pool index]`. `stadium_played` tracks the turn restriction and `stadium_used` the current Stadium's effect. `briar` and `karate` expire at turn change.
- Choose `power`, `equip`, `stadium`, `use_stadium`, `machine` and `copy` from `actions`. `used_powers` tracks shared limits and `field[i].used` individual uses. `copy.attack` indexes the opposing Active's attacks.
- With `phase=resolve` read `pending` and choose `resolve` or an offered `skip`. `slot` can point to an opposing position. `index` can select a card ID, discard or hand position, Tool holder, payment set or visible top offset. See [resolution.rs](../../src/game/resolution.rs), [items.rs](../../src/game/items.rs) and [extra.rs](../../src/game/extra.rs).
- `visible_top` gives the next draw first during peeks. Some Trainer searches use it for the sorted pool indices of the entire searchable set. Other searches use `searchable`. Keep both private to the decision maker and maintain separate seat logs. Control can briefly switch during resolution.

See [policy.rs](../../src/policy.rs) for Rust examples. Match engine version, data, decks, seed and action sequence to reproduce a game. Also store the policy seed and selected indices for external policies.

### Simultaneous effects

Re-read `actor`, `pending` and `actions` on each `resolve`. Submit only a current legal-action position. Different players may choose order and targets.

| Window | Choices and visibility |
|---|---|
| `pending == "KnockoutOrder"` | In international play the turn player uses `index` to order concurrent Knock Out Abilities in `knockout_effects`. Each entry is `[owner, Ability code, knocked-out slot]`. Its owner resolves it and sees deck contents only on a permitted search. Impossible effects drop out before the next choice. |
| `pending.AttachmentOrder` | In international play one attachment from hand can trigger healing and counters on the same `owner` and `slot`. The three `remaining` entries count two-counter, eight-counter and 90 HP healing effects. Choose one by `index`. A unique remaining outcome resolves automatically. `ending` indicates whether to continue turn end. |
| `pending.Equipment.SurvivalOrder` | When an Ability leaving 10 HP competes with a survival Tool, the owner uses the supplied `slot`. `index=0` resolves the Ability first and `index=1` the Tool. |
| `pending.Process.Execute.MaySearch` | `resolve` commits to search, `skip` declines without shuffling. Nothing searchable appears before confirmation. Unrestricted searches must then take at least one card if available. A hidden search by category may fail. |

See [Knock Out and attachment tests](../../src/game/tests/ability_english.rs) and [search tests](../../src/game/techniques/commands/tests.rs). These fields appear only in their respective windows. Keep the other player's observations, complete replays and fixed seeds out of live policy inputs.

## Attack choices and visibility

During `Resolve`, `inspected_hand` contains a sorted copy of the opposing hand only during an authorized inspection window. Otherwise it is empty. `energy_choices` lists physical indices for permitted payment combinations on either side. The current `actor` selects from legal actions. Potential search outcomes cannot reveal a hand before commitment. Cross-turn state preserves expiration turns for attack locks, switches and damage modifiers. Catalog `sequence`, card IDs and temporary match indices are distinct.
