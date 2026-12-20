# PTCG-headless · GPUI desktop

在仓库根目录启动 [GPUI 客户端](../../gui/)。在「设置」→「界面语言」切换简体中文或 English。对战中心的「简中」和「EN」单独切换标准环境、卡牌文本和可选卡组。

```sh
./scripts/gui.sh
```

桌面端有独立的 Cargo 清单和锁文件。[无头客户端](local-client.md)与桌面端共用[组牌、对战和回看逻辑](../../src/client/)。首次构建需要下载依赖，之后使用本地卡库和模型。无头引擎的编译、测试和训练无需安装 GPUI。

- Windows x64 可双击便携版的 `ptcg-desktop.exe`，或在项目根目录运行 `.\scripts\gui.cmd`。详见 [Windows 使用说明](../windows.md)。
- Linux 需要稳定版 Rust、C 链接器、pkg-config、ALSA 开发库、Fontconfig、XKB、XCB、中文字体、X11 或 Wayland 桌面以及可用的 Vulkan 驱动。Debian 和 Ubuntu 可安装下列开发包，Vulkan 驱动按显卡选择。
- macOS 需要稳定版 Rust、Xcode Command Line Tools 和支持 Metal 的设备。客户端使用运行时着色器编译。

```sh
sudo apt install build-essential pkg-config libasound2-dev libfontconfig1-dev libxkbcommon-dev libxkbcommon-x11-dev libxcb1-dev libwayland-dev fonts-noto-cjk
```

## 设置与外观

- 在「设置」中选择硬币或骰子、开关对战动效、静音或试听。总音量和「卡牌」「战斗与效果」「界面与判定」可分别调节，每格 5%。连接音频设备后可点「试听」重试。偏好保存在个人目录的 `mods/desktop.json`。
- 「Mod 管理器」的卡面、卡背、界面和对战背景可以自由组合。界面配色有 Midnight、Ember、Iris 和 Jade，背景有 Circuit、Aurora 和 Moonrise。
- 要添加配色，进入「界面」→「打开目录」，新建 `我的主题/theme.json`，例如 `{"panel":"#0d3033","teal":"#55f3bf"}`。完整示例见 [Jade](../../mods/ui-themes/Jade/theme.json)。文件位于 `mods/ui-themes` 下。
- 要添加背景，进入「对战背景」→「打开目录」，放入 `我的牌桌/background.png`。也支持 JPG、JPEG 和 WebP。建议用 16∶9 横图，牌桌会按窗口比例裁切。文件位于 `mods/playmats` 下。添加配色或背景后点「刷新」，再选中款式。

## 画面与卡牌管理

在「设置」→「画面」中可选择全屏、窗口大小和对战动画的帧率上限。窗口尺寸从 1080 × 680 到 1920 × 1080，按系统逻辑像素计算并适配屏幕空间。帧率可选 30、60、90、120 FPS 或跟随屏幕，实际帧率受显示器和设备性能影响。卡面材质可选 256 像素宽、512 像素宽或原图。显示时才缩小贴图，不会改写文件。

「卡牌管理器」在主界面和设置中都可打开。按名称、编号、招式或效果检索当前卡池。点击缩略图或「查看」放大卡面，点击「定位文件」直接在文件管理器中选中该图。当前没有匹配的 Mod 时定位原版 SVG。「打开目录」进入个人卡图包目录。

## 权重管理

在「设置」→「权重管理」点「导入权重」并选择文件。也可以将文件放到个人目录 `mods/weights/` 后点「刷新」。选择 Computer（单人对战）、Computer I 或 Computer II（观战），点目标文件旁的「启用」。也能在大厅点击电脑旁的策略名称打开此页。每个卡池的三个选择分别保存，下一局生效。

支持项目的 Master、Transfer 二进制文件（`.bin`），以及 Battle、Zero、Neural PUCT、League、Experts 和 Planning 策略文件（`.json`），每个文件最多 128 MiB。League 系列需要匹配的 Transfer 和 Hand 组件，当前仅内置 CN 所用组件，注册模型还需匹配组件指纹。含卡池信息的模型须匹配当前环境。独立的辅助网络无法单独用于对战。

导入只复制通过校验的文件。同名时保留已有文件。点击「移出」并确认会将权重移到 `mods/weights/disabled/`，引用它的席位恢复默认策略。可重新导入该文件。若手动移动了正在使用的文件，开局会提示重新选择。

## 对战记录与昵称

- 在「设置」→「通用」保存档案昵称，也可以在联机面板输入，创建或加入对局时自动保存。最多 16 字，支持中英文字母、数字、空格、点、短横线和下划线。留空使用默认称呼。
- 「Player VS Player」双方自动保存各自视角。两种本地模式可分别打开自动保存，默认关闭。开关对下一局生效。对局中可从「设置」→「对战记录」点击「保存本局」，从开局补齐记录并继续保存之后的步骤。点击右上角红色「离开对局」后需要确认。
- 「设置」→「对战记录」和大厅的「对战记录」可打开同一列表。点击「回放」进入只读牌桌，可以逐步查看、调整速度、跳转记录。电脑对战支持重新选择视角。「结束回放」会返回列表，保留先前卡池和组牌草稿。
- 回放保存在个人目录 `recordings/match-*.ptcgr` 中，每步追加写入，正常中途离开也能回看已保存的部分。回放需要与记录匹配的卡库。完整且通过校验的旧联机日志可以从「房主日志」按房主视角回放。列表可定位文件、打开目录和确认删除单个文件。回放与房主日志分别管理，详见[联机说明](pair.md)。

## 选择套牌

「对战中心」左右两边分别是 01 和 02。点击两侧箭头可以快速轮换套牌，点击「更换卡组」可以按名称搜索。点击卡片或「牌表」查看全部用牌。封面优先展示名称中提及的宝可梦，其他展示卡从本侧实际牌表中选取。展示顺序与起手、洗牌和抽牌顺序无关。

上方可切换「Player VS Computer」「Computer VS Computer」和[Player VS Player](pair.md)。联机时双方各选左侧卡组，房主创建对局，另一方用配对码加入。

本地对战时，点击 Computer、Computer I 或 Computer II 旁的策略按钮可分别设置对手。底部种子留空时每局随机，也可以填写种子或点骰子换一个种子。复现对局时还要使用相同的开局猜面和后续操作。点击中央金色「Start」开始。

## 查看卡牌

「牌表」和组牌器的卡牌库可以切换「卡面」与「列表」。卡面、手牌、牌背和空位均采用[实体卡常用的 63∶88 宽高比](https://dayonetcg.com/guides/card-sizes-and-sleeve-sizes/)。原版卡面按属性或训练家子类着色。启动脚本会按地区和编号补齐或更新[本地 SVG 卡图](../cards/art.md)。小卡面与 SVG 共用配色、斜纹和亮点位置，均使用原创几何图案。

右上角「Mod 管理器」里的「卡面」和「卡背」分别保存。卡背页先选择 P1 或 P2，再选择图案。首次安装默认分别使用 NOVA、Polar Tide。切换观战视角时，卡背随对应的电脑移动。联机时 P1 为本机，P2 为对手，选择只改变本机显示。自定义卡背使用 `mods/card-backs/款式名/back.png`。

要更换正面，在「卡面」页选择本地卡图包。点「打开目录」，放入[按语言和发行弹整理的卡图包](../cards/art.md)，再点「刷新」并选择包名。缺图或加载失败时会显示原版。点击「原版卡面」关闭 Mod。放大单卡时，「看卡文」和「看卡图」可在本地规则文字和图片之间切换。

在「牌表」或组牌器右栏点击「换图」，可以换一张，也可以换掉该版本的全部副本。可选项限定在同一语言和当前环境内，且必须共用同一份规则。两边选用同一副牌时也能各自换图。准备页的改动只用于本侧对战。要保留这些选择，请点击该侧「编辑」并保存卡组。

在牌表或牌桌点击单张卡面可放大查看完整内容。按 Esc 会逐层返回。拖动中按 Esc 只取消拖动。宝可梦卡顶部显示进化阶段、卡名、HP 和属性，中部显示特性、招式费用、招式与伤害，底部显示弱点、抵抗力、撤退费用和编号。规则文字较长时可在中部滚动阅读。对战中的战斗位旁会显示当前 HP 和状态，放大后显示印刷数值。

## 开始对战

牌桌参照[官方规则书第 7 页](https://www.pokemon.com/static-assets/content-assets/cms2/pdf/trading-card-game/rulebook/ssp_rulebook_en.pdf#page=7)布置。01 使用青色，02 使用珊瑚色。当前视角一方在下。双方的战斗位隔中线相对，备战区在各自后排。下方左侧是奖赏区，右侧是牌库和弃牌区，上方的区域镜像排列。所有卡名均朝向读者。竞技场位于中线左侧，组合竞技场可以分别点开两张卡。

把指针短暂停在明牌上可查看大图、卡名、卡号、类别和卡牌信息。在战斗位或备战位还会显示该位置当前的 HP、特殊状态、附着能量、宝可梦道具和进化来源。回看使用所选历史画面的数据。暗牌不会显示正面。单击卡面仍可查看完整大图和卡文。

备战位数量跟随场上效果变化。战斗位空缺时，备战卡会保留在原区域，直至选出新的战斗宝可梦。点击战斗位旁或备战卡底部的能量与道具栏可检查附着卡。底部手牌轻微重叠，悬停会抬起卡片，手牌较多时可以滚动或点击「查看全部」。牌桌空间足够时，另一方的手牌用最多十张牌背和实际张数表示。

1. 在「对战中心」切换环境后，双方只能各自选择本区牌表。CN 环境提供四套新手改编预组和福州赛前 32 名，EN 环境提供两套新手预组与拉斯维加斯赛事前 32 名。选择随机卡组后，每次新局只从本区前 32 名中抽取，准备页隐藏牌表和名称。
2. 「Player VS Computer」由玩家控制 01。右侧按当前局面列出引擎允许的动作。点击弃牌区、明置奖赏卡或检索按钮查看相应卡牌。「公开」会显示重抽、检索等效果中已经展示过的卡牌。
3. 「Computer VS Computer」可分别设置两侧策略。CN 默认使用 V21 对战 V20，单人对战默认使用 V21。V21 和 V20 的目标搜索次数分别为 1024 和 512，按每回合 10 秒思考预算动态调整。两者共用部分推理文件。贪心不需要权重，支持 CN 和 EN。
4. 观战时点「全宽牌桌」收起行动和记录侧栏，再点「显示侧栏」恢复。切换显示范围不会暂停对局。用暂停、单步和倍速检查决策。支持 0.5×、1×、2×、5×、10×。本地对战、观战和回放会记住最后选择的倍速。点击「再来一局」后保留倍速，使用新的随机种子。倍速不影响实时联机和倒计时。点击记录上方的分段进度条可以快速定位，点击行动记录跳到对应动作后的局面，点「上一步」查看动作前的选项。回看只读取当时的观察记录。点「回到现场」继续操作，若轮到 AI，可点「播放」继续。

人机对战的玩家或联机房主在开局时选择正面或反面，猜中方决定先后攻。AI 观战时 01 默认猜正面。硬币的星徽为正面，弯月为反面。骰子用偶数代表正面，奇数代表反面。切换表现方式不会改变判定结果。

牌桌会播放发牌、抽牌、出牌、攻击和昏厥动画。领取奖赏卡时，所选卡牌会依次从奖赏区飞向领取方手牌。受伤时，卡面上方显示本步净增的伤害。昏厥时，卡牌在原位碎裂。多张卡同时昏厥会一起退场。对手抽牌只显示牌背。点击右上角的「动效开」或「动效关」可随时切换，默认遵循系统的减少动态效果设置。

对局结束会显示获胜方、胜因、回合、步数与双方剩余奖赏卡。获胜或观战决出胜负时播放奖杯和彩带动画。关闭动效后直接显示结果。点击「查看牌桌」或按 Esc 收起，点工具栏「结算」可再次打开。回看不会自动重复弹出。人机和观战可以用「再来一局」重新开始。

自动播放时，动画跟随倍速。单步和向前回看也会播放动效。点击「上一步」、跳转记录或回到现场会直接显示目标局面。动效不改变对局进度、随机数或 AI 计时。

人机对战始终使用玩家视角，对手检索、暗牌和未公开选择不会出现在回看中。AI 观战选择「自动」会跟随当前行动方。选择「固定 01」或「固定 02」时，该方始终在下方，显示该方手牌。另一方行动时仅显示公开动作。回看时也可以切换视角。部分复杂效果使用位置和选项编号区分。未开启自动保存的本地对战只保留当前窗口中的回看记录。

每个本地 AI 每回合默认累计计时 10 秒。超时会先结算必要选择，再结束该 AI 的回合，操作记录会标明超时。人类思考和暂停不计时。配置方法见[本地 AI 回合超时](ai-timeout.md)。

## 拖动卡牌

在人机对战轮到你操作时，按住带青色光晕的可用卡牌拖动。绿色边框标出合法位置，指针移到目标上时边框变成金色。松开即可执行。按 Esc 或在目标外松开会取消拖动。单击卡面仍可查看详情。

| 拖动的卡牌 | 松开的位置 |
| --- | --- |
| 基础宝可梦 | 开局的空战斗位，或任意高亮的空备战位。备战卡按入场顺序排列 |
| 进化卡、能量或道具 | 可以进化或附着的己方宝可梦 |
| 训练家 | 指定的己方或对方卡牌、弃牌区，或中线出现的「松开使用」区域 |
| 竞技场 | 中线左侧的竞技场位。双卡组合可拖动其中一张 |
| 己方战斗宝可梦 | 拖到对方战斗位发起攻击，拖到己方备战卡撤退 |
| 己方备战宝可梦 | 拖到己方战斗位换上。发动特性时按提示拖到效果目标或中线 |
| 右侧带卡牌缩略图的检索选项 | 按效果拖入手牌区、备战区或指定目标 |
| 待领取的奖赏卡 | 己方手牌区。需要多选时逐张拖动，全部选定后一起领取 |

同一位置有多个合法招式、支付方式或效果时，在弹窗中选择具体操作。关闭弹窗可放弃本次选择。其他需要确认的步骤和没有对应落点的效果，继续用右侧行动列表操作。观战、回看和对手行动期间无法拖动出牌。

## 组牌与搜索

- 从「卡组管理」新建，或打开一副牌作为起点。内置牌表另存为副本。左栏可搜索卡组，中央可按中英文名称、印刷编号、招式和效果文字搜索，支持多个关键词。分类与属性筛选可以叠加。
- 从中央卡牌库拖到右侧卡组添加一张，反向拖回卡牌库移除一张。卡面和列表都可拖动，也可点加减按钮。超过张数限制时落点变红，卡组不会改变。
- 右栏可按类别、属性或系列分组，分组不会改变卡组或洗牌顺序。同卡异图分别列出，按所选印刷所属系列和卡面编号排序。
- 保存时调用引擎的[组牌校验](rules.md)。保存后选择「设为左侧卡组」或「设为右侧卡组」，也可从对战中心切换。覆盖已有自定义卡组需要确认。
- 自定义卡组分别保存在 `decks/custom/zh-CN/` 和 `decks/custom/en/`。每个 JSON 文件以带语言前缀的印刷编号为键、张数为值，可由无头引擎直接加载。文件默认不纳入 Git。

## 开发检查

在已配置桌面开发库的环境中执行。自动化测试无需打开窗口。

```sh
cargo fmt --manifest-path gui/Cargo.toml --check
cargo clippy --locked --manifest-path gui/Cargo.toml --all-targets -- -D warnings
cargo test --locked --manifest-path gui/Cargo.toml
```

## English

Run `./scripts/gui.sh` from the repository root. Open **设置** and select **English** under **界面语言**. The **CN** and **EN** card pools control printed card text and available decks independently.

- Choose **Player VS Computer** or host a match, call heads or tails, then let the winner choose who goes first. Under **Settings**, select **Coin** or **Die**. Even rolls count as heads and odd rolls as tails. Leave the seed blank for a random game.
- In **Computer VS Computer**, use **Auto** to follow the player acting, or **Lock 01** and **Lock 02** to keep one player at the bottom. Their hand stays visible in live play and history. Click a timeline segment or log entry to review the match. Use **Start** for either local mode.
- Open **Mod manager** to mix card art, sleeves, interface colors and playmats. To add your own, use **Open folder** in the corresponding tab and create `My Theme/theme.json` or `My Field/background.png`. See [Jade](../../mods/ui-themes/Jade/theme.json) for a theme example. Select **Refresh**, then **Use**.
- In **Settings**, toggle battle animations or adjust **Master**, **Cards**, **Battle effects** and **UI & rolls**. Use **Test sound** to preview the mix.

- **Settings → General** lets you save your nickname and turn on replay recording independently for each local mode. Both players in **Player VS Player** automatically save their own view. **Recordings** offers playback, file location and confirmed deletion. **Host journals** can replay complete, verified server logs from the host perspective.
- **Graphics** controls logical window size, fullscreen, animation frame limits and card texture quality. **Card manager** searches the current card pool. Use **Show in folder** to locate a card image or replay.
