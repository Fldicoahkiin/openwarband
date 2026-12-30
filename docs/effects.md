# Effects

[README](../README.md) · [Design](design.md) · [Models, animation and effects](content.md) · [Plugins in Lua](script.md) · **Effects** · [Places of the game](places.md) · [中文](zh-CN/effects.md)

An effect is a text file. It lists what happens when something hits the ground, burns or hums: marks, particles, sounds and a shaking camera, each with the moment at which it begins. A plugin starts it with one call and passes the numbers that it depends on.

- [A file](#file)
- [Numbers that follow a value](#curves)
- [Marks](#marks)
- [Particles](#particles)
- [Shaking](#shake)
- [Sounds](#sounds)
- [Starting one](#start)
- [Changing a file while the game runs](#saving)
- [Trying numbers](#numbers)
- [How it works](#how)
- [Why it is built this way](#decisions)
- [How it is checked](#checks)
- [What it costs](#cost)
- [What is still being built](#limits)

<a id="file"></a>
## A file

[`examples/plugins/landing/effects/landing.lua`](../examples/plugins/landing/effects/landing.lua) is somebody who comes down from a height:

```lua
return {
	takes = { drop = { from = 0, to = 250, start = 8, unit = "m" } },

	{ mark = "crack", radius = { by = "drop", { 8, 0.74 }, { 40, 1.43 }, { 250, 3.34 } },
		opens = 0.07, stays_within = 22, fades = 2.2, at_once = 4, when = { drop = { 8, 250 } } },
	{ particles = "dust", count = { by = "drop", { 1, 26 }, { 40, 56 } }, throw = "ring", uneven = 0.25,
		speed = { by = "drop", { 1, 3 }, { 40, 7.5 } }, drag = 9, life = { 0.31, 0.50 }, size = { 0.13, 0.57 }, grows = 3.4,
		colour = { 0.62, 0.55, 0.46 }, alpha = { 0.20, 0.42 }, soft = 0.3 },
	{ particles = "grit", count = 44, speed = { 2, 5.5 }, gravity = 16, bounce = 0.3, life = 0.9, size = { 0.010, 0.030 } },
	{ shake = { by = "drop", { 1, 0.004 }, { 40, 0.16 } }, falls = 9, reach = 30 },
	{ sound = { "land_1.wav", "land_2.wav" }, volume = { by = "drop", { 1, 0.3 }, { 40, 1 } }, pitch = { 0.94, 1.06 } },
}
```

The file is a Lua table and nothing else: comments and sums such as `40 / 60` work, and there is nothing to call. `takes` lists the values that whoever starts the effect passes, each with its limits and the value it has if nobody says.

Every other entry is one thing that happens. Its first word says what: `mark`, `particles`, `shake` or `sound`. Two names work in all of them:

| Name | Meaning | If left out |
|---|---|---|
| `at` | Seconds after the start | 0 |
| `when` | Limits for values of `takes`, such as `{ drop = { 8, 250 } }`. The line only happens within them | Always |

A name that nobody knows, a number beyond its limits or a missing file is a mistake. It is told with the file and the line, and with the name that was probably meant.

<a id="curves"></a>
## Numbers that follow a value

| Written as | Means |
|---|---|
| `0.9` | This number |
| `{ 0.31, 0.50 }` | Each particle, or each time a sound plays, gets one between the two |
| `{ by = "drop", { 8, 0.74 }, { 40, 1.43 } }` | A curve: 0.74 at a drop of 8, 1.43 at 40, a straight line between, and the same beyond both ends |
| `{ by = "drop", { 1, { 2, 3 } }, { 40, { 5, 9 } } }` | A curve between pairs |
| `{ by = "age", { 0, 1 }, { 1, 0 } }` | Over the life of a particle, from 0 at its start to 1 at its end. For `grows`, `fading` and `colour` |

<a id="marks"></a>
## Marks

`mark = "crack"`: rays that run out from the middle, fork, and are bridged here and there by broken arcs. No two are alike, and the same seed gives the same one.

| Name | Meaning | If left out |
|---|---|---|
| `radius` | Metres to the end of the longest ray | Has to be there |
| `opens` | Seconds from the middle to the edge | 0.07 |
| `stays_within` | It stays while the camera is within so many metres. Once nobody looks from near enough, it fades and does not come back | 22 |
| `fades` | Seconds that it takes to go after that | 2.2 |
| `at_once` | With one more of this line, the oldest one fades | 4 |
| `rays`, `forks`, `arcs`, `rough` | How many rays, how often each forks, the share of gaps that are bridged, how much lines wander in radians | `{ 7, 11 }`, 1.4, 0.55, 0.5 |
| `width`, `widens` | Metres across at the middle, and how much more for each metre of the radius | 0.022, 0.017 |
| `colour`, `alpha`, `rim`, `rim_alpha` | The gash, and the light broken edge beside it | Black, 0.93, light grey, 0.35 |
| `reach` | How many metres the ground may lie above or below the plane of the mark | 0.6 |

<a id="particles"></a>
## Particles

`particles` names what they look like:

| Word | Looks like |
|---|---|
| `"dust"` | Ragged tufts in four shapes, turned at random |
| `"grit"` | Small broken stones that tumble. They fall if nothing else is said |
| `"glow"` | Round lights that add to what is behind them |
| `"leaf.png"` | A picture in the folder of the plugin |

| Name | Meaning | If left out |
|---|---|---|
| `count` or `rate` | This many at once, or this many a second. One of them has to be there | |
| `for` | Seconds that `rate` goes on | Until the effect is stopped |
| `life`, `size` | Seconds, and metres across | Have to be there |
| `throw` | `"ring"` along the ground to all sides, `"up"`, `"ahead"` along `way`, `"ball"` to all sides | `"up"` |
| `uneven`, `rise` | For a ring: how ragged its edge is, and the share of the speed that lifts it | 0.25, `{ 0.04, 0.32 }` |
| `aside` | For `"up"` and `"ahead"`: degrees to the side, at most | 40 and 12 |
| `starts`, `speed` | Metres from the middle, metres a second | 0 |
| `drag` | How fast air takes their speed. After 1/drag seconds a third is left | 0, grit 0.2 |
| `gravity` | Metres a second squared. Negative numbers rise | 0, grit 9.8 |
| `bounce` | The share of the speed that is kept when they hit something. Without it they fly through everything | |
| `swirl` | `{ size, strength }` of eddies in the air, in metres and metres a second squared | None |
| `grows` | How many times as large they are at the end, or a curve by `age` | 1 |
| `colour`, `alpha`, `fading` | Red, green and blue; how dense they are; how that changes with `age` | |
| `bright` | How many times as bright as `colour`. From 1 on brighter than white | 1 |
| `adds` | Adds light instead of covering | Only `"glow"` |
| `soft` | Metres over which they fade in front of a surface | 0.1, grit 0 |
| `streaks` | Stand along their way | false |
| `turning` | Turns, in radians a second | 0.6, grit 14 |

<a id="shake"></a>
## Shaking

`shake` is how far the camera is moved at first, in metres. `falls` says how fast it calms down: after 1/falls seconds a third is left. From the place to `reach` metres away it gets weaker, down to nothing. The view that a plugin sets and asks for stays as it is, and only the picture is moved.

<a id="sounds"></a>
## Sounds

`sound` is a file of the plugin or a list from which one is picked. `volume`, `pitch`, `near` and `far` are those of [`sound:play`](script-api.md). `loop = true` goes on until the effect is stopped, and then `volume` and `pitch` follow the values of the effect. With `when`, a loop begins and ends as the value goes in and out of its limits.

<a id="start"></a>
## Starting one

```lua
plugin.effect("effects/landing")                                       -- reads the file and its sounds, once, while loading
plugin.effect("effects/landing", { at = { x, y, z }, drop = 40, seed = 7 })

local coil = plugin.effect("effects/coil", { at = { x, y, z } })       -- lasts until it is stopped
coil:set("charge", 0.6)
coil:move(x, y, z)
coil:stop()
```

`up` is where the ground faces, straight up if left out, and `way` is for `throw = "ahead"`. The same `seed` gives the same effect. Without one, each is different, and a recording still plays again as it was.

<a id="saving"></a>
## Changing a file while the game runs

Half a second after it was saved, the next effect that starts uses the new file. The same goes for its sounds and pictures. If there is a mistake in it, the message names the line, and the version from before is used until that is put right.

<a id="numbers"></a>
## Trying numbers

Every number in a file has a name, and can be changed while the game runs without touching the file:

| Name | Is |
|---|---|
| `landing.effects/landing.dust.speed` | The plugin, the file, the line that begins with `particles = "dust"`, and the field |
| `….dust.life[2]` | The second number of `{ 0.31, 0.50 }` |
| `….crack.radius@40` | What a curve has at 40 |
| `….dust2.size` | A second line with `dust`. They are counted from the top |
| `….shake`, `….sound.volume` | Lines that begin with `shake` and `sound` |
| `….takes.drop.start` | A value that whoever starts the effect may leave out |

`Host::change` in Rust and the tool [`values`](ai-tools.md) for AI take these names. A number beyond the limits of its field counts as the nearest that is allowed. The next effect that starts uses it. Two numbers that belong together, such as the least and the most, have to fit, or neither is taken.

A recording knows what was tried and when, and plays again in the same way. Good numbers are written back into the file, exactly where the old ones stood: comments, spaces and everything else stay. Sums such as `40 / 60` are replaced as a whole.

<a id="how"></a>
## How it works

**Steps.** Particles, marks and shaking go on 60 times a second with the rest of the game, whatever the number of pictures. Between two steps a picture shows particles between their two places. What starts in a step is seen and heard with the first picture after it.

**The same every time.** All chance comes from one row of numbers that begins with the seed, and sines and powers come from [libm](https://github.com/rust-lang/compiler-builtins), not from the system. So every particle is in the same place in every step, to the last bit, on macOS with ARM and on Windows with x86.

**Bouncing.** Particles with `bounce` ask the scene for the first surface on their way, with the same question that plugins ask. What goes into the surface is turned around and shortened, what goes along it loses less, and slow ones come to rest.

**Marks.** The ground around the place is felt with 13 rays, and the plane that fits best carries the mark. The renderer then paints it onto every surface that lies within `reach` of the plane. So it follows steps and bumps without a triangle for each of them, and ends where the ground ends.

**Drawing.** Marks come first, then flames of the place, then triangles of plugins, then particles from far to near. All of them are [strokes](design.md) of the renderer: they read the depth of the scene, so dust fades where it meets the ground instead of ending in a line.

<a id="decisions"></a>
## Why it is built this way

| Decision | Instead of | Because |
|---|---|---|
| Particles are computed on the processor | On the graphics card | They ask the scene for what they hit, and they are the same to the last bit on every card. 2,000 of them take 0.07 ms in a step. Hundreds of thousands would need the card |
| Lines whose first word says what they do | A graph of nodes | A file reads from top to bottom, can be compared line by line, and an AI or a person can write it without a tool |
| A mark is painted from one plane | A mesh that is cut to the ground | Works on steps, slopes and props alike and costs no work when it starts. A mark cannot go around a corner of more than `reach` |
| Names that nobody knows are mistakes | Leaving them out | A misspelled name would look like a number that does nothing |
| The file from before goes on after a mistake | Stopping the effect | Whoever tunes saves often, sometimes with a line half written |
| Four shapes of tufts made by the engine | Pictures in the repository | Nothing to download and no licence to keep, and a plugin can bring its own |

Libraries: `libm` (MIT or Apache-2.0). The random numbers are SplitMix64 by Steele, Lea and Flood (2014), written anew here.

<a id="checks"></a>
## How it is checked

| Check | Limit |
|---|---|
| The example from 40 m, every particle in each of 60 steps, at 0, 1 and 3 pictures a step, on macOS and Windows | The same bits |
| What a plugin's effect draws at 15, 60 and 144 pictures a second | The same bits |
| Dust of the example | Gone after 0.51 s, and nothing new comes |
| 200 stones on a floor | Bounce, come to rest, and none is ever below it |
| A crack of 3.34 m | Open after 0.07 s, there after ten minutes, gone 2.2 s after somebody goes 22 m away |
| The example from 8, 40 and 250 m on flat ground, stairs, a slope and the edge of a platform, on both backends | Mean difference below 0.02 of 255 |
| Files of 1 MB with 80,000 lines, 160,000 points, 250,000 sounds or 40,000 values | Refused within 0.05 s, with a message of less than 400 letters |
| Validation layers of both backends | No message |

<a id="cost"></a>
## What it costs

Radeon RX 6500 XT with a Ryzen 5 5600, 1920 x 1080, release build.

| | Processor | Graphics card |
|---|---:|---:|
| 2,000 particles, half of them bouncing, and four cracks of 3.34 m: a step | 0.11 ms | |
| The same: a picture | 0.65 ms for the triangles | 0.96 ms Vulkan, 0.94 ms Direct3D 11 |
| 60,000 corners of cracks, trails and dust that are new in every picture, 1280 x 720 | 0.6 ms | 2.7 ms Vulkan, 2.5 ms Direct3D 11 |

At most 256 effects run at a time, with 10,000 particles and 64 marks between them. One file has at most 64 lines, 32 values and 32 points in a curve.

<a id="limits"></a>
## What is still being built

- [ ] Particles take the light around them: dust is dark at night, and casts a shadow.
- [ ] Pictures are painted onto the ground and onto walls, such as blood and scorch marks.
- [ ] An effect hangs on a bone and goes where it goes.
- [ ] Trails and lights are part of an effect, and so is slow motion.

Particles bounce off the scene and not off people. Dust and splinters are gone within a second or two, and
looking for people around each of ten thousand of them would cost more than drawing them.
