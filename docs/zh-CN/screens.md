# 界面

[README](../../README.zh-CN.md) · [路线图](roadmap.md) · [用 Lua 写插件](script.md) · [表面](surfaces.md) · [给 AI 的接口](ai.md) · **界面** · [English](../screens.md)

菜单、对话、背包、血条，和模组脚本里的 presentation，都用同一套部件画。默认和原版一样。作者可以改一处，也可以整屏换掉。

- [ ] 做好的有：读原版的字体、排文字、部件和它们的变化，以及模组脚本里 presentation 的全部操作。其余的都还没有做，画面上还看不到。

目录：

- [由什么组成](#parts)
- [三种写法，同一棵树](#ways)
- [原版写死的屏](#original)
- [改别人的一屏](#changing)
- [文字](#text)
- [一帧怎样仍然很快](#speed)
- [编辑和 AI](#editing)
- [和模组脚本的分界](#scripts)
- [原版的规则](#rules)
- [怎样检查](#checks)
- [为什么这样做](#decisions)
- [每一种操作落在哪里](#operations)

<a id="parts"></a>
## 由什么组成

一屏是一棵**部件**的树。基本的部件只有四种，其余的都由它们拼成：

| 部件 | 画什么 | 拼成 |
|---|---|---|
| `box` | 自己不画。放下面的部件，可以裁掉超出的部分、滚动，按行、列或格子排 | 列表框、背包的格子 |
| `text` | 一段文字 | 标签、数字、输入框里的字 |
| `picture` | 游戏的网格、贴图、一块纯色，或作者写的[表面](surfaces.md) | 背景、按钮、血条 |
| `view` | 一个小场景：人物、物品、旗帜，有自己的镜头和灯 | 头像、背包里的人、纹章 |

按下、拖动、放下、输入、选择是**行为**，任何部件都能加。按钮就是一张图、一段字和“按下”。滑块、勾选框、下拉框也这样拼，拼法写在文件里，作者能换。

每个部件的每一项只登记一次：名称、类型、范围、中英文说明。文件的写法、Lua 函数、AI 的工具、编辑面板和手册都从这张表生成。大小有两项：`scale` 是原来大小的几倍，`size` 是占多宽多高。

**坐标**和原版一样：屏幕宽 1000、高 750，原点在左下角。作者自己的屏可以选左上角，也可以选怎样适应别的宽高比：和原版一样、保持比例，或贴着某一边。

**键盘和手柄**在能按的部件之间走，默认去那个方向上最近的一个，也可以写明去哪一个。

<a id="ways"></a>
## 三种写法，同一棵树

| 谁写 | 写在哪里 |
|---|---|
| 模组 | presentation、菜单、对话的操作。不用改，直接能用 |
| 引擎自带的屏 | `screens/*.lua` 说样子，`main.lua` 说做什么。和作者的插件用同样的接口，没有别的后门 |
| 插件作者 | 同上 |

一屏的样子是一张表，和[特效](effects.md)的文件一样，保存以后马上看到。对话是这样：

```lua
-- screens/dialog.lua
return {
	{ "view", name = "speaker", at = { 0, 0 }, size = { 1000, 750 } },
	{ "picture", mesh = "conversation_window", at = { 190, 30 } },
	{ "text", name = "said", at = { 215, 240 }, size = { 560, 0 }, align = "top left" },
	{ "box", name = "answers", at = { 215, 40 }, size = { 560, 110 }, scroll = true, flow = "down",
		each = { "button", text = "{text}", press = "answer" } },
}
```

```lua
-- main.lua
local dialog = plugin.screen("screens/dialog")
dialog:set("said", "你来得正好。")
dialog:set("answers", { { text = "什么事？" }, { text = "告辞。" } })
dialog:on("answer", function(row) … end)
dialog:open()
```

样子和做法分开：改样子的人不用碰代码，代码只说“这里是什么”，不说“画在哪里”。

<a id="original"></a>
## 原版写死的屏

背包、角色、部队、笔记、交易、选项、存档、大地图上的按钮、战场上的血条和消息，在原版里不能改。这里它们是引擎自带插件里的文件，用上面的接口写成。数据从模组脚本的操作来，例如 `game.troop_get_inventory_slot`，所以作者的屏也拿得到同样的数据。

战场上的血条和消息：

```lua
-- screens/battle.lua
return {
	{ "picture", mesh = "status_health_bar", at = { 870, 25 }, share = "{health}" },
	{ "box", name = "messages", at = { 20, 120 }, size = { 500, 200 }, flow = "up", keeps = 8,
		each = { "text", text = "{text}", color = "{color}", fades = { 6, 1 } } },
}
```

背包要拖动。格子和人身上的位置都是“能拿起、能放下”的部件，能不能放由代码说：

```lua
-- screens/inventory.lua
return {
	{ "view", name = "person", at = { 340, 90 }, size = { 320, 560 } },
	{ "box", name = "bag", at = { 690, 90 }, size = { 280, 560 }, scroll = true, flow = "grid", columns = 4,
		each = { "box", size = { 66, 66 }, drag = "goods", drop = "goods", tooltip = "{name}",
			{ "view", item = "{item}", size = { 60, 60 } },
			{ "text", text = "{count}", at = { 60, 4 }, align = "right" } } },
	{ "box", name = "worn", at = { 60, 90 }, size = { 240, 560 },
		each = { "box", at = "{at}", size = { 80, 80 }, drag = "goods", drop = "goods",
			{ "view", item = "{item}", size = { 74, 74 } } } },
}
```

```lua
inventory:on("drop", function(from, to)
	if fits(from.item, to.slot) then swap(from, to) end    -- 不合适就自己回到原处
end)
```

**选项**这一屏列出每个插件的设置，从它登记的参数自动生成：是数就给滑块，是几选一就给左右翻的框。作者不用为设置写界面。

一屏打开时哪些键归它、哪些仍然归游戏，写在屏的开头。暂停、能不能用 Esc 关掉也写在那里。

<a id="changing"></a>
## 改别人的一屏

插件里放一个 `changes/<哪一屏>.lua`，只写改动。部件用名称指，presentation 里没有名称的用创建的次序指：

```lua
-- changes/dialog.lua
return {
	{ "said", scale = 1.2 },
	{ remove = "hint" },
	{ after = "answers", { "button", text = { zh = "稍后再说", en = "Later" }, press = "later" } },
}
```

几个插件改同一屏时，按插件的次序一层层加。两个都改了同一项，用后一个的，并在日志里说明是谁改了谁。整屏换掉时，写一个同名的 `screens/dialog.lua`。

<a id="text"></a>
## 文字

- **原版的字体**照文件来：`font_data.xml` 说每个字在图上的位置和间距，`font.dds` 是图。英文字体的图在不透明度里存字，在颜色里存一圈更宽的轮廓。中文字体有 6,763 个汉字，每个 36 点，没有轮廓。
- **矢量字体**从模组、插件或系统里取，任何大小都清楚。描边和阴影按字的形状算，多粗都行。原版字体里没有的字也从这里补。
- **选项“清晰的文字”**：换成矢量字体来画，但是每个字占的位置照原版字体，所以排版不变。默认关。
- 换行按 Unicode 的规则，中文在字与字之间断，标点不放在行首。原版的断法不同时，presentation 照原版。
- 文字写成 `{ zh = …, en = … }`，或者模组语言文件里的名称。
- **输入法。** 输入框用系统的输入法打中文，正在拼的字显示在框里，候选窗口跟着光标。Windows、Linux、macOS 都要。

<a id="speed"></a>
## 一帧怎样仍然很快

Native 里写得最多的一屏是多人游戏的管理面板，脚本里创建 91 个部件。计分板用循环建，两百人时大约一千二百个。设计按 2,000 个部件、20,000 个字来做。

- **树一直留着，只算变了的。** 把一项设成原来的值，什么也不做。改位置和颜色不重新排文字，改文字只重排那一段。
- **一屏一个顶点缓冲。** 画的次序不变，相邻又用同一张图的部件合成一次绘制。字都在一张图集里。
- **`view` 画好以后存成贴图**，里面的东西不动就不再画。
- **看不见的不算**：滚出框外和关着的部件不排文字，也不送给显卡。
- **很长的列表**只为看得见的行建部件，滚动时换掉行里的内容。滚动条和跳到第几行按行高算，每行一样高时不用逐行去量。

| 目标，1080p | 处理器 | 显卡 |
|---|---:|---:|
| 2,000 个部件、20,000 个字，什么都没变 | 少于 0.05 毫秒 | 少于 0.3 毫秒 |
| 同上，每帧所有文字都变 | 少于 2 毫秒 | 少于 0.3 毫秒 |
| 两万行的列表，正在滚动 | 少于 0.2 毫秒 | 少于 0.3 毫秒 |
| 在两万行里按文字查找，每打一个字 | 少于 5 毫秒 | |

<a id="editing"></a>
## 编辑和 AI

游戏运行时按一个键，点中部件，能拖动、改大小、改字和颜色。改的是文件里的数字，和[试用别的数](effects.md#numbers)用同一个机制：注释和排版都不动。

presentation 的位置如果是脚本里写的常数，就改模组文件里的那个数，并给出模块系统的写法，可以贴回源码。如果是脚本算出来的，就写成一条 `changes`，并说明原因。

**编辑器自己**也用这套界面写：左边选类别，中间是列表，右边改每一项，下面看代码。为此要有四种拼出来的部件：表格、分栏、可拖的分隔线、多行的文字编辑框。

AI 用同样的命令，还能读到屏上有什么：每个部件的名称、文字、位置、能不能按。它按名称去按，不用猜坐标。

<a id="scripts"></a>
## 和模组脚本的分界

界面在自己的包里（`crates/screens`），不知道脚本是什么，也不碰显卡。操作写在 `crates/script/src/screens.rs`，用的是这些：

```rust
screens.ask(presentation)?;                                    // start_presentation：先记下
screens.open(Opened { presentation, flags, background })?;     // 脚本跑完以后，由外层循环打开
let screen = screens.active().unwrap();
let text = screen.create(Kind::Text(Flags::CENTER), "…")?;     // create_text_overlay
screen.part_mut(text).unwrap().set(Aim::At([500.0, 375.0]));   // overlay_set_position
screen.change(text, Aim::Alpha(0.0), 2000.0);                  // overlay_animate_to_alpha
screens.advance(milliseconds);                                 // 过了一段时间
let drawn = draw(&screens, &shelf, [width, height]);           // 变成一片片的图，交给渲染器
```

- **单位。** 脚本里的位置是屏幕宽的几分之几，已经除过 `set_fixed_point_multiplier` 设的倍数。界面按千分之几算。
- **小场景。** 17 种 `cur_tableau_…` 操作由脚本一方执行，把镜头、灯、网格和人放进 `view`。界面只管它什么时候要重画。
- **都有上限**：一屏 20,000 个部件，一个列表 20,000 项，一段文字 1 MB，一屏的文字加起来 4 MB。超过时脚本停下来，并说明原因。
- 点中了哪个部件，在模拟的那一步里算，不在画图时算。录像记下鼠标的位置和窗口的大小，重放时按到的是同一个。

<a id="rules"></a>
## 原版的规则

公开的说明没有写的，用一个专门写的 presentation 在运行中的原版里拍下来，再从画面上量。中文和英文的字体各拍了一轮，位置准到二十分之一个单位。

| 什么 | 规则 |
|---|---|
| 屏幕 | 1000 × 750 拉满窗口，横竖各拉各的，网格和文字跟着变形。网格的 1 就是屏幕的宽 |
| 字的大小 | `scale` 1 的字高 20，每行 18，`tf_double_space` 时 21.6 |
| 一个字在哪里 | 上一个字的位置，加它的 `postshift`，再加自己的 `preshift`。空格比文件里的数宽 4 个点 |
| 一段字从哪里开始 | 放的位置往右 5，和大小无关。居中和右对齐时，宽度里也多算这 5。有描边时是 5 加 5 倍 `scale` |
| 站在多高 | 最后一行的底线比放的位置高 1 加 5.4 倍 `scale`，更多的行往上长 |
| `tf_vertical_align_center` | 每行往下移 10.8，再移 0.5，和大小无关，所以只有平常大小的字真的居中 |
| 换行 | 只在空格处。没有自己的范围时一行最多 890，有范围时比范围窄 10。太长的词不断开，超出去 |
| 中文 | 游戏的译文在每个字后面都写了空格，字距和换行都靠它 |
| 谁盖住谁 | 材质的标志里最高一个字节是绘制次序，小的先画。次序相同的，后创建的在上面。文字在最上面 |
| 颜色 | 网格的颜色当作光：显示出来的是 0.97 倍的 1/2.2 次方。文字的颜色照原样显示。半透明按显示的数值混合 |
| 描边 | 字体图里字外面那一圈，画成黑色 |
| 编号 | 从 0 开始，每个 `create_…` 用一个，别的都不占 |
| 变化 | 匀速，从说出的那一刻算起 |
| `ti_on_presentation_run` | 每一帧一次 |
| 放在容器里的 | 从容器的左下角算位置，到边缘就裁掉。比容器高时，先看到的是最上面 |
| 打开另一屏 | 说出 `start_presentation` 的脚本先跑完，新的一屏再跑它的第一个触发器 |

- [ ] 还要量的：几屏同时开着时的次序，控件被指着和按下时的样子，自己滚动时怎样走。

<a id="checks"></a>
## 怎样检查

| 检查 | 要求 |
|---|---|
| Native、维京征服和拿破仑战争的 213 个 presentation，每一个都打开、运行、关掉 | 没有不认识的操作，部件的个数和编号与脚本里的一致 |
| 量原版用的那一屏，和 Native 里挑出的二十屏，与原版的画面叠在一起 | 位置差不到一个像素，同样的字在同样的地方换行 |
| Native 的 217 个菜单、2,773 句对话，中英文 | 文字都在窗口里，选项都按得到 |
| 一帧里什么都没变 | 重排的文字和重写的顶点都是 0。数的是次数，不是时间 |
| 按键、鼠标、手柄的录像，在每秒 30 帧和 144 帧下重放 | 按到的部件和次序都一样 |
| 两种图形接口 | 画面一致，验证层没有消息 |

<a id="decisions"></a>
## 为什么这样做

| 做法 | 没有选的 | 原因 |
|---|---|---|
| 所有的屏用一棵树 | presentation 照原版单独做一套，作者的界面另做 | 两套就要修两遍错，作者也改不了模组的屏 |
| 自己写排版和绘制 | 嵌入网页的引擎 | 网页引擎有上百兆，一帧要几毫秒，也不能逐位重放 |
| | 现成的即时界面库 | 每帧全部重排，编辑和录像都要另外记住状态。中文换行和描边也要自己补 |
| 样子写成表，做法写成 Lua | 全部写成 Lua | 表才能被编辑器和别的插件逐项改 |
| 先做到和原版一样，原版没有的默认关、最后做 | 一开始就做得更好看 | 模组的屏是照原版的样子排的，一处不同就可能盖住字 |
| 模拟的那一步里算点中了谁 | 画图时算 | 录像和 AI 要得到同样的结果 |

<a id="operations"></a>
## 每一种操作落在哪里

公开的模块系统里有 54 种界面操作，三个模组一共用到 46 种，Native 用到 42 种。次数是所有文本表里出现的总数，包括脚本、菜单、任务和对话。

| 操作 | 落成什么 | Native | 维京征服 | 拿破仑战争 |
|---|---|---:|---:|---:|
| `overlay_set_position` | `at` | 644 | 1220 | 724 |
| `jump_to_menu` | 换一个菜单 | 436 | 1344 | 15 |
| `create_text_overlay` | `text` | 355 | 727 | 366 |
| `overlay_set_size` | `scale` | 339 | 710 | 376 |
| `overlay_set_color` | `color` | 243 | 431 | 318 |
| `start_presentation` | 打开一屏 | 220 | 665 | 369 |
| `overlay_set_val` | `value` | 209 | 401 | 227 |
| `presentation_set_duration` | 多久以后关 | 198 | 921 | 253 |
| `overlay_animate_to_alpha` | `alpha`，在一段时间里变过去 | 139 | 143 | 146 |
| `create_mesh_overlay` | `picture` | 97 | 174 | 166 |
| `overlay_set_text` | `text` 的文字 | 93 | 133 | 92 |
| `set_background_mesh` | 菜单的背景 | 73 | 552 | 0 |
| `create_button_overlay` | `text`，能按 | 72 | 95 | 94 |
| `overlay_animate_to_color` | `color`，在一段时间里变过去 | 72 | 72 | 72 |
| `overlay_set_alpha` | `alpha` | 68 | 150 | 83 |
| `overlay_add_item` | 加一个选项 | 57 | 199 | 89 |
| `create_image_button_overlay` | `picture`，能按，按下换一张 | 47 | 41 | 15 |
| `is_presentation_active` | 这一屏开着没有 | 45 | 817 | 356 |
| `overlay_set_display` | `shown` | 41 | 62 | 161 |
| `create_check_box_overlay` | 勾选框 | 22 | 40 | 29 |
| `create_image_button_overlay_with_tableau_material` | `view`，能按 | 21 | 1 | 2 |
| `set_game_menu_tableau_mesh` | 菜单里的 `view` | 21 | 21 | 0 |
| `overlay_set_area_size` | `size`，超出的能滚动 | 18 | 76 | 21 |
| `create_mesh_overlay_with_tableau_material` | `view` | 17 | 41 | 8 |
| `create_number_box_overlay` | 带箭头的数字框 | 17 | 28 | 43 |
| `set_container_overlay` | 后面的部件放进这个 `box` | 16 | 24 | 19 |
| `create_slider_overlay` | 滑块 | 12 | 18 | 23 |
| `create_mesh_overlay_with_item_id` | `view`，放一件物品 | 11 | 12 | 0 |
| `overlay_set_tooltip` | `tooltip` | 11 | 0 | 0 |
| `create_combo_button_overlay` | 下拉框 | 10 | 39 | 29 |
| `create_combo_label_overlay` | 左右翻的框 | 8 | 7 | 5 |
| `overlay_set_hilight_color` | 指着时的 `color` | 5 | 5 | 20 |
| `create_simple_text_box_overlay` | 输入框，样子要量 | 4 | 8 | 5 |
| `create_listbox_overlay` | 列表框 | 4 | 4 | 4 |
| `show_object_details_overlay` | 场景里物品的名称显示不显示 | 4 | 4 | 0 |
| `create_game_button_overlay` | 按钮，用游戏菜单的样式 | 3 | 119 | 14 |
| `create_in_game_button_overlay` | 按钮，用战场上的样式 | 3 | 2 | 2 |
| `overlay_set_boundaries` | `value` 的范围 | 2 | 0 | 0 |
| `overlay_animate_to_position` | `at`，在一段时间里变过去 | 2 | 1 | 1 |
| `mouse_get_position` | 鼠标在哪里 | 1 | 64 | 7 |
| `overlay_set_mesh_rotation` | `turn`，只对网格 | 1 | 12 | 3 |
| `overlay_get_position` | 读 `at` | 1 | 2 | 0 |
| `start_background_presentation` | 打开菜单后面的一屏 | 0 | 0 | 0 |
| `create_progress_overlay` | 进度条 | 0 | 2 | 0 |
| `create_text_box_overlay` | 输入框 | 0 | 0 | 0 |
| `overlay_set_hilight_alpha` | 指着时的 `alpha` | 0 | 0 | 0 |
| `overlay_animate_to_highlight_color` | 指着时的 `color`，变过去 | 0 | 0 | 0 |
| `overlay_animate_to_highlight_alpha` | 指着时的 `alpha`，变过去 | 0 | 0 | 0 |
| `overlay_animate_to_size` | `scale`，在一段时间里变过去 | 0 | 0 | 0 |
| `overlay_obtain_focus` | 输入焦点 | 0 | 1 | 2 |
| `overlay_set_container_overlay` | 换到另一个 `box` | 0 | 0 | 2 |
| `overlay_set_additional_render_height` | 画的先后 | 0 | 5 | 0 |
| `overlay_set_material` | `picture` 的材质 | 0 | 0 | 0 |
| `set_tooltip_text` | 鼠标旁的提示 | 0 | 0 | 0 |

往小场景里放东西的 17 种 `cur_tableau_…` 操作，Native 一共用了 271 次，例如 `cur_tableau_add_mesh` 54 次、`cur_tableau_add_troop` 14 次。

### WSE2 加的

名称和编号来自 WSE2 随版本发布的模块系统。

| 操作 | 落成什么 |
|---|---|
| `overlay_get_val` | 读 `value` |
| `overlay_enable` | `enabled`：灰掉，不能按 |
| `overlay_button_set_type` | 按钮按下以后停在按下的样子，再按一次能不能弹起来 |
| `overlay_get_scroll_pos`、`overlay_set_scroll_pos` | `box` 滚到哪里，竖向或横向 |
| `overlay_item_set_text` | 改一个选项的文字 |
| `str_store_overlay_text` | 读 `text` 的文字 |
| `presentation_activate` | 几屏叠着时，让这一屏接着收操作 |
| `presentation_set_duration`，带第二个参数 | 关掉指定的一屏 |
| `start_conversation_presentation` | 叠在对话窗口上的一屏 |
| `menu_create_new`、`menu_add_item`、`menu_clear_items`、`menu_clear_generated` | 运行时造出来的菜单 |
| `conversation_screen_auto_update_choice` | 对话只有一个选项时自动往下走 |
| `set_show_use_tooltip` | 指着能用的东西时的提示 |
| `show_hud` | 战场上那一屏显示不显示 |
| `make_screenshot` | 存一张画面 |
| 标志 `tf_scrollable_horizontal`、`tf_scrollable_horizontal_style_2` | `box` 能横向滚动 |
| 脚本 `wse_window_opened` | 打开背包、角色、部队时问模组要不要换成它自己的 presentation |
