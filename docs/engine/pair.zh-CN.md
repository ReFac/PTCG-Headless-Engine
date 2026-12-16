# 双人联机与操作记录

[English](pair.md) · **简体中文** · [文档目录](../README.zh-CN.md)

## 两台电脑直接对战

两边使用相同版本的项目。Linux 和 macOS 运行 `./scripts/gui.sh`，Windows 运行 `.\scripts\gui.cmd` 或便携版的 `ptcg-desktop.exe`。在「对战中心」选择相同的简中或英文标准环境，再选择「双人联机」。每人独立选择左侧卡组，印刷版本可以不同。

1. 房主点击「创建对局」，再点「复制配对码」，私下发给另一名玩家。
2. 另一方点「粘贴」和「加入对局」。服务器验证卡库版本、语言和各自的 60 张牌，验证通过后自动开局。
3. 双方都在下方操作自己的卡，点击或拖动出牌。只有当前行动方可以提交动作。双方都可主动认输，也可查看各自的历史记录。回看期间仍会接收新局面，回到现场才能操作。

**只和可信的房主或服务器对战。** 联机前双方会看到记录提示。服务端负责洗牌和裁定，持有双方牌表、种子和操作记录，可以重建所有手牌。客户端只收到自己有权查看的局面，房主电脑上的服务端仍能看到完整对局。配对码包含地址和入场密钥，拿到有效配对码的人可以占用对应席位，请勿公开。

配对码有效期为 10 分钟。席位占用后不能再次使用，两人到齐后停止监听。连接采用 TCP 和 [Noise NNpsk0](https://noiseprotocol.org/noise.html#pre-shared-symmetric-keys)，每席使用独立的随机密钥。双方先完成握手，再交换牌表和局面。无需账号或中央配对服务。

## 网络范围

桌面房主自动选取本机地址和临时端口。优先在同一局域网或已有的虚拟局域网中使用。双方必须能通过 TCP 访问配对码中的地址。当前没有自动 NAT 穿透、第三方中继、掉线重连或云端存档。

[Windows](../windows.zh-CN.md) 源码版将以下命令中的 `./scripts/server.sh` 换成 `.\scripts\server.cmd`，便携版换成 `.\ptcg-server.exe`。

若房主有多个网络接口、使用端口映射，或希望两名玩家都通过客户端连接，可在双方都能访问的电脑上启动独立服务。以下命令在仓库根目录执行，服务每次只运行一局。

```sh
./scripts/server.sh serve zh-CN --listen 0.0.0.0:48960
```

命令输出一行 JSON，`codes[0]` 和 `codes[1]` 分别对应两个席位。将两条码分别私发给对应玩家，两人都在桌面端选择「加入对局」。英文环境将 `zh-CN` 换为 `en`。不要把含有配对码的标准输出转发到公共日志。

- `--listen` 指定本机监听地址和端口。默认监听所有 IPv4 接口，系统自动分配端口。只在同一台电脑测试时，可用 `127.0.0.1:0`。
- `--advertise` 指定写入配对码的可达 IP 和端口，支持 IPv4 和带方括号的 IPv6。端口映射需事先配置好。
- `--records` 指定私密日志目录，默认是项目下的 `recordings/`。该目录已由 Git 忽略。
- 没有桌面环境时，`cargo build --locked --release --manifest-path net/Cargo.toml` 即可构建独立服务端 `net/target/release/ptcg-server`。从仓库外运行时可用 `PTCG_HEADLESS_ROOT` 指向项目根目录。

## 无窗口客户端

`host` 在本机同时运行房主服务和一名玩家，输出访客码。`join` 从标准输入第一行读取配对码，可以连接桌面房主、命令行房主或独立服务。两条命令分别在两个终端运行。

```sh
./scripts/server.sh host zh-CN decks/fuzhou/01.json
./scripts/server.sh join zh-CN decks/fuzhou/02.json
```

客户端以 JSONL 输出事件。`type=frame` 时，`state.revision` 是当前局面版本，`state.frame.labels` 是本方可选行动。两端均把本方显示为 0。用最新版本和从 0 开始的动作索引提交，例如 `{"revision":0,"action":0}`。认输需要显式提交，例如 `{"revision":12,"concede":true}`。每次提交后等待下一帧。过期、越权和越界输入不会推进对局。关闭输入或断开连接会中止对局。

## 核验并导出操作记录

服务端逐步写入 `recordings/pair-<对局编号>.jsonl`。文件包含卡库指纹、双方套牌、随机种子、实际席位、阶段、选择索引、动作及终局奖励，不保存配对码。Unix 下创建文件的权限为 0600。正常结束产生 `end` 记录，检测到掉线时写入 `abort`。进程被强制终止可能只留下不完整的前缀。

将示例中的文件名换成已完成的对局。输出文件必须尚不存在。

```sh
./scripts/server.sh export recordings/pair-EXAMPLE.jsonl recordings/decisions.jsonl
```

导出器按原种子在双人规则下重放，逐步验证卡库、合法动作、观察摘要和最终结果。中断、截断、缺失终局、文件损坏和卡库不匹配的对局会被拒绝。认输保留胜负和此前真实选择，认输指令本身不计为出牌动作。没有任何决策就认输时会得到空文件。

| JSONL 字段 | 含义 |
| --- | --- |
| `observation` | 当前行动方所见局面和合法动作，使用引擎原始席位编号 |
| `action_index`、`action` | 选中的动作，满足 `observation.actions[action_index] == action` |
| `reward`、`terminal_reason` | 行动方视角的终局奖励与结束原因 |
| `match_id`、`revision`、`seat` | 对局编号、动作前的局面版本和原始席位 |
| `region`、`catalog_sha256` | 卡库地区与版本指纹 |

**导出文件仍需保密。** 文件省略了随机种子和完整牌表，但逐行记录了双方在各自行动时的可见手牌。请勿将整份文件发给对手或上传到公开仓库。
