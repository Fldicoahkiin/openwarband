# All functions for plugins

[README](../README.md) · [Plugins in Lua](script.md) · **All functions** · [中文](zh-CN/script-api.md)

Written by the engine from its own list, `crates/play/src/plugin/registry.rs`. [Plugins in Lua](script.md) explains how things work together.

| Function | Does | Changes the game | [For agents](ai-tools.md#call) |
|---|---|---|---|
| [`plugin.on_step(f)`](#plugin-on-step) | Calls `f(step)` 60 times a second, whatever the number of pictures | yes |  |
| [`plugin.on_frame(f)`](#plugin-on-frame) | Calls `f(frame)` after the steps that are due and before they are shown, about 60 times a second | yes |  |
| [`plugin.on_mission_start(f)`](#plugin-on-mission-start) | Calls `f()` before the first step of a scene | yes |  |
| [`plugin.on_mission_frame(f)`](#plugin-on-mission-frame) | Calls `f()` at the same moments as [`plugin | yes |  |
| [`plugin.scene.ground(x, y, z, reach)`](#plugin-scene-ground) | Asks for the ground below a place |  | yes |
| [`plugin.scene.surface(x, y, z[, reach])`](#plugin-scene-surface) | Asks what the ground below a place looks like, so that dust and splinters fit it |  | yes |
| [`plugin.scene.sweep(x, y, z, radius, height, dx, dy, dz)`](#plugin-scene-sweep) | Asks how far a capsule can go in a straight line |  | yes |
| [`plugin.scene.walk(x, y, z, radius, height, dx, dy, dz)`](#plugin-scene-walk) | Moves something that walks |  | yes |
| [`plugin.scene.ray(x, y, z, dx, dy, dz, reach)`](#plugin-scene-ray) | Asks what a straight line meets first |  | yes |
| [`plugin.scene.entry(number)`](#plugin-scene-entry) | Tells where the scene says that people start |  | yes |
| [`plugin.scene.add_shape(corners[, material])`](#plugin-scene-add-shape) | Puts triangles in the way | yes |  |
| [`shape:remove()`](#shape-remove) | Takes it out of the scene | yes |  |
| [`plugin.body(model)`](#plugin-body) | Makes a figure whose bones the plugin moves | yes |  |
| [`body:pose(values[, cut])`](#body-pose) | Says where all bones are at the end of this step | yes |  |
| [`body:set_surface(path[, material])`](#body-set-surface) | Gives a material a surface that you have written | yes |  |
| [`body:set(name, value)`](#body-set) | Changes a value of its surfaces, for this one alone | yes |  |
| [`body:remove()`](#body-remove) | Takes the figure away | yes |  |
| [`plugin.person(graph, x, y, z, yaw[, options])`](#plugin-person) | Puts somebody there who follows a [graph of movements](motion | yes |  |
| [`person:set(name, value)`](#person-set) | Sets a value of his graph, such as `set("speed", 3)` | yes |  |
| [`person:get(name)`](#person-get) | Reads a value of his graph as it is now |  | yes |
| [`person:face(yaw)`](#person-face) | Lets him turn to a direction, as fast as `turns` in his graph allows | yes |  |
| [`person:send(event[, blow])`](#person-send) | Sends an event to his graph, such as `send("attack")` | yes |  |
| [`person:hold(seconds)`](#person-hold) | Stops him and everything that he does for so long | yes |  |
| [`person:can(event)`](#person-can) | Asks whether an event would do something right now, for example whether the next strike can follow |  | yes |
| [`person:state([into][, layer])`](#person-state) | Tells what he does at the moment |  | yes |
| [`person:place()`](#person-place) | Tells where he stands |  | yes |
| [`person:bone(bone[, into])`](#person-bone) | Tells where one of his bones is at the end of the last step |  | yes |
| [`person:get_pose([values])`](#person-get-pose) | Reads all of his bones at once |  |  |
| [`person:move(x, y, z[, yaw])`](#person-move) | Puts him somewhere else at once, to bring him back or to take him to another place | yes |  |
| [`person:set_surface(path[, material])`](#person-set-surface) | Gives a material a surface that you have written | yes |  |
| [`person:remove()`](#person-remove) | Takes him away | yes |  |
| [`plugin.on_hit(f)`](#plugin-on-hit) | Calls `f(who, other, hit)` when somebody hits somebody | yes |  |
| [`plugin.on_bump(f)`](#plugin-on-bump) | Calls `f(who, other, bump)` when a loose body flies into something | yes |  |
| [`plugin.target(x, y, z, radius, height)`](#plugin-target) | Puts up something that people can hit, and that is not drawn | yes |  |
| [`target:move(x, y, z[, height])`](#target-move) | Moves it to a place | yes |  |
| [`target:remove()`](#target-remove) | Takes it away | yes |  |
| [`plugin.set_parameter(name, value)`](#plugin-set-parameter) | Changes one of the [parameters](parameters | yes |  |
| [`plugin.parameters()`](#plugin-parameters) | Lists the [parameters](parameters |  | yes |
| [`plugin.scene.people(x, y, z, radius, dx, dy, dz[, options])`](#plugin-scene-people) | Finds everybody whom a ball touches |  | yes |
| [`plugin.shapes()`](#plugin-shapes) | A place for triangles that are written anew all the time | yes |  |
| [`shapes:triangles(vertices[, options])`](#shapes-triangles) | Adds triangles to what is shown until the next `on_frame`, drawn in this order | yes |  |
| [`shapes:remove()`](#shapes-remove) | Removes the triangles and the place for them | yes |  |
| [`plugin.view()`](#plugin-view) | Tells where the camera is |  | yes |
| [`plugin.set_view([view])`](#plugin-set-view) | Points the camera, until the next call | yes |  |
| [`plugin.scene.add_model(path, x, y, z, yaw)`](#plugin-scene-add-model) | Puts up a model that stands still | yes |  |
| [`model:set_surface(path[, material])`](#model-set-surface) | Gives a material a surface that you have written | yes |  |
| [`model:set(name, value)`](#model-set) | Changes a value of its surfaces, for this one alone | yes |  |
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
| [`plugin.layers(line)`](#plugin-layers) | Asks which plugins lie over the module and who has changed what | yes |  |
| [`plugin.log(text[, ...])`](#plugin-log) | Writes a line to the log |  |  |
| [`plugin.stopwatch()`](#plugin-stopwatch) | Reads a fine clock, to measure how long code takes |  | yes |
| [`plugin.say(zh[, en][, ...])`](#plugin-say) | Picks the text in the language of the game |  | yes |
| [`plugin.spaced(text)`](#plugin-spaced) | Puts spaces between Chinese characters, for fonts that have none of their own |  | yes |

<a id="plugin-on-step"></a>
## `plugin.on_step(f)`

Calls `f(step)` 60 times a second, whatever the number of pictures. Everything that decides what happens belongs here: the same events give the same result.

<a id="plugin-on-frame"></a>
## `plugin.on_frame(f)`

Calls `f(frame)` after the steps that are due and before they are shown, about 60 times a second. The engine makes the pictures in between. For what is only looked at: the camera, trails, sparks.

<a id="plugin-on-mission-start"></a>
## `plugin.on_mission_start(f)`

Calls `f()` before the first step of a scene.

<a id="plugin-on-mission-frame"></a>
## `plugin.on_mission_frame(f)`

Calls `f()` at the same moments as [`plugin.on_frame`](#plugin-on-frame). The name that both engines know.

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

<a id="plugin-scene-surface"></a>
## `plugin.scene.surface(x, y, z[, reach])`

Asks what the ground below a place looks like, so that dust and splinters fit it. This takes some 30 microseconds, as long as dozens of calls of `plugin.scene.ground`, so ask at the moment when it is needed and not in every step. The first question at a model of a plugin also reads the images of the model.

| | | |
|---|---|---|
| `x` `y` `z` | number | Metres, in the world. |
| `reach` | number above 0, may be left out | How far down to look, in metres. 1 if it is left out. |

Gives a table. What the highest surface at or below the place looks like, or nil.

| | | |
|---|---|---|
| `z` | number | Its height. |
| `soil` | text, not always there | The kind of ground that is painted there, such as `turf`, also under a plant or a prop. nil where there is no such ground, as in rooms. |
| `surface` | text, not always there | The material that is seen there. On a prop that of its mesh, and on the ground the same as `soil`. On a model that a plugin has put up it is that of the model. nil where nothing is seen, as on a shape without a model. |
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

Moves something that walks. It slides along walls and edges, goes up and down steps and slopes, stays on the ground in between, and goes nowhere where its head has no room. Every wall stays `radius` away from its middle, so a gap has to be twice as wide. People of the original have a radius of 0.3, and a height of 1.75 if they are of the usual size. With these it gets up steps of 52 cm and slopes of 66 degrees, and the more the higher it is.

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

<a id="body-set-surface"></a>
## `body:set_surface(path[, material])`

Gives a material a surface that you have written: it can swell, glow and change its colour. One that the material has already is replaced, with its values. A file that is saved while the game runs is used at once.

| | | |
|---|---|---|
| `path` | text | A [surface](surfaces.md) in the folder of the plugin, such as `surfaces/black_matter`. `.wgsl` may be left out. |
| `material` | text, may be left out | The material of the model that gets it. Without a name, all get it that have none of their own. |

<a id="body-set"></a>
## `body:set(name, value)`

Changes a value of its surfaces, for this one alone. Pictures between two steps show it in between, as they do with bones.

| | | |
|---|---|---|
| `name` | text | A value that the file of the surface declares. |
| `value` |  | A number, or a list for a value of several numbers, such as `{ 1, 0.1, 0 }`. A number beyond its limits counts as the nearest that is allowed. |

<a id="body-remove"></a>
## `body:remove()`

Takes the figure away.

<a id="plugin-person"></a>
## `plugin.person(graph, x, y, z, yaw[, options])`

Puts somebody there who follows a [graph of movements](motion.md). The engine joins the movements, keeps the feet on the ground, lets people fly and get up, and draws them. A graph that is saved while the game runs is followed at once.

| | | |
|---|---|---|
| `graph` | text | The path of a [graph](motion.md#file) in the folder of the plugin. The graph names the model. |
| `x` `y` `z` | number | Metres, in the world. |
| `yaw` | number | Where he looks, as in `plugin.view()`. |
| `options` | table, may be left out | `model` is the path of another model with the same bones, instead of the one that the graph names. |

Gives `person`. `person.bones`, `person.names` and `person.rest` are the same as those of a [`body`](#plugin-body), and `sound:play` takes a person as its `body`. A person is always the same object, wherever a plugin gets him from: `who == enemy` compares two, and `health[who]` keeps something for him.

<a id="person-set"></a>
## `person:set(name, value)`

Sets a value of his graph, such as `set("speed", 3)`. After `set("alive", false)`, rules that ask for `alive` do not apply any more, and he stays where he falls. A name that both his graph and a surface have is set in both.

| | | |
|---|---|---|
| `name` | text | One of the `takes` of his graph, `alive`, or a value of a [surface](surfaces.md) on him. |
| `value` |  | A number, and true or false for `alive`. A value of a surface may be a list of numbers. |

<a id="person-get"></a>
## `person:get(name)`

Reads a value of his graph as it is now. A value with a `change` gets to what was set little by little.

| | | |
|---|---|---|
| `name` | text | One of the `takes` of his graph. |

Gives number.

<a id="person-face"></a>
## `person:face(yaw)`

Lets him turn to a direction, as fast as `turns` in his graph allows. He does not turn while he flies.

| | | |
|---|---|---|
| `yaw` | number | As in `plugin.view()`: 0 looks along +Y, and to the left is more. |

<a id="person-send"></a>
## `person:send(event[, blow])`

Sends an event to his graph, such as `send("attack")`. The rules of the graph decide what follows.

| | | |
|---|---|---|
| `event` | text | A name that a rule of his graph waits for with `on`. |
| `blow` | table, may be left out | What strikes him, see [`blow`](#blow). |

Gives true or false. false if he has already felt a blow of this number.

<a id="person-hold"></a>
## `person:hold(seconds)`

Stops him and everything that he does for so long. Then he goes on from the same pose at the same speed. It is for the moment in which a blow lands.

<a id="person-can"></a>
## `person:can(event)`

Asks whether an event would do something right now, for example whether the next strike can follow.

| | | |
|---|---|---|
| `event` | text | A name that a rule of his graph waits for with `on`. |

Gives true or false.

<a id="person-state"></a>
## `person:state([into][, layer])`

Tells what he does at the moment.

| | | |
|---|---|---|
| `into` | table, may be left out | A table that is filled and given back, instead of making another one. |
| `layer` | text, may be left out | A [layer](motion.md#layers) of his graph instead of the whole body. |

Gives a table. nil if the layer does nothing.

| | | |
|---|---|---|
| `name` | text | The state. |
| `time` | number | Seconds since it began. |
| `done` | true or false | Whether its movement is over. |
| `strikes` | true or false | Whether he can hit somebody at this moment. |
| `flies` | true or false | Whether his body is loose: it flies, rolls or lies there. |

<a id="person-place"></a>
## `person:place()`

Tells where he stands. It follows his body while he flies.

Gives several values. Write `local x, y, z, yaw = who:place()`.

| | | |
|---|---|---|
| `x` `y` `z` | number | Metres, in the world. |
| `yaw` | number | Where he looks. |

<a id="person-bone"></a>
## `person:bone(bone[, into])`

Tells where one of his bones is at the end of the last step.

| | | |
|---|---|---|
| `bone` |  | Its name or its number. |
| `into` | table, may be left out | A table that is filled and given back. |

Gives a table. 

| | | |
|---|---|---|
| `x` `y` `z` | number | Metres, in the world. |
| `qx` `qy` `qz` `qw` | number | How it is turned since the model stood at rest, as in `body:pose`. |

<a id="person-get-pose"></a>
## `person:get_pose([values])`

Reads all of his bones at once.

| | | |
|---|---|---|
| `values` | list of numbers, may be left out | A table or an array of `ffi` that is filled and given back. |

Gives list of numbers. Ten for each bone, just as [`body:pose`](#body-pose) takes them.

<a id="person-move"></a>
## `person:move(x, y, z[, yaw])`

Puts him somewhere else at once, to bring him back or to take him to another place. He begins anew, as if he had just been placed: in the state of `start`, at rest, and not in the air. What was `set` stays. Pictures show nothing in between.

| | | |
|---|---|---|
| `x` `y` `z` | number | Metres, in the world. |
| `yaw` | number, may be left out | The same as before if left out. |

<a id="person-set-surface"></a>
## `person:set_surface(path[, material])`

Gives a material a surface that you have written: it can swell, glow and change its colour. One that the material has already is replaced, with its values. A file that is saved while the game runs is used at once.

| | | |
|---|---|---|
| `path` | text | A [surface](surfaces.md) in the folder of the plugin, such as `surfaces/black_matter`. `.wgsl` may be left out. |
| `material` | text, may be left out | The material of the model that gets it. Without a name, all get it that have none of their own. |

<a id="person-remove"></a>
## `person:remove()`

Takes him away.

<a id="plugin-on-hit"></a>
## `plugin.on_hit(f)`

Calls `f(who, other, hit)` when somebody hits somebody. `who` strikes, `other` is the person or the [`target`](#plugin-target) that is hit, and [`hit`](#hit) says how. A blow is told once for each one whom it hits, before the next `on_step`. Every plugin hears of all blows, also of those of people that other plugins have placed. The engine only tells: whether anybody is pushed, stopped or hurt is up to plugins.

<a id="plugin-on-bump"></a>
## `plugin.on_bump(f)`

Calls `f(who, other, bump)` when a loose body flies into something. `who` is the one who flies, and `other` is the person or the [`target`](#plugin-target) that he hits, or nil if it is the scene. [`bump`](#bump) says how. It is told before the next `on_step`, after `on_hit`, and every plugin hears of all of them. In one flight, each person and each target is told once; a new blow begins a new flight. Whoever is slower than 1 m/s against somebody, or 3 m/s against the scene, only touches, and that is not told: 3 m/s is a fall from half a metre. What the one who is hit does is up to his graph, which gets the event [`bumped`](motion.md#blows), whether a plugin listens or not.

<a id="plugin-target"></a>
## `plugin.target(x, y, z, radius, height)`

Puts up something that people can hit, and that is not drawn. It is for whoever is no `person`, such as a hero whose bones the plugin moves.

| | | |
|---|---|---|
| `x` `y` `z` | number | The lowest point of the capsule, in metres. |
| `radius` | number above 0 |  |
| `height` | number above 0 | Of the whole capsule, which is always upright. |

Gives `target`.

<a id="target-move"></a>
## `target:move(x, y, z[, height])`

Moves it to a place.

| | | |
|---|---|---|
| `x` `y` `z` | number | Metres, in the world. |
| `height` | number above 0, may be left out | How high it is from now on, for example during a roll. |

<a id="target-remove"></a>
## `target:remove()`

Takes it away.

<a id="plugin-set-parameter"></a>
## `plugin.set_parameter(name, value)`

Changes one of the [parameters](parameters.md) of the engine for everybody, from the next step on, such as how fast [people turn while they walk](motion.md#walking). If several plugins set the same one, the last counts, and the player counts before all of them. When a plugin ends, what it has set ends with it.

| | | |
|---|---|---|
| `name` | text | One of [`plugin.parameters()`](#plugin-parameters), such as `walk.brakes`. |
| `value` |  | A number, or true or false for what is on or off. The nearest number that is allowed is taken. |

<a id="plugin-parameters"></a>
## `plugin.parameters()`

Lists the [parameters](parameters.md) of the engine as they are at present.

Gives a list of tables. 

| | | |
|---|---|---|
| `name` | text |  |
| `value` |  | What it is at present: a number, or true or false. |
| `start` |  | What it is if nobody changes it. |
| `from` `to` | number, not always there | The limits of a number. |
| `text` | text | What it does, in the language of the player. |
| `origin` | text | Where `start` comes from: the original, a file of it, or this engine. |
| `by` | text, not always there | Who has changed it: a module, a plugin or the player. |

<a id="plugin-scene-people"></a>
## `plugin.scene.people(x, y, z, radius, dx, dy, dz[, options])`

Finds everybody whom a ball touches: whom a claw or an arrow hits, or who is near. It goes by the shape of the bodies, and not by one wide cylinder around each.

| | | |
|---|---|---|
| `x` `y` `z` | number | The middle of a ball, in metres. |
| `radius` | number above 0 |  |
| `dx` `dy` `dz` | number | How far the ball goes, in metres. 0, 0, 0 for one that stays where it is. |
| `options` | table, may be left out | `except` is a person, a target or a list of them that do not count, such as the one who strikes. `into` is a list from before, which is filled again and given back. |

Gives a list of tables. Those whom it meets first come first.

| | | |
|---|---|---|
| `who` | person or target |  |
| `x` `y` `z` | number | Where the ball touches him. |
| `bone` | text, not always there | The name of the bone that is there. A shield and a weapon have their own. nil for a target. |
| `share` | number | From 0 to 1, how much of its way the ball has gone. |

<a id="plugin-shapes"></a>
## `plugin.shapes()`

A place for triangles that are written anew all the time.

Gives `shapes`.

<a id="shapes-triangles"></a>
## `shapes:triangles(vertices[, options])`

Adds triangles to what is shown until the next `on_frame`, drawn in this order. After that they are gone, so `on_frame` is the place to write them.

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

Points the camera, until the next call. For the pictures in between, views are joined like bones.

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

<a id="model-set-surface"></a>
## `model:set_surface(path[, material])`

Gives a material a surface that you have written: it can swell, glow and change its colour. One that the material has already is replaced, with its values. A file that is saved while the game runs is used at once.

| | | |
|---|---|---|
| `path` | text | A [surface](surfaces.md) in the folder of the plugin, such as `surfaces/black_matter`. `.wgsl` may be left out. |
| `material` | text, may be left out | The material of the model that gets it. Without a name, all get it that have none of their own. |

<a id="model-set"></a>
## `model:set(name, value)`

Changes a value of its surfaces, for this one alone. Pictures between two steps show it in between, as they do with bones.

| | | |
|---|---|---|
| `name` | text | A value that the file of the surface declares. |
| `value` |  | A number, or a list for a value of several numbers, such as `{ 1, 0.1, 0 }`. A number beyond its limits counts as the nearest that is allowed. |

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

<a id="plugin-layers"></a>
## `plugin.layers(line)`

Asks which plugins lie over the module and who has changed what. A plugin can also ask to switch others or to change their order; the player decides. The first question about a large module takes some tenths of a second.

| | | |
|---|---|---|
| `line` | text | A command with what belongs to it, such as `who itm_sword.value`. [Plugins that change a module](plugins.md#commands) has all of them. What it changes happens only after the player has agreed on the command line, and `export` is not for plugins. |

Gives table. The answer, as the command line and agents get it.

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

<a id="hit"></a>
## `hit`

What `f` receives in `plugin.on_hit`.

| | | |
|---|---|---|
| `x` `y` `z` | number | Where the blow lands. |
| `dx` `dy` `dz` | number | Which way the weapon or the fist goes there, one metre long. |
| `speed` | number | Metres a second. |
| `bone` | text, not always there | The name of the bone that is hit. If it is that of a shield or of a weapon, the blow was caught. nil for a target. |
| `with` | text | The name of the bone that strikes. |
| `state` | text | The state of the one who strikes, so that each strike can do its own harm. |
| `blow` | number | The number of this blow, which `person:send` takes as it is. |

<a id="bump"></a>
## `bump`

What `f` receives in `plugin.on_bump`.

| | | |
|---|---|---|
| `x` `y` `z` | number | Where they touch. |
| `dx` `dy` `dz` | number | Which way he flew, one metre long. |
| `speed` | number | How fast he came towards the other one or the surface, in metres a second. |
| `push` | number, not always there | How hard the other one is hit: as many metres as somebody flies who is thrown so. It is what the graph gets with `bumped`. nil for the scene. |
| `with` | text | The name of the bone with which he hits first. |
| `bone` | text, not always there | The name of the bone that is hit. nil for a target and the scene. |
| `by` | person or target, not always there | Who has thrown him. Whoever is knocked over by him and flies into somebody else passes it on. nil if nobody knows, or if that one is gone. |
| `blow` | number, not always there | The number of the blow that has thrown him. |
| `nx` `ny` `nz` | number, not always there | Which way the surface faces. `nz` is close to 1 for a floor and close to 0 for a wall. nil for people and targets. |
| `material` | text, not always there | The name of the surface, as `plugin.scene.ground` gives it. nil for people and targets. |

<a id="blow"></a>
## `blow`

What `person:send` takes as its second value. Everything may be left out.

| | | |
|---|---|---|
| `dx` `dy` | number, not always there | Which way it pushes him over the ground, however long that is. |
| `push` | number, not always there | How many metres. The rules of the graph say from how many on he staggers, slides or flies. |
| `lift` | number, not always there | How many metres higher a loose body gets than it was. `push` still says how far away it lands. Without it, the push decides how high the arc is. |
| `x` `y` `z` | number, not always there | Where it lands. A loose body spins if that is above or below its middle. |
| `hold` | number, not always there | Seconds for which he stops, as in `person:hold`. |
| `blow` | number, not always there | The number of the blow. Only the first one with the same number counts. |
| `by` | person or target, not always there | Who strikes, for [`bump.by`](#bump). With `blow = hit.blow` it can be left out: the engine knows who has struck that blow. |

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
| `length` | number | Seconds since the call before. After a pause, only the time that the game makes up for: 0.12 at most. |
| `part` | number | From 0 to 1, where that moment lies between the step before the last and the last. It is 1 in a window. |
| `mouse` | table | How far the mouse has moved since the call before: `x` to the right and `y` down, in counts of its sensor. The number of calls decides how this is split up, so it is only for what does not change the course of the game. [Otherwise](script.md#events) use the events of `on_step`. |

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

<a id="rules"></a>
## `game.rules`

What the engine decides in a mission unless a plugin does, see [Rules](script.md#rules). A function gets what stands under "Takes" and behind that the usual answer.

| Rule | Decides | Takes | Gives |
|---|---|---|---|
| `speed` | How fast somebody can go now. | `agent`: the number of the agent | `speed`: metres a second |
| `damage` | What a strike does. | `by`: who does it; `to`: whom it hits; `weapon`: the item in the hand, or -1; `way`: 0 for a thrust, 1 from the right, 2 from the left, 3 from above | `points`: points of damage before armor; `hurts`: 0 for cut, 1 for pierce, 2 for blunt |
| `shot` | What an arrow, a bolt or something thrown does. | `by`: who does it; `to`: whom it hits; `weapon`: the item in the hand, or -1; `missile`: the item that has flown | `points`: points of damage before armor; `hurts`: 0 for cut, 1 for pierce, 2 for blunt |
| `charge` | What a horse does to whom it runs into. | `by`: who rides it; `to`: whom it hits; `horse`: the agent that is the horse | `points`: points of damage before armor |
| `target` | Whom somebody goes for. | `agent`: the number of the agent | `target`: an agent, or -1 for nobody |
| `strike` | Whether somebody begins a strike or draws his bow now, and which way. | `agent`: the number of the agent; `target`: whom he goes for | `way`: as for `damage`, or -1 for not now |
| `parry` | How somebody meets a strike that comes at him. | `agent`: the number of the agent; `by`: who does it; `way`: 0 for a thrust, 1 from the right, 2 from the left, 3 from above | `way`: the way that he parries, or -1 for not at all |
| `rows` | How a division stands. | `team`: the number of the team; `division`: the number of the division; `count`: how many they are | `abreast`: how many stand side by side; `apart`: metres from one to the next |
| `flee` | Whether somebody runs away. | `agent`: the number of the agent | `flees`: 1 if he does |

<a id="manage"></a>
## `game.manage`

What the player decides about himself, his things and his people. The screens of the engine use the same. Each does it and gives a number, or gives nothing and the reason, and then nothing has changed: `local price, why = game.manage.buy(merchant, 10)`. Everything is given in whole numbers, and places and stacks are counted from 0.

| Call | What it does |
|---|---|
| `raise_attribute(troop, attribute)` | Spends a point on strength, agility, intelligence or charisma, which are 0 to 3. The answer is its new value. |
| `raise_skill(troop, skill)` | Spends a point on a skill. The answer is its new level. |
| `raise_proficiency(troop, proficiency)` | Spends weapon points on one more of a proficiency, which is 0 to 6 by `wpt_`. The answer is its new value. |
| `move_thing(troop, place, to_troop, to_place)` | Moves a thing to another place. What lies there comes back, and two quivers of the same kind are put together. Places 0 to 9 are at hand, and the baggage is behind them. Between both sides of an open trade it is bought or sold. |
| `pass_thing(troop, place, to_troop)` | Puts a thing into the first empty place of somebody's baggage. While the window of a companion is open, it goes where he wears it. |
| `move_members(party, stack, down)` | Moves a stack of a party so many places down, or up with a number below 0. The answer is its new place. |
| `move_prisoners(party, stack, down)` | The same with prisoners. |
| `talk_with_member(party, stack)` | Begins a talk with somebody of a stack in the player's party. |
| `talk_with_prisoner(party, stack)` | The same with a prisoner. |
| `classify(troop, division)` | Puts all soldiers of a troop into another division, from 0 to 8. The first three are infantry, archers and cavalry. |
| `dismiss_members(party, stack, count)` | Sends soldiers of the player's party away for good. Heroes stay. The answer is how many have gone. |
| `free_prisoners(party, stack, count)` | The same with prisoners. |
| `exchange_members(party, stack, to_party, count)` | Members go over from the player's party to another one, or the other way. The wounded go first. The answer is how many have gone. |
| `exchange_prisoners(party, stack, to_party, count)` | The same with prisoners. |
| `promote(stack, way, count)` | Soldiers of the player's party become something better, by the first or second way, 0 or 1. The answer is what that has cost. |
| `hire(from_party, troop, count)` | The player hires people of another party, as many of them as he can pay and has room for. The answer is what they have cost. |
| `sell_prisoners(troop, count)` | The player sells prisoners. The answer is what they have brought. |
| `buy(merchant, place)` | The player buys what a merchant has in this place. The answer is the price. While the window for trading with him is open, it is paid when that closes. |
| `sell(merchant, place)` | The player sells a merchant what he has in this place himself. The answer is the price. |
| `take_back(merchant, place)` | The player takes back what he has just sold, for the same money. |
| `give_back(merchant, place)` | The player returns what he has just bought, for the same money. |
| `wear_best(troop)` | Somebody puts on the best that he has, as `troop_equip_items` does. |
| `open_goods(kind, troop)` | Opens the window of things: 0 with the player's own, 1 with what was found, 2 to trade, 3 with a chest, 4 with what a companion wears. The troop is whose things are on the other side. For 0 it does not matter. |
| `open_people(kind, party)` | Opens the window of the party: 0 with the player's own, 1 to exchange people with another party, 2 to sell prisoners, 3 to hire, 4 with those who were freed or caught, 5 as 0 in a scene, 6 as 1 with heroes and leaders, 7 only to give. For 0, 2 and 5 the party does not matter. |
| `restore_people()` | Brings back both parties and the money of both sides as they were when the window of the party opened. |
| `close_window(agrees)` | Closes the window of things or of the party, and pays for what was traded. With 0 it stays open if something has to be answered first, such as whether things may be lost, and the reason is given. With 1 all of that is agreed to. |
