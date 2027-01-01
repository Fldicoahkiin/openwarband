# 改动模组的插件

[README](../../README.zh-CN.md) · [模组](modules.md) · [Lua 插件](script.md) · **改动模组的插件** · [AI 接口](ai.md) · [English](../plugins.md)

想给《潘德的预言》里的一把弓改价、加一个兵种，写一个小文件夹就行，里面只有你改的那几行。几个这样的插件可以一起用，模组自己的文件一个字节也不变，拿掉插件就回到原样。

- [从给一把弓改价开始](#first)
- [按名称写](#names)
- [数字、文字和标志](#values)
- [列表](#lists)
- [脚本和触发器里的操作](#operations)
- [对话和菜单](#talks)
- [模型、贴图、声音、场景和译文](#files)
- [拿来覆盖剧本的文件](#import)
- [次序和冲突](#order)
- [配置和存档](#setups)
- [用 Mod Organizer 2 管理](#mod-organizer)
- [全部命令](#commands)
- [导出成普通模组](#export)
- [写错的时候](#mistakes)

<a id="first"></a>
## 从给一把弓改价开始

建一个文件夹 `dear_bow`，里面放一个文件 `changes.lua`：

```lua
return {
	itm_long_bow = { value = 900 },
}
```

把文件夹放进 `openwarband/plugins`。这个位置在 Windows 上是 `%LOCALAPPDATA%\openwarband\plugins`，macOS 上是 `~/Library/Application Support/openwarband/plugins`，Linux 上是 `~/.local/state/openwarband/plugins`。然后看看弓现在多少钱、是谁改的：

```sh
openwarband layers --game C:\Warband --module "Prophesy of Pendor" who itm_long_bow.value
```

```json
{
  "path": "itm_long_bow.value",
  "now": "900",
  "steps": [
    { "module": "Native", "value": "145" },
    { "module": "Prophesy of Pendor", "value": "183" },
    { "plugin": "dear_bow", "value": "900", "file": "dear_bow/changes.lua", "line": 2 }
  ]
}
```

进游戏也不用别的步骤：

```sh
openwarband-window --game C:\Warband --module "Prophesy of Pendor"
```

主菜单最下面写着载入了哪些插件，终端里也有。一个都没有时，写的是从哪个文件夹找的。

在仓库里运行时，`openwarband` 写成 `cargo run --release --`，`openwarband-window` 写成 `cargo run --release --bin openwarband-window --`。插件放在别处时，两个程序都加 `--plugins 文件夹`。

[`examples/changes/moon_guard`](../../examples/changes/moon_guard/changes.lua) 是一个完整的例子：改一件物品的价，加一个兵种，开局时把三个这种兵交给玩家。Native、《潘德的预言》和《维京征服》都能用。

想让别人看懂它是什么、需要谁，加一个 `plugin.lua`，写法和 [Lua 插件](script.md#folder)一样，但只能直接写出数据，不能用代码算出来：改动在运行代码以前就叠好。它用 `requires` 要的插件也一样。一个插件可以既有 `changes.lua`，又有自己的 Lua 代码 `main.lua`。改动多了可以分成几个文件，放进文件夹 `module/`。

<a id="names"></a>
## 按名称写

等号左边是要改的东西。名称的开头说明它是哪一类，和模块系统里一样：

| 开头 | 是什么 | 开头 | 是什么 |
|---|---|---|---|
| `itm_` | 物品 | `script_` | 脚本 |
| `trp_` | 兵种和人物 | `mnu_` | 菜单 |
| `fac_` | 势力 | `mt_` | mission template |
| `p_` | 大地图上的队伍和城镇 | `prsnt_` | presentation |
| `pt_` | 队伍模板 | `str_` | 文字 |
| `qst_` | 任务 | `snd_`、`track_` | 声音、音乐 |
| `skl_` | 技能 | `mesh_`、`tableau_` | 界面用的网格、tableau |
| `scn_` | 场景 | `anim_`、`skin_` | 动作、皮肤 |
| `spr_` | 场景物件 | `psys_`、`pfx_` | 粒子、画面效果 |
| `icon_` | 大地图图标 | `ip_` | 说明页 |

- **改已有的**：写出要改的字段，其他字段不动。
- **加新的**：写 `like = "名称"`，照着一样已有的东西做，再写不同的地方；或者写 `new = true`，从空的开始。
- **删掉**：`remove = { "itm_a", "script_b" }`。编号会留着，内容变成空的，因为脚本和存档靠编号认东西。这个做法是推断，原版没有删除这回事。别处还提到它的地方要一起改。
- **两样东西同名时**，指的是第一个，和模块系统一样。第二个写成 `["itm_a#2"]`。

有哪些字段，用 `show` 看：

```sh
openwarband layers --game C:\Warband show trp_farmer
openwarband layers --game C:\Warband find bow
```

`show` 写出来的就是 `changes.lua` 的写法，可以直接抄进去改。

新东西总是排在最后。脚本里写着“从某个兵种到另一个兵种”的范围，不包括后来加的。

<a id="values"></a>
## 数字、文字和标志

```lua
return {
	itm_moon_blade = {
		like = "itm_hatchet",
		name = { en = "Moon Blade", zh = "月刃" },
		swing = "34|pierce",
		flags = "itp_type_one_handed_wpn|itp_primary|itp_merchandise",
		weight = 1.75,
	},
	trp_farmer = {
		upgrade = "trp_watchman",
		skills = { skl_athletics = 4 },
		proficiencies = { wpt_archery = 90 },
	},
	fac_outlaws = { relations = { fac_commoners = -0.6 } },
	str_yes = "Yes, of course.",
	["module.ini"] = { player_wounded_treshold = 20 },
}
```

| 写什么 | 怎样写 |
|---|---|
| 另一样东西 | 它的名称，例如 `upgrade = "trp_watchman"` |
| 标志 | 模块系统 `header_*.py` 里的名称，用 `\|` 连起来。也可以写数字，十六进制要放在引号里：`"0x10000"` |
| 伤害 | `"34\|pierce"`，另外两种是 `cut` 和 `blunt` |
| 玩家看到的文字 | 一段文字，或者每种语言一段：`{ en = "…", zh = "…" }`。其他语言写 `languages` 里文件夹的名称，例如 `de`。改了文字以后，模组原来的译文不再盖过它 |
| 技能、武器熟练度、势力关系 | 按名称只写要改的那几个。关系改一边，另一边跟着变 |
| 脸 | `faces = { face_1 = "0x…" }`，是游戏捏脸界面 Ctrl+E 给出的代码 |
| `module.ini`、`game_variables.txt` | 写出设置的名称和值 |

没有名称的表用文件名：`["map.txt"] = { vertices = { change = { { at = 5, z = 2 } } } }`。

<a id="lists"></a>
## 列表

```lua
return {
	trp_farmer = { items = { add = { "itm_hatchet" }, remove = { "itm_knife" } } },
	pt_looters = { members = { { "trp_looter", 5, 40 }, { troop = "trp_bandit", least = 1, most = 3 } } },
}
```

- `add` 和 `remove` 在原有的基础上加减，几个插件各加各的，都有效。
- 直接写一串就换掉整个列表。
- 一行有几个值时，可以按 `show` 里的先后写，也可以写出字段名。
- `change` 改其中一行：`{ at = 3, … }` 按位置，从 0 数起；`{ where = { … }, … }` 按内容，刚好有一行符合时才改。
- 有名称的行直接写名称，例如菜单的选项 `mno_…`。

兵种最多带 64 件物品，队伍模板最多 6 种兵，满了要先 `remove`。

<a id="operations"></a>
## 脚本和触发器里的操作

```lua
return {
	script_game_start = {
		run = {
			before = { { "assign", "$g_moon_days", 0 } },
			after = {
				{ "try_begin" },
					{ "troop_slot_eq", "trp_player", 7, 1 },
					{ "store_random_in_range", ":gold", 100, 300 },
					{ "troop_add_gold", "trp_player", ":gold" },
				{ "try_end" },
				{ "display_message", { en = "The moon is full.", zh = "月圆了。" } },
			},
		},
	},
	script_moon_rises = { new = true, run = { { "val_add", "$g_moon_days", 1 } } },
	simple_triggers = {
		add = { { 24, { { "call_script", "script_moon_rises" } } } },
	},
}
```

操作的名称和参数同模块系统。局部变量写 `":名称"`，全局变量写 `"$名称"`，一段文字写 `"@…"` 或者分语言写，寄存器写 `"reg0"`、`"s1"`、`"pos1"`。`neg` 和 `this_or_next` 写在前面：`{ "neg|eq", ":x", 1 }`。

- `run` 是执行的操作，`when` 是条件。`before` 插在前面，`after` 加在后面，直接写一串就换掉全部。
- 插进 `run` 的几条自成一段：里面有条件不成立时，只跳过这一段剩下的，不影响原来的脚本。插进 `when` 的和原来的条件一起算。
- `after` 在原来的脚本走到末尾时才执行。原来的脚本中途失败，就到不了那里。
- 几个插件都插在前面时，次序靠前的先执行。
- 每种触发器都有 `run`，`triggers`、mission template 里的触发器还有 `when`。物品、场景物件、presentation 的触发器写在它们的 `triggers` 列表里，时刻写名称，例如 `"ti_on_init_item"`。

触发器没有名称，改已有的用 `where` 找，比位置可靠，模组更新后也不会改错。`uses` 是它的操作里提到的东西：

```lua
return {
	simple_triggers = { change = { {
		where = { interval = 24, uses = "script_process_sieges" },
		interval = 12,
	} } },
}
```

<a id="talks"></a>
## 对话和菜单

```lua
return {
	dialogs = { add = { {
		before = "dlga_member_chat:close_window",
		speaker = "anyone|plyr", state = "member_chat", when = {},
		text = { en = "Tell me about the moon.", zh = "说说月亮。" },
		next_state = "moon", run = {},
	}, {
		speaker = "anyone", state = "moon", text = "It is round.", next_state = "close_window",
	} } },
	mnu_camp = { options = { mno_moon = {
		new = true, text = "Look at the moon.", run = { { "jump_to_menu", "mnu_camp" } },
	} } },
}
```

对话从上往下找第一句条件成立的，所以新的一句常常要用 `before` 排到某一句前面。每一句的名称是 `dlga_状态:下一个状态`，用 `find` 能找到。`dialogs` 里也可以写 `change` 和 `remove`，或者在最外面直接写 `["dlga_…"] = { text = "…" }`。

菜单的选项同样可以用 `before`。场景里的通道按“第几个选项”认，所以有通道的菜单，新选项加在末尾更稳妥；删掉的选项会留着位置，永远不显示。

<a id="files"></a>
## 模型、贴图、声音、场景和译文

插件里放和模组一样的文件夹，不用登记：

```text
moon_guard/
  plugin.lua
  changes.lua
  Resource/moon.brf          资源包，自动载入
  Textures/moon.dds
  Sounds/moon.ogg            再写 snd_moon = { new = true, choices = { "moon.ogg" } }
  SceneObj/scn_moon.sco      再写 scn_moon = { new = true, … }
  Data/flora_kinds.txt       整个换掉模组的这一份
  languages/de/moon.csv      一行一条：itm_moon_blade|Mondklinge
  map.txt                    整张大地图
```

文件名和模组里的一样时，用插件的。资源包里有同名的模型时，也用插件的。文件名里不能有空格。

只有这些文件夹、别的什么都没写的，例如一份汉化或一组贴图，也是插件。整份的 `troops.txt` 之类和 `module.ini` 放在插件里不起作用，`list` 会写明，用 [`import`](#import) 可以把它们变成改动。

- [ ] 模组的 `Sounds` 和 `Music` 还没有接上，插件带的声音要等它们接上以后才会响。

<a id="import"></a>
## 拿来覆盖剧本的文件

战团的很多小模组就是几个文件，例如一份改过的 `troops.txt`，要你拿去覆盖剧本里的。这样的模组没法同时用两个，也看不出改了什么。`import` 把它们变成插件：

```sh
openwarband layers --game C:\Warband --module Native import "D:\Downloads\Better Troops"
```

- 它按名称和剧本比较，只把不同的地方写进 `changes.lua`。贴图、模型、场景和译文一起带上，剧本里已有的不带。
- 做好的插件放在插件文件夹里，和别的插件一样：可以关掉，和谁冲突用 `conflicts` 看。剧本和那个文件夹都不会变。
- 新加的东西排在剧本原有的后面，不管它在那些文件里是几号。
- 回答里写着改了几项、新加几项、去掉几项。一张表有一半以上不同时，那些文件多半是照这个剧本的另一个版本做的，用了会把那个版本的内容带回来，回答里会提醒。这时打开 `changes.lua`，把不属于这个小模组的去掉。

<a id="order"></a>
## 次序和冲突

插件一个叠一个，后面的盖住前面的：

- 改的是同一样东西的不同字段，都有效。
- 改的是同一个字段，用后面那个的。`conflicts` 列出是哪几个、各改成什么、现在用的是谁的。
- 一个在列表里加了东西，另一个换掉整个列表，或者一个改了、另一个删了，同样算冲突。

`plugin.lua` 里的 `requires`、`after`、`before` 和 `conflicts` 决定先后和能不能一起用，其余的由玩家排。缺前置、互相等着对方，或者改动在这个模组里对不上时，那个插件整个不用，`list` 写明原因，别的照常。

<a id="back"></a>
### 装了新插件以后进不去

每次进得去游戏，引擎都会记下当时开着哪些插件、什么次序，以及文件是什么样。下一次没能进去，再启动时主菜单和终端会写明从那以后开了、关了、换过哪些插件。

```sh
openwarband layers --game C:\Warband since
openwarband layers --game C:\Warband back
```

`since` 列出不同，`back` 把开关和次序恢复成那时的样子，后来新装的插件是关着的。插件的文件换过，`since` 会写明，`back` 换不回旧文件。

剧本自己更新了，例如在创意工坊里，启动时也会说，并写出变了的文件。旧存档和改动它的插件不一定还合适。

<a id="setups"></a>
## 配置和存档

一套配置记着开哪些插件、什么次序、设置和存档。它在 `openwarband/setups/模组名/配置名` 里，换配置不动游戏的文件夹。

```sh
openwarband layers --game C:\Warband new hard
openwarband layers --game C:\Warband use hard
openwarband-window --game C:\Warband --setup hard
openwarband-window --game C:\Warband --load autumn
```

`--setups 文件夹` 把全部配置放到别处。没有做过配置时用 `default`。配置里还没有自己的次序时，用插件文件夹里的 `plugins.txt`。

存档记着当时开着哪些插件，以及它们加了什么。接着玩时：

| | |
|---|---|
| 插件都在 | 照旧 |
| 少了一个 | 它加的东西留着编号，内容是空的；它改过的数值和脚本变回模组原来的样子。已经在队伍里的兵还是存档时的样子 |
| 多了一个 | 从这时起有效。它在战役开始时做的事不会补做 |
| 多了一个会往大地图上加队伍的 | 这局不用它，要新开一局 |

主菜单的“载入游戏”列出这套配置的存档。缺了存档时开着的插件，会先写明是哪几个，再问要不要仍然载入。`--load` 直接接着玩，把同样的内容写在终端里。

开始新游戏时不留空位，所以拿掉插件以后，新的一局和没装过一样。

- [ ] 玩的时候自己存档。现在由脚本的 `auto_save` 存，AI 用 [`module`](ai-tools.md#module) 的 `save` 存。

<a id="mod-organizer"></a>
## 用 Mod Organizer 2 管理

[Mod Organizer 2](https://github.com/ModOrganizer2/modorganizer/releases)（MO2）是 Windows 上的模组管理器：大模组和小插件都从压缩包装，勾选开关，拖动排序，游戏文件夹始终不变。每个 profile 有自己的一套模组、次序、设置和存档。

**安装**，只做一次：

1. 装好 MO2 2.5.2 或更新的版本。
2. 把 [`game_warband.py`](../../extras/mod-organizer/game_warband.py) 放进 MO2 文件夹里的 `plugins\basic_games\games`，重启 MO2。
3. 新建一个实例，游戏选 Mount & Blade: Warband。Steam 版会自动找到，别的版本选 `mb_warband.exe` 所在的文件夹。
4. 打开设置的“插件”一页，选 Mount & Blade: Warband Support Plugin，在 `openwarband` 里填 `openwarband-window.exe` 所在的文件夹。它就在游戏文件夹里时不用填。再重启一次 MO2。

**装模组**：把压缩包拖进 MO2 的窗口，双击安装，在左栏打勾。外面多包了几层文件夹没有关系：

| 压缩包里有 | 装到 |
|---|---|
| 带 `module.ini` 的文件夹 | `Modules\它的名称`，是一个大模组 |
| 带 `plugin.lua`、`changes.lua` 或 `remaster` 的文件夹 | `openwarband\plugins\它的名称`，是一个插件 |
| `Modules\Native\…`，或者和某个装好的大模组同名的文件夹 | 盖在那个大模组上 |

别的情况 MO2 会打开手动安装的窗口，由你决定放哪里，例如只有几张贴图、看不出给哪个大模组用，或者压缩包里直接就是 `module.ini`、没有文件夹名。在那个窗口里右键新建文件夹 `Modules\模组名`，把文件拖进去。插件的文件夹名只能用小写字母、数字、`_` 和 `-`，别的名称也要这样改一次。

**次序**：左栏里越靠下越算数，文件和插件的改动都是这样。改次序和开关只在 MO2 里做，每次启动前它会重写这个 profile 的次序。

**启动**：在右上角选 OpenWarband，点运行，再选玩哪个大模组，下次默认还是它。不想每次都问，把设置里的 `ask` 改成 `false`。同一个列表里还有：

- **OpenWarband：插件冲突**，列出哪些插件改了同一处、谁算数，和[命令 `conflicts`](#commands) 一样。
- **原版**和 **WSE2**，游戏文件夹里有才显示。它们只用大模组和盖在上面的文件，不认识插件。

存档在“存档”一页里，和 profile 放在一起；复制一个 profile，存档也复制一份。

玩的时候改插件里已有的文件照样马上生效，新加的文件要重新启动才看得到。

- [ ] 在 MO2 里实际跑一遍。

<a id="commands"></a>
## 全部命令

命令行写成 `openwarband layers 命令`，Lua 写成 `plugin.layers("命令")`，AI 用工具 [`layers`](ai-tools.md#layers)。三处的命令和回答一样，回答是 JSON，在 Lua 里是一张表。

| 命令 | 作用 |
|---|---|
| `list` | 按先后列出插件：开没开，改了几处，加了什么，没有用上的写明原因 |
| `conflicts` | 哪些插件改了同一处，各改成什么，现在用的是谁的 |
| `who itm_long_bow.value` | 一个值是谁改的，从原版到最后一个插件。也可以问整样东西 `who trp_farmer`，或一个文件 `who Resource/moon.brf` |
| `show trp_farmer` | 一样东西或一个值现在的内容 |
| `find bow` | 名称或玩家看到的叫法里有这段文字的东西 |
| `on 插件`、`off 插件` | 开和关 |
| `before 插件 另一个`、`after 插件 另一个` | 排到另一个的前面、后面 |
| `changed` | 是谁开关过插件、改过次序 |
| `since`、`back` | 和上次进得去游戏时相比有什么不同，[把插件恢复成那时的样子](#back) |
| `asked`、`agree 1`、`refuse 1` | 插件和 AI 想改什么，同意或不同意第几个 |
| `setups`、`new 名称`、`use 名称` | 列出配置，照现在这套再做一套，下次启动用哪套 |
| `saves` | 存档各自带着哪些插件，和现在有什么不同 |
| `export 模组名` | [导出](#export) |
| `import 文件夹` | [把拿来覆盖剧本的文件变成插件](#import) |

开关和次序在下次启动时生效。

插件的 Lua 代码只能看。它写 `plugin.layers("off other")` 时什么也不会变，只留下一个请求，玩家在命令行里 `agree` 以后才照办。AI 要有 `test` 权限才有这个工具，`export` 和 `import` 要 `editor` 权限。`import` 可以指磁盘上任何一个文件夹，所以 AI 用它时总是先留下请求，做好的插件是关着的。它的命令会打开带代码的插件，或者让本来装不上的带代码的插件变得能装时，也只留下请求：打开它要的插件、关掉和它冲突的、调次序、换配置，都可能这样。`asked` 里的 `runs` 写明是哪几个，`print` 是它们全部文件的指纹。`agree` 只有玩家能用；文件变了，请求就换一个编号，旧的作废。

<a id="export"></a>
## 导出成普通模组

```sh
openwarband layers --game C:\Warband --module "Prophesy of Pendor" export "Pendor Moon"
```

它在 `Modules` 里写出一个新的模组，插件的改动都已经合进去，不需要 OpenWarband，给 WSE2 用。已有的文件夹不会覆盖。插件的 Lua 代码不在里面，回答里会写明是哪几个。原版只在空格处换行，要在 WSE2 里显示的中文长句，字和字之间加上空格。

<a id="mistakes"></a>
## 写错的时候

报错写明哪个文件哪一行，并猜出原本想写的名称：

```text
dear_bow/changes.lua:2: 模组的 `item_kinds1.txt` 里没有 `itm_long_bwo`
    是不是想写 `itm_long_bow`？要新加，写上 `like = "…"` 或 `new = true`。
```

有一处错，整个插件就不用，不会只改一半。插进脚本的几条还会检查 `try_begin` 有没有结束、局部变量有没有得到过值、提到的名称在不在。自己写的整个脚本可以有这类疏漏，模组自己的脚本里也有，`list` 会记下来。

一个插件最多加 200,000 行、128 MB，每个 `.lua` 文件最多 1 MB，带的文件最多 20,000 个。
