# Headless deck editing and replay

**English** · [简体中文](local-client.zh-CN.md) · [All guides](../README.md)

`local-client` shares `cardlab::client` with the desktop. Run this from the repository root to control English decks from a terminal or script. Substitute `zh-CN` for Chinese, the default if omitted.

```sh
cargo run --locked --bin local-client -- en
```

Each JSON object on stdin produces one JSON object on stdout. An invalid request returns `{"error":"…"}` and the session continues. Each process loads one language. Seat, deck, frame, slot and action indices start at zero.

Both clients initially select the first two distinct tournament lists in placement order, from Fuzhou Open or Las Vegas Masters. The Fire and Water examples retain indices 0 and 1.

## Find cards and change printings

```jsonl
{"op":"search","query":"JTG-30","group":"pokemon","element":"火","limit":10}
{"op":"card","id":"en:JTG-30"}
{"op":"versions","id":"en:SVE-2"}
{"op":"decks"}
{"op":"choose","seat":0,"index":0}
{"op":"groups","seat":0,"order":"set"}
{"op":"replace_print","seat":0,"from":"en:SVE-2","to":"en:SVE-10","count":1}
```

- `search` returns `total` and `cards`. The query is optional. Filter with `group` (`pokemon`, `trainer` or `energy`), `element` and `subtype`. Use category values from the response for the last two. The default returns up to 50 entries from `offset=0`.
- `card` returns printing details, `rules` and the engine's `compiled` representation. The `image` path is relative to the root. See [card images](../cards/art.md). Identify cards by `key`, regional `official_id` or session-local numeric `index`. Persist the language-prefixed `key`.
- `versions` lists legal, rules-equivalent regional prints including the original. `replace_print` changes one copy by default. Each player has a separate deck copy. Changes leave the saved list and any running match intact.
- In `decks`, filter `entries` by name with `query` or by origin with `custom`. `selected` contains deck indices. `lineups` contains the actual lists for the next game. `choose` reloads a list and returns `cards` sorted by number and `totals` for Pokémon, Trainers and Energy.
- `groups` operates on a specified `seat` or the draft if omitted. Set `order` to `category` (default), `element` or `set`. Typeless cards group by subtype. Groups contain `name`, `count` and sorted `cards`. Natural ordering puts CSV9C before CSV10C.

## Edit a draft

```jsonl
{"op":"draft","seat":0}
{"op":"remove","id":"en:SVE-2"}
{"op":"add","id":"en:SVE-10"}
{"op":"validate"}
{"op":"save","name":"Fire test"}
```

An empty `draft` request clears the draft. Supply either `seat` to copy a current lineup or `index` to copy a saved deck. `add` and `remove` change one card. Without `seat`, `replace_print` edits the draft. Saving validates the whole deck and writes to `decks/custom/<region>/`. Overwriting requires `"overwrite":true`. Pass the returned `index` to `choose`. Overwriting a selected custom deck reloads it for affected seats and clears unsaved print selections.

## Play and inspect

```jsonl
{"op":"start","seed":42,"policies":[null,"greedy"]}
{"op":"observe"}
{"op":"step"}
{"op":"zone","zone":"hand"}
```

`start` replaces the current match and replay using both lineups. The default seed is 42. Policies are `greedy` and `random`. With the default `[null,"greedy"]`, the player controls seat 0. Seat 1 is always a bot. Use `["random","greedy"]` to spectate. `PTCG_AI_TIMEOUT_MS` sets each bot's cumulative milliseconds per turn.

| Operation | Request or response |
| --- | --- |
| Current frame | `observe` returns `view`, action `labels`, drag `routes`, `selected` and the `log` through this frame. |
| Advance | When `can_advance` is true, `{"op":"step"}` runs one bot decision or advances one replay frame. |
| Choose | During live human play, `{"op":"step","index":0}` takes the first legal action. Optionally include `frame` to check freshness. |
| Drag | Copy `source` and `target` from a current route into `drop` and pass `cursor` as `frame`. If several `choices` come back, submit the chosen `index`. |
| Inspect | `zone` returns grouped visible IDs. Use `"hand"`, `"search"`, `"inspect"`, `"visible"`, `{"discard":0}`, `{"public":1}`, `{"prizes":0}` or `{"unit":[0,0]}`. |
| Review | `{"op":"seek","index":0}` returns to setup. Use `latest` to return to the newest frame. Play resumes only when `live` is true. |
| Concede | `{"op":"concede"}` applies only to live human play. |

If `cursor` is 1 and a route allows hand card 0 into your Active Spot, send the following request.

```json
{"op":"drop","frame":1,"source":{"hand":0},"target":{"active":0}}
```

Read the new frame after every `step` or `drop`. Inspection during replay uses only information visible in that frame. Spectators follow the acting player and cannot play or concede.
