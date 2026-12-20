# PTCG-headless · Windows x64

解压整个压缩包到可写目录，双击 **ptcg-desktop.exe**。不要直接在 ZIP 里运行，也不要单独移动 EXE。便携版包含简中和英文卡库、预设套牌、人机对战及观战所需的默认模型。运行便携版无需 Rust 或 Python。

Extract the complete folder to a writable location and run **ptcg-desktop.exe**. Keep the executables together with the data, decks and models folders. The Windows x64 package includes the desktop client, headless engine and multiplayer server. The desktop uses a Chinese UI and supports both card pools.

## 使用便携版

建议使用 Windows 10 22H2 或 Windows 11 的 64 位版本。桌面使用 Direct3D 11 和 DirectWrite，界面优先选用微软雅黑。若出现方框字，可在 Windows 的语言设置中安装简体中文补充字体。命令行和独立服务器无需打开桌面窗口。

- 在「对战中心」切换简中或英文环境，再选择卡组。「卡组管理」保存的自定义套牌位于 `decks\custom`。
- 选择「Player VS Player」，由一方创建对局并私下分享配对码。两人需在相同标准环境且能通过 TCP 直连。需要时只在可信网络上允许对应应用入站。没有自动 NAT 穿透和掉线重连。
- 房主在 `recordings` 保存双方可复现的操作日志。双方都应知情并同意。配对码包含地址和入场密钥，只交给对应玩家。网络细节和训练字段见便携包里的 `pair.md` 或源码中的 `docs\engine\pair.md`。
- 在「Mod 管理器」中点击「打开目录」，把本地包放到 `mods\card-art` 下，点击「刷新」并选择包名。路径示例为 `mods\card-art\我的卡图\en\JTG\JTG-30.png`。选「原版卡面」即可关闭。便携版不附带外部正面卡图。
- 在「Mod 管理器」的「卡背」页选择 NOVA、Navy Compass 或原版卡背。点击「打开目录」，放入 `我的卡背\back.png`，点击「刷新」后可选择自己的卡背。
- 更新便携版时，保留自己的 `recordings`、`decks\custom` 和 `mods\card-art`。旧录像的复核还需要原卡库和规则版本，请保留对应版本。

在解压后的目录打开 PowerShell。下列命令分别启动简中单局、英文单局和独立的简中配对服务器。

```powershell
.\ptcg-headless.exe run zh-CN decks\fuzhou\01.json decks\fuzhou\02.json 1 42
.\ptcg-headless.exe run en decks\en-event\01.json decks\en-event\02.json 1 42
.\ptcg-server.exe serve zh-CN --listen 0.0.0.0:48960
```

独立服务器打印两个席位的配对码，两名玩家分别使用不同的码加入。将示例中的录像名换成实际文件名，即可校验并导出训练样本。输出文件必须尚不存在。

```powershell
.\ptcg-server.exe export .\recordings\pair-EXAMPLE.jsonl .\recordings\decisions.jsonl
```

`local-client.exe` 和 `cardlab.exe` 提供 JSONL 接口。GUI 在本地绘制卡面，不依赖预生成 SVG。需要独立卡图文件时，运行 `.\card-images.exe` 在 `data\art` 生成。

## 从源码构建

安装 [Rust stable MSVC](https://rust-lang.github.io/rustup/installation/windows-msvc.html)，并在 Visual Studio Installer 中选择「使用 C++ 的桌面开发」、x64 MSVC 工具和 Windows 10 或 11 SDK。GPUI 构建时需要 SDK 提供的 `fxc.exe`。如果未能自动定位，请将 `GPUI_FXC_PATH` 设置为该文件的完整路径。原生 Windows 构建不需要 Wine、MinGW 或 Unix shell。

在源码根目录的 PowerShell 中执行下面的命令。第一条打开桌面。第二条在没有桌面窗口的情况下启动服务器。

```powershell
.\scripts\gui.cmd
.\scripts\server.cmd serve zh-CN --listen 127.0.0.1:48960
```

训练示例需要源码及 Python 3.10 或更高版本。先构建训练用的可执行程序，再从登记牌表中选取简中对局。

```powershell
$env:PYTHONUTF8 = '1'
python -m pip install -r tools\requirements.txt
cargo build --locked --release --bins --examples
python examples\train.py --region zh-CN --episodes 10 --model target\demo-model.json
```

如要检查并重新打包，安装 rustfmt、Clippy 和上述 Python 依赖，然后运行 `.\scripts\check.cmd`。检查通过后会生成 `target\PTCG-headless-windows-x64.zip`。项目中历史批量实验的 `.sh` 脚本仍需 Bash。
