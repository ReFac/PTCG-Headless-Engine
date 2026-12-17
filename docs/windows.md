# PTCG Headless Engine · Windows x64

**English** · [简体中文](windows.zh-CN.md) · [All guides](README.md)

Extract the entire portable ZIP to a writable folder and double-click **ptcg-desktop.exe**. Keep the executables with the data and decks folders. The archive includes the headless engine, server, bilingual desktop client, both card pools and sample decks. Running it requires neither Rust nor Python.

To use local artwork, put your card pack in `mods/card-art` and refresh the list in the desktop client.

Use `mods/card-backs/name/back.png` for a custom sleeve.

Choose a language and adjust audio in Settings. Back up your `mods` folder before upgrading.

## Use the portable build

Use 64-bit Windows 10 22H2 or Windows 11. The desktop uses Direct3D 11 and DirectWrite, preferring Microsoft YaHei. If characters appear as boxes, install the Simplified Chinese supplemental fonts in Windows language settings. The CLI and server work without opening a window.

- Select a region and deck in 对战中心 (Battle Center). Decks saved in 卡组管理 (Deck Manager) go to `decks\custom`.
- Choose 双人联机 (Multiplayer). One player hosts and shares the code privately. Both players need the same Standard region and a direct TCP route. If needed, allow inbound connections for the app only on trusted networks. Automatic NAT traversal and reconnection are unavailable.
- The host records both players' actions in `recordings`. Get both players' consent. Share a code only with the intended player because it carries the address and entry key. See the [pairing guide](engine/pair.md) for networking and recording fields.
- Keep `recordings` and `decks\custom` when upgrading. To verify older matches, retain the corresponding rules and card data.

Open PowerShell in the extracted directory. These commands play a Chinese game, play an English game and start a standalone Chinese server, respectively.

```powershell
.\ptcg-headless.exe run zh-CN decks\fuzhou\01.json decks\fuzhou\02.json 1 42
.\ptcg-headless.exe run en decks\en-event\01.json decks\en-event\02.json 1 42
.\ptcg-server.exe serve zh-CN --listen 0.0.0.0:48960
```

The server prints a different code for each player. To verify and export a finished game, substitute the actual recording name. Choose an output file that does not exist.

```powershell
.\ptcg-server.exe export .\recordings\pair-EXAMPLE.jsonl .\recordings\decisions.jsonl
```

`local-client.exe` and `cardlab.exe` provide JSONL interfaces. The desktop draws cards locally. To generate separate SVG files in `data\art`, run `.\card-images.exe`.

## Build from source

Install [stable Rust for MSVC](https://rust-lang.github.io/rustup/installation/windows-msvc.html). In Visual Studio Installer select Desktop development with C++, the x64 MSVC tools and the Windows 10 or 11 SDK. GPUI needs the SDK's `fxc.exe`. If detection fails, set `GPUI_FXC_PATH` to its full path. Native builds require no Wine, MinGW or Unix shell.

In PowerShell at the repository root, the first command launches the desktop and the second starts a headless server.

```powershell
.\scripts\gui.cmd
.\scripts\server.cmd serve zh-CN --listen 127.0.0.1:48960
```

For headless play alone, build just the engine. You can skip GPUI and image generation.

```powershell
cargo build --release --locked --bin ptcg-headless
.\target\release\ptcg-headless.exe run zh-CN decks\fuzhou\01.json decks\fuzhou\02.json 8 42
```

## Check and package

Full checks also require Python 3.10 or later. The following commands build the CLI, desktop and server, verify card data and run the tests. The packager writes binaries, card pools, decks and guides to `target\PTCG-headless-windows-x64.zip`, then checks that the extracted package runs independently.

```powershell
rustup component add rustfmt clippy
python -m pip install -r tools\requirements.txt
.\scripts\check.cmd
```
