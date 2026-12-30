# Tutorial: a fighter from a GLB file

[README](../README.md) · [Models, animation and effects](content.md) · [Movement](motion.md) · **Tutorial: a fighter** · [中文](zh-CN/motion-tutorial.md)

Start with a model that has movements in it, and make it walk as fast as you say, strike on the way, stagger, slide and fly when it is struck, and get up again. All of this goes into one text file, without programming.

![A man of blocks walks up, strikes, is shoved back, is thrown against a wall, and gets up.](pictures/motion-tutorial.png)

First install Rust and download the repository as the [README](../README.md#try) says. All commands below run in the folder of the repository. On Windows, add `--direct3d` to `film` if your graphics card has no Vulkan 1.3.

<a id="look"></a>
## 1. Look at the model

The example is a man of blocks with a staff, [`examples/figure/man.glb`](../examples/figure/man.glb). This command lists what the engine finds in it:

```sh
cargo run --release -p openwarband-motion --example act -- look examples/figure/man.glb
```

```text
1.78 m high, 21 bones
hips: pelvis
right leg: thigh.R, shin.R, foot.R, toe.R
left leg: thigh.L, shin.L, foot.L, toe.L
17 solid parts when physics moves it

stand             2.00 s  goes on
walk              1.00 s  goes on  1.40 m/s
run               0.64 s  goes on  4.20 m/s
strike            1.00 s  ends               a blow counts at 0.28–0.46 s
stagger_ahead     0.80 s  ends     0.88 m/s
```

The list goes on with more directions to stagger in, `pushed_…`, `thrown`, `get_up_front` and `get_up_back`. Below, you call the movements by these names.

<a id="walk"></a>
## 2. Stand and walk

Write a file `fighter.lua` into the folder `examples/figure`, next to the model:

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

`takes` has the values that the game may set, here only a speed. There are two `states`. `walk` mixes two movements: at 1.4 m/s only `walk` plays, at 4.2 m/s only `run`, and some of both in between. `in_step` makes the figure go exactly as fast as `speed` says, with steps to match. `go` says what leads from one state to the other.

Check the file, and film it:

```sh
cargo run --release -p openwarband-motion --example act -- check examples/figure/fighter.lua
cargo run --release -p openwarband-motion --example act -- film examples/figure/fighter.lua walk.png --do "0.5 speed 1.4, 3 speed 4.2, 5 speed 0"
```

`--do` sets the speed in place of a game: to 1.4 after half a second, to 4.2 after three seconds, and to 0 after five. Open `walk.png`. The lines on the ground are a metre apart, and show that feet stay where they come down.

<a id="strike"></a>
## 3. Strike on the way

Add a state, a rule and a layer:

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

- `on = "attack"` waits for an event that the game sends. You choose the name. If the player presses too early, `keep` holds the event for a quarter of a second.
- `layer = "upper"` lets the strike move `spine1` and everything above it. The legs go on walking.
- `at = "file"` takes the time in which the blow counts from the model. `next_from` is the second from which the next strike may follow.

```sh
cargo run --release -p openwarband-motion --example act -- film examples/figure/fighter.lua strike.png --do "0.5 speed 1.4, 2 attack, 2.9 attack, 5 speed 0"
```

The second strike follows the first one without going back to the standing pose.

<a id="blows"></a>
## 4. Take blows

Now somebody strikes him. Four pieces go into the file. The first replaces `takes`, the four states go into `states`, and `adds` before `go`. The rules go to the start of `go`, because rules are read from the top and the first one that applies is followed.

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

A blow comes with a push in metres. Up to 1 he takes steps, up to 5 he slides on both feet, and beyond that he flies. `push = true` makes him end exactly that far away, and `given` is the direction, which picks the movement. `thrown` hands his body over to physics. When it has lain still for 0.8 s, he gets up from the side he lies on.

The engine sends `bumped` to whoever stands where somebody else flies. Usually that is a light push that jolts him, and [`adds`](motion.md#adds) puts the jolt on top of whatever he does. With the parameter [`crowd.knocks`](motion.md#bumped), a hard hit makes him stagger or fall. The other two rules for `bumped` are there for that.

```sh
cargo run --release -p openwarband-motion --example act -- film examples/figure/fighter.lua blows.png --do "0.5 attack, 2 struck back 0.7, 4 struck left 3, 6 struck ahead 9"
```

The finished file does the same as [`examples/figure/man.lua`](../examples/figure/man.lua).

<a id="crowd"></a>
## 5. A crowd

Without `--do`, `film` lets six men walk up to one:

```sh
cargo run --release -p openwarband-motion --example act -- film examples/figure/man.lua crowd
```

The name does not end with `.png`, so it becomes a folder with 30 pictures for every second. [ffmpeg](https://ffmpeg.org) makes a video of them:

```sh
ffmpeg -framerate 30 -i crowd/%04d.png -pix_fmt yuv420p crowd.mp4
```

In the game, a plugin does all this: it sets speeds and directions, sends `attack`, hears who has hit whom, sends `struck` to whoever was hit, and stops both for a moment. [People](script.md#people) says how, and [`examples/plugins/brawl`](../examples/plugins/brawl/main.lua) is a fight that you can play.

<a id="wrong"></a>
## 6. When something is wrong

In the state `walk`, write `"wlak"` for `"walk"`, and check the file:

```text
examples/figure/fighter.lua:10: the model has no movement `wlak`
    Did you mean `walk`?
```

Every message names the file and the line, says what is wrong, and how to put it right. The language is that of your system, and `--language en` or `--language zh` chooses another.

<a id="own"></a>
## 7. A model of your own

Any GLB, glTF or FBX file with a skeleton works, as long as the movements are in the same file as the model. Look at it with `look` first. If the engine does not find what you expect:

| You see | What to do |
|---|---|
| No legs found | Feet are found by names: `foot` or `ankle`, and a side, such as `foot.L`, `RightFoot` or `mixamorig:LeftFoot` |
| A walk without a speed, or with a wrong one | Let the bone `root` carry him forward. If he walks on the spot, [leave out](motion.md#model) `speed` and `feet`, and the engine takes the speed from how fast his feet pass over the ground |
| A strike without a time in which it counts | Write the time into the graph: `at = { 0.28, 0.46 }` |
| No movements for getting up | Use any that begins on the ground. Without `get_up` he stays where he lies |

[`examples/figure/man.py`](../examples/figure/man.py) writes every movement of the man of blocks as a few lines of numbers. Change them and run `python3 examples/figure/man.py` for another man. [Movement](motion.md) lists everything that a graph can say.
