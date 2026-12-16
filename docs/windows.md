# PTCG Headless Engine · Windows x64

如果已按下方步骤生成便携包，请将整个压缩包解压到可写目录，双击 **ptcg-desktop.exe**。不要直接在 ZIP 里运行，也不要单独移动 EXE。便携版包含简中和英文卡库、预设套牌、无头引擎、双人联机服务和桌面端。运行便携版无需 Rust 或 Python。

Extract the complete folder to a writable location and run **ptcg-desktop.exe**. Keep the executables together with the data and decks folders. The Windows x64 package includes the desktop client, headless engine and multiplayer server. The desktop uses a Chinese UI and supports both card pools.

## 使用便携版

建议使用 Windows 10 22H2 或 Windows 11 的 64 位版本。桌面使用 Direct3D 11 和 DirectWrite，界面优先选用微软雅黑。若出现方框字，可在 Windows 的语言设置中安装简体中文补充字体。命令行和独立服务器无需打开桌面窗口。

- 在「对战中心」切换简中或英文环境，再选择卡组。「卡组管理」保存的自定义套牌位于 `decks\custom`。
- 选择「双人联机」，由一方创建对局并私下分享配对码。两人需在相同标准环境且能通过 TCP 直连。需要时只在可信网络上允许对应应用入站。没有自动 NAT 穿透和掉线重连。
- 房主在 `recordings` 保存双方可复现的操作日志。双方都应知情并同意。配对码包含地址和入场密钥，只交给对应玩家。网络细节和录像字段见便携包里的 `pair.md` 或源码中的 `docs\engine\pair.md`。
- 更新便携版时，保留自己的 `recordings` 和 `decks\custom`。旧录像的复核还需要原卡库和规则版本，请保留对应版本。

在解压后的目录打开 PowerShell。下列命令分别启动简中单局、英文单局和独立的简中配对服务器。

```powershell
.\ptcg-headless.exe run zh-CN decks\fuzhou\01.json decks\fuzhou\02.json 1 42
.\ptcg-headless.exe run en decks\en-event\01.json decks\en-event\02.json 1 42
.\ptcg-server.exe serve zh-CN --listen 0.0.0.0:48960
```

独立服务器打印两个席位的配对码，两名玩家分别使用不同的码加入。将示例中的录像名换成实际文件名，即可校验并导出操作记录。输出文件必须尚不存在。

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

只运行无头引擎时，在仓库根目录执行以下命令即可。Windows 下无需启动 GPUI 或生成卡图。

```powershell
cargo build --release --locked --bin ptcg-headless
.\target\release\ptcg-headless.exe run zh-CN decks\fuzhou\01.json decks\fuzhou\02.json 100 42
```

## 检查与打包

完整检查还需要 Python 3.10 或更高版本。以下命令会构建命令行引擎、桌面端和联机服务，验证卡库并运行测试。打包脚本会将可执行程序、卡库、预设套牌与使用说明写入 `target\PTCG-headless-windows-x64.zip`，并检查解压后能否独立运行。

```powershell
rustup component add rustfmt clippy
python -m pip install -r tools\requirements.txt
.\scripts\check.cmd
```
