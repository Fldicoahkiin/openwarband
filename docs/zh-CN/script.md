# Lua 插件

[README](../../README.zh-CN.md) · [设计](design.md) · [路线图](roadmap.md) · [模型、动画和特效](content.md) · **Lua 插件** · [全部函数](script-api.md) · [来源](provenance.md) · [English](../script.md)

一个插件就是一个装着 Lua 文件的文件夹。引擎每秒叫它 60 次，由它决定发生什么；每次出图前再叫一次，处理只影响观看的东西。它给出角色的骨头，向场景问地面和墙，也可以摆放镜头。

- [一个小插件](#first)
- [文件夹和清单](#folder)
- [步和帧](#steps)
- [键盘、鼠标和手柄](#events)
- [角色](#model)
- [人](#people)
- [两步之间](#between)
- [地面和墙](#scene)
- [镜头](#camera)
- [三角形](#triangles)
- [特效和声音](#effects)
- [Lua 里有什么](#lua)
- [写得快](#fast)
- [设置、别的插件和存档](#others)
- [模组](#module)
- [规则](#rules)
- [写错的时候](#mistakes)
- [运行](#run)
- [每次都得到同样的结果](#same)
- [为什么这样做](#decisions)
- [接下来](#next)

每个函数的参数见[全部函数](script-api.md)。

<a id="first"></a>
## 一个小插件

`plugins/pillar/main.lua`：

```lua
local model = {
	bones = { { name = "pillar", at = { 0, 0, 0 } } },
	parts = { { bone = "pillar", two_sided = true, corners = {
		-- 位置、法线、颜色；三个角一个三角形
		-0.5, 0, 0,  0, -1, 0,  0.8, 0.3, 0.2,
		 0.5, 0, 0,  0, -1, 0,  0.8, 0.3, 0.2,
		 0.0, 0, 2,  0, -1, 0,  0.9, 0.7, 0.3,
	} } },
}
local body = plugin.body(model)

plugin.on_step(function(step)
	local ground = plugin.scene.ground(0, 5, 10, 100)
	local half = step.time / 2
	body:pose({ 0, 5, ground and ground.z or 0,  0, 0, math.sin(half), math.cos(half),  1, 1, 1 })
end)
```

它站在前方五米的地面上，大约六秒转一圈。[`examples/plugins/blockman`](../../examples/plugins/blockman/main.lua) 是一个方块人，走路和跳跃跟原版的人一样，100 行。

<a id="folder"></a>
## 文件夹和清单

```text
plugins/
  plugins.txt          哪些插件打开，以及先后
  pillar/
    plugin.lua         清单，可以没有
    main.lua           载入时运行一次
    changes.lua        改动模组的数据，可以没有
    remaster/          代替原版的模型和贴图，可以没有
```

有 [`remaster`](remaster.md) 文件夹的插件，这两个文件都可以没有。

格式和 [warband-plugin-loader](https://github.com/Fldicoahkiin/warband-plugin-loader) 相同。`plugin.lua` 返回一张表，每一项都可以不写：

| 字段 | 含义 |
|---|---|
| `id` | 文件夹的名称：小写字母、数字、`_` 和 `-` |
| `name`、`description` | 一段文字，或 `{ zh = "…", en = "…" }` |
| `version` | 用点隔开的数字，例如 `"1.2"` |
| `openwarband` | 需要的引擎版本，例如 `">=0.1 <2"` |
| `wse2` | 同上，指 WSE2。只写了 `wse2`、没写 `openwarband` 的插件在这里不载入 |
| `modules` | 用于哪些模组，不写就是全部 |
| `requires` | 需要的插件：`{ "creatures" }` 或 `{ creatures = ">=1.0" }` |
| `conflicts` | 不能一起用的插件 |
| `before`、`after` | 只管先后，对方可以没装 |
| `settings` | 玩家能改的设置，见[下文](#others) |
| `main` | 运行哪个文件，不写就是 `main.lua` |
| `vital` | 写 `true` 时，出多少次错都不停用 |
| `native` | 自带动态库的插件在这里不载入 |

插件总在它需要的插件之后载入，其余按 `plugins.txt` 的先后：`+ 名称` 是开，`- 名称` 是关，没列出的按名称排在最后。玩一个模组时，用的是[配置](plugins.md#setups)里的那一份。

有 `changes.lua` 的插件不写代码也能改模组的物品、兵种、脚本和其他的表，见[改动模组的插件](plugins.md)。它和带代码的插件用同一份清单、同一个次序，也能互相依赖。

<a id="steps"></a>
## 步和帧

```lua
plugin.on_step(function(step) end)     -- 每秒 60 次
plugin.on_frame(function(frame) end)   -- 走完步、交给画面之前
```

游戏和画面各有一个线程。游戏的线程走完该走的步，调用 `on_frame`，把这一刻的样子交给画面的线程。画面的线程不等下一步，在上一次和这一次的样子之间按时间补出画面，每秒多少帧由显卡和屏幕决定。

平时一次走一步。电脑跟不上时一次走两步；落后超过六步，多出来的时间就丢掉，游戏放慢，不会越落越多。

`step.time` 是这一步**结束**的时刻，单位是秒，第一步是 1/60。这一步交出的东西，例如骨头，都是这个时刻的样子。

`frame.time` 是交出去的时刻。在窗口里就是最后一步的时刻，`frame.part` 是 1。不开窗口、自己定帧率出图时，它可以落在上一步和这一步之间，`frame.part` 说明在哪里：0 是上一步，1 是这一步。

决定游戏进程的写在 `on_step` 里。拖尾、火花、镜头的抖动写在 `on_frame` 里。

<a id="events"></a>
## 键盘、鼠标和手柄

`step.events` 列出这一步里发生的事，按先后排好：

```lua
{ key = "space", down = true, at = 0.0042 }                -- at：从这一步的开头算起，秒
{ key = "space", down = false, at = 0.0082 }
{ key = "mouse", x = 12, y = -3, at = 0.0101 }             -- 鼠标，向右和向下
{ key = "w", down = false, lost = true, at = 0.0120 }      -- 窗口失去了焦点
```

- 菜单、对话或 presentation 打开时，`pointer` 是鼠标的位置：`x` 向右 0 到 1000，`y` 向上 0 到 750。`letter` 是打进来的一个字，`x` 是它的 Unicode 编号。`window` 是窗口的宽和高。
- 比一步还短的轻点，按下和松开也都在。
- `lost` 表示不是玩家松手，而是窗口失去焦点，或者打开了菜单。蓄着力的一击这时应该收回，不要打出去。
- 按着不放只有一个事件，不会重复。
- 按键的名称按美式键盘上的位置定，和键盘布局、输入法无关。

| | 名称 |
|---|---|
| 按键 | `a` 到 `z`、`0` 到 `9`、`f1` 到 `f12`、`space`、`enter`、`escape`、`tab`、`backspace`、`insert`、`delete`、`home`、`end`、`page_up`、`page_down`、`left`、`right`、`up`、`down`、`caps_lock` |
| | `left_shift`、`right_shift`，`ctrl`、`alt`、`meta` 同理 |
| | `minus`、`equals`、`left_bracket`、`right_bracket`、`backslash`、`semicolon`、`quote`、`backquote`、`comma`、`period`、`slash` |
| 数字键盘 | `num_0` 到 `num_9`、`num_add`、`num_subtract`、`num_multiply`、`num_divide`、`num_decimal`、`num_enter` |
| 鼠标 | `mouse_left`、`mouse_right`、`mouse_middle`、`mouse_4`、`mouse_5` |
| 手柄 | `pad_a`、`pad_b`、`pad_x`、`pad_y`、`pad_up`、`pad_down`、`pad_left`、`pad_right`、`pad_back`、`pad_start`、`pad_guide`、`pad_left_shoulder`、`pad_right_shoulder`、`pad_left_trigger`、`pad_right_trigger`、`pad_left_thumb`、`pad_right_thumb` |

下面这些没有 `down`，有 `x` 和 `y`：

| 名称 | `x` 和 `y` |
|---|---|
| `mouse` | 鼠标向右、向下移动了多少，是鼠标自己的计数，和指针速度的设置无关 |
| `wheel` | 滚轮向右、向上的格数 |
| `stick_left`、`stick_right` | 摇杆的位置，向右、向上，从 -1 到 1 |
| `trigger_left`、`trigger_right` | 扳机按下多少，`x` 从 0 到 1 |

**用鼠标转动视角。** 在 `on_step` 里累加事件：

```lua
plugin.on_step(function(step)
	for _, event in ipairs(step.events) do
		if event.key == "mouse" then yaw = yaw - event.x * 0.0022 end
	end
	-- 这时“前”是哪个方向，不管每秒多少帧都一样
end)
```

`frame.mouse` 是上一帧以来的移动量。每帧分到多少取决于帧数，所以由它算出的结果也会随帧数变。它只适合不影响玩法的地方，例如只用来看的镜头。角色如果朝着由 `frame.mouse` 算出的方向走，帧数不同，走的路就不同。

<a id="model"></a>
## 角色

```lua
local body = plugin.body("character/hero.glb")
body.bones.head        -- 骨头的编号，从 1 开始
body.names[1]          -- 从编号查名称
body.rest[1]           -- { x, y, z }：模型静止时这根骨头的起点
body:pose(values, cut)
body:remove()
```

文件可以是引擎能读的任何[格式](content.md#formats)。骨头就是网格所绑定的关节。

`values` 按编号的先后，每根骨头 10 个数：位置 `x y z`，朝向 `x y z w`，大小 `x y z`。可以是普通的表，也可以是 [`ffi`](#ffi) 的数组；用数组时，第 `i` 根骨头的第一个数在下标 `(i - 1) * 10`。

- 全部是世界坐标。每根骨头管自己的，包括大小，不传给下级。
- **朝向和大小从模型静止的样子算起**，静止时它站在原点，面向 +Y。位置取 `body.rest`、朝向取 `0 0 0 1`、大小取 `1 1 1`，看上去就和文件里一样。文件给骨头定的轴向没有影响。
- 朝向的长度不必是 1。
- 这一步没有调用 `pose`，角色就留在原处。一步里调用几次，最后一次算数。
- 第一次给出姿势以后才显示。

用同一个文件的角色共用一份模型，所以四十个也只读取、上传一次。

模型也可以是一张表：

```lua
{
	bones = { { name = "hips", at = { 0, 0, 1 } } },   -- 静止时的起点
	parts = { {
		corners = { … },          -- 位置 x y z，法线 x y z，颜色 r g b（0 到 1）
		bone = "hips",            -- 名称或编号，不写就是 1
		weights = { … },          -- 代替 bone：每个角先写四根骨头的编号，再写四个比例
		color = { 1, 1, 1 },      -- 线性，和每个角的颜色相乘，可以大于 1
		material = "cloth",       -- 名称，给 `set_surface` 用
		roughness = 0.8, reflectance = 0.04, glows = false, two_sided = false,
	} },
}
```

三个角一个三角形，从正面看是逆时针。用同一张表做出的角色共用一份模型。

`body:set_surface("surfaces/ember", "cloth")` 给一个材质换上自己写的表面，`body:set("charge", 0.8)` 只改这一个角色的数值，见[表面](surfaces.md)。

`plugin.scene.add_model(path, x, y, z, yaw)` 放一个不动的模型。它只管画；要挡路，另外用 [`add_shape`](#scene)，这时 [`surface`](#scene) 会给出模型的材质和颜色。

<a id="people"></a>
## 人

`plugin.body` 显示一个由插件每一步给出全部骨头的角色。`plugin.person` 放一个自己会动的人，怎样动写在[动画图](motion.md)里：插件只说他往哪里走、他身上发生了什么。

```lua
local man = plugin.person("man.lua", 0, 6, 0, math.pi)     -- 动画图，站在哪里，朝哪里
local hero = plugin.target(0, 0, 0, 0.35, 1.8)              -- 他打得中的另一个东西

plugin.on_step(function(step)
	local x, y, z, yaw = man:place()
	local far = math.sqrt(x * x + y * y)
	man:face(math.atan2(x, -y))
	man:set("speed", far > 1.8 and 1.4 or 0)
	if far < 1.9 and man:can("attack") then man:send("attack") end
end)

plugin.on_hit(function(who, other, hit)
	if other == hero then plugin.log("用 %s 打中，每秒 %.1f 米", hit.with, hit.speed) end
end)
```

[`examples/plugins/brawl`](../../examples/plugins/brawl/main.lua) 是一场完整的打斗，150 行，其中一个人由你来玩，不需要任何游戏文件。

**他做什么** 由动画图决定。`person:set` 改变动画图要的数值，例如 `speed`；`person:send` 发出规则在等的事件。`person:state` 说他现在在做什么；`person:can` 说现在发一个事件会不会起作用，例如能不能接下一招。

**一次打击** 是一个带着更多内容的事件：

```lua
who:send("struck", {
	x = hit.x, y = hit.y, z = hit.z,   -- 打在哪里
	dx = 0, dy = 1,                    -- 往哪边推
	push = 7, lift = 1,                -- 沿地面多少米，往上多少米
	hold = 0.05,                       -- 停住多少秒
	blow = hit.blow,                   -- 同一个编号只挨一次
})
```

**谁打中了谁** 由引擎按武器和身体的形状算出来，在下一次 `on_step` 之前告诉 `plugin.on_hit`。打中以后推不推、停不停、扣多少血，由插件决定。`hit.bone` 是盾或武器的骨头时，说明被挡住了。

**谁飞出去撞到了什么** 由 `plugin.on_bump` 告诉插件：撞到人、target、墙和地面都算。`bump.by` 是把他打飞的人；一个撞倒下一个时也往下传，所以倒下的都能算在最先出手的人头上。

```lua
plugin.on_bump(function(who, other, bump)
	if other then
		hurt(other, bump.push * 5, bump.by)
	elseif bump.nz < 0.5 then                      -- 墙
		hurt(who, bump.speed * 4, bump.by)
	elseif bump.speed > 9 then                     -- 地面，从四米多高摔下来
		hurt(who, (bump.speed - 9) * 10, bump.by)
	end
end)
```

每次打飞最后都会落地，超过每秒 3 米也会报，这大约是从半米高掉下来的速度。出手的不是 `person` 时，在这一击里写明是谁：`who:send("struck", { push = 8, by = hero })`。

**不是人的东西打中了谁**，例如由插件给出骨头的主角的爪子，用 `plugin.scene.people` 问：一个球沿直线走过去，碰到了哪些人。`plugin.target` 反过来，让人打得中这个主角。

- 同一个人始终是同一个对象，不管来自 `plugin.person`、`on_hit` 还是 `scene.people`，在每个插件里都一样。可以用 `==` 比较，也可以在表里给每个人存东西：`health[who] = 100`。还可以直接写在这个人身上，例如 `who.life = 100`，别的插件也看得到。引擎用掉的名称不能写，例如 `send` 和 `bones`。
- 所有插件的人都在同一个世界里，能互相打中。插件重新加载时，它的人一起拿掉。
- `man:place()` 返回四个数，`state`、`bone`、`get_pose` 和 `scene.people` 能写进给它们的表。有几百个人时，这样不会留下垃圾。
- 游戏运行时保存动画图，用它的人都换成新的一版，插件接着运行。保存模型会重新加载插件。
- 人能互相穿过去，也能穿过 target，所以由插件给每个人一个位置。墙谁也穿不过去。

<a id="between"></a>
## 两步之间

出图的时刻和步对不上。引擎把每根骨头画在从 `a` 到 `b` 的 `part` 处：`a` 是上一步结束时的样子，`b` 是这一步结束时的样子。脚本要把特效贴在身体上，就照同样的算式算一遍。这个算式以后不会变：

```lua
-- 位置和大小：直线
x = a.x + (b.x - a.x) * part

-- 朝向：a 先取离 b 较近的正负号，四个数走直线，再把长度变回 1
local sign = a.x * b.x + a.y * b.y + a.z * b.z + a.w * b.w < 0 and -1 or 1
local qx = a.x * sign + (b.x - a.x * sign) * part   -- y、z、w 相同
local length = math.sqrt(qx * qx + qy * qy + qz * qz + qw * qw)
qx, qy, qz, qw = qx / length, qy / length, qz / length, qw / length
```

`body:pose(values, true)` 表示角色不是移动过去，而是直接出现在那里。这一步的画面都显示 `b`，沿途也不会留下拖影。最后一步没有调用 `pose` 时，角色停在 `b`。

引擎在这里用 32 位浮点数。

<a id="scene"></a>
## 地面和墙

```lua
local scene = plugin.scene
scene.walk(x, y, z, radius, height, dx, dy, dz)   --> { x, y, z, ground, wall, nx, ny, nz }
scene.ground(x, y, z, reach)                      --> { z, nx, ny, nz, material } 或 nil
scene.surface(x, y, z, reach)                     --> { z, soil, surface, r, g, b } 或 nil
scene.sweep(x, y, z, radius, height, dx, dy, dz)  --> { share, x, y, z, nx, ny, nz, material, inside } 或 nil
scene.ray(x, y, z, dx, dy, dz, reach)             --> { distance, x, y, z, nx, ny, nz, material } 或 nil
scene.entry(number)                               --> { x, y, z, yaw } 或 nil
local shape = scene.add_shape(corners, material)  -- 九个数一个三角形
shape:remove()
```

- **`walk`** 给用两只脚走路的东西用：沿着墙和棱滑，上下台阶和斜坡，一直贴着地面，头顶不够高的地方过不去。半径 0.3、高 1.75 时和原版的人一样，能上 52 厘米的台阶和 66 度的斜坡。`dz` 大于 0 是起跳，否则是脚下没有地面时往下落多少。
- **`ground`** 从 `z` 往下找。比 `z` 高不到一毫米的表面也算。
- **`surface`** 找的是同一个位置，说明那里看上去是什么，尘土和碎屑就能和它相配：`soil` 是那里刷的地面种类，`surface` 是材质，`r`、`g`、`b` 是不含光照的颜色。在 [`add_model`](#model) 放进来的模型上，给出的是模型的材质和颜色。一次约 30 微秒，抵得上几十次 `ground`。高度可以随便问，样子只在脚落地或打中的那一下问。`reach` 不写是 1。
- **下面什么都没有**：把 `reach` 写得很长，`ground` 仍然给 nil，就说明那里多深都没有表面。这时悬空的人已经掉出场景，会一直往下掉，要把他送回去：

  ```lua
  if scene.ground(x, y, z, 10000) then
      if on_the_ground then last = { x, y, z } end
  elseif last then
      x, y, z = last[1], last[2], last[3]
  end
  ```

- **`sweep`** 移动一个竖直的胶囊。`x y z` 是它的最低点，`height` 是总高。总高等于或小于两倍半径时就是一个球。`share` 是走得通的比例，`x y z` 是碰到的位置。
- **一开始就贴着表面**：沿着表面走，或者离开它，都走得通。往里走时 `share` 是 0。
- **一开始就陷在里面**：往哪边走 `share` 都是 0，`inside = { nx, ny, nz, depth }` 给出推出去的方向和距离。在墙角里，它一次离开所有的墙。
- 三角形两面都算。
- 不管多快，都不会穿过去。
- **`entry`** 是游戏场景里的入口点，人从那里开始。有些点悬在地面上方，最多 0.7 米，所以要再用 `ground` 找地面。
- 停下以前最多会陷进表面 0.1 毫米。不留这一点余地，地面自己的接缝会把它绊住。

`material`，以及 `walk` 给出的 `ground` 和 `wall`，是脚本给形状起的名字。在游戏场景里，它是刷在那里的地面种类，或者物件、植物、房间的名字，例如 `spr_village_house_a`。`edge` 是玩家能走的范围的边界。

用 `sweep` 时，要沿墙滑动：先走 `share` 那一段，把剩下的路里朝着墙的部分去掉，再问一次。在墙角里要做两次。

<a id="camera"></a>
## 镜头

```lua
local view = plugin.view()        --> { x, y, z, yaw, pitch, fov }
plugin.set_view(view)
plugin.set_view(nil)              -- 还给引擎
```

角度都是弧度。`yaw` 为 0 朝 +Y，向左转为正；`pitch` 为 0 是水平，向上为正；`fov` 从画面下沿到上沿。

两次之间的画面，镜头像骨头一样补出。一步里移动超过 6 米，或者转过超过 60 度，算是切换镜头，中间不补。

在 `on_step` 里，`plugin.view()` 是上一步交的镜头。上一步没有交时，是 `on_frame` 里最后一次交的。

没有脚本交镜头时，引擎自己的镜头跟着第一个角色，随鼠标转动。

<a id="triangles"></a>
## 三角形

```lua
local shapes = plugin.shapes()
plugin.on_frame(function(frame)
	shapes:triangles(vertices, { blend = "mix" })   -- 每个角 x y z r g b a
end)
```

它们显示到下一次 `on_frame`，之后还要显示就要再交一次，所以写在 `on_frame` 里。按给出的顺序画。颜色和画图软件里一样，不透明度是比例，都从 0 到 1。一个 `shapes` 最多 250,000 个角。

| `blend` | 做什么 | 选项 |
|---|---|---|
| `"mix"` | 按不透明度盖住后面 | `soft`：离表面多少米开始变淡，尘土碰到地面就没有硬边。不写时是 0.1，写 0 就是硬边 |
| `"add"` | 给后面加上光 | `soft` |
| `"mark"` | 画在地面上：顺着台阶下去，顺着斜坡上去，不会悬在空中 | `reach`：三角形两侧多少米以内的表面会被画上。不写时是 1 |

`"mark"` 在最后三分之一的距离里变淡。墙面只画到离三角形 18 到 28 厘米的高度：台阶的立面画得到，裂缝旁边的墙不会整面都是。背对三角形的表面不画，例如桌子底下。角色不受影响：不会被画上，东西在角色前面也不会变淡。

<a id="effects"></a>
## 特效和声音

```lua
plugin.effect("effects/landing", { at = { x, y, z }, drop = 40 })                -- 尘土、裂纹和一声闷响，都写在文件里

local steps = plugin.sound({ "sounds/step_1.ogg", "sounds/step_2.ogg" })
steps:play({ at = { x, y, z }, volume = 0.6, pitch = { 0.94, 1.06 } })           -- 挑一个，每次都略有不同

local hum = plugin.sound("sounds/hum.ogg"):play({ body = body, bone = "right hand", loop = true })
hum:set({ volume = charge, pitch = 1 + charge / 2 })
hum:stop(0.3)
```

一起发生的几样东西写进一个特效文件，里面的数值可以边玩边改，见[特效](effects.md)。`plugin.sound` 用来单独放一个声音，能读 WAV、OGG Vorbis、MP3 和 FLAC。

声音和显示这一步的画面同时开始，经过 Windows 自带的混音器，大约 37 毫秒后到达扬声器。有位置的声音会随距离变小，并从那一侧传来；挂在骨头上的跟着骨头走。没有声卡或者拔掉耳机时，游戏照常运行。`--mute` 关掉声音，`--headless 5 --tape out.wav` 把会听到的内容写成文件。

<a id="lua"></a>
## Lua 里有什么

LuaJIT 2.1，语言是 Lua 5.1。每个插件有自己的全局变量，自带的库也各有一份，互相改不到。

| | |
|---|---|
| 照常能用 | `string`（没有 `dump`）、`table`、`math`、`bit`、`coroutine`、`pcall`、`setmetatable`、`load`（只收文字），以及其他基本函数 |
| `require`、`dofile`、`loadfile`、`io.open`、`io.lines` | 只能用插件文件夹里的文件，而且只能读。不跟随链接。`require("core.input")` 是 `core/input.lua` 或 `core/input/init.lua` |
| `math.random` | 每次运行得到同样的数。步和帧各用各的，帧数不会打乱步里的结果 |
| `os` | `time`、`date`、`clock`、`difftime` |
| `debug` | `traceback` |
| `print` | 写进日志 |
| 没有 | `getfenv`、`setfenv`、`newproxy`、`package.loadlib`、往文件里写、`os.execute`，以及 `debug` 和 `jit` 的其余部分 |

**`pairs` 的先后不固定。** 键完全相同，两次运行的先后也可能不同。先后会影响结果时，例如循环里用了随机数，就改用列表，或者先把键排好序。

<a id="ffi"></a>
**`ffi`** 只有数字数组：

```lua
local ffi = require("ffi")
local values = ffi.new("float[?]", 890)       -- 或 "float[890]"，后面可以跟一张表或几个数作为初值
values[0] = 1.5                               -- 从 0 数起
```

| | |
|---|---|
| 类型 | `float`、`double`、`int8_t`、`uint8_t`、`int16_t`、`uint16_t`、`int32_t`、`uint32_t`，写成 `[?]` 或 `[数字]` |
| 函数 | `new`、`typeof`、`istype`、`sizeof`、`fill`、`copy`（从数组或文字复制）、`string` |
| 没有 | `cdef`、`cast`、`C`、`load`、`metatype`、结构体和指针 |

下标越界会在那一行报错。数组里只有它的元素，所以 `#values` 不能用；`ffi.sizeof(values)` 是它有多少字节。凡是接受一串数字的函数，都接受这种数组，而且稍快一些。

<a id="fast"></a>
## 写得快

LuaJIT 会把常跑的代码编译成机器码。头几遍慢，编译的那一刻也慢，之后每一步都花不了多少时间。偶尔有几步特别慢，几乎都是下面三种原因：

| | 这样写 | 不要这样写 |
|---|---|---|
| **函数** | 在文件开头写好一次，需要的东西当参数传进去 | 在每一步都会跑到的地方写 `local function turn() … end`。LuaJIT 编译不了会创建函数的代码，过一阵又会再试，正好占用打斗中途的时间 |
| **画面用的表** | 留着一张反复填，末尾多出来的写成 nil | 每张画面都新建一张。回收几千个数，一次要停 2 到 4 毫秒 |
| **少见的动作** | 载入时先空跑几十遍，不画出来：出拳、落地、地裂 | 等玩家第一次做的时候才编译 |

一个控制 89 根骨头的大插件按这几条改过。改动前后用同样 14 秒的输入来量。一百步里的九十九步，原来在 0.35 到 0.65 毫秒以内，改后在 0.26 到 0.40；出一张画面以前要做的事，原来在 0.59 到 1.21 毫秒以内，改后在 0.36 到 0.52。

### 找出慢在哪里

`openwarband-window` 结束时会按插件写出来，用 `--headless` 也有：

```text
my_mod 每一步：0.052 毫秒，一百次里九十九次在 0.269 以内
    一共：编译 180 段，放弃 165 次，全部丢掉 0 次
    第 205 步 1.01 毫秒，其中占用处理器 0：编译 0 段，放弃 1 次（在 solve.lua:195），全部丢掉 0 次
    第 3417 步 64.31 毫秒，其中占用处理器 16：编译 0 段，放弃 0 次，全部丢掉 0 次
```

第一行是每一步用时的中位数，和一百步里九十九步以内的用时；下面是最慢的几步，以及那时编译器在做什么。

- 慢的那一步里**编译**了几段：把这段代码放到载入时先跑几遍。
- 慢，但只有一小部分**占用处理器**：是别的程序挡了路，不怪插件。Windows 按 16 毫秒一格来数，所以几毫秒的步上写 0 或 16 都说明不了什么。
- 反复**放弃**：看它指出的那一行。那里在创建函数，或者调用了编译不了的东西。
- 慢，但**什么也没编译**：多半是在回收内存，去找每次都新建的表。
- **全部丢掉**：编译好的代码放不下了。引擎留了 [20,000 段的位置](#decisions)，正常不会发生。

想量自己的某一段代码：

```lua
local start = plugin.stopwatch()
solve(bones)
plugin.log("%.3f ms", (plugin.stopwatch() - start) * 1000)
```

`plugin.stopwatch()` 只能用来量用时。玩法只要用到它，同一份录制每次重放都会不一样。`os.clock` 在这里太粗，Windows 上一格就是一毫秒。

<a id="others"></a>
## 设置、别的插件和存档

```lua
settings = {
	speed = { order = 1, name = { zh = "速度", en = "Speed" }, default = 1.5, min = 0.5, max = 3, step = 0.25 },
	mode = { order = 2, default = "slow", choices = { "slow", "fast" }, labels = { "Slow", "Fast" } },
	loud = { order = 3, default = false },
}
```

`plugin.settings.speed` 是现在的值。改动以后会调用 `plugin.on_setting = function(key, value) … end`。

`plugin.provide(接口)` 提供给别的插件用，`plugin.use(id)` 取得它，没有时是 nil。要存下别的插件交来的函数，先用 `plugin.callback(f)` 包一层：以后它出错，算在它自己的插件上。

`plugin.data()` 是跟着存档走的一张表。读档之后会调用 `plugin.on_load`，`plugin.data()` 也换成另一张表。

<a id="module"></a>
## 模组

加上 `--campaign`，游戏会运行模组的脚本：第一步执行 `game_start`，以后照常运行触发器和 presentation。插件用 `game` 访问模组，名称和 WSE2 的 Lua 一样。每一步先跑插件，再跑模组。

```lua
plugin.on_step(function(step)
	if step.number ~= 2 then return end
	local gold = game.op.store_troop_gold(0)          -- 直接拿到结果
	game.troop_add_gold(0, 500)
	game.reg0 = gold
	game.s1 = "{reg0} 第纳尔"                          -- 文字照脚本里的规则填
	if game.troop_is_wounded(0) then game.display_message("你受伤了。") end
	game.call_script(game.script.game_get_troop_wage, 5, 0)
	print(game.reg0, game.gvar.g_talk_troop)
end)
```

| | |
|---|---|
| `game.名称(…)` | 执行一个操作。参数和次序同 module system，存结果的位置写 0 |
| `game.op.名称(…)` | 同上，省去存结果的位置。`val_add` 这一类仍然要给被改的数。调用 `game.op.make_default()` 以后，`game.名称(…)` 也这样 |
| `game.reg0`、`game.s0`、`game.reg[n]`、`game.sreg[n]` | 寄存器 |
| `game.gvar.名称` | 全局变量，不写 `$` |
| `game.script.名称` | 脚本的编号 |

返回值依次是：能失败的操作，先给是否成立；有结果的，再给结果；最后是 0。数和脚本里一样，都是整数。引擎还没有的操作、写错的名称、少给的参数，都会[报错并给出行号](#mistakes)。`on_frame` 里能读寄存器和变量，不能执行操作。

模组用 `display_message` 说的话，和脚本里的错误，都进日志。错误写明哪个脚本、第几个操作，从 0 数起：

```text
game_get_troop_wage 第 12 个操作（str_store_string）：没有 s300 这个文字寄存器
```

脚本用 `set_jump_mission`、`jump_to_scene` 和 `change_screen_mission` 开战时，游戏载入那个场景，照 mission template 让双方进场，触发器照常运行，`finish_mission` 以后回到菜单。W A S D 走，鼠标转视角；左键出手，按下时鼠标往哪边移，就从哪边打；右键格挡，方向自动对上来的那一击。弓弩按住左键拉开，松开射出。骑马时 A 和 D 让马转弯。按住 F 用眼前的门、梯子和绞盘，按一下和眼前的人说话、骑上眼前的马、捡起地上的武器，或者打开箱子；骑着马时是下马。没有战斗的地方，I 打开物品（任务模板允许时），P 打开部队，这时场景里的一切都停着。拿着骑枪跑到最快，枪自己夹起来冲刺。空格跳，E 踢。滚轮向上换下一件武器，向下拿出或收起盾，X 换武器的另一种用法，G 丢掉手里的。按 Tab 离开，脚本用 `question_box` 问话时，回车是“是”，Esc 是“否”。[`examples/plugins/battle`](../../examples/plugins/battle/main.lua) 用 Native 的脚本开一场自定义战斗：

```sh
openwarband-window examples/plugins/battle --game <游戏文件夹> --campaign --scene scn_quick_battle_scene_1
```

- [ ] 马跳和受惊
- [ ] 蹲下
- [ ] 会战的地形每次都不一样
- [ ] `scene_prop_fade_out` 和 `scene_prop_fade_in` 慢慢变淡：现在到时间才消失或出现
- [ ] `game.pos0`、`game.preg`、`game.const`、`game.addTrigger`、`game.hookOperation` 和 `game.addScript`

<a id="arrivals"></a>
### 谁会进场

Mission template 的各条记录轮流来人：每条来一个，再轮到下一条，直到没有人等着。`add_reinforcements_to_entry` 和 `add_visitors_to_current_scene` 加的人，下一步就到。

| 记录带有 | 来的是 |
|---|---|
| `mtef_visitor_source` | 这条记录自己编号下的访客，后加的先来。访客只来一次，所以每次进场景前都要用 `set_visitor` 或 `set_visitors` 重新写 |
| `mtef_scene_source` | `set_jump_entry` 指到它的进场点时是玩家，否则是住在那里的兵种，由 `troops.txt` 或 `add_troop_to_site` 决定 |
| `mtef_defenders`、`mtef_attackers` | 那一方的人，包括附着在那一方的部队 |
| `mtef_enemy_party`、`mtef_ally_party`，或者都没有 | 对方的人、己方的人，或者只有玩家自己部队的人 |

访客和住在场景里的人，写了多少就来多少。其他记录只有带 `mtef_use_exact_number` 时照写的人数来，否则要乘 1.25 + 4 × 战斗规模（选项里的滑块，0 到 1），玩家一方再乘（15 + 优势）/ 15，对方乘（15 − 优势）/ 15，这个数最小 0.2，最大 2.5。没动过滑块、双方势均力敌时，写 12 就是每边 31 人。优势在双方相遇时按人数和战术算出来，`set_battle_advantage` 改的是下一场任务的，从 -32 到 5。

- 从部队里来人时，玩家总是第一个，不管记录带什么标志。轮到英雄，英雄一定来。士兵里排在前面几行的大多先来。
- 玩家部队前 32 行、每行前 32 个士兵的 `dna` 一直不变，所以每场战斗长相和穿戴都一样。在部队窗口里升级，或者整行换位置，`dna` 都跟着人走。`party_stack_get_troop_dna` 给出一行里第一个人的。离开部队的总是一行里的最后一个，在战斗中阵亡的除外。
- 一条记录的访客共用 `set_visitor` 写的 `dna`，写 0 不改它。没有写过的，每次来同一个场景长相都一样。
- 每个场景都有 0 到 127 号进场点。场景文件里没有的，在场景中间附近；带 `sf_auto_entry_points` 的场景放在战场两头。每排 11 人，间隔 1.2 米，下一排在后面 1.8 米。有东西挡着，或者脚下的物件太陡，就站得近一些。地形本身多陡都可以站。
- 每过 16 步，进场点又从第一个位置排起。`mtef_no_auto_reset` 让它接着往后排，但管的是和这条记录编号相同的进场点，不一定是这条记录用的那个。
- `entry_point_set_position` 改的是联机玩家出现的位置，不影响各条记录的人。
- 进场时只有玩家手里拿着武器，而且任务要带 `mtf_battle_mode` 或 `mtf_arena_fight`。其他人要打起来才拔武器，打之前先要警觉：带 `aif_start_alarmed` 的一开始就警觉，别的人在 300 米内看见敌人，或者 10 米内有警觉的友方，才会警觉。他们每秒大约张望八次，从自己的眼睛看向对方的头，背后 2 米以外的人看不见。在那以前他们只是站着，或者去脚本指定的地方。
- 一场里超过 1000 人时，所有人一步里总共看 2000 个头，[`ai.looks`](parameters.md#ai) 可以改。原版没有这个上限，1000 人以内这里也没有。藏着的敌人比这还多时，要过久一点才会发现看得见的那一个。

<a id="gear"></a>
### 一个人带什么进场

由电脑带的人，每次进场都从自己兵种的行囊里重新挑一遍。挑到什么由他的 `dna` 决定，同一兵种里 `dna` 相同的两个士兵带的东西也相同。挑中的留在兵种的装备格里，部队窗口显示的就是最后进场的那一个。

- 士兵一定有 `tf_guarantee_…` 保证的那几样，其余看运气。抽签通过的东西里，他拿 `item_kinds1.txt` 里价值最高的一件，不算修饰。同类的东西越多，拿到最贵那件的人越少。想让一种兵穿得一样，每类只给一件，再写上保证。
- 只要行囊里有能近身打的武器，人人都会带一件。盾要有空手才带，也就是先有一件不带 `itp_two_handed` 的武器。
- 英雄拿自己用得了的最贵的，武器格能填就填满。玩家只带自己穿戴好的。

<a id="rules"></a>
## 规则

一个人跑多快、一下打多少、打谁、怎样挡，这些由引擎照原版决定。插件往 `game.rules` 里放一个函数，这条就由它决定：

```lua
-- 夜里跑得慢，白天照旧。
game.rules.speed = function(agent, usual)
	if game.is_currently_night() then return usual * 0.8 end
end
```

函数最后收到的是引擎原来的答案。返回 `nil` 或者什么都不返回，就用原来的。函数里能用 `game` 的全部操作。写 `game.rules.speed = nil` 交还给引擎。全部规则和它们的参数见 [`game.rules`](script-api.md#rules)。

函数出错，日志写明哪一行，这条规则交还给引擎。一个插件的全部规则在一步里一共只能用一个函数那么长的时间，超过也一样交还。

模组用脚本决定规则：脚本名是 `cf_rule_` 加规则的名称，参数的次序和函数一样，答案放在 `reg0` 和 `reg1`。带小数的数都乘 100。脚本失败时用原来的答案。插件排在模组的脚本前面，后加载的插件排在先加载的前面。

<a id="mistakes"></a>
## 写错的时候

出错不会影响引擎和别的插件。提示写明文件和行号，以及通常怎样改。它用程序的语言，只有 LuaJIT 自己说的话总是英文：

```text
hero/main.lua:42: body:pose: number 17 of values is NaN (bone 2 "head", turn w)
    Look for a division by zero or the root of a negative number in what is passed.
```

| 错误 | 结果 |
|---|---|
| `on_step` 或 `on_frame` 里出错 | 这次调用到此为止。同一个函数连续出错五次，停用这个插件 |
| 停不下来的循环，或者一步算了超过半秒 | 中断这一次，插件从下一步接着运行。到第三次，而且每次离上一次不到十秒，就停用这个插件。载入时可以用十秒 |
| 全部插件加起来占用超过 1 GB 内存 | 停用还要更多内存的那个插件，把它的内存让给别的插件 |
| 没完没了地调用自己 | 和其他错误一样处理 |
| 姿势的数字不对 | 报错，角色保持上一个姿势 |
| 载入时出错 | 不载入这个插件 |

保存文件以后，半秒内重新载入，需要它的插件也一起。新的写坏了，就继续用上一个好的版本。被停用的插件也这样重新开始，或者按 F5：窗口标题会写出哪些插件停下了。

这些限制只算插件自己用掉的时间。别的程序占着处理器、电脑在睡眠，都不算。停顿以后，游戏从原处接着走，最多补算[六步](script-api.md#frame)。

要试很多种走法的 `string.find` 样式，以及其他单独一次的库调用，中途叫不停。

<a id="run"></a>
## 运行

```sh
openwarband-window plugins                    # 一个文件夹里的全部插件
openwarband-window plugins/pillar             # 只运行其中一个
openwarband-window plugins --game C:\Warband --module Native    # 从主菜单开始，带上这些插件
openwarband-window plugins --game C:\Warband --campaign --module Native
openwarband-window plugins --game C:\Warband --scene scn_village_1
openwarband-window --game C:\Warband --module Native            # 打开模组的主菜单
```

点一下窗口，鼠标归游戏；按 Esc 还回来；再按一次关窗。Alt+Enter 在窗口和全屏之间切换，全屏用哪一种在选项的画面一页里选，也就是参数 [`picture.borderless`](parameters.md#picture)。窗口照上次的位置和大小打开，写了 `--size` 就照写的；第一次是 1024×768，在屏幕中间。没写 `--game` 时打开试插件用的地方：没有插件带来地面，就有一个带台阶、斜坡和墙的院子。每次启动先写出打开的是什么、载入了哪些插件，一个都没有时写明从哪个文件夹找的。`--scene` 改为搭出游戏文件里的一个场景，样子和游戏里一样，镜头从第一个入口点开始。

| | |
|---|---|
| `--record 文件` | 结束时写下全部输入 |
| `--replay 文件` | 重放 |
| `--rate 15` | 每秒多少帧。不写时每帧等屏幕刷新 |
| `--performance off` | 游戏上面不写运行情况。`rate` 只留每秒多少帧，`all` [全部写出](#performance) |
| `--headless 10 --at 1.5,4 --out 文件夹` | 不开窗口，尽快跑完十秒，并在两个时刻各出一张图。结束时写出插件里的身体最低和最远到过哪里，有没有掉出场景、第几步掉出去、有没有回来。每满一小时回收一次 Lua 的垃圾，写出 Lua、引擎和显卡驱动各占多少内存 |
| `--headless 2 --blind` | 连显卡也不用，跳过游戏的场景，其余都照常跑。测试插件时用 |
| `--close-after 8` | 八秒后关窗，并写出每帧用了多久，以及显卡的每一遍各用了多久 |
| `--hour 22`、`--grass 0.5`、`--module Native` | 场景用的：几点钟，长多少草，是哪个模组的 |
| `--solid` | 不画场景，只用纯色画出[什么挡路](places.md#what-stops-people) |
| `--eye 164.7,244.8,11.8 --toward 0.88,0.47,0 --fov 60` | 不管插件怎么说，画面都从这里看 |
| `--picture village.png` | 不开窗口，画一张图。同一个镜头下，和 `openwarband place` 画的一个像素也不差 |
| `--validate` | 让显卡驱动检查每一次调用 |
| `--version` | 写出这是哪个版本，是从哪个提交编译的。每次运行的第一行也是它。报告问题时请写上 |
| `--language zh` | 插件、全部消息和 `--help` 用的语言。不写就跟随系统 |
| `--api d3d11`、`--size 1920x1080`、`--settings 文件` | |

`--agent` 让 AI 来玩，见 [AI 接口](ai.md#connect)。

录下来的是文字，也可以手写。每个事件写明是第几步，从 1 数起，以及从这一步的开头算起多少秒：

```json
{"version": 1, "events": [
{"step": 31, "at": 0, "key": "w", "down": true},
{"step": 40, "at": 0.004, "key": "mouse", "move": [12, -3]},
{"step": 91, "at": 0.0105, "key": "w", "down": false}
]}
```

`--record` 还会写下另外五样，都可以不写：`engine` 是录制时的引擎版本，`settings` 是开始时的设置，`changed` 是游戏中途改过的设置和那时的步，`frames` 是每帧的长度，`results` 给每一步 16 位数字，代表插件在那一步交给角色的全部数字，以及那一步的镜头。两次运行里，这些数字到哪一步为止相同，结果就到哪一步为止逐位相同。

<a id="performance"></a>
### 运行情况

窗口标题写着引擎和版本、模组、用什么画，以及每秒多少帧。窗口左上角写得更多。按 Ctrl+F10 依次换成不显示、只有每秒多少帧、全部，下次打开还是这样。选项里的“显示帧率”和参数 [`picture.performance`](parameters.md#picture) 改的也是它。

| | |
|---|---|
| FPS、最慢的 1% | 每秒多少帧，以及一百帧里最慢的那一帧有多快。后一个数比前一个低得多，就是在卡顿 |
| 柱子 | 最近 150 帧，每根的高度是那一帧用的时间。横线是每秒 60 帧的位置 |
| 游戏速度 | 100% 是每秒 60 步。低于它说明电脑跟不上，游戏在放慢 |
| 处理器 | 走一步用的毫秒数，插件和脚本也算在内；画一张用的毫秒数；以及一张画面里等显卡和屏幕刷新的毫秒数。一步超过 16.7，游戏就会放慢 |
| 用了几个核心 | 平均有几个处理器核心同时在干活 |
| 显卡 | 显卡画一帧用的毫秒数 |
| 画了多少个 | 镜头或灯看得到的有多少个，场景里一共多少个，以及每一遍加起来的三角形。由显卡拼装的士兵不算在内 |
| 人、马、投射物 | 还活着的，和正在飞的。只在有任务的场景里 |
| 内存 | 程序占多少，其中插件在 Lua 里占多少 |
| 最后两行 | 场景和镜头的位置，版本、模组、显卡和画面大小 |

没有游戏的文件就没有字可以写，只有标题里有每秒多少帧。模组和插件可以用自己的 `performance.lua` 换掉这一屏的排法，见[界面](screens.md#original)。

<a id="same"></a>
## 每次都得到同样的结果

同一份录制，在同一台电脑的同一个版本上，不管每秒多少帧，每一步的数字都逐位相同。插件要做到：

- 决定游戏进程的都写在 `on_step` 里；
- 那里不用 `on_frame` 算出的东西，也不用 `frame.mouse`；
- 不依赖 `pairs` 的先后、`os.time`、`os.clock` 和 `plugin.stopwatch`。

换一种处理器或系统，`math.sin` 这类函数的末位可能不同。

<a id="decisions"></a>
## 为什么这样做

| 问题 | 选择 | 没有选的 |
|---|---|---|
| 语言 | LuaJIT。WSE2 的插件就是用它写的，常运行的代码会编译成机器码 | Lua 5.4 和 Luau：维护的人更多，但做这件事更慢，或者没有 `ffi`，现有的插件也要改 |
| 怎样接进引擎 | [mlua](https://github.com/mlua-rs/mlua)，LuaJIT 由 [luajit-src](https://github.com/mlua-rs/luajit-src-rs) 编译。它处理在 Lua 和 Rust 之间穿过的错误 | 自己写接口：这一部分的错误最难找 |
| 叫停死循环 | 另一个线程看处理器为脚本用了多少时间，到时设一个钩子。LuaJIT 要特别编译，机器码才会理会钩子，`crates/luajit` 做的就是这件事 | 数指令：管不到机器码。关掉编译：每一步要慢好几倍。看墙上的时间：电脑忙或睡眠过，好的插件也会被叫停 |
| 编译好的代码放多少 | 全部插件一共 20,000 段、64 MB。LuaJIT 自己只留 1,000 段、2 MB，满了就全部丢掉，在游戏中途重新编译，表现为某几步突然变慢。一个大的插件在载入时把动作先跑一遍，就能把它占满 | 用 LuaJIT 自己的大小：小程序才够用。不设上限：不断生成新代码的插件会一直占用更多内存 |
| 插件互不影响 | 共用一个 Lua，全局变量和库各有一份。插件之间可以传函数和表 | 每个插件一个 Lua：隔得更开，但插件之间的一切都要复制 |
| `ffi` | 只有数字数组，每次都检查下标。插件拿到的东西是空的，数字和个数放在它看不到的一张表里 | 完整的 `ffi`：能读写任何内存，插件可以跑出自己的文件夹，也可以弄垮引擎 |
| 给 Lua 的函数 | 在 `registry.rs` 里声明一次，参数的检查、[参考页](script-api.md)和 [AI 能调用的函数](ai.md#one-list)都由它生成 | 接口和文档各写一遍：慢慢就不一样了 |
| 时间 | 每秒 60 步，用整数计时，一格是 1/705,600,000 秒，一步和一毫秒都正好是整数格 | 每帧算一步：帧数不同，跳的高度就不同 |
| 两步之间的骨头 | 朝向的四个数走直线。一步很短，和匀速转动的差别看不出来，脚本也能照样算 | 匀速转动（slerp）：引擎和每个脚本里，每根骨头都要多算正弦和反余弦 |
| 骨头的朝向 | 从模型静止的样子算起 | 用骨头自己的轴：每种格式都不同，读取时还会变 |
| 问场景 | 对每个三角形直接解出答案：它的面、边外的圆柱、角外的球。多快都不会漏，三角形的先后也没有影响 | [Parry](https://parry.rs)：一轮轮逼近，到误差以内为止，相同距离时谁先谁后取决于顺序。分成小段走：速度快时会穿过薄墙 |
| 窗口和键盘 | [winit](https://github.com/rust-windowing/winit) 和 [gilrs](https://gitlab.com/gilrs-project/gilrs)。由单独的线程记下每个事件的时刻 | 出图前再问按键：每秒 15 帧时最多差 66 毫秒，还会漏掉轻点 |

mlua、luajit-src、LuaJIT、winit 和 gilrs 可以用在任何程序里，许可证列在 [THIRD_PARTY.md](../../THIRD_PARTY.md)。

<a id="next"></a>
## 接下来

- [ ] 人自己找路、自己决定做什么，插件指挥他们。
- [ ] 插件能打开菜单，在屏幕上画东西。
- [ ] 插件也能用别的语言写，做成 WebAssembly 或动态库，能用的函数一样。
- [ ] 常见牌子的手柄都试过。按键和摇杆作为[事件](#events)送来。
