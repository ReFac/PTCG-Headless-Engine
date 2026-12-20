//! UI copy only. Card names, deck names and printed rules belong to their card pool.
pub(super) fn lookup(zh: &str) -> &str {
    match zh {
        "权重与当前卡池不兼容" => "Weights do not match this card pool.",
        "权重管理" => "Model weights",
        "导入权重" => "Import weights",
        "请选择不超过 128 MiB 的有效权重文件" => {
            "Choose a valid weight file up to 128 MiB."
        }
        "无效的权重目录" => "Invalid weights folder.",
        "不支持此权重格式" => "Unsupported weights format.",
        "无法加载权重" => "Could not load weights",
        "同名权重已存在，请更名后导入" => {
            "Name already in use. Rename the file before importing."
        }
        "权重已校验，下局生效" => "Weights verified. Applies next match.",
        "已移至 disabled 文件夹，可重新导入" => {
            "Moved to the disabled folder. You can import it again."
        }
        "找不到已选权重，请重新导入或改用内置策略" => {
            "Missing weights. Import again or select a built-in strategy."
        }
        "移出后相关席位恢复默认" => "Affected seats reset to default",
        "确认移出" => "Confirm",
        "移出" => "Remove",
        "内置策略" => "Built-in strategies",
        "先选择席位，再启用权重。支持 .bin 和 .json，下一局生效。" => {
            "Select a seat, then choose .bin or .json weights. Applies next match."
        }
        "已选择" => "Selected",
        "房主 IP:端口" => "Host IP:port",
        "请输入 6 位 PIN" => "Enter a six-digit PIN.",
        "PIN 尝试次数过多，请重新开房" => "Too many PIN attempts. Create a new room.",
        "未找到同环境房间，可手动输入房主地址" => {
            "No rooms in this format. Enter a host address to connect directly."
        }
        "请搜索房间或输入房主地址" => "Find a room or enter a host address.",
        "搜索中…" => "Searching…",
        "每步不限时" => "No timer",
        "计时开启后，每步超时判负。" => {
            "With a timer, running out of time loses the match."
        }
        "搜索局域网" => "Find LAN rooms",
        "或输入房主地址" => "or enter the host address",
        "操作超时" => "Time expired",
        "随机卡组" => "Random deck",
        "仅从 32 强抽取" => "Top 32 only",
        "没有可用的赛事卡组" => "No tournament decks available.",
        "实时帧率和延迟 · 开" => "FPS and latency · On",
        "实时帧率和延迟 · 关" => "FPS and latency · Off",
        "背景音乐" => "Background music",
        "音乐音量" => "Music volume",
        "关闭音乐" => "Music off",
        "总音量已静音" => "Master audio is muted.",
        "未找到音频输出设备" => "Audio output unavailable.",
        "音乐读取失败，请检查文件格式或长度。" => {
            "Cannot play this file. Check its length and format."
        }
        "将 MP3、WAV、FLAC 或 OGG Vorbis 放进目录，刷新后选择。" => {
            "Add MP3, WAV, FLAC or OGG Vorbis files to the folder, then refresh."
        }
        "仅供预览" => "Preview only",
        "全部发行弹" => "All sets",
        "卡牌预览" => "Card gallery",
        "文件列表" => "Files",
        "房主日志" => "Host journals",
        "房主日志不完整或校验失败" => "Incomplete or invalid host journal.",
        "保存昵称" => "Save name",
        "输入昵称，最多 16 字" => "Nickname, up to 16 characters",
        "昵称已保存" => "Nickname saved.",
        "档案昵称" => "Nickname",
        "最多 16 字，创建或加入对局时自动保存。" => {
            "Up to 16 characters. Saved when you host or join a game."
        }
        "记录损坏或卡库版本不匹配" => "Damaged recording or incompatible card pool.",
        "无法读写对战记录" => "Could not read or write a recording",
        "记录已更改，请刷新" => "The recording changed. Refresh the list.",
        "没有可用的卡图文件" => "No card art file found.",
        "对战仍在进行" => "This match is still in progress.",
        "请先离开当前对局" => "Leave the current game first.",
        "离开当前对局后可播放记录。" => "Leave this match to watch a saved game.",
        "暂无对战记录" => "No recordings yet.",
        "无法读取记录" => "Unreadable recording",
        "删除这条记录？" => "Delete this replay?",
        "确认删除" => "Delete",
        "删除" => "Delete",
        "定位文件" => "Show in folder",
        "回放" => "Replay",
        "对战记录" => "Recordings",
        "自动保存" => "Auto-save",
        "自动保存对战记录" => "Auto-save replays",
        "查看" => "View",
        "未找到匹配的卡牌" => "No matching cards.",
        "卡牌管理器" => "Card manager",
        "通用" => "General",
        "画面" => "Graphics",
        "始终开启" => "Always on",
        "已开启" => "On",
        "已关闭" => "Off",
        "跟随屏幕" => "Display sync",
        "节省 · 256 px" => "Low · 256 px",
        "标准 · 512 px" => "Medium · 512 px",
        "高清 · 原图" => "High · Original",
        "窗口分辨率" => "Window resolution",
        "退出全屏" => "Exit fullscreen",
        "全屏" => "Fullscreen",
        "按系统逻辑像素调整，窗口大小受屏幕可用空间限制。" => {
            "Logical pixels. Window size is limited to your available screen area."
        }
        "退出全屏后可以调整窗口大小。" => "Exit fullscreen to resize the window.",
        "动画帧率上限" => "Animation frame limit",
        "只影响对战动画，不改变出牌速度或对局结果。" => {
            "This affects battle animations only. Game speed and results stay the same."
        }
        "卡面材质质量" => "Card texture quality",
        "调整实卡贴图的显示精度，保留本地原图。" => {
            "Choose display quality for card art. Your original files are preserved."
        }
        "末尾" => "End",
        "回到记录列表？" => "Return to recordings?",
        "关闭回放不会删除已保存的记录。" => {
            "Closing the replay keeps the saved file."
        }
        "对战记录已保存。" => "Match recording saved.",
        "已保存的对战记录会保留，可以稍后回放。" => {
            "You can watch this recording later."
        }
        "对战记录将从下一局开始自动保存。" => {
            "Auto-save starts with your next match."
        }
        "更改从下一局生效。" => "Changes apply to the next match.",
        "返回记录" => "Recordings",
        "当前仅支持字母、数字、汉字、空格和常见分隔符。" => {
            "Use letters, numbers, spaces, periods, hyphens or underscores."
        }
        "已关闭自动保存，本局离开后将无法回放。" => {
            "Auto-save was off for this match. Leaving will discard the replay."
        }
        "结束回放" => "Close replay",

        "设置" => "Settings",
        "界面语言" => "Interface language",
        "界面语言与卡牌环境独立，可随时切换。" => {
            "Changing the interface language keeps the same card pool."
        }
        "对战动效" => "Battle animations",
        "动效开" => "Motion on",
        "动效关" => "Motion off",
        "判定方式" => "Coin flips",
        "音效" => "Sound effects",
        "取消静音" => "Unmute",
        "静音" => "Mute",
        "试听" => "Test sound",
        "总音量" => "Master",
        "卡牌" => "Cards",
        "战斗与效果" => "Battle effects",
        "界面与判定" => "UI & rolls",
        "未连接音频输出，连接后点试听重试。" => {
            "No output device. Connect one and press Test sound."
        }
        "无法保存设置" => "Could not save settings",
        "硬币" => "Coin",
        "骰子" => "Die",
        "正面" => "Heads",
        "反面" => "Tails",
        "开局判定" => "Opening toss",
        "选择正面或反面，猜中的一方决定先攻或后攻。" => {
            "Call heads or tails. The winner chooses who goes first."
        }
        "偶数 · 2 / 4 / 6" => "Even · 2 / 4 / 6",
        "奇数 · 1 / 3 / 5" => "Odd · 1 / 3 / 5",
        "星徽" => "Star",
        "弯月" => "Moon",
        "抛币中…" => "Flipping…",
        "掷骰中…" => "Rolling…",
        "01 决定先后攻" => "01 chooses who goes first",
        "02 决定先后攻" => "02 chooses who goes first",
        "由你决定先后攻" => "You choose who goes first",
        "对手决定先后攻" => "Opponent chooses who goes first",
        "继续" => "Continue",
        "跳过" => "Skip",
        "自动" => "Auto",
        "固定 01" => "Lock 01",
        "固定 02" => "Lock 02",
        "奖赏 +1" => "Prize +1",
        "对战中心" => "Battle",
        "卡组管理" => "Decks",
        "全宽牌桌" => "Full table",
        "显示侧栏" => "Sidebar",
        "离开对局" => "Leave",
        "离开" => "Leave",
        "好友" => "Friend",
        "我方" => "You",
        "对手" => "Opponent",
        "玩家" => "Player",
        "我的卡组" => "My deck",
        "双方会自动保存对战记录。" => {
            "Both players automatically save a match recording."
        }
        "训练模型" => "Trained",
        "贪心策略" => "greedy",
        "greedy" => "greedy",
        "硬币皮肤" => "Coin skin",
        "骰子皮肤" => "Die skin",
        "随机策略" => "Random",
        "随机种子" => "Seed",
        "标准环境" => "Card pool",
        "CN 标准" => "CN Standard",
        "英文标准" => "EN Standard",
        "CN" => "CN",
        "更换卡组" => "Change deck",
        "牌表" => "Deck list",
        "编辑" => "Edit",
        "预设与赛事" => "Presets & events",
        "符合标准赛制" => "Standard legal",
        "自定义" => "Custom",
        "水系示例" => "Water starter",
        "火系示例" => "Fire starter",
        "保存" => "Save",
        "关闭" => "Close",
        "取消" => "Cancel",
        "返回" => "Back",
        "返回牌表" => "Deck list",
        "给卡组命名" => "Name your deck",
        "搜索卡组名称" => "Search decks",
        "搜索卡名、编号、招式或效果" => "Search name, ID, attack or effect",
        "输入 6 位 PIN" => "6-digit PIN",
        "请先保存当前卡组" => "Save your deck first.",
        "保存目标已更改，请重新确认卡组名称" => {
            "The target changed. Check the deck name again."
        }
        "Mod 管理器" => "Mod manager",
        "卡面" => "Card art",
        "卡背" => "Sleeves",
        "界面" => "Interface",
        "对战背景" => "Playmats",
        "刷新" => "Refresh",
        "启用" => "Use",
        "已启用" => "Active",
        "原版卡背" => "Original",
        "原版卡面" => "Original",
        "标准赛实卡" => "Standard scans",
        "添加本地卡背" => "Add a sleeve",
        "添加本地卡图包" => "Add an art pack",
        "添加界面皮肤" => "Add a theme",
        "添加对战背景" => "Add a playmat",
        "仅改变界面配色，卡面、卡背和对战背景各自独立。" => {
            "Theme colors are independent of card art, sleeves and playmats."
        }
        "对战背景会自动裁切，建议使用 16∶9 横图。" => {
            "Playmats are cropped to fit. Use a 16∶9 landscape image."
        }
        "在 JSON 中设置 panel 和 teal 等十六进制颜色，保存后刷新。" => {
            "Use hex colors for panel and teal in theme.json. Save and refresh."
        }
        "打开目录" => "Open folder",
        "先选上方席位，再选卡背。双方的卡背只在本机生效。" => {
            "Choose a seat and then its sleeve. Both choices are local."
        }
        "保存本局" => "Save match",
        "本局已保存" => "Match saved",
        "英文环境缺图时使用原版卡面。" => {
            "Missing English prints use the default art."
        }
        "CN 环境缺图时使用原版卡面。" => "Missing Chinese prints use the default art.",
        "支持 PNG、WebP、JPEG。放入后点击刷新，选择即可启用。" => {
            "Add PNG, WebP or JPEG files, then refresh and select a pack."
        }
        "使用项目内置的卡文和图案" => "Use bundled rules text and artwork.",
        "卡图包已变更，请刷新" => "Art pack changed. Please refresh.",
        "卡背包已变更，请刷新" => "Sleeve changed. Please refresh.",
        "请刷新后重新选择" => "Refresh and select again.",
        "先后攻选择" => "Turn order",
        "开局布置" => "Setup",
        "重抽补牌" => "Mulligan",
        "主要阶段" => "Main phase",
        "检索卡牌" => "Search",
        "效果结算" => "Resolving",
        "选择战斗宝可梦" => "Promote",
        "对局结束" => "Game over",
        "准备中" => "Preparing",
        "种子应为非负整数" => "Enter a non-negative integer for the seed.",
        "对战准备" => "Setup",
        "历史回看" => "Replay",
        "认输" => "Concede",
        "上一步" => "Back",
        "回到现场" => "Go live",
        "单步" => "Step",
        "暂停" => "Pause",
        "播放" => "Play",
        "结算" => "Result",
        "回看全局" => "Replay",
        "再来一局" => "Rematch",
        "轮到你了" => "Your turn",
        "我的手牌" => "My hand",
        "滚动查看更多" => "Scroll for more",
        "查看卡牌" => "View cards",
        "检视手牌" => "Inspect hand",
        "可检索卡牌" => "Search deck",
        "暂无手牌" => "Empty hand",
        "查看全部" => "View all",
        "选择行动" => "Choose action",
        "对手行动" => "Opponent's turn",
        "点击行动记录可回看每一步的场面。" => {
            "Select a log entry to review that step."
        }
        "仅显示对手的公开动作" => "Only public actions are shown.",
        "已选" => "Picked",
        "行动记录" => "History",
        "开局" => "Start",
        "等待首次行动" => "Waiting for the first move",
        "行动中" => "Acting",
        "已选中" => "Selected",
        "我方获胜" => "You win",
        "对手获胜" => "You lose",
        "好友获胜" => "Friend wins",
        "01 获胜" => "01 wins",
        "02 获胜" => "02 wins",
        "01 认输" => "01 conceded",
        "02 认输" => "02 conceded",
        "我方认输" => "You conceded",
        "对手认输" => "Opponent conceded",
        "同时达成胜利条件" => "Both players met a win condition",
        "对方场上没有宝可梦" => "No opposing Pokémon in play",
        "对方无法抽牌" => "Opponent could not draw",
        "拿完全部奖赏卡" => "All Prize cards taken",
        "时间到" => "Time expired",
        "达到步数上限" => "Move limit reached",
        "达成特殊胜利条件" => "Special win condition",
        "需要加赛" => "Tiebreaker required",
        "需要裁判判定" => "Judge required",
        "剩余奖赏卡" => "Prizes left",
        "对战回合" => "Turns",
        "行动步数" => "Actions",
        "查看牌桌" => "View table",
        "中毒" => "Poisoned",
        "公开 ›" => "Reveals ›",
        "右" => "R",
        "左" => "L",
        "备战" => "Bench",
        "奖赏区" => "Prizes",
        "弃牌" => "Discard",
        "待换上" => "Promote",
        "战斗位" => "Active",
        "手牌" => "Hand",
        "松开使用" => "Release to play",
        "混乱" => "Confused",
        "灼伤" => "Burned",
        "牌库" => "Deck",
        "睡眠" => "Asleep",
        "联机对手" => "Remote player",
        "麻痹" => "Paralyzed",
        "昏厥" => "Knocked Out",
        "可拖动右侧候选卡" => "Drag an option onto the board",
        "请在上方弹层中选择卡牌" => "Choose a card in the overlay above",
        "该卡牌当前无法使用  ·  松开查看原因" => {
            "Cannot use this card · Release to see why"
        }
        "可用" => "Usable",
        "不可用" => "Unusable",
        "无法使用" => "Cannot use",
        "查看展示" => "View reveal",
        "展开选择" => "Open choices",
        "收起看牌桌" => "View board",
        "知道了 · 继续" => "Got it · Continue",
        "展开选择面板" => "Open card selector",
        "卡牌选择已移至上方浮层" => "Card choices moved to the top overlay",
        "所有相关卡牌会完整显示在界面最上层，方便查看与选择。" => {
            "Related cards appear in full on the top layer for easy viewing and selection."
        }
        "点击完整卡牌即可选择  ·  点「放大」查看细节" => {
            "Click a full card to select · Click Zoom for details"
        }
        "查看完成后点击下方按钮继续" => "Click below to continue after viewing",
        "当前牌库中没有符合条件的卡牌" => "No matching cards in deck",
        "点击卡牌放大查看  ·  点击空白处或「继续」关闭" => {
            "Click a card to zoom · Click outside or Continue to close"
        }
        "点击上方卡牌即可选择" => "Click a card above to select",
        "点击下方按钮继续" => "Click a button below to continue",
        "点击选择" => "Select",
        "放大" => "Zoom",
        "不可选" => "Unavailable",
        "点击放大" => "Click to zoom",
        "牌库中的卡牌" => "Cards in deck",
        "牌库中其他卡牌（不可选）" => "Other cards in deck (unavailable)",
        "查看的卡牌" => "Viewed cards",
        "其余查看的卡牌（不可选）" => "Other viewed cards (unavailable)",
        "其余手牌（不可选）" => "Other cards in hand (unavailable)",
        "展示卡牌" => "Revealed cards",
        "向对手展示的手牌（无基础重抽）" => "Hand revealed to opponent (mulligan)",
        "对手展示的手牌（无基础重抽）" => "Opponent's revealed hand (mulligan)",
        "向对手展示的卡牌（裁判重抽）" => {
            "Cards revealed to opponent (judge mulligan)"
        }
        "对手展示的卡牌（裁判重抽）" => "Opponent's revealed cards (judge mulligan)",
        "向对手展示的检索卡牌" => "Searched cards revealed to opponent",
        "对手展示的检索卡牌" => "Opponent's revealed search cards",
        "向对手展示并返回牌库的卡牌" => "Cards revealed and returned to deck",
        "对手展示并返回牌库的卡牌" => "Opponent's cards revealed and returned to deck",
        "公开的我方牌库顶" => "Your revealed top card(s)",
        "公开的对手牌库顶" => "Opponent's revealed top card(s)",
        "公开的我方奖赏卡" => "Your face-up Prize card(s)",
        "公开的对手奖赏卡" => "Opponent's face-up Prize card(s)",
        "请先选择先攻或后攻" => "Choose who goes first first",
        "请先选择额外抽牌数量" => "Choose bonus draw count first",
        "请先完成当前检索" => "Finish searching first",
        "不能选择该宝可梦上场" => "Cannot promote that Pokémon",
        "请先选择替补宝可梦上场" => "Promote a Benched Pokémon first",
        "请先完成当前效果结算" => "Finish resolving the current effect first",
        "开局准备阶段只能放置基础宝可梦" => {
            "Only Basic Pokémon can be placed during setup"
        }
        "场上宝可梦已满" => "Your board is full",
        "开局准备阶段无法使用此牌" => "This card cannot be used during setup",
        "开局准备阶段不能操作场上宝可梦" => {
            "Pokémon in play cannot act during setup"
        }
        "开局准备阶段无法使用" => "Cannot use during setup",
        "当前回合无法使用该卡牌" => "Cannot use this card this turn",
        "备战区已满" => "Bench is full",
        "当前无法放置该宝可梦" => "Cannot place this Pokémon right now",
        "双方各自第一回合不能进化" => "Cannot evolve on either player's first turn",
        "场上没有可进化的对应宝可梦，或本回合刚上场" => {
            "No matching Pokémon in play can evolve (or it entered this turn)"
        }
        "本回合已经附着过能量" => "Already attached Energy this turn",
        "场上没有可附着能量的宝可梦" => "No Pokémon in play to attach Energy to",
        "当前无法附着此能量" => "Cannot attach this Energy right now",
        "本回合已经放置过竞技场" => "Already played a Stadium this turn",
        "场上已存在同名竞技场" => "A Stadium with the same name is already in play",
        "当前无法放置竞技场" => "Cannot play a Stadium right now",
        "场上没有可装备道具的宝可梦" => "No Pokémon in play to attach a Tool to",
        "当前没有可装备道具的宝可梦" => "No eligible Pokémon for this Tool right now",
        "先攻第一回合不能使用支援者" => {
            "Cannot play a Supporter on turn 1 going first"
        }
        "本回合已经使用过支援者" => "Already played a Supporter this turn",
        "当前不满足支援者使用条件" => "Supporter requirements are not met",
        "当前处于物品封锁状态" => "Items are currently locked",
        "当前不满足使用条件" => "Requirements are not met",
        "先攻第一回合不能攻击，且当前无可用特性或撤退" => {
            "Cannot attack on turn 1 going first, and no Ability or Retreat is available"
        }
        "该宝可梦当前无法行动" => "This Pokémon cannot act right now",
        "当前无法使用该竞技场" => "Cannot use this Stadium right now",
        "当前不能领取这张奖赏卡" => "Cannot take this Prize card right now",
        "当前无法选择该卡牌" => "Cannot select this card right now",
        "把奖赏卡拖到手牌区" => "Drag a Prize card to your hand",
        "拖到高亮区松开  ·  Esc 取消" => "Drop on a highlighted zone · Esc to cancel",
        "拖动出牌  ·  单击查看" => "Drag to play · Click to inspect",
        "只能回看已收到的对局记录" => "Only received moves can be replayed.",
        "当前不是联机对局" => "No network match is active.",
        "当前不能提交操作" => "You cannot act right now.",
        "正在提交" => "Sending",
        "等待好友行动" => "Waiting for friend",
        "联机对局缺少初始画面" => "Initial match frame missing.",
        "联机记录缺少操作说明" => "Missing move description.",
        "连接已断开" => "Disconnected",
        "宝可梦" => "Pokémon",
        "训练家" => "Trainer",
        "能量" => "Energy",
        "道具" => "Tool",
        "宝可梦道具" => "Pokémon Tool",
        "竞技场" => "Stadium",
        "竞技场·右" => "Stadium · R",
        "竞技场·左" => "Stadium · L",
        "物品" => "Item",
        "支援者" => "Supporter",
        "特殊能量" => "Special Energy",
        "基本能量" => "Basic Energy",
        "基础" => "Basic",
        "1 阶" => "Stage 1",
        "2 阶" => "Stage 2",
        "草" => "Grass",
        "火" => "Fire",
        "水" => "Water",
        "雷" => "Lightning",
        "超" => "Psychic",
        "斗" => "Fighting",
        "恶" => "Darkness",
        "钢" => "Metal",
        "龙" => "Dragon",
        "无色" => "Colorless",
        "无" => "None",
        "特性" => "Ability",
        "无需能量" => "Free",
        "附着能量" => "Attached Energy",
        "弱" => "W",
        "抗" => "R",
        "撤" => "Ret.",
        "弱点" => "Weakness",
        "抵抗" => "Resistance",
        "撤退" => "Retreat",
        "看卡图" => "Artwork",
        "看卡文" => "Card text",
        "卡图读取失败" => "Art unavailable",
        "发行日期未确认" => "Date unavailable",
        "换 1 张" => "Swap one",
        "正在加载卡图" => "Loading artwork",
        "仅更改本侧对战用牌，预设保持不变" => {
            "Applies to this side only. The preset is unchanged."
        }
        "保存卡组后保留所选版本" => "Save the deck to keep this print.",
        "上一页" => "Prev",
        "下一页" => "Next",
        "从卡牌库拖入卡牌，或点击 ＋ 添加" => "Drag here or click + to add cards.",
        "全部" => "All",
        "分组" => "Group",
        "列表" => "List",
        "卡牌库" => "Collection",
        "属性" => "Type",
        "类别" => "Class",
        "系列" => "Set",
        "当前卡组" => "Current deck",
        "拖到右侧添加" => "Drag right to add",
        "拖回卡牌库移除" => "Drag back to remove",
        "换图" => "Prints",
        "未保存" => "Unsaved",
        "还没有卡牌" => "No cards yet",
        "这里还没有卡牌" => "No cards here",
        "选择操作" => "Choose action",
        "设为右侧卡组" => "Use on right",
        "设为左侧卡组" => "Use on left",
        "设为联机卡组" => "Use online",
        "没有匹配的卡牌，请更换关键词或分类" => {
            "No cards found. Try another keyword or filter."
        }
        "没有匹配的卡组" => "No matching decks",
        "＋  新建卡组" => "＋  New deck",
        "放弃更改" => "Discard",
        "放弃未保存的更改？" => "Discard changes?",
        "切换后，当前卡组的草稿将被替换。" => {
            "Switching will replace your current deck draft."
        }
        "确认覆盖" => "Replace",
        "确认认输" => "Concede",
        "确认认输？" => "Concede the match?",
        "离开后无法恢复连接。若尚未分出胜负，建议先认输，让本局以完整结果保存。" => {
            "You cannot reconnect. Concede first to save a complete result."
        }
        "离开对局？" => "Leave match?",
        "离开联机对局？" => "Leave online match?",
        "覆盖同名卡组？" => "Replace existing deck?",
        "认输后将结束本局，仍可回看已发生的动作。" => {
            "This ends the game. You can still review it."
        }
        "返回对战中心？" => "Return to lobby?",
        "创建对局" => "Host match",
        "剪贴板中没有配对码" => "No pairing code on the clipboard.",
        "剪贴板中的内容不像配对码，请重新复制" => {
            "Invalid pairing code. Copy it again."
        }
        "加入对局" => "Join match",
        "双方需选择相同的标准环境，并能通过网络直连。" => {
            "Both players need the same card pool and a direct connection."
        }
        "复制配对码" => "Copy code",
        "对局记录" => "Match log",
        "已复制配对码" => "Code copied",
        "或用配对码加入" => "or join with a code",
        "正在创建对局…" => "Creating match…",
        "正在连接房主…" => "Connecting to host…",
        "等待好友加入" => "Waiting for friend",
        "粘贴" => "Paste",
        "请先粘贴好友发来的配对码" => "6-digit PIN first.",
        "连接成功后会自动进入牌桌。" => "The match opens when connected.",
        "选好左侧卡组，创建对局并把配对码发给好友。" => {
            "Choose your deck on the left and send your friend the code."
        }
        "邀请好友" => "Invite friend",
        "配对码在 10 分钟内有效。好友加入后将自动开始对局。" => {
            "The code expires in 10 minutes. Play starts when your friend joins."
        }
        "取消连接" => "Disconnect",
        "准备" => "Setup",
        "对方" => "Opponent",
        "选择先攻" => "Go first",
        "选择后攻" => "Go second",
        "完成准备" => "Ready",
        "不额外抽牌" => "Draw none",
        "结束回合" => "End turn",
        "使用招式学习器" => "Use Technical Machine",
        "结束检索" => "Done searching",
        "没有基础宝可梦，重抽" => "No Basic Pokémon. Mulligan.",
        "确认已查看" => "Done viewing",
        "继续结算" => "Continue",
        "检索牌库" => "Search deck",
        "处理效果" => "Resolve effect",
        "进行开局准备" => "Setting up",
        "备战区" => "Bench",
        "背面" => "Face down",
        "尝试发动特性" => "Try Ability",
        "重新抛币" => "Flip again",
        "先结算特殊状态" => "Special Conditions first",
        "先结算力之沙漏" => "Powerglass first",
        "先结算扬沙" => "Sand Stream first",
        "先结算护具" => "Armor first",
        "先结算森林瘴气" => "Forest Miasma first",
        "先结算特性" => "Ability first",
        "先结算 Amarys" => "Amarys first",
        "回复 90 HP" => "Heal 90 HP",
        "发动特性" => "Use Ability",
        "从牌库检索" => "Search deck",
        "开始检索" => "Start search",
        "抽 1 张牌" => "Draw 1 card",
        "放置 2 个伤害指示物" => "Place 2 damage counters",
        "放置 8 个伤害指示物" => "Place 8 damage counters",
        "查看牌库顶" => "Look at top cards",
        "确认效果" => "Confirm effect",
        "已处理必要选择" => "Required choices made",
        "开局准备" => "Setup",
        "上场" => "Promote",
        "攻击" => "Attack",
        "进化" => "Evolve",
        "放置竞技场" => "Play Stadium",
        "组合竞技场" => "Play split Stadium",
        "使用竞技场" => "Use Stadium",
        "先结算祝福" => "Blessing first",
        "先结算冰霜" => "Frost first",
        "先结算昏厥" => "Knock Out first",
        "复制" => "Copy",
        "选择能量" => "Choose Energy",
        "对局已经结束" => "Match over.",
        "不能替模型执行动作" => "You cannot act for the AI.",
        "请选择一个合法动作" => "Select a legal action.",
        "这个动作已不可用" => "This action is no longer available.",
        "回看时无法提交动作" => "You cannot play while reviewing.",
        "请先回到实时对局" => "Return to the live match.",
        "历史操作与当前玩家的选项不符" => {
            "The recorded action does not match your choices."
        }
        "对战记录序号不连续" => "Missing match frame.",
        "公开检索记录" => "Revealed searches",
        "公开的牌库顶" => "Revealed top cards",
        "公开返回记录" => "Revealed returns",
        "可查看的卡牌" => "Visible cards",
        "宝可梦与进化叠牌" => "Pokémon & evolution stack",
        "明置奖赏卡" => "Face-up Prizes",
        "检视的手牌" => "Inspected hand",
        "正在检索" => "Search",
        "裁判公开的卡牌" => "Judge reveals",
        "进化叠牌与附着卡" => "Evolution & attachments",
        "公开记录" => "Reveals",
        "弃牌区" => "Discard pile",
        "套牌已满，请先移除一张卡" => "Deck full. Remove a card first.",
        "原版本数量不足" => "Not enough copies of this print.",
        "请选择卡牌" => "Choose a card.",
        "至少加入 1 张基础宝可梦" => "Add at least one Basic Pokémon.",
        "每副套牌最多 1 张 ACE SPEC" => "One ACE SPEC per deck.",
        "请输入 1 到 48 个字符的套牌名称" => "Enter a deck name with 1–48 characters.",
        "请避开 Windows 保留的设备名称和文件名字符" => {
            "Avoid reserved names and filename characters."
        }
        "卡组不存在" => "Deck not found.",
        "无效座位" => "Invalid seat.",
        "套牌地区和卡库不匹配" => "This deck uses a different card pool.",
        "套牌中有当前环境不可用的卡牌" => {
            "This deck contains cards outside this format."
        }
        "只能换为当前环境中同一张卡的其他印刷" => {
            "Choose another print of this card in this format."
        }
        "已有同名套牌，请更换名称或覆盖原套牌" => {
            "A deck already uses that name. Rename or replace it."
        }
        "套牌名称不能以点开头或包含路径分隔符、冒号或控制字符" => {
            "Use a valid file name without a leading period."
        }
        "配对验证失败，或对方发送了无效消息" => {
            "Pairing failed or the peer sent an invalid message."
        }
        "连接已中断" => "Connection lost.",
        "无法直连房主，请检查配对码、网络和监听端口" => {
            "Cannot reach the host. Check the pairing code, network and port."
        }
        "配对码已过期，请重新开房" => "Code expired. Host another match.",
        "连接超时" => "Connection timed out.",
        "联机局面无效或与本地卡库不兼容" => {
            "Invalid match frame or incompatible card library."
        }
        "请提供可访问的地址和端口" => "Enter a reachable address and port.",
        "已取消配对" => "Pairing canceled.",
        "此席位已有人使用" => "Seat already taken.",
        "双方须使用相同语言的标准环境" => "Both players must use the same card pool.",
        "双方卡库版本不一致" => "Card library versions differ.",
        "套牌未通过标准环境校验" => "Deck failed Standard validation.",
        "对局尚未开始" => "The match has not started.",
        "服务器无法创建对局记录，请检查保存目录" => {
            "The host could not create a recording. Check the output folder."
        }
        "房主已离开" => "The host left.",
        "联机协议错误" => "Network protocol error.",
        "正在等待服务器确认" => "Waiting for confirmation.",
        "当前不是你的行动，或局面已更新" => {
            "Not your turn or the board has changed."
        }
        "未能提交操作" => "Could not submit the move.",
        "无法保存套牌" => "Unable to save deck",
        "无法新建套牌" => "Unable to create deck",
        "无法读取赛事牌表" => "Unable to open event decks",
        "赛事牌表格式错误" => "Invalid event deck list",
        "无效的配对码，请完整复制房主提供的代码" => {
            "Invalid code. Copy the entire pairing code from the host."
        }
        "随机" => "Random",
        "环境" => "Format",
        "CN 20.0" => "CN 20.0",
        "搜索卡组或分组" => "Search decks or groups",
        "输入自定义分组，如 比赛 / 测试" => "Custom group, e.g. Event / Testing",
        "设置分组" => "Set group",
        "新手预组" => "Starters",
        "示例卡组" => "Examples",
        "20.0 社区" => "20.0 Decks",
        "赛事 32 强" => "Top 32",
        "自定义 · 未分组" => "Custom · Ungrouped",
        "福州赛事" => "Fuzhou Event",
        "Las Vegas 赛事" => "Las Vegas Event",
        "未分组" => "Ungrouped",
        "请先选择或保存自定义卡组" => "Select or save a custom deck first.",
        "仅自定义卡组可以设置分组" => "Only custom decks can be assigned to a group.",
        "分组名称最多 24 个字符，且不能包含控制字符" => {
            "Group names allow up to 24 characters without control characters."
        }
        "免责声明" => "Disclaimer",
        "控制台" => "Console",
        "开发者控制台" => "Developer console",
        "打开控制台" => "Open console",
        "执行" => "Run",
        "清空" => "Clear",
        "快捷键 ` / F12" => "Shortcut ` / F12",
        "也可随时按键盘 ` 或 F12 开关控制台。" => "You can also press ` or F12 anytime.",
        "关闭后跳过开启动画与对战飞行特效。" => "Skips startup intro and battle flight effects.",
        "点击或按任意键跳过" => "Click or press any key to skip",
        "导入文本" => "Import text",
        "导入文本卡组" => "Import deck from text",
        "粘贴 PTCGL / Limitless 卡表文本…" => "Paste PTCGL / Limitless deck list…",
        "粘贴剪贴板" => "Paste clipboard",
        "解析并导入" => "Parse & import",
        "导入卡组" => "Imported deck",
        "复制直达链接" => "Copy link",
        "已复制链接" => "Link copied",
        "配对码与 ptcg:// 链接在 10 分钟内有效，支持 IPv4 与 IPv6。" => {
            "PIN and ptcg:// links expire in 10 minutes (IPv4 & IPv6)."
        }
        "剪贴板中的内容不像配对码或 ptcg:// 链接，请重新复制" => {
            "Clipboard does not contain a PIN or ptcg:// invite link."
        }
        "请先离开当前对局再打开联机链接" => "Leave the current match before opening an invite link.",
        "剪贴板中没有文本" => "Clipboard is empty.",
        "未能从文本中识别出当前卡池中的任何卡牌" => "No cards from this pool were recognized.",
        "CN 19.0" => "CN 19.0",
        "新分组名称" => "New group name",
        "新建" => "Create",
        "请输入 1 到 24 个字符的有效分组名称" => {
            "Enter a group name (1–24 characters)."
        }
        "默认分组名称不可新建或覆盖" => "Cannot create or overwrite a default group.",
        "默认分组不能删除或修改" => "Default groups cannot be modified or deleted.",
        "不能将自定义卡组移入默认分组" => "Custom decks cannot be moved into default groups.",
        "分组不存在" => "Group not found.",
        "直达链接" => "Invite link",
        "直达加入" => "Join via link",
        "粘贴或输入 ptcg://join?... 直达链接" => "Paste or enter ptcg://join?... link",
        "支持 IPv4 / IPv6 · ptcg://" => "IPv4 / IPv6 · ptcg://",
        "单机作弊与调试" => "Solo cheats & debug",
        "允许在单机模式下使用反悔、透视对手卡牌、摸牌、满血等；多人联机下强制禁用。" => {
            "Undo, peek opponent cards, draw, heal, etc. Strictly disabled in multiplayer."
        }
        "多人联机/回放 · 作弊功能已禁用" => "Multiplayer / replay · Cheats disabled",
        "多人联机或回放中已禁用此功能" => "Disabled in multiplayer or replay mode.",
        "多人联机或回放模式下已强制禁用作弊功能" => "Cheats are strictly disabled in multiplayer.",
        "作弊: 开" => "Cheats: On",
        "作弊: 关" => "Cheats: Off",
        "反悔一步" => "Undo",
        "看对手手牌" => "Peek hand",
        "看对手奖赏" => "Peek prizes",
        "看对手牌库顶" => "Peek top 5",
        "摸1张" => "Draw 1",
        "全场满血" => "Heal all",
        "直接胜" => "Force win",
        other => other,
    }
}
