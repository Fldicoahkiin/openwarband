# Reading models and motions

[README](../README.md) · [Design](design.md) · [Models, animation and effects](content.md) · **Reading models** · [Provenance](provenance.md) · [中文](zh-CN/model.md)

`openwarband-model` reads GLB, glTF, FBX, PMX, VMD, BVH, OBJ and SMD into one form. Animation, physics and drawing know only this form and never ask what the file was.

- [Read a model and pose it](#use)
- [What a model consists of](#form)
- [Formats](#formats)
- [Axes and units](#axes)
- [Motions](#motions)
- [MMD skeletons](#mmd)
- [What is lost](#losses)
- [Files that nobody has checked](#limits)
- [Add a format](#add)
- [How it is checked](#checks)
- [How long it takes](#time)
- [Why it is like this](#decisions)
- [Libraries and licences](#libraries)
- [What is still being built](#missing)

<a id="use"></a>
## Read a model and pose it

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

`Readers::open` reads from a folder. For an archive, implement `Files` and pass a `Source` to `Readers::read`.

Two programs in `crates/model/examples` show the rest: `inspect` lists what is in files, and `picture` draws a model with `openwarband-render`.

```text
cargo run --release -p openwarband-model --example inspect -- --losses models
cargo run --release -p openwarband-model --example picture -- figure.png figure.pmx --motion dance.vmd --time 2.5
```

<a id="form"></a>
## What a model consists of

| Part | Contents |
|---|---|
| `nodes` | Bones and everything else with a place: name, parent, transform at rest. Up to 65,535 |
| `meshes` | Vertices, triangles, any number of texture coordinate sets, joints and weights without a limit for each vertex, and shapes that only list the vertices they move |
| `skins`, `placements` | Which nodes carry a mesh, and where each mesh is shown |
| `materials`, `textures`, `images` | Colours are linear. The finish stays in the terms of the file: metal and roughness, specular and gloss, or a classic highlight with an exponent. Images stay packed until `Image::decode` |
| `morphs` | What a control changes: shapes, bones, materials, other morphs, or impulses on bodies |
| `constraints` | IK, grants (a bone takes over a share of another's motion), fixed axes, and bones that follow another model |
| `bodies`, `joints` | Rigid bodies and springs. They are read and not simulated |
| `clips` | Motions with the keys and curves of the file |
| `about` | Copyright, the author's terms and the program that wrote the file |
| `losses` | What is not in the model as it was in the file |

All indices are checked before a model is returned. Code that uses a model does not have to check them again.

<a id="formats"></a>
## Formats

A reader recognises its files by their content. A name with the wrong extension does not matter.

| Format | What is read |
|---|---|
| GLB, glTF 2.0 | Meshes, skins with any number of joints, morphs, all three kinds of interpolation, sparse and quantised numbers, Draco, meshopt, PNG, JPEG, WebP, KTX2 and DDS images, texture transforms, metal and roughness, specular and gloss, emission, unlit surfaces |
| FBX, binary and text | Meshes, skins, also with dual quaternions, blend shapes, materials with embedded images, curves with their tangents, every order of axes, rotations before and after, pivots, several stacks, files with only a motion |
| PMX 2.0 and 2.1 | Everything but soft bodies: all skinning kinds, all morphs, the order of bones, IK, grants, fixed axes, colour ramps, sphere maps, outlines, rigid bodies and joints |
| VMD | Bones, morphs, camera, light, IK switches, visibility |
| BVH | Skeleton and motion, with channels in any order |
| OBJ with MTL | Meshes and materials |
| SMD | Skeleton, motion, meshes with weights, for Warband and for Valve's engine |

Where the usual files break the rules of their format, they are read in the way that makes sense, and the list of losses says so. For PMD, MD3, Blender, Maya, 3ds Max and archives, the message says what to export instead.

<a id="materials"></a>
### What a picture shows of a material

| | GLB, glTF | FBX, OBJ | PMX |
|---|---|---|---|
| Normal map | With its strength. Green points up | Green points up | The format has none |
| Roughness and metal, point by point | From one image: green is roughness and blue is metal | Two grey images become one | The format has none |
| Reflected colour and gloss, point by point | From `KHR_materials_pbrSpecularGlossiness` | The colour, without gloss | The format has none |
| Occlusion | Red keeps out ambient light alone | Not read | The format has none |
| Light of its own | With its image | With its image | The format has none |

An image is multiplied with the number beside it. In FBX and OBJ it takes the place of the number.

Bumps need to know which way the image runs over the surface. Tangents that the file brings are used as they are. Without them they are worked out with [MikkTSpace](http://www.mikktspace.com/), as glTF asks for and as most programs do that make normal maps. They turn with the bones, and images that are mirrored in the middle of a body come out right on both sides.

A corner has one place in all images of a material. An image that lies in another way than the colour, with texture coordinates of its own or a scale of its own, is left out with a message.

<a id="axes"></a>
## Axes and units

The result has the axes of the [renderer](design.md): right-handed, Z up, metres, figures facing +Y with their right hand towards +X.

| Format | Right hand, front, up in the file | Unit |
|---|---|---|
| glTF | -X, +Z, +Y | 1 m |
| FBX | As the file says | As the file says |
| PMX, VMD | -X, -Z, +Y, left-handed | 0.08 m |
| BVH | -X, +Z, +Y | Judged by the skeleton |
| OBJ | -X, +Z, +Y | 1 m |
| SMD for Warband | +X, +Y, +Z | 0.1 m |
| SMD for Valve's engine | -X, -Y, +Z | 0.0254 m |

BVH, SMD and OBJ do not name their unit. For the first two, the reader measures the longest way along the bones from one end of the skeleton to another, which for a person is about 2.1 m from a hand to a foot, and takes the usual unit that comes closest. This length is the same in every pose, so a model and its motion get the same unit. `Source::assume` sets unit and axes for things that are not the size of a person. The unit that was taken is in the list of losses.

An MMD unit of 8 cm makes the usual models, about 20 units high, 1.6 m tall.

<a id="motions"></a>
## Motions

A clip has one track for each node that moves, with the keys of the file: steps, straight lines, cubic curves with tangents, the curves of VMD, and FBX curves with a handle on either side of a key. Rotations stay in the form of the file as well, as quaternions or as angles around three axes. A clip can therefore be edited without a loss, and takes no more memory than its file needs.

`Clip::apply` sets a pose to what it is at a time and leaves alone what the clip does not mention. Several clips can thus be applied one after another, for example for the legs and for the face.

`Clip::bind` turns a clip for one skeleton into one for another by names. It does not fit it to other proportions or another pose at rest. A BVH file has no rotations at rest, so its motion only fits a skeleton that has none either.

Some FBX motions cannot be told apart into translation, rotation and scale: those of nodes with pivots that turn, under scale that children do not take over, or from several layers. They are sampled 60 times a second, and the list of losses says so.

<a id="mmd"></a>
## MMD skeletons

`Rig::solve` works out a skeleton in the order of the file:

1. Bone morphs change the pose.
2. Layer by layer, first the bones before the physics and then those after it, each bone takes over its grant and gets its place. Parents come before children, whatever their order in the file.
3. At the end of each layer, IK chains with their goal in it turn their links, in the order of their goals. Bones that depend on the links are worked out again.

IK goes as in MMD: from the end of the chain to its root, each link turns the end towards the goal, link `n` by at most `n` times the angle of the file. Angles bounce off their limits in the first half of the iterations and stop there in the second. A knee that only turns around one axis does so from the start.

A bone with a fixed axis turns by the angle of the key around that axis, whatever axis the key has.

### Compared with other programs

The numbers for 15 chains and one goal that is already reached were measured in MMD 9.32 by the authors of [mmd-anim](https://crates.io/crates/mmd-anim), whose tests list them. All agree within 0.001 of an MMD unit or radian.

Two models with four dances were compared with mmd-anim, which follows MMD closely:

| | Places | Rotations |
|---|---|---|
| IK off | 0.016 cm at most | 0.024° at most |
| IK on, but for the feet | 0.76 cm at most | 1.07° at most |
| Feet, IK on | The same | Usually the same. In some frames the foot is rolled around the line to the toes, by up to 58° |

The feet differ for a known reason. When a leg has two chains, one for the ankle and one for the toes, mmd-anim starts the second one with the place that the toes had before the first one moved the leg. With this rule, the feet agree within 0.64°. The solver here takes the place that the toes have now, which keeps the foot in line with the leg: in the frame of a dance where the difference shows most, two models place their feet in the same way, and with the other rule one of them bends its ankle sideways. If MMD itself has this rule, such frames look different there.

<a id="losses"></a>
## What is lost

Every reader lists what it could not take over. An entry says what it is, what is different because of it, and what the author of the file can do:

```text
missing: the image `spa\skin.png` (entity not found). The surface has its plain colour. Keep the folders of the model together.
```

| Kind | Meaning |
|---|---|
| Unread | In the file and not in the model |
| Changed | In the model in another form, or resting on an assumption |
| Repaired | The file breaks the rules of its format |
| Missing | The file names something that is not there |

The same entry is counted instead of repeated. After 256 different ones, the rest is one entry with a number.

<a id="limits"></a>
## Files that nobody has checked

Models come from anywhere. A file may be wrong in any place, and may be made to be. It gives an error or a model, but no crash, no endless work, and no more memory than it may have.

| Limit | Default |
|---|---|
| One file | 2 GB |
| A model once it is read | 64 MB, or 64 times the size of its files if that is more, and 2 GB at most |
| Nodes | 65,535 |
| Files that a model names | 4,096. Each is read once, only from the folder of the model and those below |
| Texels of an image | 4096 x 4096 for any file. Up to 8192 x 8192 if the file has a byte for every 16 texels. No side above 16,384 |
| Memory while an image is unpacked | 32 bytes for each texel, and 8 MB for tables |
| IK | 4 million places of bones for one pose. Chains beyond that are left out and listed |
| FBX motions that are sampled | 20 million steps through layers beyond the first. Nodes beyond that stay at rest and are listed |

`Limits` sets the first three. Readers pay for memory before they ask for it, so a file of 1 KB that claims a billion vertices fails at once. Work that takes no memory, such as following a chain of parents, is paid for as well.

**Images.** 4096 x 4096 is as fine as textures of models usually get, and a photograph or a painting of 8192 x 8192 has far more than the 4 MB that its file needs. The memory is the same for all formats. The most that any decoder takes is 19 bytes for each texel, for a JPEG that stores four colours one after the other, and `tests/images.rs` measures the worst case of each. Where a file states a size more than once, as WebP and KTX2 do, all of them have to agree before anything is unpacked.

Only what the library knows is let through. KTX2 may hold ETC1S, UASTC, RGBA, BC1, BC3, BC4, BC5 or BC7, with the compression that belongs to it. A WebP file holds one still image, with its parts in one of the orders of the specification; one that moves is refused. Decoders see only the part of the file that has been compared. A glTF file that requires an unknown extension is refused. The message names what is not known.

Limits are for one model and one image. A program that loads many at once has to limit how many.

If a decoder from another library panics, the reader returns an error. A model that was there before stays in use.

<a id="add"></a>
## Add a format

Implement `Reader`, and add it to the list. A plugin does the same as the readers of the library:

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

`crates/model/tests/reader.rs` has this reader in full. What to keep to:

- `source.spend` or `source.spend_on` before anything whose size the file decides, also in loops.
- `Space` for axes and units: `Space::new` for any axes, `point`, `rotation` and `Mesh::convert` for the values.
- `source.beside` for files that this one names.
- `losses.add` with `format_args!` for everything that is left out, changed or assumed. Texts are cut while they are written.
- `model.checked` runs afterwards. A wrong index is an error there, and numbers that are infinite or undefined are repaired and listed.

A format needs three tests: a real file against values from another program, each of its lists repeated until the file has a megabyte (`tests/limits.rs`), and random damage (`tests/damage.rs`).

<a id="checks"></a>
## How it is checked

No test takes the library's own output as the answer.

| Format | Files | Compared with | Largest difference |
|---|---|---|---|
| glTF | 31 GLB files from three.js, Babylon.js and Khronos | `tests/reference/gltf.py`, written from the specification with numpy | 1e-6 of the size for bones, 7e-7 for vertices |
| Draco, meshopt, KTX2 | 6 of these | The C++ libraries of Google, of the meshoptimizer project and of Binomial | 7e-7 of the size, images bit by bit |
| FBX | 2 files from Mixamo | `tests/reference/fbx.py`, written from descriptions of the format with numpy, at and between keys | 4e-6 m |
| FBX with pivots, orders of axes and scale that is not handed on | Made by the test | The evaluation of ufbx itself | 2e-5 m |
| PMX | 2 models | The parser of mmd-anim, which also writes version 2.1 with every kind of skinning, morph and joint | None |
| VMD | 4 dances and one camera | mmd-anim, see [above](#mmd) | |
| BVH | A recorded motion of 455 frames | `tests/reference/bvh.py` | 1e-6 m |
| OBJ | 3 models that trimesh wrote | The parser tobj | 1e-5 m |

The same model in two formats has to come out the same:

| Model | Formats | Largest difference |
|---|---|---|
| Three figures with a motion | GLB, and SMD and BVH written by a script | 4e-6 m |
| An MMD model with a dance, and each of its 62 morphs that move vertices | PMX with VMD, and FBX written by mmd-anim | 1e-5 m |
| Three things | GLB, and OBJ written by trimesh | 1e-5 m |

`tests/limits.rs` repeats every list and every reference of every format until the file has a megabyte, alone, deep and many at once, and a model together with a motion. No file may take longer than 3 seconds or 160 times its size. The memory of ufbx is not in this count; it has a limit of its own, which is what is left for the model, once for the result and once for the work. `tests/images.rs` does the same for images. `tests/damage.rs` damages real files at random; 2,500 versions of each of 21 models and motions and of 10 images gave an error or a result, and no panic.

The files are not in the repository, so tests that need them are ignored by default:

| Variable | Folder or program |
|---|---|
| `OPENWARBAND_MODELS` | GLB and FBX files |
| `OPENWARBAND_MMD` | PMX models with their images, and VMD motions |
| `OPENWARBAND_BVH` | BVH files |
| `OPENWARBAND_PYTHON` | A Python with numpy, trimesh and Pillow. `python` by default |

```text
cargo test --release -p openwarband-model -- --include-ignored
cargo test --release -p openwarband-model --features official --test official -- --ignored
```

The second line builds the C++ decoders and needs CMake. They use the C++ runtime as a DLL, so on Windows it needs `RUSTFLAGS="-C target-feature=-crt-static"` and a target folder of its own.

<a id="time"></a>
## How long it takes

Release build, one thread, best of four, with the files in the cache of the system. Images are loaded and not unpacked.

| Format | File | Contents | Time |
|---|---|---|---|
| GLB | 3.3 MB | 16,340 vertices, 67 nodes, 18 s of motion, 4 images | 5.1 ms |
| GLB with Draco | 4.1 MB | 193,125 vertices, 214 nodes | 91 ms |
| GLB with meshopt and KTX2 | 0.3 MB | 4,368 vertices, 52 morphs | 5.1 ms |
| FBX | 3.7 MB | 35,440 vertices, 69 nodes, 19 s of motion | 35 ms |
| FBX with only a motion | 1.6 MB | 65 nodes, 20 s of motion | 11 ms |
| PMX | 4.4 MB | 28,529 vertices, 164 bones, 57 morphs, 22 images | 8.0 ms |
| VMD | 20.1 MB | 469 bones, 12 s with a key in every frame | 26 ms |
| BVH | 0.2 MB | 19 joints, 15 s | 1.1 ms |
| OBJ | 3.3 MB | 22,438 vertices, 3 images | 21 ms |
| SMD | 10.9 MB | 16,340 vertices, 65 bones | 69 ms |

Measured on an AMD Ryzen 5 5600.

<a id="decisions"></a>
## Why it is like this

**One form with the curves of the file, instead of sampled poses.** Sampling every frame would make the readers simpler. It costs the shape of the curves between frames, memory for every bone in every frame, and the chance to edit a motion afterwards. The price is that a clip knows five kinds of curves.

**The finish of a material in the terms of the file.** Turning everything into metal and roughness while reading would save the renderer a case, but cannot be undone, and gives other pictures for older materials. `openwarband-render` has its own conversion for a highlight.

**glTF without the `gltf` crate.** Its checks refuse files that require an extension it does not know, and Draco, meshopt and KTX2 are left to the caller. Reading the JSON with serde takes about as much code as working around it, and lets the reader count memory before it is used.

**FBX through ufbx.** The format has no public specification. [ufbx](https://github.com/ufbx/ufbx) reads binary and text files of many versions, up to those of today's programs. It is one C file under MIT or public domain, and builds with any C compiler. Autodesk's own SDK is closed and made for C++. The Rust crates `fbxcel` and `fbx-reader` read the tree of the file, and leave curves, pivots and skins to the caller.

**OBJ through ufbx too, SMD and BVH by hand.** Both of the latter are lines of text, and their difficulty is in conventions that no library settles.

**Decoders in Rust for what comes from the internet.** `draco-core`, `meshopt-pure` and `basisu` give the same result as the C++ libraries for the files tested. They need no CMake, and a mistake in them is a panic that is caught, not a memory error. The C++ versions are there for tests.

**PMX, VMD and the MMD skeleton by hand.** `mmd-anim` does both and is under MIT. It has its own model and its own axes, and evaluates only its own form, so using it would mean two paths for skeletons through the engine. It is the measure in the tests instead.

**Nothing is written back.** Readers serve the game. A tool that changes files needs what the readers leave out.

<a id="libraries"></a>
## Libraries and licences

| Library | For | Licence |
|---|---|---|
| ufbx | FBX, OBJ | MIT or public domain |
| draco-core | Draco | Apache-2.0 |
| meshopt-pure | meshopt | MIT |
| basisu | KTX2 with Basis Universal | Apache-2.0 |
| ruzstd | Zstandard in KTX2 | MIT |
| image | PNG, JPEG, WebP, TGA, BMP | MIT or Apache-2.0 |
| bevy_mikktspace | Tangents | MIT or Apache-2.0, and Zlib |
| encoding_rs | Shift-JIS and GB 18030 in names | MIT or Apache-2.0, and BSD-3-Clause |
| serde, serde_json | JSON | MIT or Apache-2.0 |
| glam | Vectors and matrices | MIT or Apache-2.0 |
| thiserror | Errors | MIT or Apache-2.0 |

Only for tests: mmd-anim (MIT), tobj (MIT), and with the feature `official` draco_decoder, meshopt and basis-universal (MIT or Apache-2.0).

ufbx is the only one of the default libraries that is not Rust.

<a id="missing"></a>
## What is still being built

- [ ] Hair and skirts swing. Bodies and joints are read already, and wait for the physics that moves them.
- [ ] A motion fits a skeleton with other proportions or another pose at rest.
- [ ] Soft bodies of PMX 2.1, lights and cameras of glTF and FBX, and everything else that a reader lists.
- [ ] Images that lie in another way than the colour of their material, such as shade that was worked out beforehand.
- [ ] Images of gloss in FBX files, and images that end at their edge or are mirrored there instead of beginning again.
- [ ] Vertices in SMD files that move the face (`vertexanimation`).
- [ ] A real file for each part of a format. For want of one, these have been compared only with files that another program or a test wrote: PMX 2.1, spherical skinning (SDEF and QDEF), grants without the source's own grant, VMD files with a camera, with light or with IK switches, turned textures in glTF, morphs, text files and images inside of FBX, and SMD and OBJ as a whole. What unpacking an ETC1S image takes was measured with one real image, not with the worst that one could make.
