# WSE3

**English** · [简体中文](README.zh-CN.md)

An open engine for modules of Mount & Blade: Warband, written from scratch in Rust. It runs the game from your own copy, draws it with the graphics of today, and gives people and AI the same functions to make, play and test modules: any model, any skeleton, any effect, seen the moment a file is saved.

The pages describe WSE3 as it is going to be. `[x]` marks what works now, `[ ]` what is being built.

- [What it does](#state)
- [Try it](#try)
- [Which page to read](#pages)
- [Commands without a window](#commands)
- [Use it as a library](#library)
- [Test](#test)
- [Help](#help)

<a id="state"></a>
## What it does

**Characters**

- [x] GLB, glTF, FBX, PMX, VMD, BVH, OBJ, SMD and BRF go straight in, with skeletons of up to 65,536 bones
- [x] Scripts give every bone, and movement is the same at any frame rate
- [ ] An [animation graph](docs/content.md#animation) in a text file: any two movements join without a jump, and feet stay on the ground
- [ ] People stagger, are thrown against walls and get up from where they lie
- [ ] Skeletons change while the game runs: limbs come off, enemies are held, a part of the body is handed over to physics
- [ ] Hair, skirts and capes swing, and MMD models dance with them

**Effects and surfaces**

- [x] Marks, particles, sounds and a shaking camera are written in [one text file](docs/effects.md)
- [ ] Surfaces creep, glow, melt and get wet, from a few lines of shader
- [ ] Trails and lights hang on bones

**Picture**

- [x] The same shaders draw with Vulkan 1.3 and with Direct3D 11
- [x] A thousand soldiers with soft shadows, highlights, ambient occlusion and antialiasing
- [ ] Bloom, a street full of lamps, water, fog and shafts of light
- [ ] Light that bounces, reflections and upscaling
- [ ] Ray tracing, and models with millions of triangles

**Making modules**

- [x] Plugins in Lua, loaded again when a file is saved
- [ ] Every number of an effect, movement or plugin can be tuned in a panel while playing
- [ ] People and AI edit scenes together, and WSE2 opens the files
- [ ] Plugins as WebAssembly or native libraries, and an index that installs them with what they need

**AI**

- [x] An AI on your machine walks, looks, takes pictures, changes values and repeats a recording, [over MCP](docs/ai.md)
- [ ] It makes scenes, effects and characters
- [ ] It plays from the new character to becoming a lord, and tests a module and reports

**The game**

- [x] Every place of the original, with its collisions, light and fire
- [ ] Battles, sieges and the campaign of Native, with saved games
- [ ] Prophesy of Pendor, Viking Conquest and other modules, without a change
- [ ] Larger battles than WSE2 on the same machine

**Where it runs**

- [x] Windows, 64-bit, and as a C library for 32-bit programs
- [ ] Linux and macOS
- [ ] A download that needs no compiler

<a id="try"></a>
## Try it

You need [Rust](https://rustup.rs) and a graphics card with Vulkan 1.3, or Windows for Direct3D 11.

```sh
cargo run --release --bin wse3-window -- examples/plugins/blockman
```

Walk with W A S D, jump with space. A click gives the mouse to the game, Escape gives it back, and Escape once more closes the window. With your own copy of the game you can walk through its places:

```sh
cargo run --release --bin wse3-window -- examples/plugins/blockman --game "C:/Games/MountBlade Warband" --scene scn_town_1_tavern
```

`--game` names the folder that holds `CommonRes`, `Textures` and `Modules`. The game generates the shape of the ground outdoors, so it is in no file: [Places](docs/places.md#ground) says how to give it.

<a id="pages"></a>
## Which page to read

| You want to | Read |
|---|---|
| Write a plugin | [Plugins in Lua](docs/script.md), then [all functions](docs/script-api.md) |
| Bring in a model or a motion | [Reading models](docs/model.md), and [the formats](docs/content.md#formats) |
| Make effects and sounds | [Effects](docs/effects.md) |
| Let an AI play or test | [AI interface](docs/ai.md), then [its tools](docs/ai-tools.md) |
| Know how the places of the game are drawn | [Places](docs/places.md) |
| Use the renderer or add to it | [Design](docs/design.md) |
| Know what comes next | [Roadmap](docs/roadmap.md), [Models, animation and effects](docs/content.md), [Picture](docs/rendering.md) |
| Contribute | [Contributing](CONTRIBUTING.md) and [Provenance](docs/provenance.md) |

Every page is in English and in Chinese.

<a id="commands"></a>
## Commands without a window

```sh
cargo run --release -- place scn_village_1 --game "C:/Games/MountBlade Warband" --out village.png
cargo run --release -- render examples/soldier.json --game "C:/Games/MountBlade Warband" --out soldier.png
cargo run --release -- compare one.png another.png --diff difference.png
```

`tour` loads every place of a module and lists what they lack. `scene` prints a scene with every field, `adapters` lists the graphics cards, and `pose` prints joint matrices. `--api d3d11` draws with Direct3D 11. Every command answers in JSON and exits with 1 on failure.

<a id="library"></a>
## Use it as a library

The renderer opens no window, runs no message loop and starts no thread, so it can live inside another program.

```rust
let mut renderer = Renderer::new(&DeviceOptions::default())?;
let mesh = renderer.create_mesh(&MeshData { vertices, indices, dynamic: false })?;
let material = renderer.create_material(&Material::default())?;
let target = renderer.create_target(&TargetDesc { size, format: TargetFormat::Bgra8, shared: false })?;
renderer.render(target, &frame)?;
```

`cargo build --release -p wse3-capi` makes `wse3_c.dll` for C and anything that can call it. The interface is in [`wse3.h`](crates/capi/include/wse3.h), and [`frame.c`](crates/capi/examples/frame.c) is a whole program that draws into its own Direct3D 11 texture.

<a id="test"></a>
## Test

```sh
cargo test                                      # needs neither a graphics card nor the game
WSE3_GAME=... WSE3_REFERENCE=... cargo test -- --include-ignored   # needs both, and what follows
python3 tools/docs.py                           # both languages of every page, and all links
```

`WSE3_REFERENCE` names a folder with measurements from your own game: places of props in `props` and heights of the ground in `ground`, as `crates/cli/tests/scenes.rs` describes them.

The second command also needs Windows, Visual C++, Python with numpy and Pillow, and the Vulkan validation layer. Every test on Vulkan fails if the layer is not loaded. Install the [Vulkan SDK](https://vulkan.lunarg.com/sdk/home), or copy it and set `VK_ADD_LAYER_PATH` to its `Bin` folder. The Vulkan loader ignores that variable in a program that runs as administrator.

<a id="help"></a>
## Help

| What happens | What to do |
|---|---|
| No graphics card is found | Update its driver. Vulkan needs version 1.3; on macOS that is KosmicKrisp or MoltenVK. On Windows add `--api d3d11` |
| The ground outdoors is flat | Give the heights with `--grounds`, see [Places](docs/places.md#ground) |
| A plugin does not start | The window prints the file and the line. The last version that worked goes on |
| The picture looks wrong | Start with `--validate` and add what it prints to the report |

[MIT](LICENSE). Parts are adapted from [OpenBRF Studio](https://github.com/zhangzhao-gg/openbrf_studio), see [THIRD_PARTY.md](THIRD_PARTY.md). WSE3 is a project of its own: it shares no code with WSE or WSE2, and is not affiliated with their author or with TaleWorlds.
