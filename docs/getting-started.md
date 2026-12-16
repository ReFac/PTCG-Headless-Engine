# Getting started

**English** · [简体中文](getting-started.zh-CN.md) · [All guides](README.md)

On Windows x64, see [Windows setup](windows.md). Extract the portable build and launch `ptcg-desktop.exe`, or run `.\scripts\gui.cmd` from a source checkout with MSVC Rust and the Windows SDK.

## Build from source

Install stable Rust with [rustup](https://rustup.rs/). On macOS, install the Xcode Command Line Tools with `xcode-select --install` if needed. On Linux, make sure a C linker is available. If you do not have a local copy, clone the repository with Git.

```sh
git clone https://github.com/ReFac/PTCG-Headless-Engine.git
cd PTCG-Headless-Engine
```

From the repository root, build the engine and run one local match with the first two Masters lists from Las Vegas.

```sh
cargo build --release --locked
./target/release/ptcg-headless run en decks/en-event/01.json decks/en-event/02.json 1 42
```

The last two arguments set the number of games and the starting seed. The command prints one JSON summary. Use `--help` to list commands. The engine reads the bundled card data and runs offline. If you move the executable away from the project, set `PTCG_HEADLESS_ROOT` to the project directory. Deck paths remain relative to the working directory.

## Batch matches

Use `check` to validate a deck, then pass both deck paths to `run` in seat order. Use the same region for both. For example, compare the first two Las Vegas lists with identical decision rules.

```sh
./target/release/ptcg-headless check en decks/en-event/01.json
./target/release/ptcg-headless run en decks/en-event/01.json decks/en-event/02.json 8 42 greedy greedy
```

Here `8` sets the batch size and `42` starts the seed sequence. Each new game increments the seed. The last two arguments choose each seat's moves, either `greedy` (default) or `random`. The engine uses up to 16 parallel games depending on available CPU resources.

| JSON field | Interpretation |
|---|---|
| `games`, `wins`, `draws` | Total games, wins in deck order and draws |
| `turns`, `steps` | Total turns and decisions across the batch |
| `truncated`, `ai_timeouts` | Games stopped at the step limit and optional per-seat [timeout counts](engine/ai-timeout.md) |

To use Chinese lists, change the region to `zh-CN` and use decks from `decks/fuzhou/`. See [tournament decks](events/decks.md) for both regions. For a fair comparison keep the seed range and policies fixed, then repeat with seats swapped.

## Other ways to play

On Linux or macOS, run `./scripts/gui.sh` for the optional [desktop client](engine/desktop.md) or `./scripts/server.sh --help` for [headless multiplayer](engine/pair.md).

[API](engine/api.md) · [Rules](engine/rules.md) · [Card catalog](cards/catalog.md) · [Replay](engine/trace.md)
