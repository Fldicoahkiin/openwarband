# 教程：从 GLB 开始，做一个会打的角色

[README](../../README.zh-CN.md) · [模型、动画和特效](content.md) · [动作](motion.md) · **教程：一个会打的角色** · [English](../motion-tutorial.md)

你有一个带动作的模型。读完这一页，它会按你给的速度走，边走边出手，挨打时踉跄、滑退、飞出去，再自己爬起来。你只写一个文字文件，不写代码。

![一个方块人走过来，出手，被推开，被打飞到墙上，再爬起来。](../pictures/motion-tutorial.png)

需要 [Rust](https://rustup.rs)、支持 Vulkan 1.3 的显卡（或用 Windows 的 Direct3D 11），以及这个仓库。用 Direct3D 11 时，给 `film` 加上 `--direct3d`。

- [1. 看看模型](#look)
- [2. 站着和走路](#walk)
- [3. 边走边出手](#strike)
- [4. 挨打](#blows)
- [5. 一群人](#crowd)
- [6. 写错了怎么办](#wrong)
- [7. 换成自己的模型](#own)

<a id="look"></a>
## 1. 看看模型

例子是一个拿棍的方块人，[`examples/figure/man.glb`](../../examples/figure/man.glb)。看看引擎认出了什么：

```sh
cargo run --release -p openwarband-motion --example act -- look examples/figure/man.glb
```

```text
高 1.78 米，21 根骨头
髋部：pelvis
右腿：thigh.R、shin.R、foot.R、toe.R
左腿：thigh.L、shin.L、foot.L、toe.L
交给物理时有 17 个硬的部分

stand             2.00 s  循环
walk              1.00 s  循环     1.40 m/s
run               0.64 s  循环     4.20 m/s
strike            1.00 s  放一次             0.28–0.46 s 之间算打中
stagger_ahead     0.80 s  放一次   0.88 m/s
```

后面还有另外几个方向的踉跄、`pushed_…`、`thrown`、`get_up_front` 和 `get_up_back`。下面用的就是这些名字。

<a id="walk"></a>
## 2. 站着和走路

在 `examples/figure` 文件夹里，模型旁边，写一个 `fighter.lua`：

```lua
return {
	model = "man.glb",
	takes = { speed = { from = 0, to = 4.2, unit = "m/s" } },
	start = "stand",
	states = {
		stand = { play = "stand" },
		walk = { play = { by = "speed", { 1.4, "walk" }, { 4.2, "run" } }, in_step = true },
	},
	go = {
		{ from = "stand", to = "walk", when = "speed > 0.2" },
		{ from = "walk", to = "stand", when = "speed < 0.1" },
	},
}
```

`takes` 是游戏能设置的参数，这里是速度。状态有两个。`walk` 混合两个动作：每秒 1.4 米时只放 `walk`，每秒 4.2 米时只放 `run`，中间两个都放。`in_step` 让角色正好按 `speed` 的速度走，步子跟着配合。`go` 写明什么时候从一个状态到另一个。

检查文件，再拍成画面：

```sh
cargo run --release -p openwarband-motion --example act -- check examples/figure/fighter.lua
cargo run --release -p openwarband-motion --example act -- film examples/figure/fighter.lua walk.png --do "0.5 speed 1.4, 3 speed 4.2, 5 speed 0"
```

`--do` 写的是游戏会做的事：半秒后把速度设成 1.4，第三秒设成 4.2，第五秒设成 0。打开 `walk.png`。地上的线相隔一米，能看出脚落在哪里就留在哪里。

<a id="strike"></a>
## 3. 边走边出手

加一个状态、一条规则和一个层：

```lua
return {
	model = "man.glb",
	takes = { speed = { from = 0, to = 4.2, unit = "m/s" } },
	start = "stand",
	states = {
		stand = { play = "stand" },
		walk = { play = { by = "speed", { 1.4, "walk" }, { 4.2, "run" } }, in_step = true },
		strike = { play = "strike", at = "file", next_from = 0.7, layer = "upper" },
	},
	go = {
		{ from = "stand", to = "walk", when = "speed > 0.2" },
		{ from = "walk", to = "stand", when = "speed < 0.1" },
		{ from = { "stand", "walk" }, to = "strike", on = "attack", keep = 0.25 },
	},
	layers = { upper = { from = "spine1", over = 0.12 } },
}
```

- `on = "attack"` 等游戏发来的事件，名字由你定。玩家按早了，`keep` 把它保留四分之一秒
- `layer = "upper"` 让出手只动 `spine1` 和它以上的部分，腿继续走
- `at = "file"` 用模型里写的打中时间。`next_from` 是从什么时候起能接下一次出手

```sh
cargo run --release -p openwarband-motion --example act -- film examples/figure/fighter.lua strike.png --do "0.5 speed 1.4, 2 attack, 2.9 attack, 5 speed 0"
```

第二次出手直接接在第一次后面，不用先回到站姿。

<a id="blows"></a>
## 4. 挨打

现在有人打他。把下面这些加进文件：`given` 放进 `takes`，四个状态放进 `states`，`adds` 放在 `go` 前面，规则放在 `go` 的最前面，因为只走第一条符合的：

```lua
takes = {
	speed = { from = 0, to = 4.2, unit = "m/s" },
	given = { from = -3.15, to = 3.15 },
},
```

```lua
stagger = {
	play = { round = "given", { 0, "stagger_ahead" }, { 1.57, "stagger_left" }, { 3.14, "stagger_back" }, { -1.57, "stagger_right" } },
	push = true,
},
pushed = {
	play = { round = "given", { 0, "pushed_ahead" }, { 1.57, "pushed_left" }, { 3.14, "pushed_back" }, { -1.57, "pushed_right" } },
	push = true, feet = "free",
},
thrown = { bones = "physics", keeps_speed = true, towards = "thrown" },
get_up = { play = { front = "get_up_front", back = "get_up_back" } },
```

```lua
adds = {
	jolt = { bend = { spine1 = 0.10, chest = 0.12, head = 0.25 }, over = 0.35 },
},
```

```lua
{ from = "any", to = "thrown", on = "struck", when = "push > 5" },
{ from = "thrown", to = "thrown", on = "struck" },
{ from = "any", to = "pushed", on = "struck", when = "push > 1", over = 0.06 },
{ from = "any", to = "stagger", on = "struck", over = 0.06 },
{ from = "any", add = "jolt", on = "bumped" },
{ from = "any", to = "thrown", on = "bumped", when = "push > 0.8" },
{ from = "any", to = "stagger", on = "bumped", when = "push > 0.4", over = 0.06 },
{ from = { "stagger", "pushed" }, to = "stand", when = "done" },
{ from = "thrown", to = "get_up", when = "at_rest > 0.8 and alive" },
{ from = "get_up", to = "stand", when = "done" },
```

每次挨打都写明推多少米。1 米以内他退几步，5 米以内两脚滑着退，再大就飞出去。`push = true` 让他正好停在那么远的地方。`given` 是方向，用来选动作。`thrown` 把身体交给物理；躺着不动 0.8 秒后，他按趴着还是躺着的样子爬起来。`bumped` 由引擎自己发，发给被飞来的人撞到的那个人。一开始它只是轻轻一推，只让他晃一下：[`adds`](motion.md#adds) 把晃动叠在他正在做的事上面。打开参数 [`crowd.knocks`](motion.md#crowds) 以后，撞过来有多重就是多重，后面两条规则让他踉跄或倒下。

```sh
cargo run --release -p openwarband-motion --example act -- film examples/figure/fighter.lua blows.png --do "0.5 attack, 2 struck back 0.7, 4 struck left 3, 6 struck ahead 9"
```

写完的文件就是 [`examples/figure/man.lua`](../../examples/figure/man.lua)。

<a id="crowd"></a>
## 5. 一群人

不写 `--do` 时，`film` 让六个人走向一个人：

```sh
cargo run --release -p openwarband-motion --example act -- film examples/figure/man.lua crowd
```

`crowd` 没有后缀，所以写成一个文件夹，每秒 30 张图。用 [ffmpeg](https://ffmpeg.org) 把它们变成视频：

```sh
ffmpeg -framerate 30 -i crowd/%04d.png -pix_fmt yuv420p crowd.mp4
```

[`story.rs`](../../crates/motion/examples/act/story.rs) 就是游戏在这里要做的事：设置速度和方向，发 `attack`，问此刻哪一拳算打中，给够得着的人发 `struck`，再让双方停一下。

<a id="wrong"></a>
## 6. 写错了怎么办

把状态 `walk` 里的 `"walk"` 写成 `"wlak"`，再检查一次：

```text
examples/figure/fighter.lua:10: 模型没有动作 `wlak`
    是不是想写 `walk`？
```

每条报错都写出文件和行、哪里不对、怎样改。语言跟随系统，也可以用 `--language en` 或 `--language zh` 指定。

<a id="own"></a>
## 7. 换成自己的模型

带骨架和动作的 GLB、glTF、FBX 都可以。先用 `look` 看引擎认出了什么。

- **没有认出腿？** 脚按名字找：要有 `foot` 或 `ankle`，还要分得出左右，例如 `foot.L`、`RightFoot`、`mixamorig:LeftFoot`
- **该走的时候在滑，或反过来？** 会走的动作，要么让名叫 `root` 的骨头移动，要么人在原地而脚从地上划过。两样都看不出来时，把速度和踩地的时间[写进文件](motion.md#model)
- **怎么都不算打中？** 在动画图里写时间：`at = { 0.28, 0.46 }`
- **没有起身的动作？** 用任何一个从地上开始的动作，或不写 `get_up`，他就一直躺着

[`examples/figure/man.py`](../../examples/figure/man.py) 写出了这个方块人，每个动作只是几行数字。改掉它们，运行 `python3 examples/figure/man.py`，就有了另一个人。[动作](motion.md)列出了动画图能写的全部内容。
