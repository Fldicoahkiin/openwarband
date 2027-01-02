# 插件的全部函数

[README](../../README.zh-CN.md) · [Lua 插件](script.md) · **全部函数** · [English](../script-api.md)

这一页由引擎按自己的清单 `crates/play/src/plugin/registry.rs` 写出。怎样配合使用见 [Lua 插件](script.md)。

| 函数 | 作用 | 改变游戏 | [AI 能调用](ai-tools.md#call) |
|---|---|---|---|
| [`plugin.on_step(f)`](#plugin-on-step) | 每秒调用 60 次 `f(step)`，和画面有多少帧无关 | 是 |  |
| [`plugin.on_frame(f)`](#plugin-on-frame) | 走完该走的步、交给画面之前调用 `f(frame)`，每秒大约 60 次，其间的画面由引擎补出 | 是 |  |
| [`plugin.on_mission_start(f)`](#plugin-on-mission-start) | 每个场景的第一步之前调用 `f()` | 是 |  |
| [`plugin.on_mission_frame(f)`](#plugin-on-mission-frame) | 和 [`plugin | 是 |  |
| [`plugin.scene.ground(x, y, z, reach)`](#plugin-scene-ground) | 问一个位置下面的地面 |  | 是 |
| [`plugin.scene.surface(x, y, z[, reach])`](#plugin-scene-surface) | 问一个位置下面的地面看上去是什么，尘土和碎屑就能和它相配 |  | 是 |
| [`plugin.scene.sweep(x, y, z, radius, height, dx, dy, dz)`](#plugin-scene-sweep) | 问一个胶囊沿直线能走多远 |  | 是 |
| [`plugin.scene.walk(x, y, z, radius, height, dx, dy, dz)`](#plugin-scene-walk) | 移动一个会走路的东西 |  | 是 |
| [`plugin.scene.ray(x, y, z, dx, dy, dz, reach)`](#plugin-scene-ray) | 问一条直线先碰到什么 |  | 是 |
| [`plugin.scene.entry(number)`](#plugin-scene-entry) | 取得场景里的入口点，人从那里开始 |  | 是 |
| [`plugin.scene.add_shape(corners[, material])`](#plugin-scene-add-shape) | 加上挡路的三角形，两面都算 | 是 |  |
| [`shape:remove()`](#shape-remove) | 从场景里拿掉 | 是 |  |
| [`plugin.body(model)`](#plugin-body) | 做一个由插件给出骨头的角色 | 是 |  |
| [`body:pose(values[, cut])`](#body-pose) | 给出这一步结束时全部骨头的样子 | 是 |  |
| [`body:set_surface(path[, material])`](#body-set-surface) | 给一个材质换上自己写的表面 | 是 |  |
| [`body:set(name, value)`](#body-set) | 改变它的表面的一个数值，只改这一个 | 是 |  |
| [`body:remove()`](#body-remove) | 拿掉这个角色 | 是 |  |
| [`plugin.person(graph, x, y, z, yaw[, options])`](#plugin-person) | 放一个按[动画图](motion | 是 |  |
| [`person:set(name, value)`](#person-set) | 设置动画图的一个数值，例如 `set("speed", 3)` | 是 |  |
| [`person:get(name)`](#person-get) | 读出动画图的一个数值现在是多少 |  | 是 |
| [`person:face(yaw)`](#person-face) | 让他转向一个方向，快慢由动画图的 `turns` 决定 | 是 |  |
| [`person:send(event[, blow])`](#person-send) | 给他的动画图发一个事件，例如 `send("attack")` | 是 |  |
| [`person:hold(seconds)`](#person-hold) | 让他连同正在做的一切停住这么久，然后从同样的姿势和速度接着动 | 是 |  |
| [`person:can(event)`](#person-can) | 问现在发一个事件会不会立刻起作用，例如能不能接下一招 |  | 是 |
| [`person:state([into][, layer])`](#person-state) | 取得他现在在做什么 |  | 是 |
| [`person:place()`](#person-place) | 取得他站在哪里 |  | 是 |
| [`person:bone(bone[, into])`](#person-bone) | 取得他的一根骨头在上一步结束时的位置和朝向 |  | 是 |
| [`person:get_pose([values])`](#person-get-pose) | 一次读出他的全部骨头 |  |  |
| [`person:move(x, y, z[, yaw])`](#person-move) | 直接换到一个地方，用来重生和传送 | 是 |  |
| [`person:set_surface(path[, material])`](#person-set-surface) | 给一个材质换上自己写的表面 | 是 |  |
| [`person:remove()`](#person-remove) | 拿掉他 | 是 |  |
| [`plugin.on_hit(f)`](#plugin-on-hit) | 有人打中别人时调用 `f(who, other, hit)` | 是 |  |
| [`plugin.on_bump(f)`](#plugin-on-bump) | 松开的身体撞上东西时调用 `f(who, other, bump)` | 是 |  |
| [`plugin.target(x, y, z, radius, height)`](#plugin-target) | 放一个打得中的东西，不画出来 | 是 |  |
| [`target:move(x, y, z[, height])`](#target-move) | 移到一个位置 | 是 |  |
| [`target:remove()`](#target-remove) | 拿掉它 | 是 |  |
| [`plugin.set_parameter(name, value)`](#plugin-set-parameter) | 改变引擎的一个[参数](parameters | 是 |  |
| [`plugin.parameters()`](#plugin-parameters) | 列出引擎的[参数](parameters |  | 是 |
| [`plugin.scene.people(x, y, z, radius, dx, dy, dz[, options])`](#plugin-scene-people) | 找出一个球碰到的所有人 |  | 是 |
| [`plugin.shapes()`](#plugin-shapes) | 用来放每次新写的三角形 | 是 |  |
| [`shapes:triangles(vertices[, options])`](#shapes-triangles) | 给画面加上三角形，按给出的顺序画，显示到下一次 `on_frame` | 是 |  |
| [`shapes:remove()`](#shapes-remove) | 连同放三角形的地方一起拿掉 | 是 |  |
| [`plugin.view()`](#plugin-view) | 取得镜头现在的位置和方向 |  | 是 |
| [`plugin.set_view([view])`](#plugin-set-view) | 摆放镜头，直到下一次调用 | 是 |  |
| [`plugin.scene.add_model(path, x, y, z, yaw)`](#plugin-scene-add-model) | 放一个不动的模型 | 是 |  |
| [`model:set_surface(path[, material])`](#model-set-surface) | 给一个材质换上自己写的表面 | 是 |  |
| [`model:set(name, value)`](#model-set) | 改变它的表面的一个数值，只改这一个 | 是 |  |
| [`model:remove()`](#model-remove) | 拿掉这个模型 | 是 |  |
| [`plugin.sound(files)`](#plugin-sound) | 读入声音，这样播放时不用等 | 是 |  |
| [`sound:play([options])`](#sound-play) | 放一遍，或循环播放 | 是 |  |
| [`sound:remove()`](#sound-remove) | 不再需要这些文件 | 是 |  |
| [`voice:set(options)`](#voice-set) | 改变正在放的声音，变化是平滑的，没有杂音 | 是 |  |
| [`voice:move(x, y, z)`](#voice-move) | 移到一个位置，不再跟着骨头 | 是 |  |
| [`voice:stop([seconds])`](#voice-stop) | 停下 | 是 |  |
| [`plugin.effect(path[, options])`](#plugin-effect) | 放一个特效 | 是 |  |
| [`effect:set(name, value)`](#effect-set) | 改变正在放的特效的一个数值 | 是 |  |
| [`effect:move(x, y, z)`](#effect-move) | 移到一个位置 | 是 |  |
| [`effect:stop()`](#effect-stop) | 停下 | 是 |  |
| [`plugin.data()`](#plugin-data) | 跟着存档走的数据 | 是 |  |
| [`plugin.provide(interface)`](#plugin-provide) | 提供给别的插件用的东西，通常是一张装着函数的表 | 是 |  |
| [`plugin.use(id)`](#plugin-use) | 取得别的插件提供的东西 |  |  |
| [`plugin.callback(f)`](#plugin-callback) | 存下函数以前先包一层 |  |  |
| [`plugin.layers(line)`](#plugin-layers) | 问哪些插件叠在模组上面、谁改了什么 | 是 |  |
| [`plugin.log(text[, ...])`](#plugin-log) | 往日志里写一行 |  |  |
| [`plugin.stopwatch()`](#plugin-stopwatch) | 读一个精细的时钟，用来量一段代码要多久 |  | 是 |
| [`plugin.say(zh[, en][, ...])`](#plugin-say) | 按游戏的语言取一种文字 |  | 是 |
| [`plugin.spaced(text)`](#plugin-spaced) | 在汉字之间加空格，给没有留字距的字库用 |  | 是 |

<a id="plugin-on-step"></a>
## `plugin.on_step(f)`

每秒调用 60 次 `f(step)`，和画面有多少帧无关。决定发生什么的代码都写在这里：同样的事件得到同样的结果。

<a id="plugin-on-frame"></a>
## `plugin.on_frame(f)`

走完该走的步、交给画面之前调用 `f(frame)`，每秒大约 60 次，其间的画面由引擎补出。只影响观看的东西写在这里：镜头、拖尾、火花。

<a id="plugin-on-mission-start"></a>
## `plugin.on_mission_start(f)`

每个场景的第一步之前调用 `f()`。

<a id="plugin-on-mission-frame"></a>
## `plugin.on_mission_frame(f)`

和 [`plugin.on_frame`](#plugin-on-frame) 在同样的时刻调用 `f()`。两个引擎共用的写法。

<a id="plugin-scene-ground"></a>
## `plugin.scene.ground(x, y, z, reach)`

问一个位置下面的地面。

| | | |
|---|---|---|
| `x` `y` `z` | 数字 | 米，世界坐标。 |
| `reach` | 大于 0 的数字 | 往下最多找多少米。 |

返回一张表。这个位置和它下面最高的表面；没有时是 nil。

| | | |
|---|---|---|
| `z` | 数字 | 它的高度。 |
| `nx` `ny` `nz` | 数字 | 表面的朝向，长度为 1。 |
| `material` | 文字 | 加这个形状时给的名称。 |

<a id="plugin-scene-surface"></a>
## `plugin.scene.surface(x, y, z[, reach])`

问一个位置下面的地面看上去是什么，尘土和碎屑就能和它相配。一次约 30 微秒，抵得上几十次 `plugin.scene.ground`，所以只在需要的那一下问，不要每步都问。第一次问到插件放进来的某个模型时，还要读这个模型的贴图。

| | | |
|---|---|---|
| `x` `y` `z` | 数字 | 米，世界坐标。 |
| `reach` | 大于 0 的数字，可以不写 | 往下最多找多少米，不写是 1。 |

返回一张表。这个位置和它下面最高的表面看上去是什么；没有时是 nil。

| | | |
|---|---|---|
| `z` | 数字 | 它的高度。 |
| `soil` | 文字，不一定有 | 那里刷的地面种类，例如 `turf`。上面有植物或物件时也给出。没有这种地面的地方是 nil，例如室内。 |
| `surface` | 文字，不一定有 | 看到的材质。物件上是网格的材质，地面上和 `soil` 一样。在插件放进来的模型上是模型的材质。那里没有画出来的表面时是 nil，例如只加了形状、没有放模型。 |
| `r` `g` `b` | 数字，不一定有 | 表面的颜色，取周围一米左右的平均。线性的，0 到 1，可以直接用在绘图和特效里。不含光照，夜里也一样。 |

<a id="plugin-scene-sweep"></a>
## `plugin.scene.sweep(x, y, z, radius, height, dx, dy, dz)`

问一个胶囊沿直线能走多远。多快都不会漏掉中间的东西。一开始就贴着表面时，沿表面走和离开表面都不算碰到。

| | | |
|---|---|---|
| `x` `y` `z` | 数字 | 胶囊的最低点，米。 |
| `radius` | 大于 0 的数字 |  |
| `height` | 大于 0 的数字 | 整个胶囊的高度。胶囊总是竖直的。 |
| `dx` `dy` `dz` | 数字 | 想移动的距离，米。 |

返回一张表。整段都走得通时是 nil。

| | | |
|---|---|---|
| `share` | 数字 | 0 到 1，碰到东西以前能走的比例。 |
| `x` `y` `z` | 数字 | 表面上碰到的位置。 |
| `nx` `ny` `nz` | 数字 | 从碰到的位置指向胶囊，长度为 1。 |
| `material` | 文字 | 加这个形状时给的名称。 |
| `inside` | 表，不一定有 | 只在一开始就陷在东西里面时才有，这时 `share` 是 0。写着推出去的方向 `nx`、`ny`、`nz` 和距离 `depth`。 |

<a id="plugin-scene-walk"></a>
## `plugin.scene.walk(x, y, z, radius, height, dx, dy, dz)`

移动一个会走路的东西。它沿着墙和棱滑，上下台阶和斜坡，途中一直贴着地面，头顶不够高的地方过不去。墙离它的中心始终有 `radius` 远，所以缝要有两倍宽才过得去。原版的人半径 0.3，普通体型高 1.75。用这两个数时，能上 52 厘米的台阶和 66 度的斜坡；越高的东西能上的越多。

| | | |
|---|---|---|
| `x` `y` `z` | 数字 | 脚的位置，米。 |
| `radius` | 大于 0 的数字 |  |
| `height` | 大于 0 的数字 | 从脚到头顶。 |
| `dx` `dy` | 数字 | 这一步想走的距离，米。 |
| `dz` | 数字 | 大于 0 是起跳；否则是脚下没有地面时往下落多少。 |

返回一张表。

| | | |
|---|---|---|
| `x` `y` `z` | 数字 | 脚现在的位置。 |
| `ground` | 文字，不一定有 | 站在什么上面。在空中时是 nil。 |
| `wall` | 文字，不一定有 | 没走完时，是什么挡住的。`nx`、`ny`、`nz` 是离开它的方向。 |
| `nx` `ny` `nz` | 数字，不一定有 |  |

<a id="plugin-scene-ray"></a>
## `plugin.scene.ray(x, y, z, dx, dy, dz, reach)`

问一条直线先碰到什么。方向的长短没有关系。

| | | |
|---|---|---|
| `x` `y` `z` | 数字 | 米，世界坐标。 |
| `dx` `dy` `dz` | 数字 | 方向。 |
| `reach` | 大于 0 的数字 | 最远多少米。 |

返回一张表。什么都没碰到时是 nil。

| | | |
|---|---|---|
| `distance` | 数字 | 米。 |
| `x` `y` `z` | 数字 | 表面上碰到的位置。 |
| `nx` `ny` `nz` | 数字 | 表面的朝向，长度为 1。 |
| `material` | 文字 | 加这个形状时给的名称。 |

<a id="plugin-scene-entry"></a>
## `plugin.scene.entry(number)`

取得场景里的入口点，人从那里开始。

| | | |
|---|---|---|
| `number` | 数字 | 从 0 数起。 |

返回一张表。场景里没有这个点，或者没有载入游戏的场景时是 nil。

| | | |
|---|---|---|
| `x` `y` `z` | 数字 | 米，世界坐标。 |
| `yaw` | 数字 | 站在那里时的朝向，和 `plugin.view()` 里的一样。 |

<a id="plugin-scene-add-shape"></a>
## `plugin.scene.add_shape(corners[, material])`

加上挡路的三角形，两面都算。它们不会画出来。

| | | |
|---|---|---|
| `corners` | 一串数字 | 每个角三个数，三个角一个三角形。 |
| `material` | 文字，可以不写 | 任意名称，不写时是 "stone"。 |

返回`shape`。

<a id="shape-remove"></a>
## `shape:remove()`

从场景里拿掉。

<a id="plugin-body"></a>
## `plugin.body(model)`

做一个由插件给出骨头的角色。

| | | |
|---|---|---|
| `model` | 文字或表 | 插件文件夹里的一个模型文件，或一张表，见[角色](script.md#model)。 |

返回`body`。`body.bones` 从骨头的名称查到编号，从 1 开始；`body.names` 从编号查到名称。`body.rest` 是每根骨头静止时的起点 `{ x, y, z }`。第一次给出姿势以后才显示。

<a id="body-pose"></a>
## `body:pose(values[, cut])`

给出这一步结束时全部骨头的样子。两步之间的画面由引擎[补出](script.md#between)，`cut` 为 true 时不补。

| | | |
|---|---|---|
| `values` | 一串数字 | 按 `body.bones` 的顺序，每根骨头 10 个数：位置 x y z，朝向 x y z w，大小 x y z。都是世界坐标，不传给下级。位置取 `body.rest`、朝向取 0 0 0 1、大小取 1 1 1 就是静止的样子：模型站在原点，面向 +Y。 |
| `cut` | true 或 false，可以不写 | 角色不是移动过去，而是直接出现在那里时写 true。 |

<a id="body-set-surface"></a>
## `body:set_surface(path[, material])`

给一个材质换上自己写的表面：能鼓起、发光、变色。这个材质原来的表面连同它的数值被替换。游戏运行时保存文件，立刻用新的一版。

| | | |
|---|---|---|
| `path` | 文字 | 插件文件夹里的一个[表面函数](surfaces.md)，例如 `surfaces/black_matter`，`.wgsl` 可以不写。 |
| `material` | 文字，可以不写 | 换给模型的哪个材质。不写时，没有单独指定的材质全部换上。 |

<a id="body-set"></a>
## `body:set(name, value)`

改变它的表面的一个数值，只改这一个。两步之间的画面像骨头一样补出中间的值。

| | | |
|---|---|---|
| `name` | 文字 | 表面文件里登记的一个数值。 |
| `value` |  | 一个数字；由几个数组成的写成一列，例如 `{ 1, 0.1, 0 }`。超出范围时按最近的允许值算。 |

<a id="body-remove"></a>
## `body:remove()`

拿掉这个角色。

<a id="plugin-person"></a>
## `plugin.person(graph, x, y, z, yaw[, options])`

放一个按[动画图](motion.md)行动的人。引擎负责让动作相接、让脚踩住地面、打飞和爬起来，并把他画出来。游戏运行时保存动画图，他立刻用新的一版。

| | | |
|---|---|---|
| `graph` | 文字 | 插件文件夹里一个[动画图](motion.md#file)的路径，模型写在动画图里。 |
| `x` `y` `z` | 数字 | 米，世界坐标。 |
| `yaw` | 数字 | 他朝哪里，和 `plugin.view()` 里的一样。 |
| `options` | 表，可以不写 | `model` 是另一个骨头相同的模型的路径，用来代替动画图里写的那个。 |

返回`person`。`person.bones`、`person.names` 和 `person.rest` 与 [`body`](#plugin-body) 的一样，`sound:play` 的 `body` 也可以是一个人。同一个人始终是同一个对象，不管从哪里拿到：可以用 `who == enemy` 比较，也可以用 `health[who]` 给他存东西。

<a id="person-set"></a>
## `person:set(name, value)`

设置动画图的一个数值，例如 `set("speed", 3)`。`set("alive", false)` 以后，要求 `alive` 的规则不再成立，他倒下就不再起来。动画图和表面都有的名字，两边一起设置。

| | | |
|---|---|---|
| `name` | 文字 | 他的动画图里 `takes` 的一个名字、`alive`，或他身上[表面](surfaces.md)的一个数值。 |
| `value` |  | 数字；`alive` 是 true 或 false。表面的数值可以是一列数字。 |

<a id="person-get"></a>
## `person:get(name)`

读出动画图的一个数值现在是多少。写了 `change` 的数值，是逐渐变到设置的值的。

| | | |
|---|---|---|
| `name` | 文字 | 他的动画图里 `takes` 的一个名字。 |

返回数字。

<a id="person-face"></a>
## `person:face(yaw)`

让他转向一个方向，快慢由动画图的 `turns` 决定。被打飞时不转。

| | | |
|---|---|---|
| `yaw` | 数字 | 和 `plugin.view()` 里一样：0 朝 +Y，向左转为正。 |

<a id="person-send"></a>
## `person:send(event[, blow])`

给他的动画图发一个事件，例如 `send("attack")`。接下来做什么由动画图的规则决定。

| | | |
|---|---|---|
| `event` | 文字 | 他的动画图里某条规则的 `on` 写的名字。 |
| `blow` | 表，可以不写 | 打在他身上的一击，见 [`blow`](#blow)。 |

返回true 或 false。这个编号的一击他已经挨过时是 false。

<a id="person-hold"></a>
## `person:hold(seconds)`

让他连同正在做的一切停住这么久，然后从同样的姿势和速度接着动。用在打中的那一刻。

<a id="person-can"></a>
## `person:can(event)`

问现在发一个事件会不会立刻起作用，例如能不能接下一招。

| | | |
|---|---|---|
| `event` | 文字 | 他的动画图里某条规则的 `on` 写的名字。 |

返回true 或 false。

<a id="person-state"></a>
## `person:state([into][, layer])`

取得他现在在做什么。

| | | |
|---|---|---|
| `into` | 表，可以不写 | 写进这张表并返回它，不另做一张。 |
| `layer` | 文字，可以不写 | 动画图里的一[层](motion.md#layers)，不写就是全身。 |

返回一张表。这一层没有事做时是 nil。

| | | |
|---|---|---|
| `name` | 文字 | 状态的名称。 |
| `time` | 数字 | 它开始了多少秒。 |
| `done` | true 或 false | 动作放完了。 |
| `strikes` | true 或 false | 这一刻打不打得中人。 |
| `flies` | true 或 false | 身体是不是松开的：在飞、在滚或躺着。 |

<a id="person-place"></a>
## `person:place()`

取得他站在哪里。被打飞时跟着身体走。

依次返回几个值。写成 `local x, y, z, yaw = who:place()`。

| | | |
|---|---|---|
| `x` `y` `z` | 数字 | 米，世界坐标。 |
| `yaw` | 数字 | 他朝哪里。 |

<a id="person-bone"></a>
## `person:bone(bone[, into])`

取得他的一根骨头在上一步结束时的位置和朝向。

| | | |
|---|---|---|
| `bone` |  | 名称或编号。 |
| `into` | 表，可以不写 | 写进这张表并返回它。 |

返回一张表。

| | | |
|---|---|---|
| `x` `y` `z` | 数字 | 米，世界坐标。 |
| `qx` `qy` `qz` `qw` | 数字 | 从模型静止的样子算起的朝向，和 `body:pose` 里一样。 |

<a id="person-get-pose"></a>
## `person:get_pose([values])`

一次读出他的全部骨头。

| | | |
|---|---|---|
| `values` | 一串数字，可以不写 | 写进这张表或这个 `ffi` 数组，并返回它。 |

返回一串数字。每根骨头 10 个，和 [`body:pose`](#body-pose) 收的完全一样。

<a id="person-move"></a>
## `person:move(x, y, z[, yaw])`

直接换到一个地方，用来重生和传送。动作从头开始，和刚放下时一样：回到 `start` 的状态，站着不动，不再飞。`set` 过的留着。画面不补中间的路。

| | | |
|---|---|---|
| `x` `y` `z` | 数字 | 米，世界坐标。 |
| `yaw` | 数字，可以不写 | 不写就和原来一样。 |

<a id="person-set-surface"></a>
## `person:set_surface(path[, material])`

给一个材质换上自己写的表面：能鼓起、发光、变色。这个材质原来的表面连同它的数值被替换。游戏运行时保存文件，立刻用新的一版。

| | | |
|---|---|---|
| `path` | 文字 | 插件文件夹里的一个[表面函数](surfaces.md)，例如 `surfaces/black_matter`，`.wgsl` 可以不写。 |
| `material` | 文字，可以不写 | 换给模型的哪个材质。不写时，没有单独指定的材质全部换上。 |

<a id="person-remove"></a>
## `person:remove()`

拿掉他。

<a id="plugin-on-hit"></a>
## `plugin.on_hit(f)`

有人打中别人时调用 `f(who, other, hit)`。`who` 是出手的人，`other` 是被打中的人或 [`target`](#plugin-target)，[`hit`](#hit) 写着怎样打中的。同一击打中同一个人只报一次，在下一次 `on_step` 之前。每个插件都收到所有的打击，包括别的插件放的人。引擎只报告：推不推、停不停、扣多少血由插件决定。

<a id="plugin-on-bump"></a>
## `plugin.on_bump(f)`

松开的身体撞上东西时调用 `f(who, other, bump)`。`who` 是飞着的人；`other` 是被撞的人或 [`target`](#plugin-target)，撞到场景时是 nil；[`bump`](#bump) 写着怎样撞的。在 `on_hit` 之后、下一次 `on_step` 之前调用，每个插件都收到全部。一次飞行里，同一个人或同一个 target 只报一次；再挨一下就算新的飞行。撞人的速度不到每秒 1 米，撞场景不到每秒 3 米，只算碰到，不报。每秒 3 米大约是从半米高掉下来。被撞的人怎样反应由他的动画图决定，那里会收到事件 [`bumped`](motion.md#blows)，和有没有插件在听无关。

<a id="plugin-target"></a>
## `plugin.target(x, y, z, radius, height)`

放一个打得中的东西，不画出来。给不是 `person` 的角色用，例如由插件给出骨头的主角。

| | | |
|---|---|---|
| `x` `y` `z` | 数字 | 胶囊的最低点，米。 |
| `radius` | 大于 0 的数字 |  |
| `height` | 大于 0 的数字 | 整个胶囊的高度。胶囊总是竖直的。 |

返回`target`。

<a id="target-move"></a>
## `target:move(x, y, z[, height])`

移到一个位置。

| | | |
|---|---|---|
| `x` `y` `z` | 数字 | 米，世界坐标。 |
| `height` | 大于 0 的数字，可以不写 | 从现在起有多高，例如翻滚的时候。 |

<a id="target-remove"></a>
## `target:remove()`

拿掉它。

<a id="plugin-set-parameter"></a>
## `plugin.set_parameter(name, value)`

改变引擎的一个[参数](parameters.md)，下一步起对所有人起作用，例如人[边走边转](motion.md#walking)有多快。几个插件都设了同一个时，最后设的算；玩家设的排在所有插件前面。插件停止时，它设的也一起失效。

| | | |
|---|---|---|
| `name` | 文字 | [`plugin.parameters()`](#plugin-parameters) 里的一个，例如 `walk.brakes`。 |
| `value` |  | 数字；只有开和关的是 true 或 false。超出范围时取最近的。 |

<a id="plugin-parameters"></a>
## `plugin.parameters()`

列出引擎的[参数](parameters.md)和现在的值。

返回一个列表，每一项是一张表。

| | | |
|---|---|---|
| `name` | 文字 |  |
| `value` |  | 现在的值：数字，或 true、false。 |
| `start` |  | 没有人改时的值。 |
| `from` `to` | 数字，不一定有 | 数字的范围。 |
| `text` | 文字 | 它的作用，用玩家的语言写。 |
| `origin` | 文字 | `start` 从哪里来：原版、原版的某个文件，或引擎自己。 |
| `by` | 文字，不一定有 | 谁改的：模组、插件或玩家。 |

<a id="plugin-scene-people"></a>
## `plugin.scene.people(x, y, z, radius, dx, dy, dz[, options])`

找出一个球碰到的所有人：爪子或箭打中了谁，或者谁在附近。按身体的形状判断，不是每人一个大圆柱。

| | | |
|---|---|---|
| `x` `y` `z` | 数字 | 球心，米。 |
| `radius` | 大于 0 的数字 |  |
| `dx` `dy` `dz` | 数字 | 球走多远，米。不动的球写 0, 0, 0。 |
| `options` | 表，可以不写 | `except` 是不算在内的人或 target，一个或一个列表，例如出手的人自己。`into` 是以前返回的列表，写进去并返回它。 |

返回一个列表，每一项是一张表。先碰到的排在前面。

| | | |
|---|---|---|
| `who` | 人或 target |  |
| `x` `y` `z` | 数字 | 碰到的位置。 |
| `bone` | 文字，不一定有 | 碰到的骨头的名称，盾和武器有自己的骨头。target 没有。 |
| `share` | 数字 | 0 到 1，球走了全程的多少。 |

<a id="plugin-shapes"></a>
## `plugin.shapes()`

用来放每次新写的三角形。

返回`shapes`。

<a id="shapes-triangles"></a>
## `shapes:triangles(vertices[, options])`

给画面加上三角形，按给出的顺序画，显示到下一次 `on_frame`。之后就没有了，所以要在 `on_frame` 里写。

| | | |
|---|---|---|
| `vertices` | 一串数字 | 每个角 7 个数，三个角一个三角形：世界坐标 x y z，颜色 r g b（和画图软件里一样）和不透明度，从 0 到 1。 |
| `options` | 表，可以不写 | `blend` 是 `"mix"`（盖住）、`"add"`（加亮）或 `"mark"`（贴在地上），不写时是 `"mix"`。前两种可以给 `soft`：离表面多少米开始变淡，不写时是 0.1。`"mark"` 可以给 `reach`：三角形两侧多少米以内的表面会被画上，不写时是 1。 |

<a id="shapes-remove"></a>
## `shapes:remove()`

连同放三角形的地方一起拿掉。

<a id="plugin-view"></a>
## `plugin.view()`

取得镜头现在的位置和方向。

返回一张表。在 `on_step` 里，是上一步给出的镜头；上一步没有给时，是最后一次给出的。

| | | |
|---|---|---|
| `x` `y` `z` | 数字 | 米，世界坐标。 |
| `yaw` | 数字 | 弧度。0 朝 +Y，向左转为正。 |
| `pitch` | 数字 | 弧度。0 是水平，向上为正。 |
| `fov` | 数字 | 从画面下沿到上沿的角度，弧度。 |

<a id="plugin-set-view"></a>
## `plugin.set_view([view])`

摆放镜头，直到下一次调用。两次之间的画面，镜头像骨头一样由引擎补出。

| | | |
|---|---|---|
| `view` | 表，可以不写 | 和 `plugin.view()` 返回的一样的表，没写的几项不变。nil 把镜头还给引擎，引擎会跟着第一个角色。 |

<a id="plugin-scene-add-model"></a>
## `plugin.scene.add_model(path, x, y, z, yaw)`

放一个不动的模型。只管画，不挡路；要挡路另外用 `scene.add_shape`。

| | | |
|---|---|---|
| `path` | 文字 | 插件文件夹里的模型文件。 |
| `x` `y` `z` | 数字 | 米，世界坐标。 |
| `yaw` | 数字 | 向左转多少，弧度。 |

返回`model`。

<a id="model-set-surface"></a>
## `model:set_surface(path[, material])`

给一个材质换上自己写的表面：能鼓起、发光、变色。这个材质原来的表面连同它的数值被替换。游戏运行时保存文件，立刻用新的一版。

| | | |
|---|---|---|
| `path` | 文字 | 插件文件夹里的一个[表面函数](surfaces.md)，例如 `surfaces/black_matter`，`.wgsl` 可以不写。 |
| `material` | 文字，可以不写 | 换给模型的哪个材质。不写时，没有单独指定的材质全部换上。 |

<a id="model-set"></a>
## `model:set(name, value)`

改变它的表面的一个数值，只改这一个。两步之间的画面像骨头一样补出中间的值。

| | | |
|---|---|---|
| `name` | 文字 | 表面文件里登记的一个数值。 |
| `value` |  | 一个数字；由几个数组成的写成一列，例如 `{ 1, 0.1, 0 }`。超出范围时按最近的允许值算。 |

<a id="model-remove"></a>
## `model:remove()`

拿掉这个模型。

<a id="plugin-sound"></a>
## `plugin.sound(files)`

读入声音，这样播放时不用等。文件重新保存以后，下一次 `sound:play` 就用新的。

| | | |
|---|---|---|
| `files` | 文字或表 | 插件文件夹里的 WAV、OGG Vorbis、MP3 或 FLAC 文件，最多 64 个。给几个时，每次随机挑一个。 |

返回`sound`。

<a id="sound-play"></a>
## `sound:play([options])`

放一遍，或循环播放。它和显示这一步、这一帧的画面同时响起。

| | | |
|---|---|---|
| `options` | 表，可以不写 | `at = { x, y, z }` 是一个位置；`body` 加 `bone`（名称或编号）让声音跟着一根骨头走。都不写时，声音来自四面八方。`volume` 是 1 时和文件里一样响，最大 10。`pitch` 是 1 时和文件里一样，2 高八度、快一倍；`{ 0.94, 1.06 }` 在两者之间挑一个。`loop = true` 放完再从头放，直到停下。`near` 米以内是全部音量，不写时是 2；远一倍就小一半。`far` 米以外听不到，不写时是 80。`seed` 相同，挑到的文件和音高就相同。 |

返回`voice`。

<a id="sound-remove"></a>
## `sound:remove()`

不再需要这些文件。正在放的会放完。

<a id="voice-set"></a>
## `voice:set(options)`

改变正在放的声音，变化是平滑的，没有杂音。声音已经放完时什么都不做，下面两个也一样。

| | | |
|---|---|---|
| `options` | 表 | `volume` 和 `pitch`，和 `sound:play` 里一样。没写的不变。 |

<a id="voice-move"></a>
## `voice:move(x, y, z)`

移到一个位置，不再跟着骨头。

| | | |
|---|---|---|
| `x` `y` `z` | 数字 | 米，世界坐标。 |

<a id="voice-stop"></a>
## `voice:stop([seconds])`

停下。

| | | |
|---|---|---|
| `seconds` | 数字，可以不写 | 用多久淡出，不写时是 0.05。 |

<a id="plugin-effect"></a>
## `plugin.effect(path[, options])`

放一个特效：痕迹、粒子、声音和镜头震动，都写在它的文件里。不给 `options` 时只把文件准备好，第一次放就不会更慢。文件重新保存以后，下一次调用就用新的。

| | | |
|---|---|---|
| `path` | 文字 | 插件文件夹里的特效文件，例如 `effects/landing`，`.lua` 可以不写。 |
| `options` | 表，可以不写 | `at = { x, y, z }` 是位置。文件里登记的每个数值都可以按名称给出，例如 `drop = 40`，超出范围时按最近的允许值算。`up` 是地面朝哪边，不写时朝正上方；`way` 是向前抛的粒子往哪边去。`seed` 相同，特效就相同。 |

返回`effect`。没有 `options` 时什么都不返回。

<a id="effect-set"></a>
## `effect:set(name, value)`

改变正在放的特效的一个数值。持续的部分会跟着变：不断冒出的粒子和循环的声音。特效已经结束时什么都不做，下面两个也一样。

<a id="effect-move"></a>
## `effect:move(x, y, z)`

移到一个位置。已经飞出的粒子和地上的痕迹留在原处。

| | | |
|---|---|---|
| `x` `y` `z` | 数字 | 米，世界坐标。 |

<a id="effect-stop"></a>
## `effect:stop()`

停下。已经飞出的粒子会飞完，痕迹按文件里写的时间留着。

<a id="plugin-data"></a>
## `plugin.data()`

跟着存档走的数据。

返回：一张表，可以放数字、文字、布尔值和由它们组成的表。读档之后要重新取。

<a id="plugin-provide"></a>
## `plugin.provide(interface)`

提供给别的插件用的东西，通常是一张装着函数的表。

<a id="plugin-use"></a>
## `plugin.use(id)`

取得别的插件提供的东西。

| | | |
|---|---|---|
| `id` | 文字 | 写在 `requires` 或 `after` 里，这样它会先加载。 |

返回：那个插件提供的东西，没有时是 nil。

<a id="plugin-callback"></a>
## `plugin.callback(f)`

存下函数以前先包一层。之后它出错时算在它自己的插件上；那个插件不在了，它就什么都不做。

| | | |
|---|---|---|
| `f` | 函数 | 别的插件交来的函数。 |

返回函数。

<a id="plugin-layers"></a>
## `plugin.layers(line)`

问哪些插件叠在模组上面、谁改了什么。插件也可以请求开关别的插件或改次序，由玩家决定。大模组第一次问要零点几秒。

| | | |
|---|---|---|
| `line` | 文字 | 一条命令和它的内容，例如 `who itm_sword.value`。全部命令见[改动模组的插件](plugins.md#commands)。要改什么，得玩家在命令行里同意才生效；插件不能用 `export`。 |

返回表。回答，和命令行、AI 得到的一样。

<a id="plugin-log"></a>
## `plugin.log(text[, ...])`

往日志里写一行。`print` 也写到那里。

| | | |
|---|---|---|
| `text` |  |  |
| `...` | 任意个值，可以不写 | 填进 `%s`、`%d` 等位置。 |

<a id="plugin-stopwatch"></a>
## `plugin.stopwatch()`

读一个精细的时钟，用来量一段代码要多久。玩法不能依赖它，否则同一份录制每次重放都不一样。

返回数字。引擎启动以来的秒数，精确到百万分之一秒或更细。

<a id="plugin-say"></a>
## `plugin.say(zh[, en][, ...])`

按游戏的语言取一种文字。

| | | |
|---|---|---|
| `zh` `en` | 文字 |  |
| `...` | 任意个值，可以不写 | 和 `plugin.log` 一样。 |

返回文字。

<a id="plugin-spaced"></a>
## `plugin.spaced(text)`

在汉字之间加空格，给没有留字距的字库用。

返回文字。

<a id="hit"></a>
## `hit`

`plugin.on_hit` 的 `f` 收到的表。

| | | |
|---|---|---|
| `x` `y` `z` | 数字 | 打在哪里。 |
| `dx` `dy` `dz` | 数字 | 武器或拳头当时往哪边走，长度为 1。 |
| `speed` | 数字 | 米每秒。 |
| `bone` | 文字，不一定有 | 被打中的骨头的名称。是盾或武器的骨头，就是被挡住了。target 没有。 |
| `with` | 文字 | 用来打的骨头的名称。 |
| `state` | 文字 | 出手的人在哪个状态，不同的招数可以给不同的伤害。 |
| `blow` | 数字 | 这一击的编号，可以原样交给 `person:send`。 |

<a id="bump"></a>
## `bump`

`plugin.on_bump` 的 `f` 收到的表。

| | | |
|---|---|---|
| `x` `y` `z` | 数字 | 碰在哪里。 |
| `dx` `dy` `dz` | 数字 | 他往哪边飞，长度为 1。 |
| `speed` | 数字 | 他朝对方或表面去的速度，米每秒。 |
| `push` | 数字，不一定有 | 对方被撞得多重：以这样的速度被扔出去的人能飞多少米，和动画图随 `bumped` 收到的一样。撞场景时没有。 |
| `with` | 文字 | 他先用哪根骨头撞上。 |
| `bone` | 文字，不一定有 | 被撞的骨头的名称。target 和场景没有。 |
| `by` | 人或 target，不一定有 | 是谁把他打飞的。被他撞飞的人再撞到别人，也还是这个人。不知道是谁、或者那个人已经移除时没有。 |
| `blow` | 数字，不一定有 | 把他打飞的那一击的编号。 |
| `nx` `ny` `nz` | 数字，不一定有 | 表面朝哪边。地面的 `nz` 接近 1，墙的接近 0。撞人和 target 时没有。 |
| `material` | 文字，不一定有 | 表面的名称，和 `plugin.scene.ground` 给出的一样。撞人和 target 时没有。 |

<a id="blow"></a>
## `blow`

`person:send` 的第二个参数，都可以不写。

| | | |
|---|---|---|
| `dx` `dy` | 数字，不一定有 | 沿地面往哪边推，长短没有关系。 |
| `push` | 数字，不一定有 | 推多少米。推多远算踉跄、滑退还是打飞，写在动画图的规则里。 |
| `lift` | 数字，不一定有 | 松开的身体比原来高出多少米，落在多远还是由 `push` 决定。不写时，弧高由 `push` 决定。 |
| `x` `y` `z` | 数字，不一定有 | 打在哪里。高于或低于身体中间时，松开的身体会转。 |
| `hold` | 数字，不一定有 | 他停住多少秒，和 `person:hold` 一样。 |
| `blow` | 数字，不一定有 | 这一击的编号，同一个编号只有第一次算。 |
| `by` | 人或 target，不一定有 | 是谁打的，给 [`bump.by`](#bump) 用。写了 `blow = hit.blow` 时可以不写，引擎知道那一击是谁打的。 |

<a id="step"></a>
## `step`

`plugin.on_step` 的 `f` 收到的表。

| | | |
|---|---|---|
| `number` | 数字 | 从 1 开始数。 |
| `time` | 数字 | 这一步结束的时刻，秒。 |
| `length` | 数字 | 1/60。 |
| `events` | 表 | 这一步里发生的事，按先后排好，见 [`event`](#event) 和[按键的名称](script.md#events)。 |

<a id="frame"></a>
## `frame`

`plugin.on_frame` 的 `f` 收到的表。

| | | |
|---|---|---|
| `time` | 数字 | 画面显示的时刻，秒。 |
| `length` | 数字 | 离上一次调用多少秒。停顿以后，只算游戏补上的那段时间，最多 0.12。 |
| `part` | 数字 | 0 到 1，那个时刻落在上一步和这一步之间的哪里。在窗口里是 1。 |
| `mouse` | 表 | 上次调用以来鼠标移动了多少：`x` 向右，`y` 向下，是鼠标自己的计数。每次分到多少取决于调用的次数，所以只用在不影响玩法的地方。[影响玩法的](script.md#events)用 `on_step` 里的事件。 |

<a id="event"></a>
## `event`

`step.events` 里的一项。

| | | |
|---|---|---|
| `key` | 文字 | 哪个按键、按钮、摇杆或移动。 |
| `at` | 数字 | 从这一步的开头算起，秒。 |
| `down` | true 或 false，不一定有 | 按键和按钮：按下是 true，松开是 false。 |
| `lost` | true 或 false，不一定有 | 不是玩家松手，而是窗口失去焦点或打开了菜单时为 true。 |
| `x` `y` | 数字，不一定有 | 鼠标、滚轮、摇杆和扳机才有。 |

<a id="values"></a>
## `plugin` 里的值

| | | |
|---|---|---|
| `settings` | 表 | [清单](script.md#others)里的设置现在的值。 |
| `folder` | 文字 | 插件文件夹，给 `io.open` 用。 |
| `id` | 文字 | 插件的名称。 |
| `on_setting` | 函数，可以不写 | 写成 `function(key, value)`：玩家改了设置之后调用。 |
| `on_load` | 函数，可以不写 | 写成 `function()`：读档之后调用。 |

<a id="rules"></a>
## `game.rules`

任务里由引擎决定的事，插件可以换掉，见[规则](script.md#rules)。函数先收到“收到”一栏里的数，后面是引擎原来的答案。

| 规则 | 决定什么 | 收到 | 返回 |
|---|---|---|---|
| `speed` | 一个人现在能走多快。 | `agent`: agent 的编号 | `speed`: 每秒多少米 |
| `damage` | 一下近战的伤害。 | `by`: 谁打的；`to`: 打中谁；`weapon`: 手里的物品，没有是 -1；`way`: 0 是刺，1 从右，2 从左，3 从上 | `points`: 扣护甲以前的伤害；`hurts`: 0 是砍，1 是刺，2 是钝 |
| `shot` | 箭、弩矢和投掷物的伤害。 | `by`: 谁打的；`to`: 打中谁；`weapon`: 手里的物品，没有是 -1；`missile`: 飞过来的物品 | `points`: 扣护甲以前的伤害；`hurts`: 0 是砍，1 是刺，2 是钝 |
| `charge` | 马撞人的伤害。 | `by`: 谁骑着；`to`: 打中谁；`horse`: 马的 agent 编号 | `points`: 扣护甲以前的伤害 |
| `target` | 一个人去打谁。 | `agent`: agent 的编号 | `target`: agent 编号，-1 是谁也不打 |
| `strike` | 一个人现在要不要出手或拉弓，从哪边。 | `agent`: agent 的编号；`target`: 他要打的人 | `way`: 和 `damage` 里一样，-1 是先不出手 |
| `parry` | 有人朝他出手时，他怎样挡。 | `agent`: agent 的编号；`by`: 谁打的；`way`: 0 是刺，1 从右，2 从左，3 从上 | `way`: 往哪边挡，-1 是不挡 |
| `rows` | 一个分队怎样排。 | `team`: 队伍的编号；`division`: 分队的编号；`count`: 一共多少人 | `abreast`: 一排站几个；`apart`: 相邻两人隔多少米 |
| `flee` | 一个人逃不逃。 | `agent`: agent 的编号 | `flees`: 逃是 1 |

<a id="manage"></a>
## `game.manage`

玩家给自己、物品和部队拿的主意，引擎自己的界面用的也是这些。做得成就做，返回一个数；做不成返回空和原因，什么都不变：`local price, why = game.manage.buy(merchant, 10)`。参数都是整数，格子和一组组的人从 0 数起。

| 调用 | 做什么 |
|---|---|
| `raise_attribute(troop, attribute)` | 用一点属性点加力量、敏捷、智力或魅力，依次是 0 到 3。答的是加完以后的数。 |
| `raise_skill(troop, skill)` | 用一点技能点加一项技能。答的是加完以后的级数。 |
| `raise_proficiency(troop, proficiency)` | 用武器点把一种熟练度加一，编号按 `wpt_` 是 0 到 6。答的是加完以后的数。 |
| `move_thing(troop, place, to_troop, to_place)` | 把一件东西搬到另一格，那一格里的换过来，同种的弹药会合成一份。0 到 9 格是穿戴在身上的，后面是背包。正在买卖时，在两边之间搬就是买或者卖。 |
| `pass_thing(troop, place, to_troop)` | 把一件东西放进某人背包的第一个空格。打开着同伴的装备窗口时，放到他身上该放的那一格。 |
| `move_members(party, stack, down)` | 把队伍里的一组人往下挪几位，负数是往上。答的是新的位置。 |
| `move_prisoners(party, stack, down)` | 挪的是俘虏。 |
| `talk_with_member(party, stack)` | 和玩家队伍里一组人中的一个交谈。 |
| `talk_with_prisoner(party, stack)` | 和俘虏交谈。 |
| `classify(troop, division)` | 把一个兵种的人都编进另一个兵团，编号是 0 到 8，前三个是步兵、射手和骑兵。 |
| `dismiss_members(party, stack, count)` | 遣散玩家队伍里的士兵，英雄不能遣散。答的是走了几个。 |
| `free_prisoners(party, stack, count)` | 放走的是俘虏。 |
| `exchange_members(party, stack, to_party, count)` | 在玩家的队伍和另一支之间转人，受伤的先走。答的是转了几个。 |
| `exchange_prisoners(party, stack, to_party, count)` | 转的是俘虏。 |
| `promote(stack, way, count)` | 让玩家队伍里的士兵升级，走第一条或第二条路，写 0 或 1。答的是花了多少钱。 |
| `hire(from_party, troop, count)` | 玩家从另一支队伍雇人，付得起、放得下几个就雇几个。答的是花了多少钱。 |
| `sell_prisoners(troop, count)` | 玩家卖俘虏。答的是卖了多少钱。 |
| `buy(merchant, place)` | 玩家买下商人这一格里的东西。答的是价钱。正打开着和他买卖的窗口时，关窗才付钱。 |
| `sell(merchant, place)` | 玩家把自己这一格里的东西卖给商人。答的是价钱。 |
| `take_back(merchant, place)` | 玩家收回刚卖掉的东西，按卖出的价钱。 |
| `give_back(merchant, place)` | 玩家退掉刚买的东西，按买进的价钱。 |
| `wear_best(troop)` | 让某人穿上自己最好的东西，和 `troop_equip_items` 一样。 |
| `open_goods(kind, troop)` | 打开物品窗口：0 自己的，1 战利品，2 买卖，3 箱子，4 同伴的装备。兵种是另一边东西的主人，开 0 时写什么都行。 |
| `open_people(kind, party)` | 打开部队窗口：0 自己的，1 和另一支队伍交换成员，2 卖俘虏，3 雇人，4 获救的人和抓到的俘虏，5 场景里的 0，6 同 1 但英雄和队长也能走，7 只交出。开 0、2、5 时队伍写什么都行。 |
| `restore_people()` | 把双方的队伍和钱恢复成部队窗口打开时的样子。 |
| `close_window(agrees)` | 关掉物品或部队窗口，买卖在这时付钱。写 0 时，要先回答什么（例如丢掉的东西要不要）就不关，并给出原因；写 1 就全都同意。 |
