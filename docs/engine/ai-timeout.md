# Local bot turn timeouts

**English** · [简体中文](ai-timeout.zh-CN.md) · [All guides](../README.md)

Each seat has **10 seconds per turn** by default, shared across all its decisions. Setup counts as turn 0. Human thinking, pauses, replay and animations do not use this budget. Match clocks and concessions have separate interfaces.

## Configuration

Set `PTCG_AI_TIMEOUT_MS` in milliseconds. These commands allow each seat three seconds per turn.

```sh
PTCG_AI_TIMEOUT_MS=3000 ./scripts/gui.sh
PTCG_AI_TIMEOUT_MS=3000 cargo run --release -- run en decks/en-fire.json decks/en-water.json 1 42
```

Set it to `0` to force timeouts in tests. Missing or invalid unsigned values use the default. Each match reads the setting when creating its watchdog. It applies to all local bots, including batch and single-player games. Programs submitting moves over stdin manage their own deadlines.

## After a timeout

- In the main phase the engine ends the turn, including end effects, Pokémon Checkup, Knock Outs and promotion.
- During searches and unresolved effects it declines optional choices and takes the first legal mandatory choice. Costs already paid stand.
- Setup finishes required placements automatically and handles hands without a Basic under the mulligan rules.
- On another player's turn, only required bot choices are completed. The human or external client immediately regains control when needed.
- The step limit still applies. An unexpected state without legal moves ends with `judge_required`.

`Game::ai_timeouts()` counts automatic interventions per seat, including setup and required off-turn decisions. After a timeout, `run`, `batch`, `learner_reset`, `player_reset` and subsequent observations include `ai_timeouts`. Check this count when comparing outcomes.

## Custom policies

Create a `cardlab::policy::Watchdog` per game. Use `step` for built-in policies or `choose` and `choose_with` for manual handling. Call `Game::step(index)` on `Some(index)` and `Game::timeout_ai_turn()` on `None`. Use `Watchdog::with_budget` for a custom limit.

Workers receive a copy of the seat's visible observation, shared read-only cards and an independent random stream. Late, illegal or panicking decisions lose their result and random-stream changes. A seat with an outstanding task receives no duplicate job. The pool allows up to 16 threads and 64 queued jobs. A full queue triggers immediate timeout handling.

A timeout stops waiting and advances play. Rust cannot safely kill an arbitrary thread. A blocked callback occupies a worker until it returns or the process exits. Run third-party policies in separate processes if you need to terminate them forcibly.
