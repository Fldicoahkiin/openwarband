# 模组

[README](../../README.zh-CN.md) · [路线图](roadmap.md#operations) · **模组** · [改场景](editing.md) · [来源](provenance.md) · [English](../modules.md)

战团的一个模组就是一个文件夹。里面四十来个文本文件写着兵种、物品、菜单和脚本，由模块系统编译而成。这一页讲怎样运行一个模组、脚本按什么规则执行，以及怎样在自己的程序里读取和运行模组。

- [运行模组](#run)
- [脚本怎样执行](#scripts)
- [大地图上的队伍](#map)
- [上限](#limits)
- [数据表](#tables)
- [怎样描述一张表](#layouts)
- [在自己的程序里用](#rust)

<a id="run"></a>
## 运行模组

```sh
openwarband-window --game "C:/Games/MountBlade Warband" --module MyModule
```

引擎读取 `Modules` 里的这个文件夹，打开主菜单。开始新游戏时执行 `game_start`，以后照常运行触发器和 presentation。加上 `--campaign` 就跳过主菜单，直接开始。[能跑到哪一步](compatibility.md)看模组用了哪些操作：引擎还没有的会跳过，脚本接着执行下一条。

- 从创意工坊订阅的模组不用复制，写它的编号：`--module 875202420`。引擎在同一个 Steam 库的 `steamapps/workshop/content/48700` 里找。`openwarband modules --game …` 列出全部模组和它们的编号、名称、封面。它的存档、设置和配置都记在这个编号下；要改它的场景，先复制成自己的模组。
- 文字取自各张表，或者模组 `languages` 里的译文，例如 `languages/cns/troops.csv`，一行一条：`trp_player|…`。没有译文的保留表里的原文。`--texts de` 指定用哪个文件夹；不写时，`--language zh` 用 `cns`，否则用 `en`。字体和引擎自己的词也跟着它。
- `display_message` 说的话进日志。
- `display_log_message` 还会把这一行写进战役的消息记录，日期取自 `game_get_date_text`。
- 脚本里的错误也进日志，写明哪个脚本、第几个操作：`game_start 第 12 个操作（str_store_string）：没有 s300 这个文字寄存器`。
- [Lua 插件](script.md#module)用 `game.名称(…)` 调用操作和脚本，也能读写寄存器和全局变量。
- AI 用 [`module`](ai-tools.md#module) 做同样的事，还能让地图上过几个小时，看模组做了什么。
- `module.ini` 里的 `player_wounded_treshold` 和 `hero_wounded_treshold` 有效，来自这个文件的[参数](parameters.md)都是这样。模组没有写的，用 1.174 程序自己的默认值；它和 Native 写的不一定相同，例如 `time_multiplier` 是 0.15，Native 写 0.25。
- `dict_save` 和 `array_save_file` 把文件写进 `openwarband/files/MyModule`，和 [AI 用的文件](ai.md)放在同一处。`dict_load_file`、`array_load_file` 和删除文件的操作也在这里找。扩展名是 `.wsedict` 和 `.wsearray` 的文件和 WSE 通用。
- `shell_open_url` 先问玩家，同意后才在浏览器里打开网址。玩家能看到完整的服务器名，问题出现满一秒后，用自己的键盘或鼠标才能同意，窗口至少要有 800×600 像素；AI 的工具和录制都不能替他同意。服务器名前面有 `@`、带反斜杠，或者服务器名在 64 个字母的一行里放不下的网址不打开。玩家拒绝过的网址不再问，拒绝三次以后都不再问。只能打开 `http://`、`https://`、`ftp://` 和 `ts3server://`。
- `make_screenshot` 写进存档旁边的 `screenshots` 文件夹，文件名取第二个参数。JPG 改存为 PNG。
- `send_message_to_url` 这一类操作不发送任何内容，脚本收到的是请求失败的回答：`s0` 是 `ERROR`，或执行脚本为失败指定的那一个。`play_bink_file` 不放影片。
- `execute_server_console_command` 执行改变服务器上游戏的命令。管理员、请玩家离开和关闭服务器的命令只由开服的人使用。
- `str_store_module_setting` 读 `module_config.ini` 里某一节的设置，模组可以把自己的设置写在那里。
- 菜单、对话和 [presentation](screens.md) 的样子和原版一样。打开其中一个时鼠标是自由的，Esc 交给脚本。AI 用 `module` 做选择。
- 主菜单的“自定义战斗”和原版一样，执行 `game_quick_start`，再打开模组的第三个 presentation。它改动的东西在开始战役时还原。
- 脚本让玩家进场景时，场景会打开，玩家在里面走动和战斗。
- 脚本能用 `mission_cam_…` 移动任务里的镜头，调它看多宽，给画面盖上颜色；还能加粒子和灯，选时刻、雾、雨雪、天空和光。火把会照亮拿着它的人周围。镜头不能往旁边歪，天空要在任务开始以前选才有用。
- 玩家按 R 在第一人称和第三人称之间换。
- 大地图会运转：队伍赶路、追击、逃跑、交战，玩家会遇到它们。AI 用 `module` 从一座城走到另一座城。
- [画出大地图](map.md)。
- [ ] 主菜单里的教程是灰的，点了没有反应。
- [ ] 玩家建立角色。在这之前，战役直接用模组里的那个角色。
- 几个人可以[联机玩](multiplayer.md)。一个人玩时 `multiplayer_is_server` 不成立，也没有玩家。

<a id="scripts"></a>
## 脚本怎样执行

规则同 WSE2 1.1.5.9。有几条容易忽略：

- `this_or_next` 的条件成立时，下一条操作会跳过，它不是条件也一样。下一条是循环的开头时，跳过的是循环里的第一条。脚本到了末尾，这个效果带到调用它的脚本里。
- `neg` 放在 `call_script` 前面不起作用，放在不会失败的操作前面会让它失败。
- 循环每一轮都重新读取终点。改循环变量不影响跑几轮。
- `break_loop` 和 `continue_loop` 指最里面的循环，中间隔着几层 `try_begin` 都一样。
- 除以 0 得 40000000。
- 操作要用的东西不存在时，例如 127 以上的寄存器，它什么也不做，要写入的变量保持原样，日志里写明哪里不对。条件多数仍算成立。
- `start_presentation` 要等调用它的脚本执行完，才打开 presentation。

触发器每隔一个检查间隔看一次条件。条件成立，过了延迟执行后果，然后停一个 re-arm 间隔。单位在大地图上是小时，在战斗和 presentation 里是秒。

<a id="map"></a>
## 大地图上的队伍

玩家的队伍在赶路，或者用 `rest_for_hours` 休息时，大地图上的时间才走。这时每支队伍做 `party_set_ai_behavior` 交代的事：

| | |
|---|---|
| `ai_bhvr_travel_to_party` | 去 `party_set_ai_object` 指定的队伍那里。到了城镇就进城，`party_get_cur_town` 给出是哪座城。带 `pf_auto_remove_in_town` 的队伍进城后消失 |
| `ai_bhvr_travel_to_point` | 去 `party_set_ai_target_position` 指定的位置 |
| `ai_bhvr_attack_party` | 追上去打。目标是玩家时执行 `game_event_party_encounter`，`encountered_party_is_attacker` 成立 |
| `ai_bhvr_patrol_location`、`ai_bhvr_patrol_party` | 四处走，离得越远、`party_set_ai_patrol_radius` 越小，越往回走 |
| `ai_bhvr_escort_party` | 走在一支队伍旁边 |
| `ai_bhvr_avoid_party`、`ai_bhvr_driven_by_party` | 躲开一支队伍 |
| 其他 | 留在原地 |

遇到打得过的敌人，或者太强的敌人，队伍会暂时去做别的。`get_party_ai_current_behavior` 给出它此刻在做什么。它怎样决定、能看多远、走多快，别人之间的战斗怎样打，见[大地图](map.md#speed)。

队伍按 `map.txt` 里的地形绕开水和山，船只在水上走。让船去陆地时，它停在岸边，然后执行 `game_on_disembark`。

<a id="limits"></a>
## 上限

| | |
|---|---|
| 一个脚本连同它调用的，执行的操作 | 20 亿个，超过就中止 |
| 一层层调用的脚本 | 256 层，局部变量一共 1,048,576 个 |
| 一段文字 | 1 MiB，`{…}` 套 `{…}` 最多 32 层 |
| 正则表达式查找的文字 | 64 KiB |
| 字典和数组 | 一共 256 MiB，数组最多 14 维，里面的整数是 32 位 |
| 一次 `sleep_ms` | 10 秒 |
| 一个模组写的文件 | 每个 64 MiB，一共 1 GiB |
| 名称 | 1 KiB |
| 地图上的队伍 | 16,384 支，每支 512 组兵 |
| 一次 `inflict_casualties_to_party_group` 的打击 | 10,000 次 |
| 一个兵种、队伍、势力或任务的笔记 | 16 条 |
| 战役消息日志 | 16,384 行或 8 MiB，先删最早的 |

<a id="tables"></a>
## 数据表

`openwarband-module` 把每张表读成一行行有名称的字段。字段可以改，列表末尾可以加行。没有改过的内容按原样写回，逐字节相同。

```rust
use openwarband_module::{Value, read};

let mut table = read("troops.txt", std::fs::read("troops.txt")?)?;
let farmer = table.row_mut("troops", 12).unwrap();
*farmer.get_mut("strength").unwrap() = Value::Whole(9);
std::fs::write("troops.txt", table.write()?)?;
```

- **行的编号不变。** 别的表和所有脚本都用“第几个”来指一个兵种或物品，所以只能加在末尾，不能插在中间。
- **列表前面的数量**会跟着加的行一起变。
- **出错时说明位置**，例如 `scripts.txt:4: scripts 第 0 项 (game_start)：……`。
- **文字按字节保存。** 有的模组在一个文件里混用几种编码。
- **也能读更早的格式**：战团以前的游戏写出的对话、物品、声音和兵种。

`module.ini` 和 `game_variables.txt` 每行一个设置。改一个值时，旁边的注释和空格不动。

不想复制整个模组就改它的表，写一个[改动模组的插件](plugins.md)。

[ ] 能改所有表的编辑器。

<a id="layouts"></a>
## 怎样描述一张表

每张表有一份版式，样子和文件一样，只是在写数值的地方写名称。`party_templates.txt` 的版式是：

```text
partytemplatesfile version 1
{#templates}
[templates:{id$} {name$} {flags} {menu} {faction} {personality} [members=6:{troop} (troop>=0?{least} {most} {flags} )]
]
```

读和写用的是同一份。各种记号在 `crates/module/src/layout.rs` 开头有说明，全部版式在 `crates/module/src/tables.rs`。字段的名称按照公开的模块系统。

<a id="rust"></a>
## 在自己的程序里用

`openwarband-script` 不开窗口也能运行模组：

```rust
use openwarband_script::{Handed, Machine, Place};

let mut machine = Machine::open("Modules/MyModule".as_ref())?;
machine.begin();                                 // game_start
machine.travel(24.0);                            // 大地图上过一天，触发器照常运行
let gold = machine.call("store_troop_gold", &[Handed::Number(0), Handed::Number(0)])?.values[0];
machine.event(Place::Mission(3), -28, &[0, 1, 25]);
std::fs::write("game.sav", machine.save())?;
```

`openwarband-layers` 的 `lay` 把插件叠在模组上，得到一个 `Folder`，用 `Machine::open_translated` 打开。读档前先用 `layers_of` 看存档带着哪些插件，照它来叠，编号才对得上。

| | |
|---|---|
| `call` | 执行一个操作，用 `call_script` 执行脚本。写得不对时，错误说明原因 |
| `begin`、`travel`、`step` | 开始战役、让大地图上过几个小时、让整个游戏过几毫秒。菜单或对话打开时，大地图上的时间不走 |
| `state.campaign.shown` | 玩家面前有什么：打开的 `menu`，带着文字和 `choices`；正在进行的 `talk`，带着上一句话和 `answers`；遇到的队伍 `met` |
| `choose`、`answer`、`proceed` | 在菜单里做选择、在对话里回答、没有话可说时继续 |
| `send`、`seen` | 让玩家的队伍去一个位置或一支队伍；列出玩家在大地图上看得到的队伍，每支有位置、朝向、名称、图标、颜色、旗帜和特效 |
| `context_menu`、`context_choice` | 大地图上点队伍时菜单里有什么；选其中一项 |
| `take_mission`、`back` | 脚本是否让玩家进了场景；从场景回来，菜单会重新打开 |
| `event`、`happen`、`pass` | 告诉一处的触发器发生了什么，或者过了多少时间。触发器用 `set_trigger_result` 设的结果会返回 |
| `hook_operation`、`hook_script` | 在操作或脚本执行前先问一个函数。它可以改数值、换成别的做法，或者让它失败。几个函数挂在同一处时，按加入的先后问，第一个说“不”的算数 |
| `add_trigger` | 加一个触发器 |
| `take_events` | 给玩家看和听的，例如一行文字、一个声音，带着数值和填好的文字 |
| `host`、`join`、`drop_player`、`close` | 开一个可以几个人玩的游戏，服务器这边有没有人玩都行；让人进来、离开；结束。关于服务器和玩家的操作都对它起作用。发给别人的消息从 `online.take_mail` 取，别人发来的交给 `online.arrive`。`net` 包负责把它们送过[网络](multiplayer.md) |
| `buy`、`sell`、`offers`、`hire`、`promote`、`sell_prisoners` | 像原版的窗口那样交易，价格由模组定：`game_get_item_buy_price_factor`、`game_get_join_cost`、`game_get_upgrade_cost` 等。买卖以后执行 `game_event_buy_item` 和 `game_event_sell_item` |
| `open_goods`、`open_people`、`dealing`、`move_thing`、`pass_thing`、`price_over`、`going`、`go_over`、`close_dealing` | 物品窗口和部队窗口：开着的是哪一种，什么能过去、要多少钱，关闭前要回答什么。脚本请求的窗口由 `settle` 打开 |
| `money_text`、`item_texts`、`note`、`statistics`、`scene_name`、`mission_options` | 窗口里由模组写的文字，来自 `game_get_…` 这些脚本 |
| `name_player`、`show_cheats`、`command`、`url_response` | 告诉模组：玩家取了名字、要打开作弊菜单、输入了命令，以及服务器回了什么 |
| `hear_chat`、`hear_command`、`tell_saved`、`tell_loaded`、`may_open` | 执行 WSE2 加的脚本：聊天、服务器不认识的命令、存档和窗口，即 `wse_chat_message_received`、`wse_console_command_received`、`wse_game_saved`、`wse_savegame_loaded` 和 `wse_window_opened` |
| `take_requests`、`answer_request` | 脚本用 `send_message_to_url_advanced` 向网页要什么，以及网页的回答。发不发由运行引擎的程序决定 |
| `lua` | 执行 `lua_call` 指名的函数，结果留在栈上，用 `lua_to_int` 等读取 |
| `editing`、`touching`、`zoom` | 脚本知道的场景编辑器状态、攻击怎样碰到自己人和场景物件、玩家放大看的倍数 |
| `laws` | 可以换成你自己写法的战役规则：一支队伍怎样分给别的队伍、每组兵分到多少经验、一组兵的脸由什么数决定 |
| `options`、`keys` | 玩家的设置和按键 |
| `save`、`load` | 存档，随机数也在里面。模组在后面加了新的兵种、物品等，旧存档照常能读；次序变了就不读，错误里写明第一个对不上的名称 |
| `mistakes`、`missing` | 脚本里的错误，和跳过的操作，都带着位置 |

- [ ] 在 Lua 里挂钩和加触发器，名称和 WSE2 一样：`game.hookOperation`、`game.hookScript`、`game.addTrigger`。
