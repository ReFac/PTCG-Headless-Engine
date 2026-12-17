# 在 macOS 上构建桌面端

[English](macos.md) · **简体中文** · [文档目录](README.zh-CN.md)

本地安装包仅支持 Apple 芯片 Mac（arm64）。在项目根目录执行 `./scripts/gui.sh` 可直接运行[桌面端](engine/desktop.zh-CN.md)。制作本地安装包需要 Rust、Xcode 命令行工具和 Python 3.11 或更高版本。

```sh
rustup target add aarch64-apple-darwin
python3 scripts/package_macos.py
```

安装包及其 SHA-256 校验文件生成在 `dist/`。在该目录用 `shasum -a 256 -c PTCG-headless-0.1.5-macOS-AppleSilicon.pkg.sha256` 核对哈希。安装目标是 macOS 14 或更新版本的「应用程序」目录。应用使用临时签名，安装包没有开发者签名或 Apple 公证。

脚本只复制运行所需的卡库、预设牌组、图标与指南。个人文件保存在 `~/Library/Application Support/PTCG/`。升级前可备份这个文件夹。自定义牌组在 `decks/custom`，本机导入的卡图在 `mods/card-art`。公开版使用贪心和随机策略，仓库不包含 Mod 包和模型权重。

在「Mod 管理器」中选择本机卡面和卡背，详细路径见[卡图指南](cards/art.zh-CN.md)。

界面语言、音量和动效在「设置」中调整。偏好保存在个人目录的 `mods/desktop.json`。

在「设置」→「对战记录」管理 `recordings/` 中的本机回放。

桌面端寻找局域网房间时需要本地网络权限。连接步骤见[双人联机](engine/pair.zh-CN.md)。

「再来一局」会保留上次的播放倍速，最高 10×。
