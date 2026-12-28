# 插件的全部函数

[README](../../README.zh-CN.md) · [Lua 插件](script.md) · **全部函数** · [English](../script-api.md)

这一页由引擎按自己的清单 `crates/play/src/plugin/registry.rs` 写出。怎样配合使用见 [Lua 插件](script.md)。

| 函数 | 作用 | 改变游戏 | [AI 能调用](ai-tools.md#call) |
|---|---|---|---|
| [`plugin.on_step(f)`](#plugin-on-step) | 每秒调用 60 次 `f(step)`，和画面有多少帧无关 | 是 |  |
| [`plugin.on_frame(f)`](#plugin-on-frame) | 每次出图前调用 `f(frame)` | 是 |  |
| [`plugin.on_mission_start(f)`](#plugin-on-mission-start) | 每个场景的第一步之前调用 `f()` | 是 |  |
| [`plugin.on_mission_frame(f)`](#plugin-on-mission-frame) | 每次出图前调用 `f()` | 是 |  |
| [`plugin.scene.ground(x, y, z, reach)`](#plugin-scene-ground) | 问一个位置下面的地面 |  | 是 |
| [`plugin.scene.sweep(x, y, z, radius, height, dx, dy, dz)`](#plugin-scene-sweep) | 问一个胶囊沿直线能走多远 |  | 是 |
| [`plugin.scene.walk(x, y, z, radius, height, dx, dy, dz)`](#plugin-scene-walk) | 移动一个会走路的东西 |  | 是 |
| [`plugin.scene.ray(x, y, z, dx, dy, dz, reach)`](#plugin-scene-ray) | 问一条直线先碰到什么 |  | 是 |
| [`plugin.scene.entry(number)`](#plugin-scene-entry) | 取得场景里的入口点，人从那里开始 |  | 是 |
| [`plugin.scene.add_shape(corners[, material])`](#plugin-scene-add-shape) | 加上挡路的三角形，两面都算 | 是 |  |
| [`shape:remove()`](#shape-remove) | 从场景里拿掉 | 是 |  |
| [`plugin.body(model)`](#plugin-body) | 做一个由插件给出骨头的角色 | 是 |  |
| [`body:pose(values[, cut])`](#body-pose) | 给出这一步结束时全部骨头的样子 | 是 |  |
| [`body:remove()`](#body-remove) | 拿掉这个角色 | 是 |  |
| [`plugin.shapes()`](#plugin-shapes) | 用来放每次新写的三角形 | 是 |  |
| [`shapes:triangles(vertices[, options])`](#shapes-triangles) | 给下一张画面加上三角形，按给出的顺序画 | 是 |  |
| [`shapes:remove()`](#shapes-remove) | 连同放三角形的地方一起拿掉 | 是 |  |
| [`plugin.view()`](#plugin-view) | 取得镜头现在的位置和方向 |  | 是 |
| [`plugin.set_view([view])`](#plugin-set-view) | 摆放镜头，直到下一次调用 | 是 |  |
| [`plugin.scene.add_model(path, x, y, z, yaw)`](#plugin-scene-add-model) | 放一个不动的模型 | 是 |  |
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
| [`plugin.log(text[, ...])`](#plugin-log) | 往日志里写一行 |  |  |
| [`plugin.stopwatch()`](#plugin-stopwatch) | 读一个精细的时钟，用来量一段代码要多久 |  | 是 |
| [`plugin.say(zh[, en][, ...])`](#plugin-say) | 按游戏的语言取一种文字 |  |  |
| [`plugin.spaced(text)`](#plugin-spaced) | 在汉字之间加空格，给没有留字距的字库用 |  | 是 |

<a id="plugin-on-step"></a>
## `plugin.on_step(f)`

每秒调用 60 次 `f(step)`，和画面有多少帧无关。决定发生什么的代码都写在这里：同样的事件得到同样的结果。

<a id="plugin-on-frame"></a>
## `plugin.on_frame(f)`

每次出图前调用 `f(frame)`。只影响观看的东西写在这里：镜头、拖尾、火花。

<a id="plugin-on-mission-start"></a>
## `plugin.on_mission_start(f)`

每个场景的第一步之前调用 `f()`。

<a id="plugin-on-mission-frame"></a>
## `plugin.on_mission_frame(f)`

每次出图前调用 `f()`。两个引擎共用的写法。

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
| `soil` | 文字，不一定有 | 那里刷的地面种类，例如 `turf`。上面有植物或物件时也给出。没有这种地面的地方是 nil，例如室内。 |
| `surface` | 文字，不一定有 | 看到的材质。物件上是网格的材质，地面上和 `soil` 一样。那里没有画出来的表面时是 nil，例如插件加的形状。 |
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

移动一个会走路的东西。它沿着墙滑，上下 60 厘米以内的台阶和 62 度以内的斜坡，和原版的人一样，途中一直贴着地面，头顶不够高的地方过不去。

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

<a id="body-remove"></a>
## `body:remove()`

拿掉这个角色。

<a id="plugin-shapes"></a>
## `plugin.shapes()`

用来放每次新写的三角形。

返回`shapes`。

<a id="shapes-triangles"></a>
## `shapes:triangles(vertices[, options])`

给下一张画面加上三角形，按给出的顺序画。画完就没有了，所以要在 `on_frame` 里写。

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

摆放镜头，直到下一次调用。`on_frame` 里给的原样用于这一帧；`on_step` 里给的，两步之间的画面像骨头一样由引擎补出。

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
| `length` | 数字 | 离上一次出图多少秒。停顿以后，只算游戏补上的那段时间，最多 0.12。 |
| `part` | 数字 | 0 到 1，画面落在上一步和这一步之间的哪里。 |
| `mouse` | 表 | 上一帧以来鼠标移动了多少：`x` 向右，`y` 向下，是鼠标自己的计数。每帧分到多少取决于帧数，所以只用在不影响玩法的地方。[影响玩法的](script.md#events)用 `on_step` 里的事件。 |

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
