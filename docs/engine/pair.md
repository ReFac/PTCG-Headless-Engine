# Two-player matches and recordings

**English** · [简体中文](pair.zh-CN.md) · [All guides](../README.md)

## Play directly between computers

Use matching project versions. Run `./scripts/gui.sh` on Linux or macOS, or `.\scripts\gui.cmd` or the portable `ptcg-desktop.exe` on Windows. In 对战中心 (Battle Center), select the same Chinese or English Standard environment and choose 双人联机 (Multiplayer). Each player chooses the left deck independently. Printings can differ.

1. The host clicks 创建对局 (Create match), then 复制配对码 (Copy code), and sends the code privately.
2. The guest clicks 粘贴 (Paste) and 加入对局 (Join). The server checks catalog version, language and both 60-card decks before starting automatically.
3. Each player controls the cards at the bottom by clicking or dragging. Only the acting player can submit a move. Either can concede or review their own history. During review, updates continue to arrive. Return to the live frame to play.

**Play only with a trusted host.** Both players see a recording notice. The server shuffles and resolves the match. It has the decks, seed and actions needed to reconstruct every hand. Each client receives only its own view, but a server on the host's computer still knows the entire game. Keep the code private. Anyone with the address and entry key it contains can claim that seat.

Codes expire after ten minutes. A claimed seat cannot be reused. The listener closes when both players join. Connections use TCP and [Noise NNpsk0](https://noiseprotocol.org/noise.html#pre-shared-symmetric-keys) with independent random keys per seat. The handshake precedes deck and state exchange. No account or central matchmaking service is required.

Set your nickname in Settings. Both players save their own view in `recordings/`. Use Recordings for playback. Hosts can also open complete, verified games in Host journals.

## Network setup

The desktop host selects a local address and temporary port. A shared LAN or existing virtual LAN works best. Both players must reach the advertised address over TCP. There is no automatic NAT traversal, relay, reconnect or cloud save.

On [Windows](../windows.md) replace `./scripts/server.sh` with `.\scripts\server.cmd` in a checkout or `.\ptcg-server.exe` in the portable build.

For multiple interfaces, port forwarding or two separate clients, run a standalone server on a computer both players can reach. Run this from the repository root. Each process hosts one match.

```sh
./scripts/server.sh serve zh-CN --listen 0.0.0.0:48960
```

The server prints one JSON line. Send `codes[0]` and `codes[1]` privately to their respective players. Both select Join in the desktop client. Replace `zh-CN` with `en` for English. Keep stdout out of public logs.

- `--listen` sets the local address and port. The default uses all IPv4 interfaces and an OS-assigned port. Use `127.0.0.1:0` for single-machine testing.
- `--advertise` sets the reachable IP and port in the code. IPv4 and bracketed IPv6 are supported. Configure any forwarding separately.
- `--records` selects the private log directory. The default, `recordings/` under the project root, is ignored by Git.
- Build the server alone with `cargo build --locked --release --manifest-path net/Cargo.toml`. It produces `net/target/release/ptcg-server`. Set `PTCG_HEADLESS_ROOT` to the repository root when running elsewhere.

## Headless clients

`host` starts a local server and player and prints a guest code. `join` reads the code from the first line of stdin and can connect to desktop, CLI or standalone hosts. Run the commands in separate terminals.

```sh
./scripts/server.sh host zh-CN decks/fuzhou/01.json
./scripts/server.sh join zh-CN decks/fuzhou/02.json
```

Clients emit JSONL events. On `type=frame`, read the revision from `state.revision` and your available actions from `state.frame.labels`. Both clients show the local player as seat 0. Submit the latest revision and a zero-based action index, for example `{"revision":0,"action":0}`. Concede explicitly with a request such as `{"revision":12,"concede":true}`. Wait for the next frame after each submission. Stale, unauthorized or out-of-range inputs leave the state unchanged. Closing stdin or disconnecting aborts play.

## Verify and export decisions

The host appends to `recordings/pair-<match-id>.jsonl`. Each journal records the catalog fingerprint, decks, seed, original seats, phases, choices, actions and final rewards. It omits codes and uses mode 0600 on Unix. Completed games end with `end`, detected disconnects with `abort`. Killing the process can leave a partial journal.

Replace the example input with a finished recording. The destination must be new.

```sh
./scripts/server.sh export recordings/pair-EXAMPLE.jsonl recordings/decisions.jsonl
```

Export replays the original seed under two-player rules and verifies the catalog, legal moves, observation digests and result. It rejects interrupted, truncated, unfinished, damaged or mismatched recordings. A concession preserves the result and earlier decisions without adding a move. Conceding before any decision yields an empty file.

| JSONL fields | Meaning |
| --- | --- |
| `observation` | Acting player's view and legal actions, with original engine seat numbers |
| `action_index`, `action` | Selected move, satisfying `observation.actions[action_index] == action` |
| `reward`, `terminal_reason` | Final reward from the acting player's perspective and end reason |
| `match_id`, `revision`, `seat` | Game, pre-action revision and original seat |
| `region`, `catalog_sha256` | Region and catalog fingerprint |

**Keep exports private too.** They omit the seed and full lists, but successive rows contain each player's visible hand. Do not send the full export to the opponent or upload it to a public repository.
