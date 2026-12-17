# Build the desktop client on macOS

**English** · [简体中文](macos.zh-CN.md) · [All guides](README.md)

The installer targets Apple Silicon (arm64) only. Use `./scripts/gui.sh` in the project root to run the [desktop client](engine/desktop.md) directly. To build a local installer, install Rust, Xcode Command Line Tools and Python 3.11 or newer.

```sh
rustup target add aarch64-apple-darwin
python3 scripts/package_macos.py
```

The installer and its SHA-256 checksum appear in `dist/`. In that directory run `shasum -a 256 -c PTCG-headless-0.1.5-macOS-AppleSilicon.pkg.sha256` to verify the file. The installer targets Applications on macOS 14 or later. The app uses an ad hoc signature. The package is unsigned and has no Apple notarization.

The script copies the card pools, preset decks, icon and guides. Back up `~/Library/Application Support/PTCG/` to keep personal files, including decks in `decks/custom` and local art in `mods/card-art`. This repository excludes Mod packs and model weights.

Select local faces and sleeves in the Mod manager. See the [art guide](cards/art.md) for file paths.

Change the interface language, volume and motion in Settings. The client saves preferences in `mods/desktop.json` in your personal folder.

Open Settings → Recordings to manage local replays in `recordings/`.

Allow local network access to find LAN rooms. See [multiplayer](engine/pair.md) for connection steps.

Rematches remember the previous playback speed, up to 10×.
