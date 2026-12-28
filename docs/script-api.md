# All functions for plugins

[README](../README.md) · [Plugins in Lua](script.md) · **All functions** · [中文](zh-CN/script-api.md)

Written by the engine from its own list, `crates/play/src/plugin/registry.rs`. [Plugins in Lua](script.md) explains how things work together.

| Function | Does | Changes the game | [For agents](ai-tools.md#call) |
|---|---|---|---|
| [`plugin.on_step(f)`](#plugin-on-step) | Calls `f(step)` 60 times a second, whatever the number of pictures | yes |  |
| [`plugin.on_frame(f)`](#plugin-on-frame) | Calls `f(frame)` before each picture | yes |  |
| [`plugin.on_mission_start(f)`](#plugin-on-mission-start) | Calls `f()` before the first step of a scene | yes |  |
| [`plugin.on_mission_frame(f)`](#plugin-on-mission-frame) | Calls `f()` before each picture | yes |  |
| [`plugin.scene.ground(x, y, z, reach)`](#plugin-scene-ground) | Asks for the ground below a place |  | yes |
| [`plugin.scene.sweep(x, y, z, radius, height, dx, dy, dz)`](#plugin-scene-sweep) | Asks how far a capsule can go in a straight line |  | yes |
| [`plugin.scene.walk(x, y, z, radius, height, dx, dy, dz)`](#plugin-scene-walk) | Moves something that walks |  | yes |
| [`plugin.scene.ray(x, y, z, dx, dy, dz, reach)`](#plugin-scene-ray) | Asks what a straight line meets first |  | yes |
| [`plugin.scene.entry(number)`](#plugin-scene-entry) | Tells where the scene says that people start |  | yes |
| [`plugin.scene.add_shape(corners[, material])`](#plugin-scene-add-shape) | Puts triangles in the way | yes |  |
| [`shape:remove()`](#shape-remove) | Takes it out of the scene | yes |  |
| [`plugin.body(model)`](#plugin-body) | Makes a figure whose bones the plugin moves | yes |  |
| [`body:pose(values[, cut])`](#body-pose) | Says where all bones are at the end of this step | yes |  |
| [`body:remove()`](#body-remove) | Takes the figure away | yes |  |
| [`plugin.shapes()`](#plugin-shapes) | A place for triangles that are written anew all the time | yes |  |
| [`shapes:triangles(vertices[, options])`](#shapes-triangles) | Adds triangles to the next picture, drawn in this order | yes |  |
| [`shapes:remove()`](#shapes-remove) | Removes the triangles and the place for them | yes |  |
| [`plugin.view()`](#plugin-view) | Tells where the camera is |  | yes |
| [`plugin.set_view([view])`](#plugin-set-view) | Points the camera, until the next call | yes |  |
| [`plugin.scene.add_model(path, x, y, z, yaw)`](#plugin-scene-add-model) | Puts up a model that stands still | yes |  |
| [`model:remove()`](#model-remove) | Takes the model away | yes |  |
| [`plugin.sound(files)`](#plugin-sound) | Reads sounds, so that they start without a delay | yes |  |
| [`sound:play([options])`](#sound-play) | Plays it once, or in a loop | yes |  |
| [`sound:remove()`](#sound-remove) | Forgets the files | yes |  |
| [`voice:set(options)`](#voice-set) | Changes a sound while it plays, evenly and without a click | yes |  |
| [`voice:move(x, y, z)`](#voice-move) | Moves it to a place | yes |  |
| [`voice:stop([seconds])`](#voice-stop) | Stops it | yes |  |
| [`plugin.effect(path[, options])`](#plugin-effect) | Starts an effect | yes |  |
| [`effect:set(name, value)`](#effect-set) | Changes a value of an effect while it runs | yes |  |
| [`effect:move(x, y, z)`](#effect-move) | Moves it to a place | yes |  |
| [`effect:stop()`](#effect-stop) | Stops it | yes |  |
| [`plugin.data()`](#plugin-data) | What the plugin keeps in saved games | yes |  |
| [`plugin.provide(interface)`](#plugin-provide) | Offers something to other plugins, usually a table with functions | yes |  |
| [`plugin.use(id)`](#plugin-use) | Asks for what another plugin offers |  |  |
| [`plugin.callback(f)`](#plugin-callback) | Wraps a function before it is kept |  |  |
| [`plugin.log(text[, ...])`](#plugin-log) | Writes a line to the log |  |  |
| [`plugin.stopwatch()`](#plugin-stopwatch) | Reads a fine clock, to measure how long code takes |  | yes |
| [`plugin.say(zh[, en][, ...])`](#plugin-say) | Picks the text in the language of the game |  |  |
| [`plugin.spaced(text)`](#plugin-spaced) | Puts spaces between Chinese characters, for fonts that have none of their own |  | yes |

<a id="plugin-on-step"></a>
## `plugin.on_step(f)`

Calls `f(step)` 60 times a second, whatever the number of pictures. Everything that decides what happens belongs here: the same events give the same result.

<a id="plugin-on-frame"></a>
## `plugin.on_frame(f)`

Calls `f(frame)` before each picture. For what is only looked at: the camera, trails, sparks.

<a id="plugin-on-mission-start"></a>
## `plugin.on_mission_start(f)`

Calls `f()` before the first step of a scene.

<a id="plugin-on-mission-frame"></a>
## `plugin.on_mission_frame(f)`

Calls `f()` before each picture. The name that both engines know.

<a id="plugin-scene-ground"></a>
## `plugin.scene.ground(x, y, z, reach)`

Asks for the ground below a place.

| | | |
|---|---|---|
| `x` `y` `z` | number | Metres, in the world. |
| `reach` | number above 0 | How far down to look, in metres. |

Gives a table. The highest surface at or below the place, or nil.

| | | |
|---|---|---|
| `z` | number | Its height. |
| `nx` `ny` `nz` | number | The direction the surface faces, one metre long. |
| `material` | text | The name that the shape was given. |
| `soil` | text, not always there | The kind of ground that is painted there, such as `turf`, also under a plant or a prop. nil where there is no such ground, as in rooms. |
| `surface` | text, not always there | The material that is seen there. On a prop that of its mesh, and on the ground the same as `soil`. nil where nothing is seen, as on a shape that a plugin has added. |
| `r` `g` `b` | number, not always there | What colour the surface has, on the average of a metre or so. Linear from 0 to 1, as drawings and effects take it, and without any light: at night it is the same. |

<a id="plugin-scene-sweep"></a>
## `plugin.scene.sweep(x, y, z, radius, height, dx, dy, dz)`

Asks how far a capsule can go in a straight line. Nothing is too fast for it. For one that touches a surface from the start, going along it or away from it is free.

| | | |
|---|---|---|
| `x` `y` `z` | number | The lowest point of the capsule, in metres. |
| `radius` | number above 0 |  |
| `height` | number above 0 | Of the whole capsule. It stands upright. |
| `dx` `dy` `dz` | number | The way it wants to go, in metres. |

Gives a table. nil when the whole way is free.

| | | |
|---|---|---|
| `share` | number | From 0 to 1, how much of the way it can go until it touches something. |
| `x` `y` `z` | number | Where the surface is touched. |
| `nx` `ny` `nz` | number | From the place that is touched towards the capsule, one metre long. |
| `material` | text | The name that the shape was given. |
| `inside` | table, not always there | Only when the capsule is inside something from the start, and then `share` is 0. The way out: its direction `nx`, `ny`, `nz` and its length `depth`. |

<a id="plugin-scene-walk"></a>
## `plugin.scene.walk(x, y, z, radius, height, dx, dy, dz)`

Moves something that walks. It slides along walls, goes up and down steps of up to 60 cm and slopes of up to 62 degrees like the people of the original, stays on the ground in between, and goes nowhere where its head has no room.

| | | |
|---|---|---|
| `x` `y` `z` | number | Where the feet are, in metres. |
| `radius` | number above 0 |  |
| `height` | number above 0 | From the feet to the top. |
| `dx` `dy` | number | The way it wants to go in this step, in metres. |
| `dz` | number | Above 0 it jumps. Otherwise it is how far it falls if there is no ground under it. |

Gives a table. 

| | | |
|---|---|---|
| `x` `y` `z` | number | Where the feet are now. |
| `ground` | text, not always there | What it stands on. nil in the air. |
| `wall` | text, not always there | What kept it from going all the way, with the direction away from it in `nx`, `ny` and `nz`. |
| `nx` `ny` `nz` | number, not always there |  |

<a id="plugin-scene-ray"></a>
## `plugin.scene.ray(x, y, z, dx, dy, dz, reach)`

Asks what a straight line meets first. The length of the direction does not matter.

| | | |
|---|---|---|
| `x` `y` `z` | number | Metres, in the world. |
| `dx` `dy` `dz` | number | Which way. |
| `reach` | number above 0 | How far, in metres. |

Gives a table. nil when nothing is hit.

| | | |
|---|---|---|
| `distance` | number | In metres. |
| `x` `y` `z` | number | Where the surface is touched. |
| `nx` `ny` `nz` | number | The direction the surface faces, one metre long. |
| `material` | text | The name that the shape was given. |

<a id="plugin-scene-entry"></a>
## `plugin.scene.entry(number)`

Tells where the scene says that people start.

| | | |
|---|---|---|
| `number` | number | Counted from 0. |

Gives a table. nil if the scene has no such point, or if there is no scene of the game.

| | | |
|---|---|---|
| `x` `y` `z` | number | Metres, in the world. |
| `yaw` | number | Where people face there, as in `plugin.view()`. |

<a id="plugin-scene-add-shape"></a>
## `plugin.scene.add_shape(corners[, material])`

Puts triangles in the way. Both of their sides count. They are not drawn.

| | | |
|---|---|---|
| `corners` | list of numbers | Three numbers for a corner, three corners for a triangle. |
| `material` | text, may be left out | Any name. "stone" if left out. |

Gives `shape`.

<a id="shape-remove"></a>
## `shape:remove()`

Takes it out of the scene.

<a id="plugin-body"></a>
## `plugin.body(model)`

Makes a figure whose bones the plugin moves.

| | | |
|---|---|---|
| `model` | text or table | The path of a model in the folder of the plugin, or a table, see [Figures](script.md#model). |

Gives `body`. `body.bones` leads from the names of the bones to their numbers, which start at 1, and `body.names` back. `body.rest` lists where each bone starts at rest, as `{ x, y, z }`. The body shows from its first pose on.

<a id="body-pose"></a>
## `body:pose(values[, cut])`

Says where all bones are at the end of this step. Pictures between two steps show them [in between](script.md#between), unless `cut` is true.

| | | |
|---|---|---|
| `values` | list of numbers | Ten numbers for each bone, in the order of `body.bones`: place x y z, turn x y z w, size x y z. All in the world, and none is handed down to other bones. A bone at its place of `body.rest` with 0 0 0 1 and 1 1 1 is at rest: the model stands at the origin and faces +Y. |
| `cut` | true or false, may be left out | true when the figure did not move there but appears there. |

<a id="body-remove"></a>
## `body:remove()`

Takes the figure away.

<a id="plugin-shapes"></a>
## `plugin.shapes()`

A place for triangles that are written anew all the time.

Gives `shapes`.

<a id="shapes-triangles"></a>
## `shapes:triangles(vertices[, options])`

Adds triangles to the next picture, drawn in this order. They are gone after it, so `on_frame` is the place to write them.

| | | |
|---|---|---|
| `vertices` | list of numbers | Seven numbers for a corner, three corners for a triangle: x y z in the world, r g b as in a paint program and alpha, from 0 to 1. |
| `options` | table, may be left out | `blend` is `"mix"` for covering, `"add"` for light, `"mark"` for what lies on the ground. `"mix"` if left out. `soft` goes with the first two: metres over which they fade in front of a surface, 0.1 if left out. `reach` goes with `"mark"`: metres to either side of a triangle within which surfaces are painted, 1 if left out. |

<a id="shapes-remove"></a>
## `shapes:remove()`

Removes the triangles and the place for them.

<a id="plugin-view"></a>
## `plugin.view()`

Tells where the camera is.

Gives a table. In `on_step`, it is the view that the step before gave, or else the last one that was given.

| | | |
|---|---|---|
| `x` `y` `z` | number | Metres, in the world. |
| `yaw` | number | Radians. 0 looks towards +Y, and it grows to the left. |
| `pitch` | number | Radians. 0 is level, and it grows upwards. |
| `fov` | number | Radians from the lower to the upper edge of the picture. |

<a id="plugin-set-view"></a>
## `plugin.set_view([view])`

Points the camera, until the next call. A view that is given in `on_frame` is for that picture as it is. Views that are given in `on_step` are joined like bones for the pictures between two steps.

| | | |
|---|---|---|
| `view` | table, may be left out | A table like that of `plugin.view()`. What is left out of it stays as it is. nil gives the camera back to the engine, which then follows the first body. |

<a id="plugin-scene-add-model"></a>
## `plugin.scene.add_model(path, x, y, z, yaw)`

Puts up a model that stands still. It is only drawn and stops nothing, for which there is `scene.add_shape`.

| | | |
|---|---|---|
| `path` | text | A model in the folder of the plugin. |
| `x` `y` `z` | number | Metres, in the world. |
| `yaw` | number | Turn to the left, in radians. |

Gives `model`.

<a id="model-remove"></a>
## `model:remove()`

Takes the model away.

<a id="plugin-sound"></a>
## `plugin.sound(files)`

Reads sounds, so that they start without a delay. A file that is saved again is heard from the next `sound:play` on.

| | | |
|---|---|---|
| `files` | text or table | WAV, OGG Vorbis, MP3 or FLAC files in the plugin's folder, 64 at most. Of several, one is picked each time. |

Gives `sound`.

<a id="sound-play"></a>
## `sound:play([options])`

Plays it once, or in a loop. It is heard with the picture that shows this step or frame.

| | | |
|---|---|---|
| `options` | table, may be left out | `at = { x, y, z }` for a place, or `body` with `bone`, a name or a number, for a bone that carries the sound along. With neither, it comes from everywhere. `volume` is 1 as in the file, and at most 10. `pitch` is 1 as in the file and 2 an octave higher and twice as fast; `{ 0.94, 1.06 }` picks a number in between. `loop = true` starts again at the end until it is stopped. Up to `near` metres it has its full volume, 2 if left out, and twice as far away half of it. From `far` metres on it cannot be heard, 80 if left out. The same `seed` picks the same file and pitch. |

Gives `voice`.

<a id="sound-remove"></a>
## `sound:remove()`

Forgets the files. What plays goes on.

<a id="voice-set"></a>
## `voice:set(options)`

Changes a sound while it plays, evenly and without a click. Does nothing once it has ended, as do the next two.

| | | |
|---|---|---|
| `options` | table | `volume` and `pitch`, as in `sound:play`. What is left out stays as it is. |

<a id="voice-move"></a>
## `voice:move(x, y, z)`

Moves it to a place. It then leaves its bone.

| | | |
|---|---|---|
| `x` `y` `z` | number | Metres, in the world. |

<a id="voice-stop"></a>
## `voice:stop([seconds])`

Stops it.

| | | |
|---|---|---|
| `seconds` | number, may be left out | How long it takes to fade out, 0.05 if left out. |

<a id="plugin-effect"></a>
## `plugin.effect(path[, options])`

Starts an effect: marks, particles, sounds and a shaking camera, as its file says. Without `options` it only gets the file ready, so that the first time takes no longer than the others. A file that is saved again counts from the next call on.

| | | |
|---|---|---|
| `path` | text | A file of an effect in the folder of the plugin, such as `effects/landing`. `.lua` may be left out. |
| `options` | table, may be left out | `at = { x, y, z }` is the place. Every value that the file takes can be given by its name, such as `drop = 40`; a value beyond its limits counts as the nearest that is allowed. `up` is where the ground faces, straight up if left out, and `way` where particles go that are thrown ahead. The same `seed` gives the same effect. |

Gives `effect`. Nothing without `options`.

<a id="effect-set"></a>
## `effect:set(name, value)`

Changes a value of an effect while it runs. What lasts follows it: particles that keep coming, and sounds in a loop. Does nothing once the effect has ended, as do the next two.

<a id="effect-move"></a>
## `effect:move(x, y, z)`

Moves it to a place. Particles that are in the air and marks stay where they are.

| | | |
|---|---|---|
| `x` `y` `z` | number | Metres, in the world. |

<a id="effect-stop"></a>
## `effect:stop()`

Stops it. Particles that are in the air fly on, and marks stay as long as the file says.

<a id="plugin-data"></a>
## `plugin.data()`

What the plugin keeps in saved games.

Gives: A table for numbers, texts, flags and tables of these. Ask for it again after a game was loaded.

<a id="plugin-provide"></a>
## `plugin.provide(interface)`

Offers something to other plugins, usually a table with functions.

<a id="plugin-use"></a>
## `plugin.use(id)`

Asks for what another plugin offers.

| | | |
|---|---|---|
| `id` | text | Listed in `requires` or `after`, so that it is loaded before. |

Gives: What that plugin provides, or nil.

<a id="plugin-callback"></a>
## `plugin.callback(f)`

Wraps a function before it is kept. An error in it is then reported with the plugin it came from, and it does nothing once that plugin is gone.

| | | |
|---|---|---|
| `f` | function | A function that another plugin passed. |

Gives function.

<a id="plugin-log"></a>
## `plugin.log(text[, ...])`

Writes a line to the log. `print` does the same.

| | | |
|---|---|---|
| `text` |  |  |
| `...` | any values, may be left out | Put in place of `%s`, `%d` and so on. |

<a id="plugin-stopwatch"></a>
## `plugin.stopwatch()`

Reads a fine clock, to measure how long code takes. Nothing in the game may depend on it: the same recording would then play differently every time.

Gives number. Seconds since the engine started, to a millionth or finer.

<a id="plugin-say"></a>
## `plugin.say(zh[, en][, ...])`

Picks the text in the language of the game.

| | | |
|---|---|---|
| `zh` `en` | text |  |
| `...` | any values, may be left out | As in `plugin.log`. |

Gives text.

<a id="plugin-spaced"></a>
## `plugin.spaced(text)`

Puts spaces between Chinese characters, for fonts that have none of their own.

Gives text.

<a id="step"></a>
## `step`

What `f` receives in `plugin.on_step`.

| | | |
|---|---|---|
| `number` | number | Counts from 1. |
| `time` | number | Seconds at the end of the step. |
| `length` | number | 1/60. |
| `events` | table | What happened during the step, in order, see [`event`](#event) and [the names of keys](script.md#events). |

<a id="frame"></a>
## `frame`

What `f` receives in `plugin.on_frame`.

| | | |
|---|---|---|
| `time` | number | The moment that the picture shows, in seconds. |
| `length` | number | Seconds since the picture before. After a pause, only the time that the game makes up for: 0.12 at most. |
| `part` | number | From 0 to 1, where the picture lies between the step before the last and the last. |
| `mouse` | table | How far the mouse has moved since the picture before: `x` to the right and `y` down, in counts of its sensor. The number of pictures decides how this is split up, so it is only for what does not change the course of the game. [Otherwise](script.md#events) use the events of `on_step`. |

<a id="event"></a>
## `event`

One of `step.events`.

| | | |
|---|---|---|
| `key` | text | Which key, button, stick or movement. |
| `at` | number | Seconds since the start of the step. |
| `down` | true or false, not always there | For keys and buttons: true when pressed, false when let go. |
| `lost` | true or false, not always there | true when the player did not let go, but the window lost the keyboard or a menu opened. |
| `x` `y` | number, not always there | For the mouse, the wheel, sticks and triggers. |

<a id="values"></a>
## Values in `plugin`

| | | |
|---|---|---|
| `settings` | table | The settings of the [manifest](script.md#others) with their present values. |
| `folder` | text | The folder of the plugin, for `io.open`. |
| `id` | text | The name of the plugin. |
| `on_setting` | function, may be left out | Set it to `function(key, value)`: called after the player changed a setting. |
| `on_load` | function, may be left out | Set it to `function()`: called after a saved game was loaded. |
