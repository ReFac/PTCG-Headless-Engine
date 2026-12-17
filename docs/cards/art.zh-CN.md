# 按印刷编号生成卡面

[English](art.md) · **简体中文** · [文档目录](../README.zh-CN.md)

每个印刷版本对应一个独立 SVG 文件。卡面使用本地卡文、勘误、数字和原创几何图案，宽高比为 63∶88。命令无需桌面环境或网络。对战直接读取卡库，生成的图像不影响卡牌合法性和效果。

在项目根目录执行以下命令。更新分弹数据后，应先按[卡库说明](catalog.zh-CN.md)重建印刷索引。

```sh
cargo run --locked --bin card-images
cargo run --locked --bin card-images -- --check
```

第一条命令只写入新增或发生变化的卡面及索引。第二条命令逐一重新计算并比较文件内容，检查缺失、重复、多余或过期的卡图，不写文件。两条命令均会保留目录中未登记的 SVG 并报告路径。请将自行绘制的文件另存到生成目录以外。

## 文件与索引

| 语言 | 印刷标识 | 相对项目根目录的路径 |
| --- | --- | --- |
| 简中 | CSV9.5C-023 | `data/art/zh-CN/CSV9.5C/CSV9.5C-023.svg` |
| 英文 | JTG-30 | `data/art/en/JTG/JTG-30.svg` |

每个地区的 `data/art/<region>/index.jsonl` 按系列和编号自然排序。每行含 `region`、`set_code`、`number`、`official_id`、来源编号 `id`、规则记录 `record`、`path` 及 FNV-1a 64 位校验值 `checksum`。编号保留前导零、大小写及系列中的连字符。对于没有印刷数字的特典或字母能量代码，分别用 `number_kind=unprinted` 和 `number_kind=energy_code` 标注来源中的替代标识。跨语言即便编号相同，也分开保存。

`data/art/` 可本地重建，不提交到 Git。目录涵盖印刷索引中的存档版本。组牌时仍以当前地区和环境允许的编号为准。无头生成器与 GPUI 共用 `cardlab::card_art` 的颜色和图案种子，GPUI 会根据可用空间重新排版。

## 本机卡图包

在「Mod 管理器」打开卡面目录。图片按 `mods/card-art/包名/地区/发行弹/印刷编号.png` 存放，例如 `mods/card-art/自用/zh-CN/CSV9.5C/CSV9.5C-023.png`。英文卡图使用 `en`。刷新并启用包后，未匹配的印刷版本仍显示原版。只使用你有权使用的图片。

卡背放在 `mods/card-backs/款式名/back.png`。支持 PNG、WebP、JPG、JPEG，建议使用 63∶88 竖图。

界面配色文件放在 `mods/ui-themes/主题名/theme.json`，对战背景放在 `mods/playmats/背景名/background.png`。添加后在对应页面刷新。
