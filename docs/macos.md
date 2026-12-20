# PTCG-headless · macOS 安装版

适用于Apple 芯片 Mac（arm64）。最低系统版本为 macOS 14。双击 `PTCG-headless-0.1.8-macOS-AppleSilicon.pkg`，按安装器提示安装后，在「应用程序」打开 PTCG-headless。建议准备 3 GB 可用空间。运行时不需要 Rust、Python 或联网下载资源。

本地构建的应用采用临时签名。安装包没有 Apple Developer ID 签名，也未经过 Apple 公证。系统可能提示无法验证开发者。安装前可在安装包所在目录执行 `shasum -a 256 -c PTCG-headless-0.1.8-macOS-AppleSilicon.pkg.sha256` 核对文件。

## 0.1.8 更新内容

- 新增「CN 20.0」（对战地铁 20.0 · 超群划空，2,775 张卡）环境作为默认卡池，并附带 125 套 20.0 社区套牌（36 个原型分组）。
- 卡组管理与对战选牌支持按分类筛选与分组浏览，并支持为自定义卡组指定分组（保存于 `decks/custom/groups.json`）。
- 更换为 `20.0官方卡图` 独立高清 WebP 卡图包（6,281 张，WebP `q=80, method=6`，约 373.5 MiB，最高 960px 宽，适配 Retina 屏原图清晰度），移除旧版标准赛实卡与高清图包。其中简中尚未发售的 312 张 20.0 预览卡暂用 CardCorpus 官方英文高清卡图。
- 移除 V20 / V21 旧模型，改为内置 **V27**（4096 搜索预算，仅适配 CN 20.0 环境；CN 标准与 EN 标准自动回退贪心策略）。

- 牌桌可调至 10×。点击「再来一局」或重新打开应用后，自动沿用上次的倍速。联机实战和房主倒计时不受影响。

- 对局中点击右上角红色「离开对局」，确认后返回对战中心。回放时同一位置显示「结束回放」。
- 「设置」→「权重管理」可以从 Finder 导入本地模型。先选 Computer、Computer I 或 Computer II，再点「启用」。CN 和 EN 各自保存选择，下一局生效。个人权重目录为 `~/Library/Application Support/PTCG/mods/weights/`，支持的格式见[权重管理](engine/desktop.md#权重管理)。
- 「设置」→「对战记录」可以为人机对战、电脑观战分别开启自动保存。也可在对局中点「保存本局」，补存之前的步骤并继续记录。双人联机始终自动保存。

- 「设置」→「通用」可设置档案名，留空显示 Player。「画面」可打开实时帧率与延迟，延迟只在联机对战时测量。
- 「设置」→「BGM」可切换三首循环音乐。将 MP3、WAV、FLAC 或 OGG Vorbis 音乐放入 `~/Library/Application Support/PTCG/mods/bgm/`，点击「刷新」后选择。每首歌最多解码 4,800 万个采样帧，44.1 kHz 时约 18 分钟。音乐音量与总音量共同生效。
- 「卡牌管理器」→「卡牌预览」可按发行弹筛选，点击图片放大。金色编号表示仅供预览。切换「文件列表」可在 Finder 中定位卡图。
- 双人模式由房主选择每步不限时或 30、60、120、300 秒，开启后超时判负。客人可搜索同环境的局域网房间，点击搜索结果切换房间，输入六位 PIN。也可以填写房主 IP 和端口。允许应用访问本地网络后才能搜索。
- 更换卡组时选择「随机卡组」，每次开局从当前环境赛事前 32 名中随机抽取，牌组名称保持隐藏。「再来一局」会更换随机种子。
- 两个环境都带有新手预组。CN 四套按[训练家的宝可梦](https://www.pokemon.cn/tcg/product/23939.html)公开的主轴改编，具体配比由项目提供。EN 两套采用 [Espeon ex](https://bulbapedia.bulbagarden.net/wiki/Espeon_ex_30th_Celebration_Battle_Deck_%28TCG%29) 和 [Umbreon ex](https://bulbapedia.bulbagarden.net/wiki/Umbreon_ex_30th_Celebration_Battle_Deck_%28TCG%29) 的 60 张牌表，基本能量使用项目的 SVE 版本。
- CN 20.0 内置 V27（4096 次搜索预算）和贪心。CN 标准与 EN 标准内置贪心。
- 新增 JP Gold 和 Pocket Silver 卡背，可在 Mod 管理器中为两个席位分别设置。

## 资源与存档

应用已更名为 PTCG-headless，个人目录沿用旧名称以保留卡组、Mod 与历史记录。在「设置」中可以调整画面和音效、管理 Mod、查找卡牌文件、设置档案昵称和查看本机回放。详见[对战记录与昵称](engine/desktop.md#对战记录与昵称)。


- 「设置」中可以切换界面语言、硬币或骰子和对战动效，也可以调节音量。偏好保存在个人目录的 `mods/desktop.json`。
- 对战中心右上角单独切换 CN 20.0、CN 或 EN 卡池。新安装默认启用「20.0官方卡图」。在「Mod 管理器」的「卡面」页选择「原版卡面」即可关闭。添加自己的卡图时，点击「打开目录」，放入[卡图包](cards/art.md)并刷新。
- 「Mod 管理器」→「卡背」先选 P1 或 P2 再选图案。全新安装默认使用 NOVA 和 Polar Tide。旧版选择保留至两侧，各自都可以修改。个人卡背放在 `~/Library/Application Support/PTCG/mods/card-backs/款式名/back.png`。
- 「Mod 管理器」的「界面」和「对战背景」可分别更换。自定义文件放在 `mods/ui-themes` 和 `mods/playmats`，详见[设置与外观](engine/desktop.md#设置与外观)。
- 用户文件都在 `~/Library/Application Support/PTCG/`。自定义牌组存放在 `decks/custom`，回放与联机日志存放在 `recordings`，个人卡图和选择在 `mods/card-art`。更新应用时保留此目录。
- 应用内资源位于 `/Applications/PTCG-headless.app/Contents/Resources`。包含 V27 完整推理组件、配置、预设与 20.0 社区套牌、双语卡库、原版 SVG 卡面及 `20.0官方卡图` WebP 卡图包。不要直接修改应用包里的文件。
- 桌面、引擎、联机服务和命令行工具位于 `/Applications/PTCG-headless.app/Contents/MacOS`。操作说明见[桌面端](engine/desktop.md)和[双人联机](engine/pair.md)。

## 在 macOS 重新打包

使用装有 Xcode 命令行工具、稳定版 Rust 和 Python 3.11 或更新版本的 Mac。项目根目录需要有本地 `mods/card-art/20.0官方卡图` 卡图包。执行以下命令后，安装包和校验文件位于 `dist`。

```sh
rustup target add aarch64-apple-darwin
cargo run --locked --bin card-images
python3 scripts/package_macos.py
```
