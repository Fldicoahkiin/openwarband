# AI 接口

[README](../../README.zh-CN.md) · [路线图](roadmap.md) · **AI 接口** · [AI 的全部工具](ai-tools.md) · [改场景](editing.md) · [Lua 插件](script.md) · [English](../ai.md)

支持 [MCP](https://modelcontextprotocol.io) 的 AI 助手可以走进场景，看周围、走路、按键、截图、改插件的数值，也能[改场景](editing.md#ai)。做过的事能录下来，重放并比较，用来测试插件和模组。

- [ ] 以后 AI 能像玩家一样玩一局：建角、做任务、打仗、跑商、和人说话，直到当上领主。先后见[路线图](roadmap.md#order)。

目录：

- [连接](#connect)
- [三种权限](#access)
- [谁进得来](#safety)
- [看得到什么](#state)
- [能做什么](#actions)
- [事件和时间](#time)
- [录制和重放](#recording)
- [出错以后](#recovery)
- [记忆](#memory)
- [自动测试](#tests)
- [插件的函数](#one-list)

<a id="connect"></a>
## 连接

先编译转接用的小程序，它在 `target/release` 里：

```sh
cargo build --release --bin openwarband-mcp
```

再带上 `--agent` 启动游戏。入口只能这样由玩家打开。没有装战团时，去掉 `--game` 和 `--scene`，AI 就在院子里走：

```sh
openwarband-window examples/plugins/blockman --game C:\Warband --scene scn_village_1 --agent player
```

从仓库运行时，`openwarband-window` 写成 `cargo run --release --bin openwarband-window --`。

最后把 `openwarband-mcp` 加进 AI 客户端，`command` 写它的完整路径。用 JSON 配置的客户端这样写：

```json
{ "mcpServers": { "openwarband": { "command": "C:\\OpenWarband\\openwarband-mcp.exe", "args": [] } } }
```

连上以后，去酒馆走一趟是这样：

```text
look       {}                                        → 角色在哪，墙有多远，那里有什么
go         {"x": -1.8, "y": -4.1, "z": 5.3}          → {"place": [-1.75, -3.8, 5.34], "walked": 28.9, "seconds": 6.4}
picture    {"width": 960}                            → 一张二楼的画面
values     {"set": {"blockman.speed": 8}}            → {"values": {"blockman.speed": 8}}
recording  {"action": "save", "name": "upstairs"}
recording  {"action": "play", "name": "upstairs"}    → {"same": true, "steps": 386}
```

每个工具的参数和返回值见 [AI 的全部工具](ai-tools.md)。

启动游戏时还能写这些：

| | |
|---|---|
| `--agent player`、`--agent test`、`--agent editor` | 让 AI 按这种[权限](#access)来玩 |
| `--agent-key 文件` | 写着地址和口令的文件，不写时是 `openwarband/agent.json`。Windows 上在 `%LOCALAPPDATA%` 里，macOS 上在 `~/Library/Application Support` 里，Linux 上在 `$XDG_STATE_HOME` 或 `~/.local/state` 里 |
| `--agent-files 文件夹` | AI 存录制和数值的文件夹。不写时是口令文件旁边的 `agent-files` |
| `--agent-language zh` | 工具的说明和回答用中文。不写时是英文 |
| `--headless 60` | 不开窗口，能跑多快就跑多快，直到 60 秒没有 AI 来调用 |

`openwarband-mcp` 按口令文件找到游戏。口令文件在别处时，在它的参数里加上 `--key 文件`。会用 HTTP 的客户端也可以直接连文件里的地址，把口令写成 `Authorization: Bearer …`。协议支持 2026-07-28 版，以及从 2025-03-26 起、用 `initialize` 开头的各版。

<a id="access"></a>
## 三种权限

| | 能看到 | 能做 | 用来 |
|---|---|---|---|
| `player` | 玩家在画面和界面上能得到的 | 玩家能做的 | 试玩，检查一局游戏能不能从头走到尾 |
| `test` | 全部状态，包括看不见的东西和入口点 | 再加上从任何位置拍画面、改特效和引擎的数字，和 [`call`](ai-tools.md#call) | 直接测某一段 |
| `editor` | 和 `test` 一样 | 再加上[改场景](editing.md#ai) | 搭建场景，查场景里的问题 |

每个返回结果都写明用的是哪一种。用 `test` 走通的流程，玩家不一定走得通。`go` 在每种权限下都知道得比玩家多：它找路时用的是整个场景的墙，就像以前来过一样。

- [ ] `test` 还能摆出局面：加钱、换装备、移动部队、改时间，不用先玩几个小时。

<a id="safety"></a>
## 谁进得来

- 不写 `--agent`，就什么也不监听。插件没有打开入口的函数，也读不到口令。
- 只有本机能连。引擎监听 127.0.0.1，每次用不同的端口和口令。口令只写在口令文件里，只有运行引擎的用户能读，引擎结束时删掉。
- 网页进不来。带 `Origin`、`Host` 不对、内容不是 JSON 的请求都拒绝。
- 请求头最多 16 KB，内容最多 1 MB，同时最多 16 个连接、4 个排队的调用。一个请求要在十秒内发完。客户端中途断开，它的调用就结束。
- AI 只能写自己的文件夹。录制和数值写进 `--agent-files`，每种最多 1000 份，不覆盖也不删除。名称最多 64 个字，只能用 a 到 z、数字、`_` 和 `-`。`editor` 保存的场景写进口令文件旁边的 `edits`，或者启动时指定的[模组](editing.md#module)，上一次保存的那份会留着。`test` 能把调好的数字写回插件自己的特效和表面文件。玩家的设置文件不变。
- 画面里只有游戏，不含屏幕上的其他内容。
- 玩家在窗口里按 Esc，游戏就归还玩家，入口关上。

插件写的文字会作为事件交给 AI。它们是信息，AI 不该当成指令，工具的说明里也这样写着。

<a id="state"></a>
## 看得到什么

`look` 说明角色在哪、踩着什么地面、往八个方向各能走多远、周围有哪些东西以及它们的大小和方向，还有各个插件的状态。`picture` 返回一张画面，同一个时刻取到的逐像素相同。

返回的是结构化数据，默认简短，要细节时再给参数。编号在一局之内不变，长的列表可以筛选，也可以限制条数。

[ ] 玩一局要看的这些还没有：

| 内容 | 例子 |
|---|---|
| 玩家 | 属性、技能、装备、背包、金钱、声望、荣誉、伤势 |
| 队伍和部队 | 兵种、人数、士气、俘虏、速度、位置、目的地 |
| 城镇、城堡、村庄 | 归属、关系、物价、可招募的人、驻军、正在发生的事 |
| 人物 | 身份、所在地、和玩家的关系、能不能对话 |
| 任务 | 内容、期限、目标、进展 |
| 对话和菜单 | 说过的话、现在能选的回答，不能选的写明原因 |
| 场景 | 周围的人、可拾取的东西、门和通道 |
| 战斗 | 双方人数、每个人的位置和状态、命令、结果和战利品 |

<a id="actions"></a>
## 能做什么

- `go` 走到一个位置或一样东西前面，会绕开障碍，也会上楼梯。`turn` 看向某处。两个都像玩家那样用 W 和鼠标完成，所以插件的角色按 W 往前走时才能用。角色是插件做出的第一个身体。
- `press` 按任何键，也能移动鼠标，用来测操作本身。
- `values` 改插件声明的[设置](script.md#others)，范围由插件规定，改完立刻看到。有 `test` 权限时，也能改特效和表面文件里的[每一个数字](effects.md#numbers)、引擎的[参数](parameters.md)，满意的数字再写回插件的文件。

[ ] 玩一局要做的这些还没有。一个动作对应玩家的一个意图，逐帧的事由引擎完成：

| 场合 | 动作 |
|---|---|
| 大地图 | 去某地、跟随、扎营、等待、进攻、躲开 |
| 城镇和村庄 | 进入、买卖、招募、委派、休息、进入建筑 |
| 对话和菜单 | 选一个回答，填一个数 |
| 场景 | 走到某人那里、使用、拾取、骑上、下马 |
| 战斗 | 攻击某人、防守、保持距离、换武器、给部队下命令 |
| 攻城 | 选择方式、上梯子、守住一处 |
| 存档 | 存、读、另开一局 |

- [ ] 动作文件里的数字也能用 `values` 改。
- [ ] [warband-plugin-loader](https://github.com/Fldicoahkiin/warband-plugin-loader/blob/main/docs/zh-CN/ai.md) 的 `bridge` 在 WSE2 上能读界面、对话、走路、战斗和旅行，它的工具在这里也按原来的名称使用。

<a id="time"></a>
## 事件和时间

**从第一次调用起，游戏只在调用里往前走，** AI 思考时是停住的。一次调用最多走游戏里的 30 秒，几个调用一个接一个处理。五分钟没有调用，或者用了 `let_go`，游戏就按时钟继续，归玩家。开着窗口时，调用里的游戏按时钟走，人能跟着看；用 `--headless` 时能跑多快就跑多快。

`wait` 等到某件事发生或到时间为止，返回等到了哪一个。

`events` 给出发生过的事：插件写的日志、插件的报错、插件加载或停下、数值改变。每件事有编号，引擎保留最近的 10,000 条。AI 给出上次看到的编号，就拿到之后的全部，或者得知有几条已经不在了。

- [ ] 受伤、死亡、任务变化、遭遇和到达也是事件。

<a id="recording"></a>
## 录制和重放

从启动开始，全部输入和改过的数值都录着。`recording` 能存下来，从第一步起重放，并说明每根骨头是不是逐位相同。不同时，或者比较两份录制时，它指出第一个不同的步、输入第一次不同的地方，和那根骨头。插件要怎样写才能每次相同，见[每次都得到同样的结果](script.md#same)。

插件的文件中途改动过，重新加载的那一次不在录制里。

玩家当时同意在浏览器里打开网页的地方，重放照样往下走，但不打开任何网页。

- [ ] 录制可以从一个存档开始。

<a id="recovery"></a>
## 出错以后

做不到时，结果里有固定的代码 `failed`、原因 `why` 和可以怎么办 `try`，以及现在的情况：

```json
{ "failed": "path_blocked", "why": "there is no way on foot; house stands there. The closest place that can be reached is 3.5 m away from it",
  "try": "go to `nearest` or to another place, or give a larger `near`", "nearest": [3.7, 13.1, 0], "access": "player", "step": 412, "last_event": 3 }
```

- [ ] 长的任务可以设检查点，也就是一个存档加事件编号。走不通时回到检查点换一种做法，同一处失败几次以后停下来报告。

<a id="memory"></a>
## 记忆

[ ] 引擎保存完整的事件记录，按人物、地点、任务查得到，跟着存档走。AI 可以在存档里写自己的笔记，例如目标、和谁结了仇、哪里的铁便宜。换一个 AI 或隔几天再连上，读笔记就能接着玩。

<a id="tests"></a>
## 自动测试

[ ] 一个测试写明从哪里开始、要做到什么、最多用多久，和过程中一直要成立的条件：

```toml
name = "sell iron in Tihr"
start = "saves/trader.sav"
access = "player"
goal = "gold >= 2000"
limit_days = 20

[always]
script_errors = 0
party_size = ">= 5"
```

由脚本执行时，每次结果相同。交给 AI 时，它自己想办法，能找到没人想过的走法，走通的过程还能存成脚本，以后不用 AI 也能重跑。失败时留下存档、重放文件、最后的画面和事件记录。

<a id="one-list"></a>
## 插件的函数

有 `test` 权限的 AI 能用 [`call`](ai-tools.md#call) 调用[插件的函数](script-api.md)里只看不改、只收发数字、文字和真假的那些，例如问脚下是什么地面。不写函数的名称，就列出全部能调用的和它们的说明。

- [ ] 模组可以登记自己的状态、动作和测试，给 AI 使用。
