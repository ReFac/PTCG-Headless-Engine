# PTCG Headless Engine

**English** · [简体中文](README.zh-CN.md)

A Pokémon Trading Card Game (PTCG) battle engine written in Rust. **No GUI required.** Run offline matches from the terminal, compare decks across batches of games, or control each move from a script.

Supports Linux, [macOS](docs/macos.md) and [Windows x64](docs/windows.md).

## Features

- **Batch simulations** — Run games in parallel across CPU cores and get a JSON summary of wins, draws and turn counts.
- **Cards and decks** — Validate your own decks against the bundled English and Simplified Chinese card pools or play with [tournament lists](docs/events/decks.md).
- **Scripting** — Use the [JSONL API](docs/engine/api.md) to inspect the current game state, list legal actions and play one move at a time.
- **Multiplayer and replays** — Connect [two players directly](docs/engine/pair.md), save match records and [replay each move](docs/engine/trace.md).

Use the [optional desktop client](docs/engine/desktop.md) to build decks by dragging cards, play against the computer or watch a match.

[Getting started](docs/getting-started.md) · [Card sets](data/sets/README.md) · [Rules](docs/engine/rules.md) · [All guides](docs/README.md)

This is an unofficial project.
