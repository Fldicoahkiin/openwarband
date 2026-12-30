# Reading models and motions

[README](../README.md) · [Models, animation and effects](content.md) · **Reading models** · [Movement](motion.md) · [Plugins in Lua](script.md) · [中文](zh-CN/model.md)

Models in GLB, glTF, FBX, PMX, OBJ and SMD work as soon as they are in the folder of a plugin. Nothing has to be converted. See what the engine reads from a file, and draw a picture of it without a window:

```sh
cargo run --release -p openwarband-model --example inspect -- --losses examples/figure/man.glb
cargo run --release -p openwarband-model --example picture -- man.png examples/figure/man.glb
```

`inspect` counts bones, triangles, materials, images, morphs and motions. With `--losses` it lists [what could not be read as it is](#losses). `picture` draws the model beside a post with a stripe for every 10 cm, which shows whether its size and its direction are right.

- [In a plugin](#use)
- [Formats](#formats)
- [Materials](#materials)
- [Axes and units](#axes)
- [Motions](#motions)
- [MMD models](#mmd)
- [What is lost](#losses)
- [Limits](#limits)
- [From a Rust program](#program)
- [Add a format](#add)

<a id="use"></a>
## In a plugin

```lua
plugin.scene.add_model("statue.glb", 0, 5, 0, 0)          -- stands there, is only drawn, and stops nobody
local golem = plugin.body("golem.glb")                     -- the plugin gives its bones in each step
local man = plugin.person("man.lua", 0, 6, 0, math.pi)     -- moves by himself; the graph man.lua names the model
```

What each of them takes is under [`add_model`](script-api.md#plugin-scene-add-model), [Bodies](script.md#model) and [People](script.md#people), and [Movement](motion.md) says how a graph is written. When you save a model, the plugin loads again and shows the new one. **If its images are files of their own, save the model again after you change an image.** The engine looks at the time of the model file. Images inside a GLB file come with it.

In the game, a vertex follows the four bones that weigh the most.

- [ ] Morphs, such as expressions, play in the game. So far only `picture` shows them

<a id="formats"></a>
## Formats

The engine recognises a file by its content. A name with the wrong extension does not matter.

| Format | What is read |
|---|---|
| GLB, glTF 2.0 | Meshes, skins with any number of joints, morphs, all three kinds of interpolation, sparse and quantised numbers, Draco, meshopt, PNG, JPEG, WebP, KTX2 and DDS images, texture transforms, metal and roughness, specular and gloss, emission, unlit surfaces |
| FBX, binary and text | Meshes, skins, also with dual quaternions, blend shapes, materials with embedded images, curves with their tangents, every order of axes, rotations before and after, pivots, several stacks, files with only a motion |
| PMX 2.0 and 2.1 | Everything but soft bodies: all skinning kinds, all morphs, the order of bones, IK, grants, fixed axes, colour ramps, sphere maps, outlines, rigid bodies and joints |
| VMD | Bones, morphs, camera, light, IK switches, visibility |
| BVH | Skeleton and motion, with channels in any order |
| OBJ with MTL | Meshes and materials |
| SMD | Skeleton, motion, meshes with weights, for Warband and for Valve's engine |

Where the usual files break the rules of their format, they are read in the way that makes sense, and the list of losses says so. For PMD, MD3, Blender, Maya, 3ds Max and archives, the message says what to export instead. A glTF file that requires an extension the engine does not know is refused, and the message names it.

- [ ] Soft bodies of PMX 2.1, lights and cameras of glTF and FBX, and everything else that `--losses` lists
- [ ] Vertices in SMD files that move the face (`vertexanimation`)
- [ ] A real file for each part of a format. These have been compared only with files that another program or a test wrote, so if one comes out wrong, please [open an issue](https://github.com/Fldicoahkiin/openwarband/issues) with the file: PMX 2.1, SDEF and QDEF skinning, grants without the source's own grant, VMD files with a camera, with light or with IK switches, turned textures in glTF, morphs, text files and images inside of FBX, and SMD and OBJ as a whole

<a id="materials"></a>
## Materials

| | GLB, glTF | FBX, OBJ | PMX |
|---|---|---|---|
| Normal map | With its strength. Green points up | Green points up | The format has none |
| Roughness and metal, point by point | From one image: green is roughness and blue is metal | Two grey images become one | The format has none |
| Reflected colour and gloss, point by point | From `KHR_materials_pbrSpecularGlossiness` | The colour, without gloss | The format has none |
| Occlusion | Red keeps out ambient light alone | Not read | The format has none |
| Light of its own | With its image | With its image | The format has none |

In GLB and glTF, an image is multiplied with the number beside it. In FBX and OBJ it takes the place of the number.

For a normal map, the engine needs to know which way the image runs over the surface. Tangents that the file brings are used as they are. Without them they are worked out with [MikkTSpace](http://www.mikktspace.com/), as most programs do that make normal maps. Images that are mirrored in the middle of a body come out right on both sides.

All images of a material need the same texture coordinates and the same scale. One that lies in another way than the colour is left out with a message.

- [ ] Images that lie in another way than the colour, such as shade that was worked out beforehand
- [ ] Images of gloss in FBX files, and images that end at their edge or are mirrored there instead of beginning again

<a id="axes"></a>
## Axes and units

In the engine, Z is up, the unit is a metre, and figures face +Y with their right hand towards +X. Each format is converted from these:

| Format | Right hand, front, up in the file | Unit |
|---|---|---|
| glTF | -X, +Z, +Y | 1 m |
| FBX | As the file says | As the file says |
| PMX, VMD | -X, -Z, +Y, left-handed | 0.08 m |
| BVH | -X, +Z, +Y | Judged by the skeleton |
| OBJ | -X, +Z, +Y | 1 m |
| SMD for Warband | +X, +Y, +Z | 0.1 m |
| SMD for Valve's engine | -X, -Y, +Z | 0.0254 m |

BVH and SMD do not name their unit, so the engine guesses it from the size of the skeleton. It measures the longest way along the bones from one end to another, which for a person is about 2.1 m from a hand to a foot, and takes the usual unit that comes closest. The list of losses says which. For things that are not the size of a person the guess is wrong. Save those as GLB, which has a unit.

An MMD unit counts as 8 cm, so the usual models, about 20 units high, are 1.6 m tall.

<a id="motions"></a>
## Motions

A [graph](motion.md) plays the movements that are in the model file, by their names.

- [ ] A graph takes movements from another file, such as VMD, BVH, or FBX with only a motion. Until then, put the movements and the model into one GLB file in a modeling program
- [ ] A motion fits a skeleton with other proportions or another pose at rest

Keys and curves stay as they are in the file. Some FBX motions cannot be told apart into translation, rotation and scale. They are sampled 60 times a second, and the list of losses says so: bones with pivots that turn, bones under scale that children do not take over, and motions in several layers.

`picture` can put a motion from another file onto a model. It matches bones by their names and does not fit the motion to other proportions. A BVH file has no rotations at rest, so its motion only fits a skeleton that has none either:

```sh
cargo run --release -p openwarband-model --example picture -- figure.png figure.pmx --motion dance.vmd --time 2.5
```

<a id="mmd"></a>
## MMD models

PMX files are read as they are. There is no need to remove bones, merge textures or store vertices for each frame.

| | What | Where it works |
|---|---|---|
| Mesh and textures | All of them | The game and `picture` |
| Skeleton | Every bone, with IK, grants (a bone takes over a share of another's motion) and fixed axes | `picture`. In the game, a plugin gives the bones |
| VMD motions | Curves of bones and morphs, IK switches | `picture`. For the game, see [Motions](#motions) |
| [ ] Colour ramps, sphere maps and outlines | They are read and not drawn yet | |
| Rigid bodies and joints | They are read and nothing swings yet, see [Body physics](content.md#body) | |

- [ ] An MMD model can also be a character in the game. The engine recognizes head, hands and feet by their standard names, so it can hold a weapon, wear a helmet, be hit, and play the actions of the original. In turn, a dance from a VMD file can be used on other human models. Where the guess is wrong, the graph corrects it

The skeleton is worked out in the order of the file:

1. Bone morphs change the pose.
2. Layer by layer, first the bones before the physics and then those after it, each bone takes over its grant and gets its place. Parents come before children, whatever their order in the file.
3. At the end of each layer, IK chains with their goal in it turn their links, in the order of their goals. Bones that depend on the links are worked out again.

IK has the rules of MMD: from the end of the chain to its root, each link turns the end towards the goal, link `n` by at most `n` times the angle of the file. Angles bounce off their limits in the first half of the iterations and stop there in the second. A knee that only turns around one axis does so from the start. A bone with a fixed axis turns by the angle of the key around that axis, whatever axis the key has.

When a leg has one chain for the ankle and one for the toes, the second one starts with the place that the toes have now. If MMD takes the place from before the leg moved, the foot looks different from MMD in some frames, rolled around the line to the toes by up to 58°.

Many MMD models may not be passed on or changed. Read the notes that came with a model before you publish anything with it.

<a id="losses"></a>
## What is lost

Whatever could not be taken over is listed item by item, and `inspect --losses` shows the list. An entry says what it is, what is different because of it, and what the author of the file can do:

```text
missing: the image `spa\skin.png` (entity not found). The surface has its plain colour. Keep the folders of the model together.
```

| Kind | Meaning |
|---|---|
| unread | In the file and not in the model |
| changed | In the model in another form, or resting on an assumption |
| repaired | The file breaks the rules of its format |
| missing | The file names something that is not there |

The same entry is counted instead of repeated. After 256 different ones, the rest is one entry with a number.

<a id="limits"></a>
## Limits

A file beyond these limits, or a broken one, gives a message and nothing worse. The model that was there before stays in use.

| | At most |
|---|---|
| One file | 2 GB |
| Memory of a model once it is read | 64 MB, or 64 times the size of its files if that is more, and 2 GB in any case |
| Bones and other nodes | 65,535. For somebody who follows a [graph](motion.md#limits), 4,096 |
| Files that a model names | 4,096. They are only looked for in the folder of the model and those below, and links are not followed |
| An image | 4096 × 4096 for any file. Up to 8192 × 8192 if the file has a byte for every 16 texels. No side above 16,384 |
| IK | 4 million places of bones for one pose. Chains beyond that are left out and listed |
| FBX motions that are sampled | 20 million steps through layers beyond the first. Bones beyond that stay at rest and are listed |

Where an image states its size more than once, all of them have to agree. KTX2 may hold ETC1S, UASTC, RGBA, BC1, BC3, BC4, BC5 or BC7. A WebP file may hold one still image.

<a id="program"></a>
## From a Rust program

The readers are a library of their own, `openwarband-model`. It reads files and does not write them.

```rust
use openwarband_model::{Readers, Rig};

let readers = Readers::default();
let model = readers.open("figure.pmx")?;
let motion = readers.open("dance.vmd")?;

// Match the motion to the model by names. What finds no partner is in `binding.losses`.
let (clip, binding) = motion.clips[0].bind(&motion, &model);

let rig = Rig::new(&model);
let mut pose = model.rest();
clip.apply(&model, 2.5, &mut pose);
let solved = rig.solve(&pose);
```

`solved.nodes` has the matrix of every bone, `solved.morphs` the weight of every morph, and `solved.shapes` the shapes that each mesh needs. `Skin::matrices` turns them into the matrices for skinning on the graphics card. `Model::deform` does the same on the processor, for any number of joints.

`Clip::apply` only changes the bones that a clip mentions, so several clips can be applied one after another, for example for the legs and for the face. `Readers::open` reads from a folder. For an archive, implement `Files` and pass a `Source` to `Readers::read`. `Source::assume` sets unit and axes for BVH, OBJ and SMD, and `Limits` sets the first three limits. They are for one model and one image. A program that loads many at once has to limit how many.

| A `Model` has | Contents |
|---|---|
| `nodes` | Bones and everything else with a place: name, parent, transform at rest |
| `meshes` | Vertices, triangles, any number of texture coordinate sets, joints and weights without a limit for each vertex, and shapes that only list the vertices they move |
| `skins`, `placements` | Which nodes carry a mesh, and where each mesh is shown |
| `materials`, `textures`, `images` | Colours are linear. The finish stays in the terms of the file: metal and roughness, specular and gloss, or a classic highlight with an exponent. Images stay packed until `Image::decode` |
| `morphs` | What a control changes: shapes, bones, materials, other morphs, or impulses on bodies |
| `constraints` | IK, grants, fixed axes, and bones that follow another model |
| `bodies`, `joints` | Rigid bodies and springs. They are read and not simulated |
| `clips` | Motions with the keys and curves of the file |
| `about` | Copyright, the author's terms and the program that wrote the file |
| `losses` | What is not in the model as it was in the file |

All indices are checked before a model is returned. Code that uses a model does not have to check them again.

<a id="add"></a>
## Add a format

Implement `Reader`, and add it to the list. `crates/model/tests/reader.rs` has this one in full:

```rust
struct Triangles;

impl Reader for Triangles {
    fn name(&self) -> &str { "TRI" }
    fn extensions(&self) -> &[&str] { &["tri"] }

    fn recognize(&self, source: &Source) -> Certainty {
        if source.bytes.starts_with(b"TRI1") { Certainty::Yes } else { Certainty::No }
    }

    fn read(&self, source: &Source) -> Result<Model> { /* … */ }
}

readers.add(Triangles);
```

- [ ] A plugin can add a format too. So far it goes into the engine's own list, in `crates/model/src/format/mod.rs`

What to keep to:

- `source.spend` or `source.spend_on` before you ask for memory whose size the file decides, also in loops. Work that takes no memory, such as following a chain of parents, is paid for in the same way.
- `Space` for axes and units: `Space::new` for any axes, `point`, `rotation` and `Mesh::convert` for the values.
- `source.beside` for files that this one names.
- `losses.add` with `format_args!` for everything that is left out, changed or assumed. Texts are cut while they are written.
- `model.checked` runs afterwards. A wrong index is an error there, and numbers that are infinite or undefined are repaired and listed.

A format needs three tests: a real file against values from another program, each of its lists repeated until the file has a megabyte (`tests/limits.rs`), and random damage (`tests/damage.rs`). Tests that need real files are skipped unless you add `--include-ignored`. These variables say where the files are:

| Variable | Folder or program |
|---|---|
| `OPENWARBAND_MODELS` | GLB and FBX files |
| `OPENWARBAND_MMD` | PMX models with their images, and VMD motions |
| `OPENWARBAND_BVH` | BVH files |
| `OPENWARBAND_PYTHON` | A Python with numpy, trimesh and Pillow. `python` by default |
