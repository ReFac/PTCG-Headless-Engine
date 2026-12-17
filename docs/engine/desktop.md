# GPUI desktop client

**English** · [简体中文](desktop.zh-CN.md) · [All guides](../README.md)

Launch the [desktop client](../../gui/) from the repository root. Change the interface language in Settings. The card pool selector independently controls the Standard format, card text and deck lists.

```sh
./scripts/gui.sh
```

The desktop has its own Cargo manifest and lockfile. It shares [deck editing, battle and replay logic](../../src/client/) with the [headless client](local-client.md). The first build downloads dependencies. Later games use local card data. Building and testing the headless engine requires no GPUI.

- **Windows x64** — Open `ptcg-desktop.exe` from a portable build or run `.\scripts\gui.cmd` from the root. See [Windows setup](../windows.md).
- **Linux** — Install stable Rust, a C linker, pkg-config, Fontconfig, XKB, XCB, Chinese fonts and a working Vulkan driver. Use X11 or Wayland. The following packages cover Debian and Ubuntu development libraries. Choose the Vulkan driver for your GPU.
- **macOS** — Use stable Rust, Xcode Command Line Tools and a Metal-capable device. The client compiles shaders at runtime.

```sh
sudo apt install build-essential pkg-config libfontconfig1-dev libxkbcommon-dev libxkbcommon-x11-dev libxcb1-dev libwayland-dev libasound2-dev fonts-noto-cjk
```

Hover to inspect an enlarged face, including Energy and Tools attached to a Pokémon. Choose sleeves in the Mod manager. The result animation shows the outcome when a match ends.

## Local settings

Choose a coin or die, toggle motion and adjust the master and effects volumes. The client stores preferences in `mods/desktop.json`. Mix card art, sleeves, interface themes and playmats. For a custom theme, try `{"panel":"#0d3033","teal":"#55f3bf"}` in `theme.json`.

Call heads or tails at the start. Spectators can follow the active seat or lock either camera.

Use Settings to edit your nickname, toggle full screen and select resolution, texture quality and frame rate. Card manager lets you search and locate files.

Open Recordings to play, locate or delete replays. Direct matches save each player’s own view automatically. Enable auto-save separately for solo matches and computer matches. Keep `recordings/` and the matching catalog version to replay a game.

Browse cards by set in Card manager. In Settings → BGM, open the folder, add an MP3, WAV, FLAC or OGG Vorbis file, then refresh and select a track. Graphics settings can show frame rate, plus latency in direct matches.

In Mod manager → Sleeves, select P1 or P2 before choosing a design. P1 is your seat and P2 your opponent in a direct match. Sleeves follow each computer as the spectator camera changes. Each format keeps separate strategies for Computer, Computer I and Computer II.

Choose 0.5×, 1×, 2×, 5× or 10× in local matches and replays. Rematch keeps the last speed and rolls a new seed. Speed has no effect on the live network clock. During a match use Settings → Recordings → Save this match to include all earlier steps and keep recording. The red Leave button in the upper right asks for confirmation.

## Choose decks

In 对战中心 (Battle Center), 01 is on the left and 02 on the right. Cycle with the arrows or search by name with 更换卡组 (Change deck). Click a card or 牌表 (Deck list) to inspect the list. Covers prioritize Pokémon mentioned in the deck name and draw other display cards from the actual list. This display order is independent of shuffling, opening hands and draws.

Choose Player VS Computer, Computer VS Computer or [Player VS Player](pair.md). Each player chooses their left-hand deck in a direct match.

Click a computer’s strategy button to select Greedy or Random, then click Start.

## Inspect cards

Switch between 卡面 (Card view) and 列表 (List) in the deck list or editor. Cards, backs, hand cards and empty slots use the [physical 63∶88 ratio](https://dayonetcg.com/guides/card-sizes-and-sleeve-sizes/). Color indicates type or Trainer subtype. The launcher creates or updates [local SVGs](../cards/art.md) by region and number. Thumbnails and SVGs share original geometric patterns, colors, stripes and highlights.

Choose 换图 (Change print) in the list or editor's right panel for one or all copies of a printing. Alternatives must be legal in the same language and format with identical rules. Players can select different prints of the same deck. Setup changes apply to that side for this game. To keep them, choose 编辑 (Edit) and save.

Click a card in the list or on the board to enlarge it. Esc backs out one level or cancels a drag. Pokémon show stage, name, HP and type at the top, Abilities, costs, attacks and damage in the scrollable center, and Weakness, Resistance, Retreat Cost and number below. The table shows current HP and status by the Active Pokémon. The enlarged view shows printed values.

Enable local faces in the Mod manager. Missing printings keep their generated art. See [the folder layout](../cards/art.md).

## Play and spectate

The layout follows [page 7 of the rulebook](https://www.pokemon.com/static-assets/content-assets/cms2/pdf/trading-card-game/rulebook/ssp_rulebook_en.pdf#page=7). Cyan 01 sits below coral 02. Active Pokémon face across the center with Benches behind them. Player 01's Prizes sit on the left, deck and discard on the right. Player 02's layout mirrors it. All names face the reader. The Stadium is left of center. Inspect each half of a two-card Stadium separately.

Bench size follows card effects. When the Active Spot empties, Benched cards stay put until promotion. Click the Energy and Tool strip beside the Active or below a Benched Pokémon to inspect attachments. Hover to raise an overlapping hand card, scroll, or click 查看全部 (Show all). Space permitting, the opponent's hand shows up to ten backs plus the actual count.

1. Choose CN or EN. CN offers four starter decks and EN offers two. Random deck draws from the regional top 32 and hides the result until play begins.
2. In Player VS Computer you control 01. Legal actions appear on the right. Click the discard pile, face-up Prizes or search button to inspect cards. 公开 (Revealed) shows cards exposed during mulligans, searches and other effects.
3. In Computer VS Computer choose greedy or random independently. Keep decks, policies, seed and actions fixed to reproduce a match.
4. 全宽牌桌 (Full width) hides the sidebar. 显示侧栏 (Show sidebar) restores it without pausing. Pause, step or change speed to inspect decisions. Click a progress segment or log entry to jump to the resulting position. 上一步 (Previous) shows the options before that action. 回到现场 (Live) returns to play. Click 播放 (Play) to resume bot turns.

Animations show deals, draws, plays, attacks and Knock Outs. Net damage appears above the card. Knocked Out cards shatter in place and simultaneous Knock Outs leave together. Opposing draws show card backs only. Toggle 动效开 or 动效关 at the top right. The default respects the system's reduced-motion preference.

Playback speed affects animations. Forward steps and forward replay animate. Previous, jumps and returning live show the target immediately. Animations do not affect state, randomness or bot timers.

A solo replay keeps your perspective and hides private opposing hands and choices. Changing the spectator camera only changes the information on screen.

Each bot has ten seconds per turn by default. Timeouts resolve required choices before ending the turn and appear in the log. Pauses and human thinking do not count. See [timeout settings](ai-timeout.md).

## Drag cards

During your turn, drag a cyan-highlighted card. Legal destinations have green borders that turn gold on hover. Release to play. Esc or dropping outside cancels. A click still opens details.

| Drag | Drop |
| --- | --- |
| Basic Pokémon | Empty Active Spot during setup or any highlighted Bench vacancy. Bench order follows entry order. |
| Evolution, Energy or Tool | An eligible Pokémon you control |
| Trainer | Indicated friendly or opposing card, discard pile or central 松开使用 (Release to play) area |
| Stadium | Stadium slot left of center. Drag either half for a pair. |
| Your Active Pokémon | Opposing Active to attack or one of your Benched Pokémon to retreat |
| Your Benched Pokémon | Your Active Spot to promote, or the indicated target or center for an Ability |
| Search choice with a thumbnail on the right | Hand, Bench or specified target, depending on the effect |
| Prize to claim | Your hand. Drag multiple selections one at a time. They move together after confirmation. |

If several attacks, payments or effects share a destination, choose from the dialog or close it to cancel. Use the right-hand action list for confirmations and actions without drop targets. You cannot drag to play during spectating, review or an opponent's decision.

## Build and search decks

- Open 卡组管理 (Deck Manager) and create a deck or start from an existing one. Save built-in lists as copies. Search deck names on the left. In the center use multiple keywords for Chinese or English names, print numbers, attacks or effect text. Combine category and type filters.
- Drag from the center to the right to add one card, or back to remove it. Both views support dragging and plus/minus buttons. A red destination means the count would exceed a limit. The deck stays unchanged.
- Group by category, type or set on the right. Grouping keeps the deck and shuffle order intact. Alternate prints appear separately, sorted by their own set and number.
- Saving runs [deck validation](rules.md). Assign the saved list with 设为左侧卡组 (Use on left) or 设为右侧卡组 (Use on right), or switch in Battle Center. Overwriting a custom list requires confirmation.
- Files in `decks/custom/zh-CN/` and `decks/custom/en/` map language-prefixed printing IDs to counts. The CLI can load them directly. Git ignores them by default.

## Development checks

Install desktop development libraries first. Automated tests do not open a window.

```sh
cargo fmt --manifest-path gui/Cargo.toml --check
cargo clippy --locked --manifest-path gui/Cargo.toml --all-targets -- -D warnings
cargo test --locked --manifest-path gui/Cargo.toml
```
