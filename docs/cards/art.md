# 桌面卡图 Mod 与原版卡面

## 独立切换卡背

打开「Mod 管理器」→「卡背」，可以选择英文 NOVA、蓝白罗盘 Navy Compass 或原版双色卡背。点击「打开目录」，放入 `我的卡背/back.png`，再点「刷新」并选择。可用 PNG、WebP、JPG 或 JPEG，推荐竖版 63∶88。选择写入个人目录的 `mods/card-backs/active.txt`，独立于正面卡图。详见[卡背示例与来源](../../mods/card-backs/README.md)。

## 安装与切换本地卡图

在[桌面端](../engine/desktop.md)右上角点击「Mod 管理器」→「卡面」→「打开目录」。把一个卡图包放入 `mods/card-art/`，点击「刷新」，再点击包名。桌面端会显示该包匹配当前环境的张数。切换卡牌环境时沿用同一个包。调整界面语言不影响卡图。选择「原版卡面」即可关闭，原图无需还原或重新生成。

每个包是一个独立目录。第一层目录名就是界面中的包名，之后依次是语言、发行弹和完整印刷编号。

```text
mods/card-art/
├── active.txt
└── 我的卡图/
    ├── zh-CN/
    │   └── CSV9.5C/
    │       └── CSV9.5C-023.png
    └── en/
        └── JTG/
            └── JTG-30.webp
```

- 一个包可只放一张卡或某几弹。文件名使用下方索引的 `official_id`，保留前导零、大小写、连字符和小数点。相同编号有多种格式时，依次优先 PNG、WebP、JPG、JPEG。
- 一次启用一个包。缺图、文件损坏或所选包不存在时，显示原版卡面。新增、替换或移走文件后点击「刷新」重新加载。选择保存在本机的 `active.txt`，随包迁移时只需复制包目录。
- 在单卡详情中点击「看卡文」可查看卡库中的文字和勘误。「换图」选择同卡的其他印刷版本，卡图 Mod 仅改变该版本在本机的显示。卡组、联机、录像、无头客户端的路径和规则不受影响。
- 本地卡图包和配置不提交到 Git，也不随便携版分发。桌面端只读本地图片，不执行包内脚本。

### 从本地图库构建独立包

若已有带 `index.jsonl` 的本地图库，可选用[导入工具](../../tools/install_card_art.py)。每行需要 `region`、`set_code`、`official_id`、相对图库的 `path` 和文件的 `sha256`。工具会核对校验值，将 AVIF 按原分辨率转为 PNG，其他支持的图片原样复制。源文件不变。导入 AVIF 需要支持该解码器的 Pillow，直接使用已安装的包无需 Python。

```sh
python -m pip install "Pillow>=12,<13"
python tools/install_card_art.py --source data/art/scans --name 标准赛实卡 --activate
```

同名包已存在时导入会停止。更新时可以换一个包名，验证后再移除旧包。省略 `--activate` 会保留当前选择。导入完成后重启桌面端，或在「Mod 管理器」里点击「刷新」。

## 按印刷编号生成原版卡面

每个印刷版本对应一个独立 SVG 文件。卡面使用本地卡文、勘误、数字和原创几何图案，宽高比为 63∶88。命令无需桌面环境或网络。对战和训练直接读取卡库，生成的图像不影响卡牌合法性和效果。

在项目根目录执行以下命令。更新分弹数据后，应先按[卡库说明](catalog.md)重建印刷索引。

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
