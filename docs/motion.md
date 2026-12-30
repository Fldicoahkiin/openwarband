# Movement

[README](../README.md) · [Models, animation and effects](content.md) · [Reading models](model.md) · **Movement** · [Tutorial: a fighter](motion-tutorial.md) · [中文](zh-CN/motion.md)

A text file says how a figure moves: which movements of its model it plays and when, what leads from one to the next, and which blows knock it down. This file is called a graph. A plugin sets a speed and sends events such as "attack". The engine joins any two movements smoothly, keeps feet on the ground, and hands the body over to physics when it is thrown.

![One man with a staff before a wall. Six others walk up to him; he makes one stagger, shoves another one back and throws others against the wall, and they get up and come back.](pictures/motion.png)

If you have never written one, begin with the [tutorial](motion-tutorial.md). This page lists everything that a graph can say.

- [The file](#file)
- [Values that the game sets](#takes)
- [States](#states)
- [Rules](#rules)
- [Layers](#layers)
- [Additions](#adds)
- [What the model says](#model)
- [Blows](#blows)
- [Walking, alone and in a crowd](#crowds)
- [Looking, checking and filming](#tools)
- [Limits](#limits)

<a id="file"></a>
## The file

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

Save this as `examples/figure/walk.lua`, and you can [check and film it](#tools). [`man.lua`](../examples/figure/man.lua) in the same folder is a complete one that strikes and takes blows. A plugin puts somebody into the world who follows such a file with [`plugin.person`](script.md#people).

| Part | Holds | If left out |
|---|---|---|
| `model` | The model, seen from the folder of this file | `plugin.person` has to be given a `model` |
| `takes` | [Values](#takes) that the game sets | None |
| `start` | The state that everybody begins in. It moves the whole body | It is needed |
| `states` | The [states](#states) of the figure | It is needed |
| `turns` | How many radians a second he turns at most, 0 to 1000 | The parameter [`walk.turns`](parameters.md#walk) |
| `go` | [Rules](#rules): what leads from one state to another. They are read from the top, and the first one that applies is followed | The figure stays in its first state |
| `layers` | [Parts of the body](#layers) that move by themselves | The whole body moves as one |
| `adds` | [Small movements](#adds) on top of what goes on: a jolt, a recoil, breath | Nothing is added |

The file is a Lua table. It can have comments and sums such as `40 / 60`, but no function calls. A mistake is reported in English or in Chinese with the file, the line, what is wrong, and the name that you probably meant. At most 20 are listed at a time.

If you save the file while the game runs, everybody who follows it has the new version within a second. They go on with what they are doing, and their pose changes smoothly. Somebody whose state is gone from the new version goes back to `start`. If there is a mistake in it, the last good version stays, and the mistake is reported once for each time you save.

<a id="takes"></a>
## Values that the game sets

`speed = { from = 0, to = 4.2, start = 0, change = 9, unit = "m/s", about = "How fast he goes" }`

| Field | Means | If left out |
|---|---|---|
| `from`, `to` | Limits, with `from` below `to`. A number beyond them counts as the nearest one within | 0 and 1 |
| `start` | The value before anybody sets one, within the limits | The one closest to 0 |
| `change` | How much it changes in a second at most, 0.001 or more | It changes at once. `speed` follows the parameters [`walk.gains` and `walk.loses`](parameters.md#walk) |
| `unit`, `about` | A unit and an explanation for people | |

Two names have a meaning of their own. `speed` is how fast a state with `in_step` goes. `given` is set to the direction of a blow when one is felt, as an angle in radians seen from the figure: 0 is ahead, 1.57 to the left. Names that [conditions](#rules) use for something else, such as `time` and `push`, cannot be values.

- [ ] Going sideways and backwards. A figure goes where it looks. The game will be able to name another direction to go in, and `{ round = "going", … }` will pick the movement by the angle between the two. `speed` stays how fast it goes

Some numbers can be a curve that follows a value: `over = { by = "speed", { 0, 0.1 }, { 4, 0.3 } }`. Each point is the value first and then the result, and every point needs a larger value than the one before. Between two points the curve is a straight line, and beyond the ends it stays level. Curves work for `turns`, for `next_from` and `rate` of a state, for `over` of a rule or a layer, and for `share` of a layer or an addition.

<a id="states"></a>
## States

| Field | Means | If left out |
|---|---|---|
| `play` | What it plays, see the next table | It is needed, unless `bones = "physics"` |
| `in_step` | With `true`, the figure goes as fast as `speed` says, and steps get longer and quicker with it. `takes` has to have a `speed` | The movement carries the figure as far as it goes in its file |
| `feet` | `"ground"` holds feet where they come down, `"free"` leaves them to the movement | `"ground"` |
| `at` | From which second to which a blow counts: `{ 0.28, 0.46 }`, several such pairs, or `"file"` for what the [model says](#model) | Never |
| `with` | The bones that he strikes with: `"staff"`, or `{ "foot.L", "foot.R" }`. It goes together with `at` | The [weapon](#model), or hands and feet if he holds none |
| `next_from` | Seconds after which rules may leave the state | At once |
| `layer` | The [layer](#layers) that the state moves | The whole body |
| `push` | With `true`, the figure goes as many metres as the [blow](#blows) says, in its direction | It goes as the movement does |
| `rate` | How fast it plays, 0 to 100. 1 is as in the file | 1 |
| `bones` | `"physics"` lets the body go and hands it over to physics. A state of a layer cannot have it | `"movement"` |
| `keeps_speed` | With `true`, a loose body starts with the speed that every bone has. Only for `bones = "physics"` | It starts at rest |
| `towards` | The movement whose pose the muscles of a loose body pull towards. Only for `bones = "physics"` | The pose of the file |

`play` is one of these:

| Written as | Plays |
|---|---|
| `"stand"` | This movement |
| `{ by = "speed", { 1.4, "walk" }, { 4.2, "run" } }` | A mix of the two movements around the value. The values go from small to large. With `in_step`, their steps fall together |
| `{ round = "given", { 0, "ahead" }, { 1.57, "left" }, { 3.14, "back" }, { -1.57, "right" } }` | A mix of the two directions around an angle |
| `{ front = "get_up_front", back = "get_up_back" }` | The first if the body lies on its front, the second if it lies on its back |

With `feet = "ground"`, a foot that stands stays where it came down, and leans with a slope. Where the whole sole has no room, the foot looks for a place up to 18 cm away, and on its way it is lifted over the edges of stairs. Whoever walks over an edge falls, and walks on where he lands. Movements that slide over the ground on both feet want `"free"`.

- [ ] A movement sends an event at a moment of its own, for the sound of a step or for an effect
- [ ] Corrections on top of a movement, such as hands that stay on a weapon and a head that turns to a target
- [ ] Every direction of attack of every character and weapon can be given another movement, and be reset at any time

<a id="rules"></a>
## Rules

`{ from = { "stand", "walk" }, to = "strike", on = "attack", when = "speed < 5", keep = 0.25, over = 0.1 }`

| Field | Means | If left out |
|---|---|---|
| `from` | One state, several, or `"any"`. A rule from `"any"` also breaks into states whose `next_from` has not passed | It is needed |
| `to` | The state to go to | Either `to` or `add` is needed |
| `add` | One of [`adds`](#adds), which is put on top of what goes on | Nothing is added |
| `on` | An event that the game sends, by a name of your choice, or [`bumped`](#bumped) from the engine | Only `when` decides. One of the two is needed |
| `when` | A condition | Only `on` decides |
| `keep` | Seconds for which an event waits that comes too early, up to 10 | It is lost |
| `over` | Seconds in which what is left of the last movement goes away, 0 to 5. It takes longer where the body would be thrown around otherwise, and never more than 2 | As long as is gentle |
| `layers` | `"stay"` lets [layers](#layers) go on that the rule would stop | They stop |

`keep`, `over` and `layers` go together with `to`. It is a mistake to write `layers = "stay"` in a rule that stops no layers anyway.

Conditions compare numbers with `<`, `<=`, `>`, `>=`, `==` and `~=`, join with `and`, `or`, `not` and brackets, and calculate with `+ - * /`. They know the values of `takes` and these:

| Name | Is |
|---|---|
| `time` | Seconds since the state began |
| `done` | True when the movement has ended |
| `at_rest` | Seconds for which a loose body has hardly moved |
| `alive` | Whether he lives, as the game [has set it](script-api.md#person-set) |
| `push`, `lift`, `height`, `dx`, `dy` | What came with the event: metres over the ground, metres up, height above the feet, direction. Only for rules with `on` |

A step is a sixtieth of a second. In one step, the whole body and each layer follow one rule with `to` at most, and that rule uses up its event. Rules that only `add` something use up nothing: all of them that apply are followed, and the rules after them get the same event. States that lead to each other in a circle change once a step, and nothing hangs.

<a id="layers"></a>
## Layers

`layers = { upper = { from = "spine1", share = { ["upperarm.L"] = 0.5 }, over = 0.12 } }`

A state with `layer = "upper"` moves only the bones of this layer, so somebody can strike while he walks. Either `from` or `share` is needed.

| Field | Means | If left out |
|---|---|---|
| `from` | The bone that the layer begins with. Everything that hangs on it belongs to the layer | Only what `share` names |
| `share` | How much single bones move, with everything on them, 0 to 1 | All the way |
| `over` | Seconds that the layer takes to go away when its state ends, 0 to 5 | As long as is gentle |

All layers stop with a rule from `"any"`, and with one that leads to a state with `push` or with `bones = "physics"`. Somebody who strikes while he walks and is made to stagger strikes no further, and from that step on he hits nobody. With `layers = "stay"` in the rule, his arms go on and still hit. On the way to `bones = "physics"` nothing can stay, because physics moves the whole body. Between other states, such as standing and walking, layers go on.

<a id="adds"></a>
## Additions

An addition is a small movement on top of what somebody does. It changes no state: he goes on walking or striking, and his body jolts, recoils or breathes as well.

```lua
adds = {
	-- The engine bends these bones, and lets them come back.
	jolt = { bend = { chest = 0.10, head = 0.20 }, over = 0.35, most = 0.6 },
	-- A movement of the model.
	recoil = { play = "shot", bones = "chest", over = 0.25 },
	-- This one goes on all the time, as strong as a value says.
	breath = { play = "breathe", share = { by = "tired", { 0, 0.3 }, { 1, 1 } } },
},
go = {
	{ from = "any", add = "jolt", on = "struck" },
	{ from = "any", add = "recoil", on = "shoots" },
	{ from = "any", to = "thrown", on = "struck", when = "push > 5" },
	-- …
},
```

Every blow jolts him here, and a heavy one throws him too, because a rule that only adds something leaves the event to the others.

| Field | Means | If left out |
|---|---|---|
| `bend` | Bones, and how many radians each one bends for a push of one metre, 0 to 3.14, in the direction of the event. An event without a push counts as one metre, and one without a direction bends him back | Either `bend` or `play` is needed |
| `play` | A movement, or a mix of several as in a state. What is added is how it differs from its own first moment | |
| `bones` | The bone from which on `play` moves him, with everything that hangs on it | The spine, the head and the arms |
| `share` | How much of it is added, from 0 to 1. It may follow a value | 1 |
| `over` | Seconds until nothing is left of it, 0.02 to 10 | 0.35 for `bend`, and as long as the movement for `play` |
| `most` | How many radians `bend` moves a bone at most, however many come at once. The closer it gets, the less another one adds | 0.6 |

- A movement that loops goes on all the time if no rule begins it. Any other addition that no rule begins is a mistake.
- A rule with `when` and without `on` adds something once, when its condition comes to hold.
- Hips and legs cannot be moved, and naming one of these bones is a mistake. So feet, the way over the ground and the room for others are the same as without the addition.
- Several `bend` at once add up to `most`, and several of one `play` to one whole movement.
- Whom a blow hits goes by where the weapon is with everything that is added.

<a id="model"></a>
## What the model says

A movement in a glTF or GLB file can carry `extras`:

```json
{ "name": "walk", "extras": { "loops": true, "feet": { "right": [[0, 0.6]], "left": [[0, 0.1], [0.5, 1]] } } }
```

| Field | Means | If left out |
|---|---|---|
| `loops` | It goes on from the start | It does if the last pose is the first one |
| `feet` | From which second to which each foot stands | When it is near the ground and moves as the ground does |
| `at` | From which second to which a blow counts, for states with `at = "file"` | Never |
| [ ] `speed` | Metres a second, for a walk on the spot. This number is not read yet | How far `root` goes, or how fast the ground passes under the feet |

What is left out is worked out from the movement itself, so other formats work too. **Write neither `feet` nor `speed` for a walk on the spot:** with either of them, the engine takes it for a movement that goes nowhere. Where a bone called `root` carries the figure along, neither changes the speed. A wrong entry in `extras` is no error and counts as left out. [`look`](#tools) shows what was read.

The engine finds bones by their names. Capitals do not matter, nor does a prefix such as `mixamorig:`.

- Feet have `foot`, `ankle` or `足首` in the name, and a side: `foot.R`, `LeftFoot`, `左足首`. Shin, thigh and hips are the bones above them. A name with `ik` in it does not count. A figure whose feet are not found moves as its file says, and can be thrown all the same.
- `root` or `root_motion`, if it moves, carries the figure over the ground.
- A weapon is a bone outside of the trunk and the limbs whose mesh reaches further from where the bone starts than three tenths of the figure's height. A large shield counts as one too. If he should not strike with it, name only the real weapon in `with`. Shorter things, such as a small shield or a dagger, are parts of their own when they are hit. To strike with one, name it in `with` as well.

For physics, a figure is made of up to 64 solid parts that are fitted into its mesh. Joints bend as far as the movements show, and a little more. Skeletons with other proportions, with one leg, or with a bone shrunk to nothing need nothing special in the graph.

- [ ] Figures that are only a few centimetres high stay on the ground when they are thrown for metres

<a id="blows"></a>
## Blows

With [`person:send`](script.md#people), a plugin sends an event by a name of its choice, such as `struck`. [With it](script-api.md#blow) go a push in metres, a direction, the place that was hit, and a number. Which push makes somebody stagger, slide or fly stands in the rules, as in `when = "push > 5"`.

- The push is how far the figure moves. In a state with `push`, it ends exactly that far away, whatever it did before, or at the first wall. Thrown, it flies that far over level ground, and then slides and rolls on.
- The lift is how much higher a loose body gets than it was, while the push still says how far away it lands. A lift alone goes straight up, and with a push of 6 and a lift of 3 he flies in a high arc. Without a lift, the push decides how high the arc is.
- A blow above or below the middle of a loose body makes it spin.
- Another blow in the air turns the body around. It keeps a quarter of the speed that it had.
- The number tells one blow from another. The same number is felt once, however often it is sent.
- A stop when a blow lands is up to the plugin, in the event or with [`person:hold`](script-api.md#person-hold). Afterwards he goes on with the same pose and the same speed.

<a id="hits"></a>
### Who is hit

During the time in `at` of a state, the engine looks at everything that the weapon goes through. It tells [`plugin.on_hit`](script-api.md#plugin-on-hit) who strikes whom, with which bone, where, in which direction and how fast, once for each blow and everybody it hits. If a blow lands on a shield, the bone of the shield is named. Whether anybody is pushed, stopped or hurt is up to the plugin.

A thrown body collides with the ground and with walls, comes to rest, and gets up from the pose it lies in. Its hands, feet and weapon do not touch other bodies.

<a id="bumped"></a>
### Flying into somebody

When a body flies into somebody who stands there, the engine sends him the event `bumped`, with the direction, the height, and a push of 0.3 m at most. A graph may let him sway: `{ from = "any", add = "jolt", on = "bumped" }`. The body flies on. Without a rule for `bumped` he stands there like a post. People walk over whoever lies still.

With the parameter [`crowd.knocks`](parameters.md#crowd), the body loses speed to him, more if it hits him with the trunk than with a hand. The push is then as many metres as somebody flies who is thrown so fast, and the rules are written as for a blow: `{ from = "any", to = "thrown", on = "bumped", when = "push > 0.8" }`.

Limbs that come off, bones that are hidden and joints that change while the game runs are not there yet. What is planned is under [Changing a skeleton](content.md#skeleton).

<a id="crowds"></a>
## Walking, alone and in a crowd

Somebody who sets off has 83% of `speed` for two seconds, and all of it a second later. Up steps and slopes he has 70%. A wall stops him at once, and he does not slow down before it. How narrow a gap, how high a step and how steep a slope he can take is as [measured in the original](measurements.md#walking), scaled to his height.

In a crowd, everybody walks straight on. Those who get too close to each other are softly pressed apart, so many can press in on one. A [target](script.md#people) gives way to nobody. How wide people are and how hard they press also follows [measurements of the original](measurements.md#crowd).

All of these numbers are [parameters](parameters.md#walk). A plugin changes them for everybody while the game runs, with [`plugin.set_parameter`](script-api.md#plugin-set-parameter). With [`crowd.around`](parameters.md#crowd), people go around each other and slow down before whoever is in the way: they look 1.2 s ahead, and pass on the right if both sides are free.

<a id="tools"></a>
## Looking, checking and filming

```sh
cargo run --release -p openwarband-motion --example act -- look examples/figure/man.glb
cargo run --release -p openwarband-motion --example act -- check examples/figure/man.lua
cargo run --release -p openwarband-motion --example act -- film examples/figure/man.lua crowd.png
```

`look` lists the bones that were found, all movements, and what could not be taken from the model as it is. `check` says what is wrong with a graph. `film` draws pictures without a window. If the name ends with `.png`, all of them go into one file, and otherwise into a folder. Without options, it shows six men who walk up to one.

| Option of `film` | Does |
|---|---|
| `--do "0.5 speed 1.4, 3 attack, 5 struck back 3"` | Shows one man who does what is written. Each entry is a second and then a value with its number, or an event. After an event there may be a direction (`ahead`, `back`, `left`, `right`) and a push in metres |
| `--crowd 6` | How many walk up to him, 60 at most and 6 if left out |
| `--stairs`, `--slope` | With `--do`: up ten stairs and down a slope, or the other way round |
| `--side` | With `--do`: from the side, close to his legs |
| `--from 0`, `--to 10` | The seconds between which it films |
| `--every 15` | Steps from one picture to the next. If left out, 15 for one file and 2 for a folder |
| `--columns 6`, `--size 960x540` | Pictures in a row, and the size of each. These are also the values if left out |
| `--direct3d` | Draws with Direct3D 11 |

All three commands take `--language en` or `--language zh`. Without it they use the language of the system.

<a id="limits"></a>
## Limits

A graph has at most 1 MB, 1000 states, 2000 rules, 100 values, 16 layers and 100 additions. A curve or a `play` has at most 100 points, `with` 32 bones, `bend` 64, and a condition 1000 letters.

A model that follows a graph has at most 4096 bones, and its bones times its movements make 20 million at most. A movement lasts an hour at most, and a model is no more than a kilometre high. Anything beyond that is refused with a reason. All plugins together have at most 2000 people and 2000 targets.

Loose bodies take the most time, about 0.08 ms for each one in each step. That was measured on a Ryzen 5 5600 with four threads and 500 men of blocks in a fight. When one blow in 20 threw somebody, 81 men were loose on average and a whole step took 11 ms. At 60 steps a second there are 16.7 ms for each.

- [ ] The same steps give the same bits in the 32-bit and the 64-bit program, and on all three systems. So far that is only certain for one program on one computer, on any number of threads
