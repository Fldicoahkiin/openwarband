# Plugins in Lua

[README](../README.md) · [Design](design.md) · [Roadmap](roadmap.md) · [Models, animation and effects](content.md) · **Plugins in Lua** · [All functions](script-api.md) · [Provenance](provenance.md) · [中文](zh-CN/script.md)

A plugin is a folder with Lua files. The engine calls it 60 times a second to decide what happens and once before each picture for what is only looked at. It gives the bones of its figures, asks the scene for ground and walls, and points the camera.

- [A small plugin](#first)
- [Folder and manifest](#folder)
- [Steps and pictures](#steps)
- [Keys, mouse and gamepad](#events)
- [Figures](#model)
- [People](#people)
- [Between two steps](#between)
- [Ground and walls](#scene)
- [Camera](#camera)
- [Triangles](#triangles)
- [Effects and sounds](#effects)
- [What Lua has](#lua)
- [Code that runs fast](#fast)
- [Settings, other plugins, saved games](#others)
- [The module](#module)
- [Rules](#rules)
- [Mistakes](#mistakes)
- [Run it](#run)
- [The same result every time](#same)
- [Why it is built this way](#decisions)
- [What comes next](#next)

[All functions](script-api.md) lists every function with its arguments.

<a id="first"></a>
## A small plugin

`plugins/pillar/main.lua`:

```lua
local model = {
	bones = { { name = "pillar", at = { 0, 0, 0 } } },
	parts = { { bone = "pillar", two_sided = true, corners = {
		-- place, normal, colour: three corners make a triangle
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

It stands on the ground five metres ahead and turns once in about six seconds. [`examples/plugins/blockman`](../examples/plugins/blockman/main.lua) is a man of blocks who walks and jumps like the people of the original, in 100 lines.

<a id="folder"></a>
## Folder and manifest

```text
plugins/
  plugins.txt          which plugins are on, and their order
  pillar/
    plugin.lua         the manifest, may be missing
    main.lua           runs once when the plugin is loaded
    changes.lua        changes the data of the module, may be missing
    remaster/          models and textures in place of the original's, may be missing
```

A plugin with a folder [`remaster`](remaster.md) needs neither of the two files.

The format is the one of [warband-plugin-loader](https://github.com/Fldicoahkiin/warband-plugin-loader). `plugin.lua` returns a table, and every field may be left out:

| Field | Meaning |
|---|---|
| `id` | The name of the folder: lower case letters, digits, `_` and `-` |
| `name`, `description` | A text, or `{ zh = "…", en = "…" }` |
| `version` | Numbers with dots, such as `"1.2"` |
| `openwarband` | The versions of this engine it needs, such as `">=0.1 <2"` |
| `wse2` | The same for WSE2. A plugin with `wse2` and without `openwarband` is not loaded here |
| `modules` | Modules it is for. All if left out |
| `requires` | Plugins it needs: `{ "creatures" }` or `{ creatures = ">=1.0" }` |
| `conflicts` | Plugins it does not go together with |
| `before`, `after` | Order only. The others need not be there |
| `settings` | What the player can change, see [below](#others) |
| `main` | The file that runs, `main.lua` if left out |
| `vital` | `true` keeps it running however often it fails |
| `native` | Plugins with a library of their own are not loaded here |

Plugins load after what they need, and otherwise in the order of `plugins.txt`: `+ name` is on, `- name` is off, and what is not listed comes last by name. While a module is played, the file of the [setup](plugins.md#setups) counts.

A plugin with a `changes.lua` changes items, troops, scripts and the other tables of a module without any code, see [Plugins that change a module](plugins.md). It has the same manifest and the same order as those with code, and either kind can need the other.

<a id="steps"></a>
## Steps and pictures

```lua
plugin.on_step(function(step) end)     -- 60 times a second
plugin.on_frame(function(frame) end)   -- after the steps, before they are shown
```

The game and the pictures each have a thread. That of the game runs the steps that are due, calls `on_frame`, and hands over how everything is at that moment. That of the pictures does not wait for the next step: it makes pictures between the last two moments as time goes by, as many a second as the graphics card and the screen allow.

Usually it is one step at a time. A computer that cannot keep up runs two at a time, and what it is behind by more than six steps is let go: the game slows down instead of falling further behind.

`step.time` is the moment at which the step **ends**, in seconds: 1/60 in the first step. What a step gives, such as bones, holds for that moment.

`frame.time` is the moment that is handed over. In a window that is the moment of the last step, and `frame.part` is 1. Pictures that are made without a window at a rate of their own can lie between the step before the last and the last, and `frame.part` says where: 0 is the step before, 1 is the last step.

What decides the course of the game belongs into `on_step`. Trails, sparks and a shaking camera belong into `on_frame`.

<a id="events"></a>
## Keys, mouse and gamepad

`step.events` lists what happened during the step, in order:

```lua
{ key = "space", down = true, at = 0.0042 }                -- at: seconds since the step began
{ key = "space", down = false, at = 0.0082 }
{ key = "mouse", x = 12, y = -3, at = 0.0101 }             -- the mouse, to the right and down
{ key = "w", down = false, lost = true, at = 0.0120 }      -- the window lost the keyboard
```

- While a menu, a dialog or a presentation is open, `pointer` says where the pointer is: `x` from 0 to 1000 to the right, and `y` from 0 to 750 upwards. `letter` has a letter that was typed as `x`, by its number in Unicode. `window` has the width and height of the window.
- A tap that is shorter than a step still has both events.
- `lost` marks keys that the player did not let go: the window lost the keyboard, or a menu opened. A charged blow should then be dropped and not thrown.
- A held key is one event and does not repeat.
- Keys are named after their place on an American keyboard, whatever the layout.

| | Names |
|---|---|
| Keys | `a` to `z`, `0` to `9`, `f1` to `f12`, `space`, `enter`, `escape`, `tab`, `backspace`, `insert`, `delete`, `home`, `end`, `page_up`, `page_down`, `left`, `right`, `up`, `down`, `caps_lock` |
| | `left_shift`, `right_shift`, and the same with `ctrl`, `alt` and `meta` |
| | `minus`, `equals`, `left_bracket`, `right_bracket`, `backslash`, `semicolon`, `quote`, `backquote`, `comma`, `period`, `slash` |
| Number pad | `num_0` to `num_9`, `num_add`, `num_subtract`, `num_multiply`, `num_divide`, `num_decimal`, `num_enter` |
| Mouse | `mouse_left`, `mouse_right`, `mouse_middle`, `mouse_4`, `mouse_5` |
| Gamepad | `pad_a`, `pad_b`, `pad_x`, `pad_y`, `pad_up`, `pad_down`, `pad_left`, `pad_right`, `pad_back`, `pad_start`, `pad_guide`, `pad_left_shoulder`, `pad_right_shoulder`, `pad_left_trigger`, `pad_right_trigger`, `pad_left_thumb`, `pad_right_thumb` |

These have `x` and `y` in place of `down`:

| Name | `x` and `y` |
|---|---|
| `mouse` | How far the mouse moved to the right and down, in counts of its sensor. The speed of the pointer does not change it |
| `wheel` | Notches to the right and up |
| `stick_left`, `stick_right` | Where the stick is, from -1 to 1 to the right and up |
| `trigger_left`, `trigger_right` | How far it is pressed, `x` from 0 to 1 |

**Turning the view with the mouse.** Add up the events in `on_step`:

```lua
plugin.on_step(function(step)
	for _, event in ipairs(step.events) do
		if event.key == "mouse" then yaw = yaw - event.x * 0.0022 end
	end
	-- "forward" is now the same direction at any number of pictures
end)
```

`frame.mouse` has the movement since the picture before. How it is split up depends on the number of pictures, so whatever is worked out from it does too. It is for things that do not change the course of the game, such as a camera for looking only. A figure that walks where a view from `frame.mouse` points takes another path at another number of pictures.

<a id="model"></a>
## Figures

```lua
local body = plugin.body("character/hero.glb")
body.bones.head        -- the number of a bone, counted from 1
body.names[1]          -- and back
body.rest[1]           -- { x, y, z }: where the bone starts while the model is at rest
body:pose(values, cut)
body:remove()
```

The file may have any [format](content.md#formats) that the engine reads. Bones are the joints that the meshes are tied to.

`values` has ten numbers for each bone in the order of their numbers: place `x y z`, turn `x y z w`, size `x y z`. It is a plain list, or an array of [`ffi`](#ffi), where the first number of bone `i` has the index `(i - 1) * 10`.

- Everything is in the world. Nothing is handed down from bone to bone, not even the size.
- **Turn and size are counted from the model at rest**, as it stands at the origin and faces +Y. A bone at its place of `body.rest` with the turn `0 0 0 1` and the size `1 1 1` looks as in the file. The axes that a file gives its bones play no part.
- Turns need not have the length 1.
- A step without `pose` leaves the figure where it is. Of several calls in one step, the last counts.
- The figure shows from its first pose on.

Figures of one file share it, so forty of them are read and uploaded once.

A model can also be a table:

```lua
{
	bones = { { name = "hips", at = { 0, 0, 1 } } },   -- where they start at rest
	parts = { {
		corners = { … },          -- place x y z, normal x y z, colour r g b from 0 to 1
		bone = "hips",            -- a name or a number, 1 if left out
		weights = { … },          -- in place of bone: for each corner four numbers of bones, then four shares
		color = { 1, 1, 1 },      -- linear, multiplied with that of the corners, may exceed 1
		material = "cloth",       -- a name for `set_surface`
		roughness = 0.8, reflectance = 0.04, glows = false, two_sided = false,
	} },
}
```

Three corners make a triangle, counter-clockwise seen from the front. Bodies made from the same table share it.

`body:set_surface("surfaces/ember", "cloth")` gives a material a surface that you have written, and `body:set("charge", 0.8)` changes a value of it for this figure alone, see [Surfaces](surfaces.md).

`plugin.scene.add_model(path, x, y, z, yaw)` puts up a model that stands still. It is only drawn. What stops people is added with [`add_shape`](#scene), and [`surface`](#scene) then tells the material and the colour of the model.

<a id="people"></a>
## People

`plugin.body` shows a figure whose bones the plugin gives in every step. `plugin.person` puts somebody there who moves by himself, as a [graph of movements](motion.md) says: the plugin only tells him where to go and what happens to him.

```lua
local man = plugin.person("man.lua", 0, 6, 0, math.pi)     -- the graph, where he stands and where he looks
local hero = plugin.target(0, 0, 0, 0.35, 1.8)              -- something else that he can hit

plugin.on_step(function(step)
	local x, y, z, yaw = man:place()
	local far = math.sqrt(x * x + y * y)
	man:face(math.atan2(x, -y))
	man:set("speed", far > 1.8 and 1.4 or 0)
	if far < 1.9 and man:can("attack") then man:send("attack") end
end)

plugin.on_hit(function(who, other, hit)
	if other == hero then plugin.log("hit with %s at %.1f m/s", hit.with, hit.speed) end
end)
```

[`examples/plugins/brawl`](../examples/plugins/brawl/main.lua) is a whole fight in 150 lines, with a man that you play. It needs no files of the game.

**What he does** is up to the graph. `person:set` changes the values that it takes, such as `speed`, and `person:send` sends the events that its rules wait for. `person:state` tells what he does at the moment, and `person:can` whether an event would do something now, for example whether the next strike can follow.

**A blow** is an event with more to say:

```lua
who:send("struck", {
	x = hit.x, y = hit.y, z = hit.z,   -- where it lands
	dx = 0, dy = 1,                    -- which way it pushes
	push = 7, lift = 1,                -- metres over the ground, metres up
	hold = 0.05,                       -- seconds for which he stops
	blow = hit.blow,                   -- the same number is felt only once
})
```

**Who hits whom** is what the engine finds out, from the shape of the weapon and of the bodies. `plugin.on_hit` hears of it before the next `on_step`. What comes of a blow, such as a push, a stop or harm, is up to the plugin. If `hit.bone` is that of a shield or a weapon, the blow was caught.

**Who flies into what** tells `plugin.on_bump`: people, targets, walls and the ground. `bump.by` is whoever has thrown him, also after one has knocked over the next, so that everybody who falls counts for the one who began it.

```lua
plugin.on_bump(function(who, other, bump)
	if other then
		hurt(other, bump.push * 5, bump.by)
	elseif bump.nz < 0.5 then                      -- a wall
		hurt(who, bump.speed * 4, bump.by)
	elseif bump.speed > 9 then                     -- the ground, from more than four metres up
		hurt(who, (bump.speed - 9) * 10, bump.by)
	end
end)
```

Every throw ends on the ground, and that is told as well if it is faster than 3 m/s, as fast as after a fall from half a metre. If somebody who is no `person` strikes, the blow says who: `who:send("struck", { push = 8, by = hero })`.

**Whom something hits** that is no person, such as the claws of a hero whose bones the plugin gives, tells `plugin.scene.people`: a ball that goes along a line, and everybody whom it touches. `plugin.target` is the other way round: it lets people hit that hero.

- A person is always the same object, whether it comes from `plugin.person`, `on_hit` or `scene.people`, and in every plugin. `==` compares two, and a table can have something for each: `health[who] = 100`. Every plugin can also write into the person itself, such as `who.life = 100`, and the others see it. The names of the engine, such as `send` or `bones`, are taken.
- People of all plugins are in the same world and can hit each other. Those of a plugin go when it is loaded again.
- `man:place()` gives four numbers, and `state`, `bone`, `get_pose` and `scene.people` fill a table that they are given. With hundreds of people that leaves no garbage behind.
- Saving the graph while the game runs changes everybody who follows it, and the plugin goes on. Saving the model loads the plugin again.
- People walk through each other and through targets, so a plugin gives each one a place of his own. Nobody walks through a wall.

<a id="between"></a>
## Between two steps

Pictures come at other moments than steps. The engine shows each bone `part` of the way from where it was at the end of the step before (`a`) to where it is at the end of this step (`b`). A script that puts something onto a body does the same sum, and this will not change:

```lua
-- place and size: a straight line
x = a.x + (b.x - a.x) * part

-- turn: from whichever sign of a is nearer to b, a straight line between the four numbers, then
-- back to length 1
local sign = a.x * b.x + a.y * b.y + a.z * b.z + a.w * b.w < 0 and -1 or 1
local qx = a.x * sign + (b.x - a.x * sign) * part   -- and the same for y, z and w
local length = math.sqrt(qx * qx + qy * qy + qz * qz + qw * qw)
qx, qy, qz, qw = qx / length, qy / length, qz / length, qw / length
```

`body:pose(values, true)` says that the figure did not move there but appears there. All pictures of that step show it at `b`, and nothing in the picture is smeared along the way. Without a `pose` in the last step, the figure stands still at `b`.

The engine uses numbers of 32 bits here.

<a id="scene"></a>
## Ground and walls

```lua
local scene = plugin.scene
scene.walk(x, y, z, radius, height, dx, dy, dz)   --> { x, y, z, ground, wall, nx, ny, nz }
scene.ground(x, y, z, reach)                      --> { z, nx, ny, nz, material } or nil
scene.surface(x, y, z, reach)                     --> { z, soil, surface, r, g, b } or nil
scene.sweep(x, y, z, radius, height, dx, dy, dz)  --> { share, x, y, z, nx, ny, nz, material, inside } or nil
scene.ray(x, y, z, dx, dy, dz, reach)             --> { distance, x, y, z, nx, ny, nz, material } or nil
scene.entry(number)                               --> { x, y, z, yaw } or nil
local shape = scene.add_shape(corners, material)  -- nine numbers for a triangle
shape:remove()
```

- **`walk`** is for whoever goes on two feet: it slides along walls and edges, goes up and down steps and slopes, stays on the ground, and goes nowhere where its head has no room. With a radius of 0.3 and a height of 1.75, like a person of the original, it gets up steps of 52 cm and slopes of 66 degrees. `dz` above 0 is a jump; otherwise it says how far to fall where there is no ground.
- **`ground`** looks down from `z`. A surface up to a millimetre above it still counts.
- **`surface`** looks for the same place and says what is to be seen there, so that dust and splinters fit it: `soil` is the kind of ground that is painted there, `surface` the material, and `r`, `g`, `b` its colour without any light. On a model of [`add_model`](#model) they are those of the model. This takes some 30 microseconds, as long as dozens of calls of `ground`. So ask for the height as often as you like, and for the looks at the moment when a foot or a blow lands. `reach` is 1 if it is left out.
- **Nothing below**: `ground` with a long reach gives nil where there is no surface at any depth. Whoever is in the air there falls out of the scene and would fall for ever, so bring them back:

  ```lua
  if scene.ground(x, y, z, 10000) then
      if on_the_ground then last = { x, y, z } end
  elseif last then
      x, y, z = last[1], last[2], last[3]
  end
  ```

- **`sweep`** moves an upright capsule. `x y z` is its lowest point and `height` its whole height. If the height is twice the radius, or less, it is a ball. `share` is the part of the way that is free, and `x y z` the place that is touched.
- **Touching from the start**: going along the surface, or away from it, is free. Going into it gives a `share` of 0.
- **Inside something from the start**: `share` is 0 whatever the direction, and `inside = { nx, ny, nz, depth }` leads out. In a corner it leads off all the walls.
- Both sides of a triangle count.
- However fast the capsule is, it passes through nothing.
- **`entry`** is where a scene of the game says that people start. Some of these points hang up to 0.7 m above the floor, so look for it with `ground`.
- It may sink a tenth of a millimetre into a surface before it is stopped. The seams of a floor would catch it otherwise.

`material`, and what `walk` calls `ground` and `wall`, is the name that a script gave to its shape. In a scene of the game it is the kind of ground that is painted there, or the name of the prop, plant or room, such as `spr_village_house_a`. `edge` is where the player's way ends.

With `sweep`, to slide along a wall, go `share` of the way, take from the rest what points into the normal, and ask again. In a corner that is needed twice.

<a id="camera"></a>
## Camera

```lua
local view = plugin.view()        --> { x, y, z, yaw, pitch, fov }
plugin.set_view(view)
plugin.set_view(nil)              -- the engine takes over again
```

All angles are radians. `yaw` 0 looks towards +Y and grows to the left, `pitch` 0 is level and grows upwards, and `fov` reaches from the lower to the upper edge of the picture.

For the pictures in between, views are joined like bones. One that moves by more than 6 metres or turns by more than 60 degrees is a cut, and nothing is shown in between.

In `on_step`, `plugin.view()` gives the view that the step before has set. If it set none, it gives the last one from `on_frame`.

While no script sets a view, the engine's own camera follows the first body and turns with the mouse.

<a id="triangles"></a>
## Triangles

```lua
local shapes = plugin.shapes()
plugin.on_frame(function(frame)
	shapes:triangles(vertices, { blend = "mix" })   -- x y z r g b a for each corner
end)
```

They are shown until the next `on_frame`. What is to stay after that has to be given again, so they belong into `on_frame`. They are drawn in the order in which they are given. Colours are as in a paint program, alpha is a share, all from 0 to 1. One `shapes` holds up to 250,000 corners.

| `blend` | What it does | Option |
|---|---|---|
| `"mix"` | Covers what is behind it by alpha | `soft`: metres over which it fades in front of a surface, so that dust has no hard edge on the ground. 0.1 if left out, 0 for a sharp edge |
| `"add"` | Adds light to what is behind it | `soft` |
| `"mark"` | Is painted onto the ground: down a step, up a slope, and nowhere in the air | `reach`: metres to either side of the triangle within which surfaces are painted. 1 if left out |

A mark fades over the last third of its reach. On walls it ends 18 to 28 cm from the triangle, which covers the front of a step and leaves out a wall beside a crack. What does not face the triangle, such as the lower side of a table, takes nothing. Bodies are left alone: marks do not paint them, and nothing fades in front of them.

<a id="effects"></a>
## Effects and sounds

```lua
plugin.effect("effects/landing", { at = { x, y, z }, drop = 40 })                -- dust, cracks, a thump, as the file says

local steps = plugin.sound({ "sounds/step_1.ogg", "sounds/step_2.ogg" })
steps:play({ at = { x, y, z }, volume = 0.6, pitch = { 0.94, 1.06 } })           -- one of them, never quite the same

local hum = plugin.sound("sounds/hum.ogg"):play({ body = body, bone = "right hand", loop = true })
hum:set({ volume = charge, pitch = 1 + charge / 2 })
hum:stop(0.3)
```

What belongs together goes into the file of an effect, where its numbers can be changed while the game runs: see [Effects](effects.md). `plugin.sound` is for a sound alone. WAV, OGG Vorbis, MP3 and FLAC are read.

A sound starts with the picture that shows its step. From there to the loudspeaker it takes about 37 ms with Windows' own mixer. Sounds that have a place get quieter with the distance and come from their side; one on a bone goes where the bone goes. Without a sound card, or while headphones are pulled out, the game goes on in the same way. `--mute` turns sounds off, and `--headless 5 --tape out.wav` writes down what would be heard.

<a id="lua"></a>
## What Lua has

LuaJIT 2.1, with the language of Lua 5.1. Each plugin has globals and copies of the libraries of its own, so none can break another's.

| | |
|---|---|
| As usual | `string` (without `dump`), `table`, `math`, `bit`, `coroutine`, `pcall`, `setmetatable`, `load` (text only) and the rest of the basic functions |
| `require`, `dofile`, `loadfile`, `io.open`, `io.lines` | Only files in the folder of the plugin, and only for reading. Links are not followed. `require("core.input")` is `core/input.lua` or `core/input/init.lua` |
| `math.random` | The same numbers every time. Steps and pictures have their own, so the number of pictures does not disturb the steps |
| `os` | `time`, `date`, `clock`, `difftime` |
| `debug` | `traceback` |
| `print` | Writes to the log |
| Not there | `getfenv`, `setfenv`, `newproxy`, `package.loadlib`, `io.write` to files, `os.execute`, the rest of `debug` and `jit` |

**The order of `pairs` is not fixed.** It differs from one run to the next, even with the same keys. Where the order matters, for example because something random happens in the loop, go through a list, or sort the keys first.

<a id="ffi"></a>
**`ffi`** has arrays of numbers and nothing else:

```lua
local ffi = require("ffi")
local values = ffi.new("float[?]", 890)       -- or "float[890]", with a table or numbers to begin with
values[0] = 1.5                               -- counted from 0
```

| | |
|---|---|
| Types | `float`, `double`, `int8_t`, `uint8_t`, `int16_t`, `uint16_t`, `int32_t`, `uint32_t`, as `[?]` or `[number]` |
| Functions | `new`, `typeof`, `istype`, `sizeof`, `fill`, `copy` from an array or a text, `string` |
| Not there | `cdef`, `cast`, `C`, `load`, `metatype`, structures and pointers |

An index outside the array is an error at that line. An array has its elements and nothing else, so `#values` does not work; `ffi.sizeof(values)` is its length in bytes. Wherever a function takes a list of numbers, it takes such an array too, and is a little faster with it.

<a id="fast"></a>
## Code that runs fast

LuaJIT turns code that runs often into machine code. The first runs are slow, and so is the moment in which it compiles; after that a step costs little. What makes single steps slow is nearly always one of these:

| | Do | Instead of |
|---|---|---|
| **Functions** | Write them once, at the top of the file, and pass what they need | `local function turn() … end` inside something that runs in every step. LuaJIT gives up on code that makes functions, tries again later, and that takes time in the middle of the play |
| **Tables for pictures** | Keep one and fill it again. What is left over at the end is set to nil | A new list for every picture. The collector has to clear thousands of numbers away, which takes 2 to 4 ms at a time |
| **What happens rarely** | Play it a few dozen times while loading, for nobody and without drawing: a blow, a landing, a crack in the ground | Letting it compile when the player does it for the first time |

A large plugin that moves a figure of 89 bones was measured before and after it was changed in these ways, with the same input for 14 seconds. In 99 of 100 steps it had needed up to 0.35 to 0.65 ms, and then 0.26 to 0.40; before a picture up to 0.59 to 1.21 ms, and then 0.36 to 0.52.

### Finding out what is slow

`openwarband-window` prints it for each plugin at the end, with `--headless` too:

```text
my_mod in a step: 0.052 ms, 99 of 100 within 0.269
    in all: compiled 180, gave up 165, threw all away 0
    1.01 ms in step 205, 0 of them on the processor: compiled 0, gave up 1 at solve.lua:195, threw all away 0
    64.31 ms in step 3417, 16 of them on the processor: compiled 0, gave up 0, threw all away 0
```

- Slow and only a small part **on the processor**: other programs were in the way, and not the plugin. Windows counts this in pieces of 16 ms, so 0 or 16 says nothing about a step of a few milliseconds.
- **Compiled** in a step that is slow: warm it up while loading.
- **Gave up** again and again: look at the line. It makes a function, or calls something that cannot be compiled.
- Slow and **nothing compiled**: most likely the collector. Look for tables that are made anew.
- **Threw all away**: there was no more room for compiled code. The engine has [room for 20,000 pieces](#decisions), so this should not happen.

For a part of your own code, take the time yourself:

```lua
local start = plugin.stopwatch()
solve(bones)
plugin.log("%.3f ms", (plugin.stopwatch() - start) * 1000)
```

`plugin.stopwatch()` is for measuring only. If the game depends on it in any way, the same recording plays differently every time. `os.clock` is too coarse for this: on Windows it moves on by whole milliseconds.

<a id="others"></a>
## Settings, other plugins, saved games

```lua
settings = {
	speed = { order = 1, name = { zh = "速度", en = "Speed" }, default = 1.5, min = 0.5, max = 3, step = 0.25 },
	mode = { order = 2, default = "slow", choices = { "slow", "fast" }, labels = { "Slow", "Fast" } },
	loud = { order = 3, default = false },
}
```

`plugin.settings.speed` is the present value. `plugin.on_setting = function(key, value) … end` is called after a change.

`plugin.provide(interface)` offers something to others, and `plugin.use(id)` gets it, or nil. A plugin that keeps a function of another one wraps it with `plugin.callback(f)` first: an error in it then counts for the plugin it came from.

`plugin.data()` is a table that goes into saved games. After loading one, `plugin.on_load` is called, and `plugin.data()` gives another table.

<a id="module"></a>
## The module

With `--campaign`, the game runs the scripts of a module: `game_start` in the first step, then its triggers and presentations. Plugins reach the module through `game`, with the names that scripts in Lua have in WSE2. In each step, plugins come first and the module behind them.

```lua
plugin.on_step(function(step)
	if step.number ~= 2 then return end
	local gold = game.op.store_troop_gold(0)          -- a result comes back
	game.troop_add_gold(0, 500)
	game.reg0 = gold
	game.s1 = "{reg0} coins"                          -- texts are filled in as in scripts
	if game.troop_is_wounded(0) then game.display_message("You are hurt.") end
	game.call_script(game.script.game_get_troop_wage, 5, 0)
	print(game.reg0, game.gvar.g_talk_troop)
end)
```

| | |
|---|---|
| `game.name(…)` | Carries out an operation. It takes what the operation takes in the module system, in the same order, with a 0 in the place of a result |
| `game.op.name(…)` | The same without the place for the result. `val_add` and its like still take the value that they change. After `game.op.make_default()`, `game.name(…)` does this as well |
| `game.reg0`, `game.s0`, `game.reg[n]`, `game.sreg[n]` | Registers |
| `game.gvar.name` | A global variable, without the `$` |
| `game.script.name` | The number of a script |

An operation gives back whether it holds if it is one that can fail, then its result if it has one, then 0. Numbers are whole, as in scripts. An operation that the engine does not have, a name with a mistake in it or a missing value is an [error with a line](#mistakes). `on_frame` can read registers and variables, and carries out no operations.

What a module says with `display_message`, and mistakes in its scripts, go into the log. A mistake names the script and the number of the operation in it, counted from 0:

```text
game_get_troop_wage, operation 12 (str_store_string): there is no register s300 for texts
```

When a script begins a mission with `set_jump_mission`, `jump_to_scene` and `change_screen_mission`, the game loads the scene, brings both sides in by the mission template and runs its triggers. After `finish_mission` the menu comes back. Walk with W A S D and look with the mouse. The left button strikes from the side to which the mouse moves when it goes down, and the right button blocks the strike that comes. Hold the left button to draw a bow or a crossbow, and let go to shoot. On horseback, A and D turn the horse. Hold F to use the door, the ladder or the winch in front of you, and press it to talk to the person there, to get on the horse, to pick up a weapon from the ground or to open a chest. Where nobody fights, I opens your things if the mission allows it, and P your party. Everything in the scene stands still meanwhile. On a horse, it gets you off. At full gallop you hold a lance under your arm by yourself. Space jumps, and E kicks. The wheel takes the next weapon when it goes up, and takes or puts away the shield when it goes down. X uses a weapon the other way, and G drops what you hold. Tab leaves. When a script asks something with `question_box`, Enter is yes and Esc is no. [`examples/plugins/battle`](../examples/plugins/battle/main.lua) begins a custom battle with the scripts of Native:

```sh
openwarband-window examples/plugins/battle --game <folder of the game> --campaign --scene scn_quick_battle_scene_1
```

- [ ] Horses that jump or rear
- [ ] Crouching
- [ ] Another terrain for each battle in the field
- [ ] `scene_prop_fade_out` and `scene_prop_fade_in` fade: for now things are gone or there when the time is over
- [ ] `game.pos0`, `game.preg`, `game.const`, `game.addTrigger`, `game.hookOperation` and `game.addScript`

<a id="arrivals"></a>
### Who comes into a scene

The records of a mission template take turns: each brings one, then the next record does, until nobody waits any more. What `add_reinforcements_to_entry` or `add_visitors_to_current_scene` adds comes in the next step.

| The record has | It brings |
|---|---|
| `mtef_visitor_source` | The visitors of its own number, whoever was named last first. They come once, so name them again with `set_visitor` or `set_visitors` before each visit |
| `mtef_scene_source` | The player if `set_jump_entry` names its entry point, or a troop that lives there by `troops.txt` or `add_troop_to_site` |
| `mtef_defenders`, `mtef_attackers` | People of that side and of the parties attached to it |
| `mtef_enemy_party`, `mtef_ally_party`, neither | People of the other side, of the player's side, or of his own party |

Visitors and residents come as many as the record says or scripts have named. For all others, the number of the record only counts as it is with `mtef_use_exact_number`. Without that it is multiplied by 1.25 + 4 · battle size, where the battle size is the slider from 0 to 1, and by (15 + advantage) / 15 for the side of the player or (15 − advantage) / 15 for the other one, at least 0.2 and at most 2.5. A 12 brings 31 on each side as long as nobody has touched the slider and both are equal. The advantage comes from the numbers and the tactics of both sides when they meet. `set_battle_advantage` changes it for the next mission, from -32 to 5.

- From a party, the player comes first, whatever the flags of the record say. A hero comes as soon as it is his turn. Soldiers of the first stacks come before most others.
- The first 32 soldiers in each of the first 32 stacks of the player keep their `dna`, and with it their faces and what they wear, from one battle to the next. They take it along when they become better in the window of the party or when their stack moves. `party_stack_get_troop_dna` gives that of the first one. Whoever leaves the party is the last one of his stack, except for those who die in a battle.
- All visitors of a record share the `dna` of `set_visitor`, and 0 leaves it as it is. Those for whom no script has named one look the same each time in the same scene.
- Every scene has the entry points 0 to 127. Those that its file lacks are close to its middle, or for `sf_auto_entry_points` at both ends of the field. 11 people stand in a row, 1.2 metres from each other, and the next row 1.8 metres behind them. Where something is in the way, or what they would stand on is too steep, they stand closer. The bare ground may be as steep as it likes.
- Every 16 steps people come in at the first place of a point again. `mtef_no_auto_reset` stops that for the point with the number of the record, which may be another one than the point of the record.
- `entry_point_set_position` moves where players come in who play with others, and not the people of records.
- Only the player has a weapon in his hand when he comes, with `mtf_battle_mode` or `mtf_arena_fight`. All others take one when they begin to fight. They do so once they are alarmed: from the beginning with `aif_start_alarmed`, or when they see an enemy within 300 metres, or when a friend within 10 metres is alarmed. They look around about eight times a second, from their eyes to the heads of the others, and see nobody behind their backs who is farther away than 2 metres. Before that they stand around, or go where a script sends them.
- With more than 1,000 people in a battle, all of them together look at 2,000 heads in a step, or as many as [`ai.looks`](parameters.md#ai) says. The original has no such limit, and with up to 1,000 people there is none here either. With more hidden enemies than that it takes longer until somebody notices the one whom he can see.

<a id="gear"></a>
### What people take along

Whoever the computer leads chooses from the baggage of his troop each time he comes into a scene. His `dna` decides, so two soldiers of a troop with the same number take the same things. What he takes stays in the places of the troop, and the window of the party shows the last one.

- A soldier gets what his `tf_guarantee_…` promises, and everything else by chance. Of the things that his draw allows he takes the one with the highest value in `item_kinds1.txt`, whatever its modifier. The more things of a kind a troop has, the fewer of its soldiers get the dearest one. To make all of them look alike, give the troop a single thing of each kind and a guarantee for it.
- Everybody who has a weapon to fight with takes one. A shield comes only with something that leaves a hand free, so without `itp_two_handed`.
- Heroes take the dearest things that they can use, and fill every place for a weapon as long as there is one. The player comes with what he has put on.

<a id="rules"></a>
## Rules

How fast somebody runs, what a strike does, whom he goes for and how he parries is decided by the engine, as in the original. A plugin that puts a function into `game.rules` decides it instead:

```lua
-- Everybody is slower at night, and as usual by day.
game.rules.speed = function(agent, usual)
	if game.is_currently_night() then return usual * 0.8 end
end
```

The last thing that the function gets is the usual answer. If it returns `nil` or nothing, that one counts. It can use all operations of `game`. `game.rules.speed = nil` gives the rule back to the engine. All rules and what they take stand under [`game.rules`](script-api.md#rules).

When a function has a mistake, the log says in which line, and the engine has the rule back. All rules of a plugin together may take as long in one step as a single function may, and behind that they go back to the engine as well.

A module decides a rule with a script that is called `cf_rule_` and the name of the rule. It gets the same values in the same order, and leaves its answer in `reg0` and `reg1`. Numbers with digits behind the point are multiplied by 100. If the script fails, the usual answer counts. Plugins are asked before the script of the module, and those that were loaded later before the others.

<a id="mistakes"></a>
## Mistakes

A mistake stops neither the engine nor other plugins. The message names the file and the line and says what usually helps. It is in the language of the program; only what LuaJIT itself says is always in English:

```text
hero/main.lua:42: body:pose: number 17 of values is NaN (bone 2 "head", turn w)
    Look for a division by zero or the root of a negative number in what is passed.
```

| Mistake | What happens |
|---|---|
| An error in `on_step` or `on_frame` | The call ends there. After five in a row in the same function the plugin is stopped |
| A loop without an end, or a step that works for longer than half a second | It is broken off, and the plugin goes on with the next step. After the third time, each within ten seconds of the one before, the plugin is stopped. While loading it has ten seconds |
| More than a gigabyte of memory for all plugins together | The plugin that asks for more is stopped, and the others have its memory |
| A function that calls itself without an end | An error like any other |
| Wrong numbers for a pose | An error, and the figure keeps its last pose |
| An error while loading | The plugin is not loaded |

Saving a file loads the plugin again within half a second, together with those that need it. If that fails, the version from before goes on. A plugin that was stopped begins again in the same way, or with F5: the title of the window names those that are stopped.

Only the work of the plugin itself counts towards these limits. Time in which other programs have the processors or the computer sleeps does not. After a pause, the game goes on where it was and makes up for [six steps](script-api.md#frame) at most.

A pattern for `string.find` that tries very many ways, or another single call into a library, cannot be interrupted.

<a id="run"></a>
## Run it

```sh
openwarband-window plugins                    # all plugins in a folder
openwarband-window plugins/pillar             # one of them
openwarband-window plugins --game C:\Warband --module Native    # from the main menu on, with these plugins
openwarband-window plugins --game C:\Warband --campaign --module Native
openwarband-window plugins --game C:\Warband --scene scn_village_1
openwarband-window --game C:\Warband --module Native            # the main menu of a module
```

A click gives the mouse to the game, Escape gives it back, and Escape once more closes the window. Alt+Enter goes from the window to the whole screen and back. Which way that is done is on the page for graphics in the options, which is the parameter [`picture.borderless`](parameters.md#picture). The window opens where it was the last time, and as large, unless `--size` is written. The first time it is 1024×768, in the middle of the screen. Without `--game`, a place to try plugins in opens: if none of them brings ground, it is a yard with stairs, a ramp and walls. At each start, the program first says what it opens and which plugins it has loaded, or in which folder it has looked for them. `--scene` puts up a scene from the files of the game instead, as the game shows it, and the camera starts at the first entry point.

| | |
|---|---|
| `--record file` | Writes all input at the end |
| `--replay file` | Plays it again |
| `--rate 15` | Pictures a second. Without it, each one waits for the screen |
| `--performance off` | Writes nothing over the game about how fast it runs. `rate` leaves the pictures a second, `all` [tells everything](#performance) |
| `--headless 10 --at 1.5,4 --out folder` | Ten seconds without a window, as fast as it can, with pictures of two moments. At the end it says how low and how far the bodies of plugins have been, and which of them fell out of the scene, when, and whether they came back. At every full hour it clears the garbage of Lua away, and says how much memory Lua, the engine and the graphics driver have |
| `--headless 2 --blind` | Needs no graphics card either, and leaves out the scenes of the game. Everything else runs as usual. For testing plugins |
| `--close-after 8` | Closes the window after eight seconds and prints how long the pictures took, and each pass of the graphics card |
| `--hour 22`, `--grass 0.5`, `--module Native` | For the scene: the hour of the day, how much grass grows, and the module that it is from |
| `--solid` | Shows [what stops people](places.md#what-stops-people) in the scene instead of the scene, in plain colours |
| `--eye 164.7,244.8,11.8 --toward 0.88,0.47,0 --fov 60` | Takes the pictures from there, whatever plugins say |
| `--picture village.png` | Draws one picture without a window. From the same eye it is the one that `openwarband place` draws, to the last pixel |
| `--validate` | The graphics driver checks every call |
| `--version` | Says which version this is, and from which commit it was built. It is also the first line of every run. Name it when you report a problem |
| `--language zh` | The language of plugins, of all messages and of `--help`. Without it, that of the system |
| `--api d3d11`, `--size 1920x1080`, `--settings file` | |

`--agent` lets an AI play, see [AI interface](ai.md#connect).

A recording is text and can be written by hand. An event names its step, counted from 1, and the seconds since that step began:

```json
{"version": 1, "events": [
{"step": 31, "at": 0, "key": "w", "down": true},
{"step": 40, "at": 0.004, "key": "mouse", "move": [12, -3]},
{"step": 91, "at": 0.0105, "key": "w", "down": false}
]}
```

`--record` adds five more things, which may be left out: `engine` with the version that made it, `settings` with the values at the start, `changed` with those that were changed during the game and the step, `frames` with the lengths of the pictures, and `results` with 16 digits for each step. They stand for all the numbers that plugins gave to bodies in that step, and for where it was seen from. Two runs were the same, bit for bit, for as long as these digits are the same.

<a id="performance"></a>
### How fast it runs

The title of the window names the engine with its version, the module, what draws, and the pictures a second. In the upper left corner the window tells more. Ctrl+F10 turns from everything to nothing and then to the pictures a second alone, and that stays so the next time. The line "Show framerate" in the options does the same, and so does the parameter [`picture.performance`](parameters.md#picture).

| | |
|---|---|
| FPS, 1% low | Pictures a second, and how fast the slowest in a hundred still come. If the second number is far below the first, the game stutters |
| The bars | The last 150 pictures, each as high as it took. The line is at 60 pictures a second |
| Game speed | At 100% there are 60 steps a second. Below that the computer cannot keep up, and the game goes on in slow motion |
| CPU | Milliseconds for a step with its plugins and scripts, for drawing a picture, and how long a picture waits for the graphics card and for the screen. With more than 16.7 for a step the game slows down |
| Cores busy | How many processor cores worked at the same time, on average |
| GPU | Milliseconds that the graphics card worked on a picture |
| Drawn | The draws that the camera or a light saw, of all in the scene, and the triangles of all passes. Soldiers that the graphics card puts together are not among them |
| People, horses, missiles | Those that are alive, and what is flying. Only in a scene with a mission |
| Memory | What the program holds, and the part of it that plugins hold in Lua |
| The last two lines | The scene and where the camera is in it, the version, the module, the graphics card and the size of the picture |

Without the files of a game there are no letters to write with, and only the title tells the pictures a second. A module or a plugin can lay the numbers out in another way with a `performance.lua` of its own, see [screens](screens.md#original).

<a id="same"></a>
## The same result every time

The same recording gives the same numbers in every step, bit for bit, at any number of pictures, on the same computer with the same build. This holds for a plugin that

- decides everything in `on_step`,
- uses there nothing that `on_frame` has worked out, and not `frame.mouse`,
- does not depend on the order of `pairs`, on `os.time`, `os.clock` or `plugin.stopwatch`.

Another processor or system may round `math.sin` and its kind differently.

<a id="decisions"></a>
## Why it is built this way

| Question | Choice | Not chosen |
|---|---|---|
| Language | LuaJIT. Plugins for WSE2 are written for it, and code that runs often becomes machine code | Lua 5.4 and Luau: maintained by more people, but slower for this or without `ffi`, and existing plugins would have to change |
| Binding | [mlua](https://github.com/mlua-rs/mlua), with LuaJIT built by [luajit-src](https://github.com/mlua-rs/luajit-src-rs). It handles errors that cross between Lua and Rust | A binding of our own: that is the part where mistakes are hardest to find |
| Stopping endless loops | A thread looks at how long the processor has worked for the script, and sets a hook. LuaJIT looks for hooks in machine code only if it is built for that, which `crates/luajit` does | Counting instructions: does not reach machine code. Turning the compiler off: steps would take many times as long. The clock on the wall: stops good plugins when the computer is busy or has slept |
| Room for compiled code | 20,000 pieces in 64 MB, for all plugins together. LuaJIT itself keeps 1,000 in 2 MB, and when that is full it throws all of them away and compiles again in the middle of the play, which shows as slow steps. One large plugin that plays its moves while loading fills it alone | What LuaJIT does by itself: enough for small programs. No limit at all: a plugin that makes new code without an end would take more and more memory |
| Keeping plugins apart | One Lua for all, with globals and libraries for each. They can pass functions and tables to each other | One Lua for each: safer, but everything between two plugins would have to be copied |
| `ffi` | Arrays of numbers that check every index. What a plugin holds is empty; the numbers and their count are in a table that it never sees | The whole library: reads and writes any memory, so that a plugin could leave its folder or crash the engine |
| Functions for Lua | Declared once in `registry.rs`. The checks of the arguments, [the reference](script-api.md) and what an [AI can call](ai.md#one-list) come from it | Writing the binding and the documentation by hand: they drift apart |
| Time | 60 steps a second in whole numbers, 1/705,600,000 of a second each, of which steps and milliseconds both have a whole number | Steps as long as the picture: jumps would reach another height at another number of pictures |
| Bones between steps | A straight line between the four numbers of a turn. A step is short enough that the difference to an even turn cannot be seen, and scripts can repeat it exactly | An even turn (slerp): needs a sine and an arc cosine for each bone, in the engine and in every script |
| Turns of bones | From the model at rest | Along the bone's own axes: other in every format, and changed by reading |
| Questions to the scene | Solved for each triangle: its faces, cylinders around the edges and balls around the corners. Nothing is skipped at any speed, and the order of the triangles has no effect | [Parry](https://parry.rs): works towards the answer in rounds that end at a tolerance, and which triangle wins a tie depends on the order. Small steps along the way: pass through thin walls when fast |
| Window and keyboard | [winit](https://github.com/rust-windowing/winit) and [gilrs](https://gitlab.com/gilrs-project/gilrs). A thread of its own notes the time of each event | Asking for keys before each picture: up to 66 ms off at 15 pictures a second, and short taps are lost |

mlua, luajit-src, LuaJIT, winit and gilrs may be used in any program; their licences are listed in [THIRD_PARTY.md](../THIRD_PARTY.md).

<a id="next"></a>
## What comes next

- [ ] People find their own way and choose what to do, and plugins command them.
- [ ] Plugins open menus and draw on the screen.
- [ ] Plugins are written in other languages too, as WebAssembly or native libraries, with the same functions.
- [ ] Gamepads of the usual makers have been tried. Their buttons and sticks arrive as [events](#events).
