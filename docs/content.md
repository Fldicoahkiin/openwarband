# Models, animation and effects

[README](../README.md) · [Roadmap](roadmap.md) · **Models, animation and effects** · [Plugins in Lua](script.md) · [AI interface](ai.md) · [中文](zh-CN/content.md)

Models, movements, effects, surfaces and sounds are ordinary files in the folder of a plugin. They work without being converted, and when you save one, the running game picks it up. Here is a man of blocks who walks in circles.

Make a folder `plugins/walker`, copy `man.glb` and `man.lua` into it from [`examples/figure`](../examples/figure), and write a `main.lua`:

```lua
local man = plugin.person("man.lua", 0, -6, 0, 0)     -- somebody who follows man.lua, where he stands, where he looks
man:set("speed", 1.4)
plugin.on_step(function(step) man:face(step.time / 3) end)
```

```sh
cargo run --release --bin openwarband-window -- plugins/walker
```

| What you bring | In the plugin | How to write it |
|---|---|---|
| A model that stands still, or whose bones the plugin gives | [`plugin.body`](script.md#model), [`plugin.scene.add_model`](script-api.md#plugin-scene-add-model) | [Reading models and motions](model.md) |
| Somebody who walks, fights and falls: a graph, and a model with movements | [`plugin.person`](script.md#people) | The [tutorial](motion-tutorial.md), then [Movement](motion.md) |
| A landing, a blast, a fire: particles, cracks, shaking and sound | [`plugin.effect`](script.md#effects) | [Effects](effects.md) |
| A surface that glows, dissolves or swells | `set_surface` | [Surfaces](surfaces.md) |
| A sound on its own | [`plugin.sound`](script.md#effects) | [Sounds](script-api.md#plugin-sound) |

<a id="files"></a>
## When you save a file

| Saved | What happens |
|---|---|
| A graph | Within a second, everybody who follows it has the new version and goes on with what he is doing |
| An effect | Half a second later, the next one that starts is the new one |
| A surface | Everything that wears it changes once its shaders are made |
| A sound | The next time it plays, it is the new one |
| A model, `main.lua` | The plugin loads again |

If a file is broken, the last good version stays, and the message says which file, where, and what to do.

<a id="formats"></a>
## Formats

| Kind | Used directly |
|---|---|
| Models with movements of their own | GLB, glTF, FBX, PMX, SMD |
| Objects without a skeleton | OBJ |
| [ ] Files with only a motion | VMD, BVH, and FBX and GLB without a mesh. So far they are [only good for pictures](model.md#motions) |
| Textures of models | DDS, PNG, JPEG, TGA, BMP, WebP, KTX2 |
| Pictures for particles | PNG |
| Sounds | WAV, OGG Vorbis, MP3, FLAC |
| BRF files and skyboxes of Warband | Read with the [scenes](places.md) of the game and of modules |
| [ ] BRF files in a plugin | A model in one of them is put up by the path of the file |
| [ ] A sky of your own | HDR, EXR |

GLB is the first choice for models. Mesh, skeleton, skin, movements, morphs and textures are in one file, and the common modeling programs export it. Compression and older ways of writing that GLB files from the web often have are read as well, such as Draco, meshopt, integer coordinates, WebP textures and specular-glossiness materials. Project files of Blender, 3ds Max and Maya have to be exported as GLB or FBX first. What is read of each format and what is not is under [Formats](model.md#formats) of models.

<a id="skeleton"></a>
## Changing a skeleton while it runs

The skeleton in a model file is how a character starts. Each one can be changed on its own while the game runs. A change counts from the next step, and others with the same model stay as they are. What works today is to switch the whole body between its movements and physics, see `bones` under [States](motion.md#states).

- [ ] Each bone follows the movement, physics or code on its own, or a mix of them. A wounded arm hangs down while the rest goes on
- [ ] A bone can be hidden. Its skin is not drawn and can no longer be hit
- [ ] Bones can be added, removed and moved to another parent: a tentacle grows, a weapon goes from the hand to the back
- [ ] Constraints can be added, removed, and changed in strength and range at any time: fixed, hinge, ball joint with limits, spring, IK, look at, follow. One can connect two characters, or a character and an object, to hold an enemy, ride on somebody or be tied to a rope. It can break under too much force and send an event
- [ ] Severed limbs: the cut goes through a bone, the body hides that part, and the part becomes an object of its own with the pose and speed it had. A material closes the cut. The other movements go on, and the graph knows what is missing and can use others
- [ ] A step of your own between any two of these: the graph, layers, constraints and corrections, body physics, skinning. It reads and changes the pose of every bone, and it can also take the place of one of them

<a id="body"></a>
## Body physics

- [ ] Hair, skirts, capes and pendants swing with the body, and touch it without passing through. Rigid bodies and joints in a model file, such as PMX, are used as they are. For other models, the graph names the chains of bones that swing, with their softness, drag and greatest angle. It looks the same at any frame rate. Farther from the camera something cheaper takes over, and beyond that only the movement plays

<a id="shaders"></a>
## Shaders

There are three ways, each with more freedom than the one before:

| Way | What to write | Good for |
|---|---|---|
| Material parameters | Colour, metal, roughness and textures in the model file, and no code | Most models |
| [Surface functions](surfaces.md) | A few lines of WGSL that return colour, normal, glow and movement of vertices | Flowing dark matter, dissolving, wind |
| [A step of the picture](visuals.md) | Whole shaders and the images they need, with depth, normals, motion, lights and shadows at hand | Full-screen effects, special rendering |

One WGSL text works on Vulkan and on Direct3D 11.

<a id="tuning"></a>
## Tuning while playing

The [settings](script.md#others) of a plugin and every number in the files of its [effects](effects.md#numbers) and [surfaces](surfaces.md#saving) can be changed while the game runs. You do not have to declare them anywhere else. Each has a name, a range, the value in the file and what it is for. Numbers of the engine can be changed too, see [Parameters](parameters.md).

An AI lists and changes them with the tool [`values`](ai-tools.md#values), and gets pictures back to check. What is tried works as if it stood in the file. Good values go back into the file they came from. Only the numbers that changed are written, and comments and spaces stay where they are.

- [ ] A panel in the game has sliders for them, and the result shows at once
- [ ] Numbers of graphs are listed too
- [ ] A preview program opens a model, a movement or an effect without the game, loops it and steps through it. So far, [`picture`](model.md) draws a model, and [`film`](motion.md#tools) makes a series of pictures of a movement
