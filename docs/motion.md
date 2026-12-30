# Movement

[README](../README.md) · [Design](design.md) · [Models, animation and effects](content.md) · [Reading models](model.md) · **Movement** · [Tutorial: a fighter](motion-tutorial.md) · [中文](zh-CN/motion.md)

A text file says how a figure moves: which movements of its model it plays, what leads from one to the next, and which blows knock it down. The game sends intentions such as "attack" and values such as a speed. The engine joins any two movements without a jump, keeps feet on the ground, and hands the body over to physics when it is thrown.

![One man with a staff before a wall. Six others walk up to him; he makes one stagger, shoves another one back and throws others against the wall, and they get up and come back.](pictures/motion.png)

If this is new to you, begin with the [tutorial](motion-tutorial.md). This page lists everything.

- [The file](#file)
- [Values that the game sets](#takes)
- [States](#states)
- [Rules](#rules)
- [Layers](#layers)
- [Additions](#adds)
- [What the model says](#model)
- [Blows](#blows)
- [From a program](#code)
- [Looking, checking and filming](#tools)
- [How it works](#how)
- [Why it is built this way](#decisions)
- [How long it takes](#time)
- [How it is checked](#checks)
- [Libraries and licences](#libraries)

<a id="file"></a>
## The file

[`examples/figure/man.lua`](../examples/figure/man.lua) moves the man of blocks. This is a shorter one:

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

| Part | Holds | If left out |
|---|---|---|
| `model` | The model, seen from the folder of this file | Whoever loads the file brings the model |
| `takes` | [Values](#takes) that the game sets | None |
| `start` | The state that everybody begins in | It is needed |
| `states` | What the figure can be doing | It is needed |
| `turns` | How many radians a second he turns at most | the parameter [`walk.turns`](parameters.md#walk) |
| `go` | [Rules](#rules): what leads from one state to another. The first one that applies is followed | The figure stays in its first state |
| `layers` | [Parts of the body](#layers) that move by themselves | The whole body moves as one |
| `adds` | [Small movements](#adds) on top of what goes on: a jolt, a recoil, breath | Nothing is added |

The file is a Lua table and nothing else. Comments and sums such as `40 / 60` work, and there is nothing to call. A mistake is told with the file and the line, with what is wrong, and with the name that was probably meant, in English or in Chinese.

**Saving it while the game runs.** Within a second, everybody who follows the file follows the new version. They go on with what they are doing, and the pose goes over into that of the new version without a jump. With a mistake in the file, the last good version stays, and the mistake is told once.

Plugins put people there who follow such a file, see [People](script.md#people).

<a id="takes"></a>
## Values that the game sets

`speed = { from = 0, to = 4.2, start = 0, change = 9, unit = "m/s", about = "How fast he goes" }`

| Field | Means | If left out |
|---|---|---|
| `from`, `to` | Limits. What the game sets beyond them is cut off | 0 and 1 |
| `start` | The value before anybody sets one | The one closest to 0 |
| `change` | How much it changes in a second at most, so that it does not jump | At once, and 9 for `speed` |
| `unit`, `about` | Words for people | |

Two names have a meaning of their own. `speed` is how fast a state with `in_step` goes. `given` is set to the direction of a blow when one is felt, as an angle seen from the figure: 0 is ahead, 1.57 to the left.

- [ ] Going sideways and backwards. A figure goes where it looks. The game will be able to name another direction to go in, and `{ round = "going", … }` will pick the movement by the angle between the two. `speed` stays how fast it goes

Wherever a number may depend on a value, a curve can stand in its place: `over = { by = "speed", { 0, 0.1 }, { 4, 0.3 } }`.

<a id="states"></a>
## States

| Field | Means | If left out |
|---|---|---|
| `play` | The movement, see below | It is needed, unless `bones = "physics"` |
| `in_step` | The figure goes as fast as `speed` says. Steps get longer and quicker with it | The movement carries the figure as far as it goes in its file |
| `feet` | `"ground"` holds feet where they come down, `"free"` leaves them to the movement | `"ground"` |
| `at` | From when to when a blow counts: `{ 0.28, 0.46 }`, several such pairs, or `"file"` for what the [model says](#model) | Never |
| `with` | The bones that he strikes with: `"staff"`, or `{ "foot.L", "foot.R" }` | The weapon, or hands and feet if he holds none |
| `next_from` | Seconds after which rules may leave the state | At once |
| `layer` | The [layer](#layers) that the state moves | The whole body |
| `push` | The figure goes as many metres as the [blow](#blows) says, in its direction | It goes as the movement does |
| `rate` | How fast the state plays, 1 is as in the file | 1 |
| `bones` | `"physics"` makes a loose body of the figure | `"movement"` |
| `keeps_speed` | A loose body starts with the speed that every bone has | It starts at rest |
| `towards` | The movement whose pose the muscles of a loose body pull towards | The pose of the file |

`play` is one of these:

| Written as | Plays |
|---|---|
| `"stand"` | This movement |
| `{ by = "speed", { 1.4, "walk" }, { 4.2, "run" } }` | A mix of the two movements around the value. With `in_step`, their steps fall together |
| `{ round = "given", { 0, "ahead" }, { 1.57, "left" }, { 3.14, "back" }, { -1.57, "right" } }` | A mix of the two directions around an angle |
| `{ front = "get_up_front", back = "get_up_back" }` | One or the other, depending on which side the body lies |

<a id="rules"></a>
## Rules

`{ from = { "stand", "walk" }, to = "strike", on = "attack", when = "speed < 5", keep = 0.25, over = 0.1 }`

| Field | Means | If left out |
|---|---|---|
| `from` | One state, several, or `"any"`. A rule from any state also breaks into states whose `next_from` has not passed | It is needed |
| `to` | The state to go to | Either `to` or `add` is needed |
| `add` | One of [`adds`](#adds), which is put on top of what goes on | Nothing is added |
| `on` | An event that the game sends, or [`bumped`](#blows) | Only `when` decides |
| `when` | A condition | Only `on` decides |
| `keep` | Seconds for which an event waits that comes too early | It is lost |
| `over` | Seconds in which what is left of the last movement goes away. It takes longer where the body would be thrown around otherwise | As long as is gentle |
| `layers` | `"stay"` lets [layers](#layers) go on that the rule would stop | They stop |

Conditions compare numbers with `<`, `<=`, `>`, `>=`, `==` and `~=`, join with `and`, `or`, `not` and brackets, and calculate with `+ - * /`. They know the values of `takes` and these:

| Name | Is |
|---|---|
| `time` | Seconds since the state began |
| `done` | True when the movement has ended |
| `at_rest` | Seconds for which a loose body has hardly moved |
| `alive` | What the game says about it |
| `push`, `lift`, `height`, `dx`, `dy` | What the event of `on` told: metres over the ground, metres up, height above the feet, direction |

In one step, a figure and each of its layers follow one rule with `to` at most, and that rule uses up its event. Rules that only `add` something use up nothing: all of them that apply are followed, and the rules after them get the same event. States that lead to each other in a circle take one step each, and nothing hangs.

<a id="layers"></a>
## Layers

`layers = { upper = { from = "spine1", share = { ["upperarm.L"] = 0.5 }, over = 0.12 } }`

A state with `layer = "upper"` moves the bone in `from` and everything that hangs on it, and the rest goes on. `share` gives single bones, with everything on them, another share between 0 and 1. `over` is how long the layer takes to go away when its state ends.

A rule that leads to a state with `push` stops all layers, and so do every rule from `"any"` and every one that leads to `bones = "physics"`. Somebody who strikes while he walks and is made to stagger strikes no further, and from that step on he hits nobody. With `layers = "stay"` in the rule, his arms go on and still hit. Physics moves the whole body, so nothing can stay there. Between other states, such as standing and walking, layers go on.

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
| `bend` | Bones, and how many radians each one bends for a push of one metre, in the direction of the event. An event without a push counts as one metre, and one without a direction bends him back | Either `bend` or `play` is needed |
| `play` | A movement, or a mix of several as in a state. What is added is how it differs from its own first moment | |
| `bones` | The bone from which on `play` moves him, with everything that hangs on it | The spine, the head and the arms |
| `share` | How much of it is added, from 0 to 1. It may follow a value | 1 |
| `over` | Seconds until nothing is left of it | 0.35 for `bend`, and as long as the movement for `play` |
| `most` | How many radians `bend` moves a bone at most, however many come at once. The closer it gets, the less another one adds | 0.6 |

- **All the time** goes a movement that loops and that no rule begins.
- **With `when` and without `on`**, a rule adds something once, when its condition comes to hold.
- **Hips and legs do not move**, so feet, the way over the ground and the room for others are the same as without it. A graph that names one of these bones has a mistake.
- **Several at once** add up: those of `bend` up to `most`, and those of one `play` up to one whole movement.
- Whom a blow hits goes by where the weapon is with everything that is added.

<a id="model"></a>
## What the model says

A movement in a glTF or GLB file can carry `extras`:

```json
{ "name": "walk", "extras": { "loops": true, "speed": 1.4, "feet": { "right": [[0, 0.6]], "left": [[0, 0.1], [0.5, 1]] } } }
```

| Field | Means | If left out |
|---|---|---|
| `loops` | It goes on from the start | It does if the last pose is the first one |
| `feet` | From when to when each foot stands, in seconds | When it is near the ground and moves as the ground does |
| `speed` | Metres a second, for a movement that goes. Say it even if the movement stays on the spot | Read from the root, or from how fast the ground passes under the feet |
| `at` | From when to when a blow counts | Never |

What is left out is read from the movement itself, so files without `extras` and other formats work too.

The engine finds bones by their names. Feet are bones with `foot` or `ankle` in the name and a side: `foot.R`, `LeftFoot`, `mixamorig:RightFoot`. Shin, thigh and hips are the bones above them. A bone called `root` that moves is the one that carries the figure over the ground. A figure without feet that are found moves as its file says, and can be thrown all the same.

For physics, a figure is made of up to 64 solid parts, fitted into its mesh: trunk, head, arms, legs, and whatever sticks out far, such as a weapon. Joints bend as far as the movements show, and a little more. Skeletons with other proportions, with one leg, or with a bone shrunk to nothing work the same way. A model that is more than a kilometre high, or a movement that ends before it starts, is refused with a reason.

- [ ] Rigid bodies and joints from PMX files

<a id="blows"></a>
## Blows

The game sends an event of its own choice, such as `struck`, with a direction, a push in metres, a lift, a height, and a number.

- **The number** tells one blow from another. The same one is felt once, however often it is sent
- **The push** is how far it moves the figure. In a state with `push`, the figure ends that far away, whatever it did before, or at the first wall. Thrown, it flies that far over level ground, and then slides and rolls on
- **The lift** is how much higher a loose body gets than it was, in metres. The push still says how far away it lands. A lift alone goes straight up, and with a push of 6 and a lift of 3 he flies in a high arc. Without a lift, the push decides how high the arc is
- **The height** makes a loose body spin, if the blow does not arrive in its middle
- **In the air**, another blow turns the body around: it keeps a quarter of the speed that it had
- **A stop** for a moment, when a blow arrives, is up to the game: `hold(0.05)` stops somebody for 0.05 s, with everything that he does. Then he goes on with the same pose and the same speed

Which push makes somebody stagger, slide or fly stands in the rules, as in the example: `when = "push > 5"`.

**Who is hit.** From when until when a blow counts stands in `at`. During that time the engine looks at everything that the weapon goes through and tells who strikes whom, with which bone, where, in which direction and how fast. It tells each blow once for everybody whom it hits. A shield or a weapon counts as a part of its own: if a blow lands on a shield, the bone of the shield is named. Whether anybody is pushed, stopped or hurt is up to the game.

A thrown body collides with the ground and with walls, comes to rest, and gets up from the pose it lies in.

**Into somebody else.** When a body flies into somebody who stands there, the engine sends him the event `bumped`, with the direction, the height, and a push of 0.3 m at most. A graph may let him sway: `{ from = "any", add = "jolt", on = "bumped" }`. The body flies on, and people walk over whoever lies still.

With `crowd.knocks`, the body loses speed to him, more if it hits him with the trunk than with a hand, and the push is as many metres as somebody flies who is thrown so fast. The rules say what he does, as after a blow: `{ from = "any", to = "thrown", on = "bumped", when = "push > 0.8" }`. Without a rule for `bumped` he stands there like a post.

**On his way,** somebody has 83% of `speed` for the first two seconds, and all of it a second later. Up steps and slopes he has 70% of it. A wall stops him at once, and he does not slow down before it. How narrow a gap, how high a step and how steep a slope he gets through and up is as [measured in the original](measurements.md#walking), for his height. Each of these numbers is a [parameter](parameters.md#walk).

**In a crowd,** people walk straight on. Those who get too close to each other are softly pressed apart, so many can press in on one. A [target](script.md#people) gives way to nobody. How wide they are and how hard they press is set after [measurements of the original](measurements.md#crowd).

<a id="crowds"></a>

[Parameters](parameters.md#crowd) change that for everybody while the game runs. With `crowd.around`, people go around each other and slow down before whoever is in the way: they look 1.2 s ahead, and pass on the right if both sides are free. A plugin sets it with [`plugin.set_parameter`](script-api.md#plugin-set-parameter), and a program with `World::follow`.

- [ ] Limbs that come off, bones that are hidden, and joints that change while the game runs
- [ ] Steps of your own between the movement, the feet and the physics

<a id="code"></a>
## From a program

```rust
let figure = Arc::new(Figure::open(Path::new("man.glb"))?);
let graph = Arc::new(Graph::read(&text, "man.lua", &figure).map_err(Error::Graph)?);
let mut world = World::new();
world.add_solid(&corners);
let man = world.add(Person::new(figure, graph, Vec3::ZERO, 0.0));

world.person_mut(man).unwrap().set("speed", 1.4);
world.person_mut(man).unwrap().send("struck", Told { dy: -1.0, push: 3.0, height: 1.2, blow: Some(7), ..Told::default() });
world.step();
let bones = world.person(man).unwrap().bones();
```

To follow a file that is edited, open it with `GraphFile` and ask a few times a second:

```rust
let mut file = GraphFile::open(path, "man.lua", figure.clone())?;
// …
let old = file.graph().clone();
match file.refresh() {
    Some(Ok(new)) => world.change_graph(&old, &new),
    Some(Err(mistakes)) => println!("{mistakes}"),
    None => {}
}
```

`World::step` goes on by a sixtieth of a second. `Figure::matrices` turns bones into matrices for the renderer. A person can be asked for `state`, for `time` in it, whether an event would be followed now (`can`), and which `blow` counts at the moment. After each step, `World::take_hits` tells who has hit whom, and `World::touched` finds everybody whom a ball touches on its way.

<a id="tools"></a>
## Looking, checking and filming

A program shows figures without a window:

```sh
cargo run --release -p openwarband-motion --example act -- look examples/figure/man.glb
cargo run --release -p openwarband-motion --example act -- check examples/figure/man.lua
cargo run --release -p openwarband-motion --example act -- film examples/figure/man.lua crowd.png
```

`look` lists the bones that were found, all movements, and what could not be taken from the file as it is. `check` says what is wrong with a graph. `film` writes pictures: of a crowd that walks up to one man, or of what `--do "0.5 speed 1.4, 3 attack, 5 struck back 3"` says. If the name ends with `.png`, all pictures go into one file, and otherwise into a folder. `--stairs` lets him climb ten stairs and go down a slope, `--slope` the other way round, and `--side` shows him from the side, close to his legs. `--direct3d` draws with Direct3D 11.

<a id="how"></a>
## How it works

Every step of a sixtieth of a second:

1. The rules decide whether another state begins, for the whole body and for each layer
2. The movements of the state give every bone. If another state has begun, the difference between where each bone is and where the new movement has it, in place and in speed, is kept
3. What is left of these differences is added. Each goes to nothing along a curve of fifth degree that starts with exactly this difference and this speed, and ends without speed and without acceleration
4. Feet that stand stay where they came down. If the movement wants one somewhere else, it takes a step. Hips come down and heels come up as far as legs need it. On slopes and stairs:
   - The hips follow the ground as if it were smoothed over a metre, so stairs are a slope for them
   - A foot comes down where the whole sole has room, up to 18 cm beside the place that the movement has for it, and leans with a slope
   - On its way it is lifted over every edge. Down stairs, the ball of the foot comes first
   - Whoever walks over an edge falls, and walks on where he lands
5. Loose bodies fly, in up to 4 smaller steps depending on how fast they are, and in up to 7 when somebody falls hard. Hands, feet and weapons do not touch other bodies. A body that lies still for half a second sleeps until something touches it. When one gets up, its pose is the start of the next movement

Only one state is played at a time, so joining costs the same however quickly states follow each other.

<a id="decisions"></a>
## Why it is built this way

**Differences that fade, instead of two movements that are mixed.** Mixing the old movement with the new one needs both to run on, and a third when a blow interrupts the change. It also slows the body down in the middle. Fading the difference needs the new movement only, starts at once, and keeps the speed of every bone. The price is that a pose far away takes up to two seconds to go away.

**A table of data, instead of a script.** A graph that can only name things can be checked as a whole before it runs, and cannot hang. What needs a decision that the rules cannot make is sent by the game as an event.

**Rapier, instead of Jolt or Box3D.** All three are open source and made for games. A figure of 16 parts was thrown 60 times at each of four places with Rapier 0.36 and Jolt 5.7: neither let anybody through a wall, both sank a few centimetres deep on hard landings before they were tuned, and both took about as long for 40 bodies. Rapier is written in Rust, needs no C++ compiler, and builds for 32-bit Windows. The bindings of Jolt for Rust need a C++ compiler and come for 64 bits only. Box3D was at its first version, 0.1. It needs CMake and a C compiler and was not measured.

**Fewer looks for contacts, and more rounds for the forces.** With 5 looks in each step on average and 3 rounds after each of them, 217 loose bodies took 111 ms in a crowd, on a machine that was busy. With 1 or 2 looks, 6 rounds and hands that touch nobody, they took 43 ms, and 23 ms on four threads. The price is that a body lies half a centimetre deep in the ground, instead of a tenth of that.

**Muscles outside of the physics library.** Joints with motors and limits made limbs shake at rest. Here joints only hold parts together. How far they bend, how they relax and how they come to rest is worked out in the engine, by turning two parts against each other without adding anything to the way they go together.

**Walls are thick, weapons are not.** A body never passes through anything. A spear that is caught in a wall when its owner is thrown is drawn out of it within a moment, because pushing it out at once shot people away.

<a id="time"></a>
## How long it takes

Two armies of 250 men of blocks walk up to each other and fight for half a minute. Whoever is thrown twice stays on the ground and comes back after six seconds.

```sh
cargo run --release -p openwarband-motion --example battle -- examples/figure/man.lua 500 30 20
```

The last number says that one blow in 20 throws somebody. Ryzen 5 5600, Windows, four threads, and nothing else to do. The numbers are the median of all steps after the first ten seconds, from the middle one of three runs. In brackets, 99 of 100 steps take no longer.

| | One blow in 1,000 throws | One in 20 | One in 5 |
|---|---:|---:|---:|
| People who follow the graph | 498 | 419 | 331 |
| People whom physics moves | 2 | 81 | 169 |
| Of those, lying still for half a second | 0 | 16 | 43 |
| **A whole step**, ms | **3.9** (5.1) | **11.0** (14.7) | **15.3** (22.2) |
| Graphs, movements, feet and room, ms | 1.8 | 1.7 | 1.4 |
| Bodies that hit people who stand, ms | 0.0 | 1.0 | 1.1 |
| Physics, ms | 0.2 | 6.7 | 11.6 |
| Who hits whom, ms | 1.8 | 1.5 | 1.0 |

A step has 16.7 ms at 60 steps a second, for everything in the game. What matters is not the five hundred, but how many of them are loose at the same time: each one takes about 0.08 ms. A plugin in Lua that commands both armies takes 1 ms more.

<a id="checks"></a>
## How it is checked

`tests/reference/clips.py` plays movements from the file by itself. It shares no code with the engine, and `pairs.py` compares.

| What | How | Result |
|---|---|---|
| Any movement after any other | The man of blocks: 15 movements, all pairs at 5 moments, 1,125 changes | In one step, joints leave their course by 2.3 cm on average at most, beyond what the file does itself. The limit is 3.3 cm |
| The same, broken on purpose | The new movement starts at rest, or feet are not held | Both are found |
| Feet that stand | The same changes | They move 0.7 mm in a step at most |
| Slopes of 10°, 20° and 30°, stairs of 10, 18 and 25 cm | Standing, walking and running over them, askew and along them, compared with the same steps on level ground | Soles that stand are no more than 1.9 cm deeper in the ground, and a passing foot brushes an edge by up to 3.5 cm. From one step to the next, the hips of a walking man change their pace up or down by 0.4 cm at most, and those of a running one by 1.2 cm. On stairs of 25 cm, 42° steep, a passing foot goes 5 cm into an edge and 12 cm when he runs, and the hips change by up to 1.0 and 1.7 cm |
| Thrown at a wall, into a corner, up stairs and off a roof 45 m high | 1000 times each, compared with the places as boxes | Nobody passes through anything, and nobody sinks deeper than 1.8 cm. All lie still 2.7 s after they touch the ground |
| Pushes | 200, from standing, walking, running, striking and staggering | They end where the blow says, to a tenth of a millimetre |
| A stop | Compared with somebody who was not stopped | The same afterwards, to the last bit |
| Saving the file while somebody walks | Another movement for the same state, a new state, a mistake, no text at all | Noticed after a fifth of a second at most. Joints stay within the limit above, and the walk goes on |
| Odd figures | 5000 versions of real models with bones between 0 and endless, and damaged movements | Each moves, or is refused with a reason |
| Graphs with mistakes | 19 by hand, 20,000 at random | Each mistake names its line. Nothing hangs |

`cargo test -p openwarband-motion` runs what needs no other program. Three more need something:

```sh
OPENWARBAND_MODELS=... OPENWARBAND_PYTHON=... cargo test --release -p openwarband-motion -- --include-ignored
```

`OPENWARBAND_MODELS` names a folder with GLB and FBX files that have movements, and `OPENWARBAND_PYTHON` a Python with numpy. `OPENWARBAND_FIGURES` may name a folder with more GLB files whose bones are called as in the example; all pairs of their movements are judged too.

In one build on one machine, the same steps give the same bits, on any number of threads.

- [ ] Figures that are only a few centimetres high stay on the ground when they are thrown for metres. A figure of 3 cm with many thin limbs fell through it
- [ ] The same bits in the 32-bit and the 64-bit build. Both pass the same tests, and their results differ in the last digits
- [ ] The same bits on Windows, Linux and macOS

<a id="libraries"></a>
## Libraries and licences

| Library | For | Licence |
|---|---|---|
| Rapier, with Parry, nalgebra and simba | Bodies and joints | Apache-2.0 |
| glam | Vectors and turns | MIT or Apache-2.0 |
| rayon | Threads | MIT or Apache-2.0 |
| serde, serde_json | `extras` in glTF files | MIT or Apache-2.0 |
| thiserror | Errors | MIT or Apache-2.0 |

The man of blocks is made for OpenWarband and under its MIT License. [`examples/figure/man.py`](../examples/figure/man.py) writes the whole file, mesh, skeleton and movements, from numbers, with nothing but Python.
