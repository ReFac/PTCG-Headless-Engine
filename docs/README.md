# Project guide

**English** · [简体中文](README.zh-CN.md)

[Project home](../README.md) · [Getting started](getting-started.md) · [Card sets](../data/sets/README.md) · [JSONL API](engine/api.md)

## Find a guide

| Task | Documentation | Related files |
|---|---|---|
| Run matches or change the format | [Rules](engine/rules.md) · [Environment](engine/environment.md) | [Decks](../decks/) · [Configurations](../configs/) |
| Host a match and verify the recording | [Pairing and export](engine/pair.md) | [Server](../net/) · [Launcher](../scripts/server.sh) |
| Build and package on macOS | [macOS guide](macos.md) | [Packaging script](../scripts/package_macos.py) |
| Build and package on Windows x64 | [Windows guide](windows.md) | [Native checks](../scripts/check.cmd) · [Portable package](../scripts/package_windows.py) |
| Play, spectate or build decks | [Desktop client](engine/desktop.md) | [Launcher](../scripts/gui.sh) · [GPUI source](../gui/src/) |
| Edit decks, switch prints and review games without a GUI | [Local JSONL client](engine/local-client.md) | [Shared logic](../src/client/) · [CLI](../src/bin/local-client.rs) |
| Generate artwork for each printing | [Card images](cards/art.md) | [Headless generator](../src/bin/card-images.rs) |
| Set a bot's turn deadline | [Timeouts](engine/ai-timeout.md) | [Client](../src/client/) |
| Look up a printing and its first legal date | [Bilingual catalog](cards/catalog.md) | [Sets](../data/sets/README.md) · [Releases](../data/releases/) |
| Update card data | [Chinese pool](cards/cn.md) · [English pool](cards/en.md) · [Chinese dates](cards/releases-cn.md) · [English dates](cards/releases-en.md) | [Chinese importer](../tools/cn_cards.py) · [English importer](../tools/en.py) · [Catalog builder](../tools/catalog.py) |
| Check card effects and coverage | [Effects](cards/effects.md) · [Classification](cards/classify.md) · [Pool changes](cards/pool_delta.md) | [Effect tables](../data/effects/) · [Baselines](../data/baselines/) · [Reports](../reports/cards/) |
| Reproduce a match or investigate a ruling | [Step API](engine/api.md) · [Replay](engine/trace.md) | [Example trace](../reports/engine/trace.jsonl) · [Regression notes](../reports/engine/rules-validation.md) |
| Compare tournament decks | [Event archive](events/decks.md) | [Las Vegas](../decks/en-event/) · [Fuzhou](../decks/fuzhou/) · [Other registrations](../data/events/) |
| Analyze tournament lists | [Fuzhou Open](events/recent.md) · [Opening hands and Prizes](events/openings.md) | [Submissions](../data/recent/) · [Playable decks](../decks/fuzhou/) · [Statistics](../reports/fuzhou/) |

## Read the code

- Follow a match from the [command line](../src/main.rs) to [state and legal actions](../src/game.rs), [setup](../src/game/setup.rs), [Pokémon Checkup](../src/game/checkup.rs) and [Knock Outs and Prize cards](../src/game/knockout.rs).
- The engine [loads both regions](../src/library.rs), [merges set files](../src/library/sets.rs) and [compiles cards](../src/cards.rs). Look up individual effects under [Abilities](../src/game/abilities/), [attacks](../src/game/techniques/), [Items](../src/game/items/) and [Pokémon Tools](../src/game/equipment.rs).
- [Scenario tests](../src/game/tests/) check internal state. [Rust integration tests](../tests/) cover the command line and card pools. [Python tests](../tests/python/) cover data processing and analysis.

## Run checks locally

Use stable Rust with Clippy and rustfmt, and Python 3.10 or later. Run from the repository root on Linux or macOS.

```sh
rustup component add clippy rustfmt
python3 -m venv .venv
. .venv/bin/activate
python3 -m pip install -r tools/requirements.txt
./scripts/check.sh
```

The [check script](../scripts/check.sh) builds the engine, verifies the catalog and replay, and runs Rust stress tests, Python tests and two-player tests. The [desktop client](engine/desktop.md) has separate dependencies. Test it with `cargo test --locked --manifest-path gui/Cargo.toml`.
