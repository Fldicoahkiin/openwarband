# Effects

[README](../README.md) · [Models, animation and effects](content.md) · [Plugins in Lua](script.md) · **Effects** · [Surfaces](surfaces.md) · [中文](zh-CN/effects.md)

An effect is a text file that says what happens when something hits the ground, burns or hums: cracks in the ground, particles, sounds and a shaking camera, each with the moment at which it begins. A plugin starts it with one call and passes a few numbers along, such as the height of a fall. Look at one first:

```sh
cargo run --release --bin openwarband-window -- examples/plugins/landing
```

A stone falls from 40 m, and E drops it again. Leave it running and change numbers in [`effects/landing.lua`](../examples/plugins/landing/effects/landing.lua). Once you save, the next landing uses them.

- [A file](#file)
- [Numbers that follow a value](#curves)
- [Marks](#marks)
- [Particles](#particles)
- [Shaking](#shake)
- [Sounds](#sounds)
- [Starting one](#start)
- [Changing a file while the game runs](#saving)
- [Trying numbers](#numbers)
- [Limits](#limits)

<a id="file"></a>
## A file

This is `landing.lua` in a simpler form:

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

The file is a Lua table. It can have comments and sums such as `40 / 60`, but no function calls. `takes` lists the values that can be passed when the effect starts. Each has these fields:

| Field | Meaning | If left out |
|---|---|---|
| `from`, `to` | The least and the most. A number beyond them counts as the nearest one within | They are needed |
| `start` | What it is if nobody passes it | The same as `from` |
| `unit` | A unit for people | |

You choose the names of the values, except for `by`, `age`, `at`, `up`, `way` and `seed`.

Every other entry is one thing that happens. One of `mark`, `particles`, `shake` and `sound` says what it is, and an entry has only one of them. These two fields work in all of them:

| Name | Meaning | If left out |
|---|---|---|
| `at` | Seconds after the start, 0 to 60 | 0 |
| `when` | Limits for values of `takes`, such as `{ drop = { 8, 250 } }`. The line only happens within them | Always |

Paths of sounds and pictures begin at the folder of the plugin, wherever the file of the effect lies. A name that nobody knows, a number beyond its limits or a missing file is a mistake. The message has the file and the line, and the name that you probably meant.

- [ ] Trails, lights, changes to the whole picture and slow motion are part of an effect. A trail hangs on a bone, and its shape, its width and how torn it is can be set

<a id="curves"></a>
## Numbers that follow a value

| Written as | Means | For |
|---|---|---|
| `0.9` | This number | Everything |
| `{ 0.31, 0.50 }` | Each particle, or each time a sound plays, gets one between the two. The smaller one comes first | `starts`, `speed`, `life`, `size`, `alpha`, `rise`, `rays`, `pitch` |
| `{ by = "drop", { 8, 0.74 }, { 40, 1.43 } }` | A curve: 0.74 at a drop of 8, 1.43 at 40, a straight line between, and the same beyond both ends | `count`, `rate`, `starts`, `speed`, `life`, `size`, `alpha`, `colour`, `radius`, `shake`, `volume`, `pitch` |
| `{ by = "drop", { 1, { 2, 3 } }, { 40, { 5, 9 } } }` | A curve between pairs | `starts`, `speed`, `life`, `size`, `alpha`, `pitch` |
| `{ by = "age", { 0, 1 }, { 1, 0 } }` | Over the life of a particle, from 0 at its start to 1 at its end | `grows`, `fading`, `colour` |

For `alpha` and `colour`, this goes for particles. Those of a mark are plain numbers, and so are all fields that the table does not name. The points of a curve go from small to large, and there are at most 32.

<a id="marks"></a>
## Marks

`mark = "crack"` makes rays that run out from the middle, fork, and are bridged here and there by broken arcs. No two are alike, and the same seed gives the same one.

The engine takes the plane that fits the ground around the place best, and paints the mark onto every surface within `reach` of it. So a mark follows stairs and slopes, and ends where the ground ends.

| Name | Meaning | Limits | If left out |
|---|---|---|---|
| `radius` | Metres to the end of the longest ray | 0 to 20 | It is needed |
| `opens` | Seconds from the middle to the edge | 0 to 10 | 0.07 |
| `stays_within` | It stays while the camera is within so many metres. Once nobody looks from near enough, it fades and does not come back | 0 to 1000 | 22 |
| `fades` | Seconds that it takes to go after that | 0 to 60 | 2.2 |
| `at_once` | How many of this line stay at a time. With one more, the oldest fades | 1 to 16 | 4 |
| `rays` | How many rays | 1 to 24 | `{ 7, 11 }` |
| `forks` | How often each ray forks, on average | 0 to 4 | 1.4 |
| `arcs` | The share of gaps between rays that are bridged | 0 to 1 | 0.55 |
| `rough` | How much lines wander, in radians | 0 to 1.5 | 0.5 |
| `width` | Metres across at the middle | 0 to 1 | 0.022 |
| `widens` | How many metres wider it is for each metre of the radius | 0 to 0.2 | 0.017 |
| `colour`, `alpha` | Colour and density of the gash | 0 to 1 | Nearly black, 0.93 |
| `rim`, `rim_alpha` | The light broken edge beside it | 0 to 1 | Light grey, 0.35 |
| `reach` | How many metres the ground may lie above or below the plane of the mark | 0.05 to 5 | 0.6 |

- [ ] Pictures are painted onto the ground and onto walls, such as blood and scorch marks

<a id="particles"></a>
## Particles

`particles` names what they look like:

| Word | Looks like |
|---|---|
| `"dust"` | Ragged tufts in four shapes, turned at random |
| `"grit"` | Small broken stones that tumble and fall |
| `"glow"` | Round lights that add to what is behind them |
| `"leaf.png"` | A PNG picture in the folder of the plugin |

| Name | Meaning | Limits | If left out |
|---|---|---|---|
| `count` | How many at once. Either this or `rate` is needed, and not both | 0 to 2000 | |
| `rate` | How many a second | 0 to 5000 | |
| `for` | Seconds that `rate` goes on | 0 to 600 | Until the effect is stopped |
| `life` | Seconds that each one lives | 0.02 to 60 | It is needed |
| `size` | Metres across | 0 to 50 | It is needed |
| `throw` | `"ring"` along the ground to all sides, `"up"`, `"ahead"` along `way`, `"ball"` to all sides | | `"up"` |
| `uneven` | Only for `"ring"`: how ragged its edge is | 0 to 1 | 0.25 |
| `rise` | Only for `"ring"`: the share of the speed that lifts them | 0 to 4 | `{ 0.04, 0.32 }` |
| `aside` | Only for `"up"` and `"ahead"`: degrees to the side, at most | 0 to 180 | 40 and 12 |
| `starts` | Metres from the middle | 0 to 100 | 0 |
| `speed` | Metres a second | 0 to 200 | 0 |
| `drag` | How fast air takes their speed. After 1/drag seconds a third is left | 0 to 60 | 0, grit 0.2 |
| `gravity` | Metres a second squared. With negative numbers they rise | -100 to 100 | 0, grit 9.8 |
| `bounce` | The share of the speed that is kept when they hit the scene | 0 to 0.95 | They fly through everything |
| `swirl` | `{ size, strength }` of eddies in the air, in metres and metres a second squared | 0.01 to 100, 0 to 200 | None |
| `grows` | How many times as large they are at the end, or a curve by `age` | 0 to 100 | 1 |
| `colour` | Red, green and blue, as in a paint program | 0 to 1 | White, grit a brownish grey |
| `alpha` | How dense they are | 0 to 1 | 1 |
| `fading` | How the density changes with `age`. It is multiplied with `alpha` | 0 to 1 | They fade slowly, grit only in the last fifth of its life |
| `bright` | How many times as bright as `colour`. Above 1 they are brighter than white | 0 to 100 | 1 |
| `adds` | `true` adds light, `false` covers what is behind | | `true` for `"glow"`, `false` for the others |
| `soft` | Metres over which they fade in front of a surface, so that no hard edge shows on the ground | 0 to 20 | 0.1, grit 0 |
| `streaks` | With `true` they stand along their way | | `false` |
| `turning` | Turns, in radians a second | 0 to 100 | 0.6, grit 14 |

Particles take 60 steps a second, whatever the number of pictures. They bounce off the scene and not off people. Marks are drawn first, then flames of the scene, then triangles that plugins draw, and then particles from far to near.

- [ ] Particles take the light around them: dust is dark at night, and casts a shadow

<a id="shake"></a>
## Shaking

| Name | Meaning | Limits | If left out |
|---|---|---|---|
| `shake` | Metres that the camera moves at first | 0 to 2 | It is needed |
| `falls` | How fast it calms down. After 1/falls seconds a third is left | 0.1 to 100 | 9 |
| `reach` | It gets weaker with the distance, and at so many metres nothing is left | 0.1 to 1000 | 30 |

Only the picture moves. The view that a plugin sets and asks for stays as it is.

<a id="sounds"></a>
## Sounds

| Name | Meaning | Limits | If left out |
|---|---|---|---|
| `sound` | A file, or a list from which one is picked each time. WAV, OGG Vorbis, MP3 and FLAC are read | At most 32 | It is needed |
| `volume` | 1 is as loud as in the file | 0 to 4 | 1 |
| `pitch` | 1 is as in the file, 2 an octave higher and twice as fast | 0.1 to 8 | 1 |
| `loop` | With `true` it goes on until the effect is stopped | | `false` |
| `near` | Metres up to which it has its full volume. Twice as far away it has half of it | 0.01 to 1000 | 2 |
| `far` | Metres from which on it cannot be heard | 0.02 to 10000 | 120 |

`volume` and `pitch` of a loop follow the values of the effect. With `when`, a loop begins and ends as the value goes in and out of its limits. For a sound on its own, there is [`plugin.sound`](script.md#effects).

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

`up` is where the ground faces, straight up if left out, and `way` is for `throw = "ahead"`. The same `seed` gives the same effect, on every system. Without one, each is different, and a recording still plays again as it was. The [reference](script-api.md#plugin-effect) has the functions one by one.

- [ ] An effect hangs on a bone and goes where it goes

<a id="saving"></a>
## Changing a file while the game runs

Half a second after it was saved, the next effect that starts uses the new file. The same goes for its sounds and pictures. If there is a mistake in it, the message names the line, and the version from before is used until that is put right.

<a id="numbers"></a>
## Trying numbers

Every number in a file has a name, and can be changed while the game runs without touching the file. An AI does so with the tool [`values`](ai-tools.md#values):

| Name | Is |
|---|---|
| `landing.effects/landing.dust.speed` | The plugin, the file, the line that begins with `particles = "dust"`, and the field |
| `….dust.life[2]` | The second number of `{ 0.31, 0.50 }` |
| `….crack.radius@40` | What a curve has at 40 |
| `….dust2.size` | A second line with `dust`. They are counted from the top |
| `….shake`, `….sound.volume` | Lines that begin with `shake` and `sound` |
| `….takes.drop.start` | A value that whoever starts the effect may leave out |

A number beyond the limits of its field counts as the nearest that is allowed. The next effect that starts uses it. Two numbers that belong together, such as the least and the most, have to fit, or neither is taken. A recording knows what was tried and when, and plays again in the same way.

When good numbers are written back into the file, they go exactly where the old ones stood. Comments, spaces and everything else stay. Sums such as `40 / 60` are replaced as a whole.

<a id="limits"></a>
## Limits

At most 256 effects run at a time, with 10,000 particles and 64 marks between them. Beyond that, a new effect does not start, further particles do not appear, and the oldest mark goes. It is a mistake if the largest `rate` times the longest `life` is more than 10,000.

A file has at most 1 MB, 64 lines and 32 values, and a plugin uses at most 200 files of effects. A picture for particles has at most 32 MB and 4096 points along a side.

2,000 particles, half of them bouncing, and four cracks of 3.34 m take 0.11 ms of a Ryzen 5 5600 in each step. A picture of 1920 × 1080 with them takes 0.65 ms of the processor and less than 1 ms of a Radeon RX 6500 XT.
