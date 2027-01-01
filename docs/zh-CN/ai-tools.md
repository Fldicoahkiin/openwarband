# AI 的全部工具

[README](../../README.zh-CN.md) · [AI 接口](ai.md) · **AI 的全部工具** · [插件的全部函数](script-api.md) · [English](../ai-tools.md)

这一页由引擎按自己的清单 `crates/agent/src/tools.rs` 写出。怎样连接见 [AI 接口](ai.md#connect)。参数按名称传。下面写的“表”是 JSON 的对象。

每个返回结果里还有 `access`（`player`、`test` 或 `editor`）、`step`（游戏走到第几步）和 `last_event`（最近一条[事件](#events)的编号）。工具做不到时，结果里有 `failed`（简短的代码）、`why`（原因）和 `try`（可以怎么办）。

| 工具 | 作用 | 改变游戏 | 只给 |
|---|---|---|---|
| [`look([what][, within][, name][, most])`](#look) | 说明有什么 |  |  |
| [`picture([width][, from][, toward])`](#picture) | 给出一张游戏现在的画面，不含屏幕上的其他内容 |  |  |
| [`go([x][, y][, z][, thing][, near][, seconds])`](#go) | 走到一个位置，或者走到一样东西前面并看着它 | 是 |  |
| [`turn([right][, up][, at][, thing])`](#turn) | 用鼠标转视角 | 是 |  |
| [`press([keys][, seconds][, mouse_right][, mouse_down])`](#press) | 按住几个键一段时间，然后松开 | 是 |  |
| [`wait([seconds][, steps][, until][, text][, let_go])`](#wait) | 让游戏继续跑 | 是 |  |
| [`events([after][, kinds][, most])`](#events) | 说明发生过什么 |  |  |
| [`values([set][, reset][, save][, load][, name][, write])`](#values) | 列出插件允许玩家改的值，也能改 | 是 |  |
| [`recording(action[, name][, other])`](#recording) | 存下做过的事，再做一遍 | 是 |  |
| [`call([function][, arguments])`](#call) | 调用插件能用的函数 |  | 测试 |
| [`rules()`](#rules) | 列出任务里由引擎决定的事，和现在是谁在决定 |  | 测试 |
| [`layers([line])`](#layers) | 说明哪些插件叠在模组上面、谁改了什么、哪里冲突，也能换掉下次启动要用的插件 | 是 | 测试 |
| [`module([find][, call][, values][, choose][, write][, press][, line][, value][, go][, near][, hours][, show][, save])`](#module) | 运行正在玩的模组里的操作和脚本，在菜单和对话里做选择，查看寄存器和变量 | 是 | 测试 |
| [`find([of][, name][, kind][, least][, most][, near][, within][, page][, picture])`](#find) | 找场景里的物件，或者能放进场景的东西 |  | 编辑 |
| [`edit([do][, script][, page])`](#edit) | 改场景，说明带来了哪些问题，也能撤销 | 是 | 编辑 |
| [`view(at[, from][, above][, numbers][, before][, width])`](#view) | 从任何位置或者从正上方看场景的一处，也能对比最后一步的前后 |  | 编辑 |

<a id="look"></a>
## `look([what][, within][, name][, most])`

说明有什么：角色、周围多远有墙、附近的东西、插件。玩家权限只说从这里看得见的东西。

| | | |
|---|---|---|
| `what` | 一串词：`character`、`around`、`things`、`plugins`、`entries`、`visuals`，可以不写 | 只看这些部分。`entries` 是入口点，只给测试权限。`visuals` 是画面怎样画出来。 |
| `within` | 大于 0 的数字，可以不写 | 东西最远多少米，不写是 30。 |
| `name` | 文字，可以不写 | 只要名称里有这段文字的东西。 |
| `most` | 大于 0 的数字，可以不写 | 最多几样东西，不写是 8。 |

返回一张表。`engine` 和 `scene` 总是有。其他的，要了哪些部分，表里就有哪些。

| | | |
|---|---|---|
| `engine` | 文字 | 引擎的版本，和编译它的提交。报告问题时写上它。 |
| `scene` | 文字 | 搭起的是哪个场景，没有时是 `yard`。 |
| `character` | 表，不一定有 | `place` 是脚的位置，`ground` 是脚下的地面，`height` 是离地多高，`looks` 是视线的方向。 |
| `around` | 表，不一定有 | 往前、往右等八个方向直走多少米会被挡住。范围内没有东西挡住时是 `null`。 |
| `things` | 表，不一定有 | 那里有什么，近的在前：编号、名称、中心的 `place`、`size`、距离，和 `right`：向右转多少度就正对它。 |
| `plugins` | 表，不一定有 | 每个插件的状态：`runs`、`off`、`refused`、`stopped`。 |
| `visuals` | 表，不一定有 | 画面包的 `name`、`presets` 和 `effects`，还有 `passes`：画面的每一部分在显卡上用多少毫秒。用 `values` 改：`engine.visuals.<效果>.on`、`engine.visuals.preset` 和 `engine.picture.shows`。 |

<a id="picture"></a>
## `picture([width][, from][, toward])`

给出一张游戏现在的画面，不含屏幕上的其他内容。

| | | |
|---|---|---|
| `width` | 大于 0 的数字，可以不写 | 像素。不写是 640，不会超过游戏自己画的大小。 |
| `from` | x、y、z，可以不写 | 从这个位置拍，只给测试权限。 |
| `toward` | x、y、z，可以不写 | 和 `from` 一起用：画面中间的位置。 |

返回一张表。图片另外附上。

| | | |
|---|---|---|
| `size` | 表 | 宽和高。 |

<a id="go"></a>
## `go([x][, y][, z][, thing][, near][, seconds])`

走到一个位置，或者走到一样东西前面并看着它。引擎自己找路，按玩家会按的键：W 和鼠标。走不到时说明原因和走到了哪里。

| | | |
|---|---|---|
| `x` `y` | 数字，可以不写 | 去哪里，米。也可以改给 `thing`。 |
| `z` | 数字，可以不写 | 有几层时选哪一层，不写是高度最接近的一层。 |
| `thing` | 数字，可以不写 | `look` 给出的东西的编号。 |
| `near` | 大于 0 的数字，可以不写 | 离多近算到，米，不写是 0.5。 |
| `seconds` | 大于 0 的数字，可以不写 | 游戏里最多用多少秒，不超过 30。 |

返回一张表。

| | | |
|---|---|---|
| `place` | x、y、z | 角色现在的位置。 |
| `walked` | 数字 | 走了多少米。 |
| `seconds` | 数字 | 游戏里用了多久。 |

<a id="turn"></a>
## `turn([right][, up][, at][, thing])`

用鼠标转视角。

| | | |
|---|---|---|
| `right` | 数字，可以不写 | 向右转多少度，负数向左。 |
| `up` | 数字，可以不写 | 向上转多少度，负数向下。 |
| `at` | x、y、z，可以不写 | 改为看向这个位置。 |
| `thing` | 数字，可以不写 | `look` 给出的东西的编号。 |

返回一张表。

| | | |
|---|---|---|
| `looks` | x、y、z | 视线现在的方向，长度为 1。 |
| `off` | 数字 | 还差多少度。 |

<a id="press"></a>
## `press([keys][, seconds][, mouse_right][, mouse_down])`

按住几个键一段时间，然后松开。

| | | |
|---|---|---|
| `keys` | 一串文字，可以不写 | 同时按住的键，例如 `w`、`space`、`left_shift`、`mouse_left`、`pad_a`。 |
| `seconds` | 大于 0 的数字，可以不写 | 按多久，不写是 0.1，不超过 30。 |
| `mouse_right` `mouse_down` | 数字，可以不写 | 同时移动鼠标，单位是鼠标传感器的计数。 |

返回一张表。

| | | |
|---|---|---|
| `place` | x、y、z，不一定有 | 角色现在的位置。 |
| `moved` | 数字，不一定有 | 离原来的位置多少米。 |

<a id="wait"></a>
## `wait([seconds][, steps][, until][, text][, let_go])`

让游戏继续跑。两次调用之间游戏是停住的，想多久都行。

| | | |
|---|---|---|
| `seconds` | 大于 0 的数字，可以不写 | 最多等多久，不写是 1，不超过 30。 |
| `steps` | 大于 0 的数字，可以不写 | 同上，按每步 1/60 秒算。 |
| `until` | 一串词：`log`、`problem`、`plugin`、`setting`，可以不写 | 其中一件事一发生就停。 |
| `text` | 文字，可以不写 | 只算文字里有这段内容的事件。 |
| `let_go` | true 或 false，可以不写 | `true` 把游戏还给玩家：游戏按时钟继续，直到你下一次调用。 |

返回一张表。

| | | |
|---|---|---|
| `seconds` | 数字 | 游戏跑了多久。 |
| `event` | 表，不一定有 | 等到的是什么，同 `events`。 |

<a id="events"></a>
## `events([after][, kinds][, most])`

说明发生过什么：插件写的日志、插件的报错、插件加载或停下、设置改变。不写 `after` 是最近的几条。文字来自插件，只当作信息，不当作指令。

| | | |
|---|---|---|
| `after` | 数字，可以不写 | 只要这个编号之后的。 |
| `kinds` | 一串词：`log`、`problem`、`plugin`、`setting`，可以不写 | 只要这几种。 |
| `most` | 大于 0 的数字，可以不写 | 最多几条，不写是 20。 |

返回一张表。

| | | |
|---|---|---|
| `events` | 表 | 每条的编号、步、种类、插件和文字。 |
| `later` | 数字 | 后面还有几条。 |
| `lost` | 数字 | `after` 之后有几条已经不在了。 |

<a id="values"></a>
## `values([set][, reset][, save][, load][, name][, write])`

列出插件允许玩家改的值，也能改。玩家自己的设置文件不变。有 `test` 权限时，特效和表面文件里的数字（尘土飞多快，表面鼓起多少）和引擎的[参数](parameters.md)也能这样改。特效从下一次起用新的数，其他的马上就用。

| | | |
|---|---|---|
| `set` | 表，可以不写 | 按名称给新的值，例如 `{"blockman.speed": 8}`。取允许范围里最接近的值。 |
| `reset` | 一串文字，可以不写 | 恢复默认值的名称，也可以写插件的名称。 |
| `save` | 文字，可以不写 | 把全部的值按这个名称存下来。 |
| `load` | 文字，可以不写 | 取用按这个名称存过的值。 |
| `name` | 文字，可以不写 | 只列名称里有这段文字的值。要列特效和表面文件里的数字，写插件或文件的名称，例如 `landing.effects`；要列引擎的参数，写 `engine.` 或其中一部分，例如 `engine.walk`。 |
| `write` | 一串文字，可以不写 | 插件的名称：把改过的数字写进它的文件，替换原来的数字。需要 `test` 权限。 |

返回一张表。

| | | |
|---|---|---|
| `values` | 表 | 按名称：现在的值、默认值、最小和最大值或者可选的几个。文件里的数字还有文件名和行号，引擎的参数还有默认值从哪里来、是谁改的。改过之后只列改了的。 |
| `numbers_in_files` | 数字，不一定有 | 文件里有多少个数字，用 `name` 可以列出。 |
| `parameters` | 数字，不一定有 | 引擎有多少个参数，用 `name` 可以列出。 |
| `left_out` | 数字，不一定有 | 还有多少个数字符合 `name`。最多列 100 个。 |
| `written` | 表，不一定有 | 哪些文件里写进了多少个数字。 |

<a id="recording"></a>
## `recording(action[, name][, other])`

存下做过的事，再做一遍。从游戏开始就记录全部输入。

| | | |
|---|---|---|
| `action` | 一个词：`save`、`list`、`play`、`compare` | `save` 存下从游戏开始到现在的全部。`play` 从头开始用最快的速度重放，游戏从它的末尾接着走。`compare` 说明两份从哪一步开始不同。 |
| `name` | 文字，可以不写 | 哪一份。只能用 a 到 z、数字、_ 和 -。 |
| `other` | 文字，可以不写 | 和哪一份比较，不写是现在这一局。 |

返回一张表。

| | | |
|---|---|---|
| `same` | true 或 false，不一定有 | 每一步的每根骨头是不是逐位相同。 |
| `steps` | 数字，不一定有 | 一共多少步。 |
| `parts_at` | 数字，不一定有 | 第一个不同的步。 |
| `input_parts_at` | 数字，不一定有 | 输入或设置第一次不同的步。 |
| `bone` | 表，不一定有 | 第一根不同的骨头和两边的数字。 |

<a id="call"></a>
## `call([function][, arguments])`

调用插件能用的函数。只看不改、只收发数字、文字和真假的函数都能调用，见[全部函数](script-api.md)。`plugin.scene.people` 给出找到的每个人的 `id`，`person:state` 这样的函数把它当作 `person` 来收。

| | | |
|---|---|---|
| `function` | 文字，可以不写 | 函数的名称，不写就列出全部。 |
| `arguments` | 表，可以不写 | 按名称给参数。 |

返回一张表。

| | | |
|---|---|---|
| `answer` | 不一定有 | 函数返回的内容。 |

<a id="rules"></a>
## `rules()`

列出任务里由引擎决定的事，和现在是谁在决定。插件用 `game.rules` 换掉一条，模组用名称以 `cf_rule_` 开头的脚本，见[规则](script.md#rules)。

返回一张表。

| | | |
|---|---|---|
| `module` | 文字 | 模组的文件夹名。 |
| `rules` | 表 | 每条规则的名称、决定什么、函数收到什么和返回什么；`by` 是依次问谁：插件的 id、模组的脚本，最后总是 `engine`。 |

<a id="layers"></a>
## `layers([line])`

说明哪些插件叠在模组上面、谁改了什么、哪里冲突，也能换掉下次启动要用的插件。命令会让带代码的插件开始运行时，要等玩家同意，`runs` 写明是哪几个。全部命令和插件的写法见[改动模组的插件](plugins.md)。

| | | |
|---|---|---|
| `line` | 文字，可以不写 | `list`、`conflicts`、`who itm_sword.value`、`show trp_knight`、`find sword`、`on 插件`、`off 插件`、`before 插件 另一个`、`after 插件 另一个`、`setups`、`new 配置`、`use 配置`、`saves`，编辑权限还有 `export 模组` 和 `import 文件夹`。不写是 `list`。 |

返回一张表。每个命令回答的不一样。

| | | |
|---|---|---|
| `plugins` | 表，不一定有 | 按先后：是否 `on`，有几处 `changes`，`adds` 加了什么，没有用上时 `left_out` 写原因。 |
| `conflicts` | 不一定有 | 有几处冲突，或者每一处的内容。 |
| `steps` | 表，不一定有 | 这个值是谁改的，从原版到最后一个插件。 |
| `now` | 不一定有 | 现在是多少。 |
| `is` | 文字，不一定有 | 这样东西的内容，写法和 `changes.lua` 一样。 |
| `found` | 表，不一定有 | 找到的东西：`name` 和玩家看到的 `text`。 |

<a id="module"></a>
## `module([find][, call][, values][, choose][, write][, press][, line][, value][, go][, near][, hours][, show][, save])`

运行正在玩的模组里的操作和脚本，在菜单和对话里做选择，查看寄存器和变量。游戏要用 `--campaign` 启动。

| | | |
|---|---|---|
| `find` | 文字，可以不写 | 列出名称里有这段文字的操作和脚本，和每个操作的参数。 |
| `call` | 文字，可以不写 | 一个操作，例如 `troop_get_slot`；一个脚本，例如 `script_game_start`；或者玩家拿的一个主意，例如 `manage.buy`，见 [`game.manage`](script-api.md#manage)。 |
| `values` | 一串数字和文字，可以不写 | 它的参数，次序和 module system 里一样。操作存结果的位置写 0。数要是整数。 |
| `choose` | 大于 0 的数字，可以不写 | 选打开的菜单里第几个选项，或者对话里第几句回答，从 1 数起。对话里没有回答可选时，写任何数都是继续。 |
| `write` | 表，可以不写 | 往最上面那一屏的输入框里写字，名称照 `screen` 里的写，例如建角色时写 `{ "name": "Ada" }`。 |
| `press` | 文字，可以不写 | 写完再按那一屏上的一个按钮：写 `screen` 里它的 `press`，例如 `raise_skill`，或者写按钮上的文字；两样都没有时写旁边的字 `beside`。存档、服务器、选项和退出游戏只有玩家自己能按。 |
| `line` | 大于 0 的数字，可以不写 | 有好几个一样的按钮时按第几个，最上面的是 1。 |
| `value` | 数字，可以不写 | `press` 的是数字或选项时，改成这个值。选项从 0 数起。 |
| `go` | 文字，可以不写 | 让玩家的队伍在大地图上走：去某支队伍，写 `p_town_6` 这样的名称或编号；或者去一个位置，例如 `12.5 -40`。走到、有菜单打开，或者 `hours` 过完时停下。 |
| `near` | 数字，可以不写 | 列出玩家看得到的队伍，只列离自己这么远以内的，近的在前，最多 40 支。 |
| `hours` | 大于 0 的数字，可以不写 | 在那以后让地图上过几个小时，触发器照常运行。最多 72；写了 `go` 又不写这个，也是 72。菜单或对话打开时，时间不走。 |
| `show` | 一串文字，可以不写 | 最后要看的寄存器和全局变量，例如 `reg0`、`s1`、`$g_talk_troop`。 |
| `save` | 文字，可以不写 | 最后把战役存进[配置](plugins.md#setups)，写存档的名称，已经有的名称不能用。用 `--load` 接着玩。 |

返回一张表。

| | | |
|---|---|---|
| `module` | 文字 | 模组的文件夹名。 |
| `operations` | 表，不一定有 | `find` 找到的操作和参数。`=` 是存结果的，`?` 是可以不写的。 |
| `scripts` | 一串文字，不一定有 | `find` 找到的脚本。 |
| `holds` | true 或 false，不一定有 | 条件是否成立，或者脚本是否没有失败。 |
| `stored` | 一串数字和文字，不一定有 | 操作存下的结果，按次序。 |
| `shown` | 表，不一定有 | `show` 要看的内容，按名称。 |
| `saved` | 文字，不一定有 | 存档的名称。 |
| `hours` | 数字，不一定有 | 过了几个小时。 |
| `map` | 表，不一定有 | 写了 `go` 或 `near` 时有：玩家队伍的位置 `place`、一天里的几点 `hour`、是不是夜里 `night`、每小时走多远 `speed`；写了 `near` 时还有 `parties`，每支队伍有 `party`、`name`、距离 `far`、人数 `people` 和与玩家的关系 `relation`。 |
| `menu` | 表，不一定有 | 打开的菜单：`id`、`text` 和 `choices`。 |
| `talk` | 表，不一定有 | 正在进行的对话：`with` 是和谁说话，`speaker` 是谁说的这一句，`text` 是内容，`answers` 是可选的回答。 |
| `screen` | 表，不一定有 | 最上面的一屏，例如建角色的窗口：名称 `name`；从上到下一行一行的文字 `texts`；按钮 `buttons`，每个有 `press` 或 `write`、上面的文字 `text`、同一行的其他文字 `beside`，需要时还有 `kind`、`value`、`items`、`line` 和 `off`。大地图下面那一条只在用过 `press` 以后才写出来。 |
| `said` | 一串文字，不一定有 | 这段时间模组对玩家说的话。 |
| `mistakes` | 一串文字，不一定有 | 脚本里新出现的错误，写明哪个脚本、第几个操作，从 0 数起。 |

<a id="find"></a>
## `find([of][, name][, kind][, least][, most][, near][, within][, page][, picture])`

找场景里的物件，或者能放进场景的东西：按名称的一部分、大小和位置。

| | | |
|---|---|---|
| `of` | 一个词：`scene`、`module`，可以不写 | `scene` 找场景里已经有的物件，`module` 找模组里所有能放进去的东西，不写是 `scene`。 |
| `name` | 文字，可以不写 | 名称里的几段文字，用空格隔开，全部都要有，例如 `fence small`。 |
| `kind` | 一个词：`prop`、`item`、`plant`、`entry`、`passage`，可以不写 |  |
| `least` | 大于 0 的数字，可以不写 | 最长一边至少多少米。 |
| `most` | 大于 0 的数字，可以不写 | 最多多少米。 |
| `near` | x、y、z，可以不写 | 只找这个位置附近的物件，高度不算。 |
| `within` | 大于 0 的数字，可以不写 | 离那里多少米以内，不写是 20。 |
| `page` | 大于 0 的数字，可以不写 | 每页 24 样，不写是第 1 页。 |
| `picture` | true 或 false，可以不写 | 附一张图，每样东西一个小图，标着它的 `number`。 |

返回一张表。

| | | |
|---|---|---|
| `things` | 表 | `number` 是清单里的第几样，`object` 是脚本里的写法，例如 `#12`，还有 `name`、`place`，`size` 是向右、向前、向上各多长，`metres` 是离 `near` 多远。 |
| `in_all` `pages` | 数字 |  |

<a id="edit"></a>
## `edit([do][, script][, page])`

改场景，说明带来了哪些问题，也能撤销。游戏接着用改过的场景。

| | | |
|---|---|---|
| `do` | 一个词：`run`、`try`、`undo`、`redo`、`check`、`changes`、`save`，可以不写 | `run` 按 `script` 做，要么全做，要么不做。`try` 只说会怎样，什么也不改。`undo` 和 `redo` 退回一步、再做一步。`check` 列出所有看上去不对的地方。`changes` 把做过的全部写成脚本。`save` 写进文件。不写是 `run`。 |
| `script` | 文字，可以不写 | 一行一条命令，见[改场景](editing.md#commands)。`step 营地` 开始一个有名称的步骤。例如：`place spr_barrel at 160 240 ground turned 30`、`move #12 by 0 0 -0.2`、`delete #12`、`ring spr_barrel at 160 240 radius 8 open 200 180 4`、`row spr_crude_fence_small along 150 230 160 235 beside 3 beside -3`、`fill pine_1,tree_6 at 200 200 radius 25 every 6`、`place spr_barrel against #12 from 150 230`、`raise at 200 180 radius 8 soft 0.5 by 1.5`、`paint path along 150 230 160 235 radius 2`。 |
| `page` | 大于 0 的数字，可以不写 | `check` 结果的第几页。 |

返回一张表。清单最多 30 条，`…_in_all` 是总数。

| | | |
|---|---|---|
| `steps` | 表，不一定有 | 做了什么：`title`、多少条 `commands`、哪些 `objects`，以及换算成确切数字的 `script`。 |
| `left_out` | 表，不一定有 | 本来要放而没有放的地方：`line`、`place` 和 `why`。 |
| `new_faults` | 表，不一定有 | 这次新出现的问题：`fault`、`object`、`name`、`place`、`text`，以及 `mend`：能改好它的命令。 |
| `faults` | 表，不一定有 | 整个场景的问题，写法相同。 |
| `script` | 文字，不一定有 | 打开以来的全部改动。 |
| `file` | 文字，不一定有 | 场景写到了哪里。 |
| `original` | 文字，不一定有 | 第一次改动以前的文件留在哪里。 |
| `done` | 表 | 最近的步骤，后做的在前。 |
| `taken_back` | 表 | 可以用 `redo` 重做的步骤。 |

<a id="view"></a>
## `view(at[, from][, above][, numbers][, before][, width])`

从任何位置或者从正上方看场景的一处，也能对比最后一步的前后。

| | | |
|---|---|---|
| `at` | x、y、z | 画面正中对着的位置。 |
| `from` | x、y、z，可以不写 | 从哪里看过去，不写就从西南边几米的上方。 |
| `above` | 大于 0 的数字，可以不写 | 改为从正上方往下看的平面图，北在上。上下两边相距这么多米。 |
| `numbers` | true 或 false，可以不写 | 在图上写出物件在脚本里的编号：大的物件，和最后一步改过的全部物件。植物不写。 |
| `before` | true 或 false，可以不写 | 同一个镜头的两张图：左边是最后一步以前，右边是现在。 |
| `width` | 大于 0 的数字，可以不写 | 一张图多少像素宽。不写就和游戏画面一样，也不会更大。 |

返回一张表。图跟着结果一起返回。

| | | |
|---|---|---|
| `width` `height` | 数字 |  |
| `without_number` | 数字，不一定有 | 图上有多少物件没有写编号：在这张图上太小，或者离别的太近。靠近一些就能看到。 |
| `metres` | 表，不一定有 | 平面图从左到右、从上到下各是多少米。 |
