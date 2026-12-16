# Diagnose and replay bot matches

**English** · [简体中文](trace.zh-CN.md) · [All guides](../README.md)

[trace](../../examples/trace.rs) records one automatic game offline and checks both decks' inventories after each step. Use it to investigate unexpected actions, rewards or changes after an engine update.

**Keep diagnostic logs for offline analysis.** The header contains full lists and a seed. Together with action indices they reveal hidden state. Never give a bot the log, digests or action sequence. During play send only the acting seat's [observation](api.md).

## View the Chinese play-by-play

Read the [rendered example](../../reports/engine/trace.txt) or use the [read-only viewer](../../tools/inspect_trace.py) to verify and display the [sample journal](../../reports/engine/trace.jsonl). Python 3.10+ suffices without third-party packages.

```sh
cargo build --locked --release --example trace
python3 tools/inspect_trace.py reports/engine/trace.jsonl --turn 10
python3 tools/inspect_trace.py reports/engine/trace.jsonl --step 139
```

Omit filters to see the whole game. Turn numbers refer to when a choice starts. Setup is turn 0. Slots are zero-based and change on switches or promotion. Zone changes are net differences after resolution. Step 139 shows seat 1 losing a Pokémon and seat 0 taking its last two Prizes. The viewer accepts no moves and omits the seed, complete lists and hand contents. Use it after play.

## Record and verify

Run from the repository root with an unused destination. On Unix only the current user gets read and write access.

```sh
cargo run --release --example trace -- record zh-CN decks/fuzhou/05.json decks/fuzhou/08.json 43 /tmp/match.jsonl
cargo run --release --example trace -- replay /tmp/match.jsonl
```

After the output path, specify seat 0 and 1 policies in order. Each accepts `greedy` or `random` and defaults to `greedy`.

```sh
cargo run --release --example trace -- record zh-CN decks/fuzhou/05.json decks/fuzhou/08.json 43 /tmp/mixed.jsonl greedy random
cargo run --release --example trace -- replay /tmp/mixed.jsonl
cargo run --release --example trace -- record en decks/en-fire.json decks/en-water.json 44 /tmp/en-match.jsonl random greedy
cargo run --release --example trace -- replay /tmp/en-match.jsonl
cargo test --example trace
```

Seats follow deck order. The seed is an unsigned 64-bit integer. Policy randomness matches `cardlab run`. Games have a 1,024-action limit. Successful replay prints `"verified":true` and an end summary. Check `truncated` for a step-limit stop. Verification establishes reproducibility only.

## Reproduce an environment

Supply a local JSON configuration with `--env` when recording. Try the [synergy experiment](../../configs/synergy.json) with the same lists, seed and policies as a baseline and compare the first differing effect. It changes the rules, so report results separately.

```sh
cargo run --release --example trace -- record zh-CN decks/fuzhou/05.json decks/fuzhou/08.json 42 /tmp/synergy.jsonl --env configs/synergy.json
cargo run --release --example trace -- replay /tmp/synergy.jsonl
```

You can also vary only deck limits. This example allows two Night Stretchers in Chinese. Deck 05 uses two, deck 08 one. Lowering the limit to one rejects 05 before recording.

```sh
work=$(mktemp -d)
cat > "$work/limit.json" <<'JSON'
{
  "version": 1,
  "region": "zh-CN",
  "label": "Night Stretcher limited to two copies",
  "limits": {"cn-66f44bcbfce67bb4": 2}
}
JSON
cargo run --release --example trace -- record zh-CN decks/fuzhou/05.json decks/fuzhou/08.json 42 "$work/limit.jsonl" --env "$work/limit.json"
cargo run --release --example trace -- replay "$work/limit.jsonl"
```

If supplied, `region` must match the command. The parsed configuration lives in `offline.environment` and contributes to `inputs_digest`. Replay uses this embedded configuration, needs no original file and rejects additional `--env` arguments. Omitting the configuration on record uses defaults. Both regions use `data/sets/<region>/`.

## Read JSONL

Each line contains one object. Only the `public` field of a `step` describes public changes. The header occupies line 1. Action `n` occupies line `n + 1`.

| Row | Contents |
|---|---|
| `header` | Format version, step limit, `offline` parameters and digests of decks, configuration, playable pool and initial observation. Lists contain IDs and counts, so files can move. |
| `step` | Pre-choice `turn`, `phase`, `actor`, zero-based legal `index`, `action` type, full `action_digest` and post-action `state_digest` and `public` |
| `end` | Winner, reason, rewards, turns, steps and truncation. Each seat's `counts` lists total draws then its own Knock Outs. |

During setup both boards are hidden and `public` is `null`. Entering turn 1 summarizes opening hands, mulligans, bonuses and the first turn draw. Later `public.turn` may differ from the outer pre-action turn. `coins` lists flips in order, with `true` for heads. `stadium` contains owner and card ID or `null`.

Read `public.seats[0]` and `public.seats[1]` separately.

- `drawn` counts actual draws, excluding searches, recovery and Prizes. Redrawing shuffled cards can take the total past 60.
- `knocked_out` excludes recovery and Bench reductions. `prizes_taken` and `prizes_left` count this step's claims and remaining Prizes.
- `deck_delta`, `hand_count_delta` and `discard_delta` give net counts without revealing hands, Prize identities or deck order.
- `field` lists changed slots with `before` and `after`. Normally `slot=0` is Active. When `needs_promotion` is true, all remaining Pokémon await promotion. Switching or promoting can change several slots.
- Each `counters` unit represents 10 damage. A pending forced Knock Out appears as `null`. A Pokémon knocked out and removed in one step leaves no intermediate damage snapshot. Check `knocked_out` for totals.

Print only steps with Knock Outs and both players' Prize counts to investigate extra Prizes.

```sh
python3 - <<'PY'
import json
with open("/tmp/match.jsonl", encoding="utf-8") as log:
    for line in log:
        row = json.loads(line)
        if not row.get("public"):
            continue
        seats = row["public"]["seats"]
        ko = [s["knocked_out"] for s in seats]
        if any(ko):
            print(row["step"], ko, [s["prizes_taken"] for s in seats])
PY
```

## Find the first divergence

At setup and after each `step` the engine audits card IDs and quantities per seat across decks, hands, Prizes, discard piles, Evolution stacks, Energy, Tools and Stadiums. It checks phase and legal actions. A mismatch returns a nonzero exit code.

Replay reconstructs the game from the header and recomputes the policy choice. On matching indices, it applies the move and compares the whole row, including action and resulting observation digests. Hidden deck order or random-stream differences can remain undetected until they affect an observation.

- `header: mismatch at record.catalog_digest` indicates a changed pool. Restore matching code, dependencies and data.
- `step 12: index mismatch` means the twelfth choice differs. Check policies, random streams and action ordering.
- `step 12: mismatch at record.public.seats[1].drawn` identifies seat 1's draw count. Check resolution and turn transitions.
- Missing, extra, reordered or invalid rows and missing endings fail. Whitespace and key order are immaterial.

The 64-bit FNV-1a digests used for card revisions detect accidental changes and version drift. They provide no cryptographic authentication. Anyone able to rewrite an entire log can produce consistent digests.
