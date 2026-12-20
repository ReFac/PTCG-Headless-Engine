# 双人联机与操作记录

## 两台电脑直接对战

两边使用相同版本的项目。Linux 和 macOS 运行 `./scripts/gui.sh`，Windows 运行 `.\scripts\gui.cmd` 或便携版的 `ptcg-desktop.exe`。在「对战中心」选择相同的简中或英文标准环境，再选择「Player VS Player」。每人独立选择左侧卡组，印刷版本可以不同。

1. 房主设置每步限时，点击「创建对局」并猜正反面，然后把六位 PIN 私下发给好友。默认不限时，启用后每次需要选择时开始计时，超时的一方判负。
2. 好友点「搜索局域网」，有多个结果时点击房间名切换。也可以手动填写可达的 IP 和端口。输入六位 PIN 后点「加入对局」。服务器验证卡库、语言和牌表后开始对战。
3. 双方在下方操作自己的牌，可随时回看自己的历史画面。回看或打开设置期间服务器继续计时。联机一方开启「实时帧率和延迟」后，毫秒数表示本机到房主服务的往返耗时。

房主服务负责洗牌和判定，持有牌表、随机种子和操作记录。双方只能从客户端看到各自的局面。局域网搜索使用 UDP 48761，房间只回应昵称、环境、端口和时限，六位 PIN 有效期为十分钟。访客使用 SPAKE2 协商此次连接的密钥，通过 Noise 握手后再传输牌表。房间最多接受八次 PIN 握手，双方到齐后停止搜索响应并关闭监听。

双方的桌面端各自写入本机 `recordings/match-*.ptcgr`。打开「设置」→「对战记录」可回放本方收到的画面。「房主日志」可查看单独的 `pair-*.jsonl`，只有完整且与卡库一致的日志可回放。删除回放和删除房主日志分别确认，文件留在各自电脑上。

## 网络范围

桌面房主自动选取本机地址和临时端口。优先在同一局域网或已有的虚拟局域网中使用。双方必须能通过 TCP 访问房主地址。当前没有自动 NAT 穿透、第三方中继、掉线重连或云端存档。

[Windows](../windows.md) 源码版将以下命令中的 `./scripts/server.sh` 换成 `.\scripts\server.cmd`，便携版换成 `.\ptcg-server.exe`。

命令行客户端继续使用原有长配对码，和桌面 PIN 房间分开。若要让两个命令行客户端连接独立服务，可在双方都能访问的电脑上启动独立服务。以下命令在仓库根目录执行，服务每次只运行一局。

```sh
./scripts/server.sh serve zh-CN --listen 0.0.0.0:48960
```

命令输出一行 JSON，`codes[0]` 和 `codes[1]` 分别对应两个席位。将两条码分别私发给对应玩家，两人分别通过命令行 join 加入。英文环境将 `zh-CN` 换为 `en`。不要把含有配对码的标准输出转发到公共日志。

- `--listen` 指定本机监听地址和端口。默认监听所有 IPv4 接口，系统自动分配端口。只在同一台电脑测试时，可用 `127.0.0.1:0`。
- `--advertise` 指定写入配对码的可达 IP 和端口，支持 IPv4 和带方括号的 IPv6。端口映射需事先配置好。
- `--records` 指定私密日志目录，默认是项目下的 `recordings/`。该目录已由 Git 忽略。
- 没有桌面环境时，`cargo build --locked --release --manifest-path net/Cargo.toml` 即可构建独立服务端 `net/target/release/ptcg-server`。从仓库外运行时可用 `PTCG_HEADLESS_ROOT` 指向项目根目录。

## 无窗口客户端

`host` 在本机同时运行房主服务和一名玩家，输出访客码。`join` 从标准输入第一行读取配对码，可以连接命令行房主或独立服务。两条命令分别在两个终端运行。

```sh
./scripts/server.sh host zh-CN decks/fuzhou/01.json
./scripts/server.sh join zh-CN decks/fuzhou/02.json
```

客户端以 JSONL 输出事件。`type=frame` 时，`state.revision` 是当前局面版本，`state.frame.labels` 是本方可选行动。两端均把本方显示为 0。用最新版本和从 0 开始的动作索引提交，例如 `{"revision":0,"action":0}`。认输需要显式提交，例如 `{"revision":12,"concede":true}`。每次提交后等待下一帧。过期、越权和越界输入不会推进对局。关闭输入或断开连接会中止对局。

## 导出训练样本

服务端逐步写入 `recordings/pair-<对局编号>.jsonl`。文件包含卡库指纹、双方套牌、随机种子、实际席位、阶段、选择索引、动作及终局奖励，不保存配对码。Unix 下创建文件的权限为 0600。正常结束产生 `end` 记录，检测到掉线时写入 `abort`。进程被强制终止可能只留下不完整的前缀。

将示例中的文件名换成已完成的对局。输出文件必须尚不存在。

```sh
./scripts/server.sh export recordings/pair-EXAMPLE.jsonl recordings/decisions.jsonl
```

导出器按原种子在双人规则下重放，逐步验证卡库、合法动作、观察摘要和最终结果。中断、截断、缺失终局、文件损坏和卡库不匹配的对局会被拒绝。认输保留胜负和此前真实选择，认输指令本身不会成为策略标签。没有任何决策就认输时会得到空文件。

| JSONL 字段 | 学习时的用法 |
| --- | --- |
| `observation` | 唯一的策略输入，包含该步行动方所见局面和合法动作，使用引擎原始席位编号 |
| `action_index`、`action` | 行为克隆标签，满足 `observation.actions[action_index] == action` |
| `reward`、`terminal_reason` | 行动方视角的终局奖励与结束原因，只作监督标签或筛选条件 |
| `match_id`、`revision`、`seat` | 按局划分训练集和测试集，按原始席位区分玩家，按版本还原时序 |
| `region`、`catalog_sha256` | 区分简中、英文环境和卡牌编号版本 |

导出文件不含随机种子或整副牌表，但不同行分别包含双方当时的手牌。整份文件仍需保密。训练时不要把另一方的手牌行、未来动作或终局奖励拼回当前输入。联机只证明有两端连接，无法认证玩家水平或排除脚本，建议在训练前筛选样本。

若要接入已有的 [高手示范流程](../experiments/master.md)，可使用下列命令。中间的 JSON 包含双方牌表和种子，按私密录像处理。

```sh
./scripts/server.sh annotate recordings/pair-EXAMPLE.jsonl recordings/private-master.json
cargo run --locked --release --example master -- annotate zh-CN recordings/private-master.json > recordings/teacher.jsonl
```

`annotate` 仅接受可在原有自动规则和合并印刷版本的卡库中等价重放的对局。认输、需要额外手动裁定或无法复现的对局请用 `export`。模型训练原有的赛事划分限制仍然生效。保存和导出录像不会自动更新权重。
