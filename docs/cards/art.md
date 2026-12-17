# Generate card images by print ID

**English** · [简体中文](art.zh-CN.md) · [All guides](../README.md)

Each printing gets a separate SVG with a 63∶88 aspect ratio. Images use local card text, errata, numbers and original geometric patterns. Generation requires no display or network. The engine reads the catalog directly, so images have no effect on legality or gameplay.

Run from the repository root. After changing set data, [rebuild the printing index](catalog.md) first.

```sh
cargo run --locked --bin card-images
cargo run --locked --bin card-images -- --check
```

The first command writes only new or changed images and indexes. The second recalculates each file and checks for missing, duplicate, extra or stale images without writing. Both preserve and report unregistered SVGs. Keep your own drawings outside the output directory.

## Files and indexes

| Region | Print ID | Path relative to the repository |
|---|---|---|
| Simplified Chinese | CSV9.5C-023 | `data/art/zh-CN/CSV9.5C/CSV9.5C-023.svg` |
| English | JTG-30 | `data/art/en/JTG/JTG-30.svg` |

Each `data/art/<region>/index.jsonl` uses natural set and number order. Rows include `region`, `set_code`, `number`, `official_id`, source `id`, rules `record`, `path` and a 64-bit FNV-1a `checksum`. Identifiers retain leading zeros, case and internal hyphens. Promos without printed numbers use `number_kind=unprinted` and letter-coded Energy uses `number_kind=energy_code`. Identical IDs in different languages stay separate.

Rebuild `data/art/` locally. Git excludes it. Images include archived prints, while deck building follows the current regional environment. The headless generator and GPUI share color and pattern seeds from `cardlab::card_art`. GPUI adapts the layout to available space.

## Local art packs

Open the card art folder in the Mod manager. Use `mods/card-art/pack/region/set/print-id.png`, for example `mods/card-art/MyPack/en/JTG/JTG-30.png`. The Chinese region key is `zh-CN`. Refresh and enable the pack. Missing printings keep their generated faces. Use images you have permission to use.

Place each sleeve in `mods/card-backs/name/back.png`. PNG, WebP, JPG and JPEG work best in a portrait 63∶88 ratio.

Put interface colors in `mods/ui-themes/name/theme.json` and playmat pictures in `mods/playmats/name/background.png`. Refresh the corresponding tab after copying files.
