# OpenWarband

**English** · [简体中文](README.zh-CN.md)

OpenWarband (OWB for short) is an open-source engine in development that runs modules of Mount & Blade: Warband, written in Rust. It is to Warband what [OpenMW](https://openmw.org/) is to Morrowind: a program of its own that reads the files of the game that you own, and takes the place of the program of the game. It draws with Vulkan 1.3 or Direct3D 11 and runs plugins in Lua. An AI on the same computer can use it through [MCP](docs/ai.md).

**It cannot play a module yet.** Scenes, movement, effects and plugins work. Module scripts, menus, battles and the campaign are being built, in the order of the [roadmap](docs/roadmap.md#order).

**This is an unofficial project.** It is neither made nor approved by TaleWorlds Entertainment or by the authors of WSE and WSE2, and contains none of their code. It comes without files of the game.

The pages describe OpenWarband as it is going to be. What is still being built carries the mark `[ ]`. Everything else works and has been tested or measured.

- [How it relates to the game](#relation)
- [What it does](#state)
- [Try it](#try)
- [Which page to read](#pages)
- [Commands without a window](#commands)
- [Use it as a library](#library)
- [Test](#test)
- [Help](#help)
- [Thanks](#thanks)

<a id="relation"></a>
## How it relates to the game

OpenWarband needs the game that you own, for its models, pictures, scenes and texts. It does not use, change or contain the program of the game.

| | How it works | Program that runs |
|---|---|---|
| WSE | Is loaded into the program of the game and extends it there | The one of the game |
| WSE2 | Implements the game again and comes with a program of its own | The one of WSE2 |
| OpenWarband | Is written from scratch, reads the files of the game and comes with a program of its own | The one of OpenWarband |

- **They live side by side.** The game, WSE2 and OpenWarband can all be installed, and you start the one that you want. Removing OpenWarband leaves the game as it was.
- **Why a program of its own:** drawing, skeletons, movement and the main loop are all inside of the program. OpenWarband brings its own for each of them, and so can decide how they work and run on other systems.
- **What it costs:** everything that the program of the game does has to be written again. Battles and the campaign are not there yet, so a whole game is played with the original or with WSE2 for now.

<a id="state"></a>
## What it does

**Characters**

- Reads models and motions from GLB, glTF, FBX, PMX, VMD, BVH, OBJ, SMD and BRF. A skeleton can have up to 65,536 bones. [Reading models](docs/model.md) lists what each format loses
- A script can place every bone, 60 times a second. The same input gave the same bones, to the last bit, at 15, 60 and 144 pictures a second
- One [text file](docs/motion.md) says how a figure moves. Any two movements join without a jump, and feet stay where they come down
- People stagger, slide, are thrown against walls, and get up from the pose they lie in. In a crowd they press in on one man as closely as [in the original](docs/measurements.md#crowd). A program [films them](docs/motion-tutorial.md) without a window
- [Plugins](docs/script.md#people) put people there who follow these files, send them somewhere, and hear who hits whom. A file is read again when it is saved
- [ ] Skeletons change while the game runs: limbs come off, enemies are held, a part of the body is handed over to physics
- [ ] Hair, skirts and capes swing, and MMD models dance with them

**Effects and surfaces**

- Marks, particles, sounds and a shaking camera are written in [one text file](docs/effects.md)
- Surfaces creep, swell, glow and dissolve, from [a few lines of shader](docs/surfaces.md), with values of its own for each body
- [ ] Trails and lights hang on bones
- [ ] Ground and walls [break](docs/breaking.md) into pieces that keep their looks, and people walk into the crater

**Picture**

- One set of shaders for Vulkan 1.3 and Direct3D 11, whose pictures are [compared by tests](docs/design.md#checking-the-pictures)
- Soft shadows, highlights, ambient occlusion and antialiasing, measured with a thousand soldiers in one place
- Bloom around bright spots, and an eye that gets used to dark and to bright places
- [ ] A street full of lamps, water, fog and shafts of light
- [ ] Light that bounces, reflections and upscaling
- [ ] Ray tracing, and models with millions of triangles

**Making modules**

- Plugins in Lua, loaded again when a file is saved
- Scenes are changed by [commands in a text file](docs/editing.md), which also show what two versions of a scene differ in. A check finds what hangs in the air, is buried or closes a way. WSE2 opens the files
- [ ] Every number of an effect, movement or plugin can be tuned in a panel while playing
- People and AI change the same scene, [in the window](docs/editing.md#window) and [over MCP](docs/editing.md#ai)
- [ ] Plugins as WebAssembly or native libraries, and an index that installs them with what they need

**AI**

- An AI on your machine walks, looks, takes pictures, changes values and repeats a recording, [over MCP](docs/ai.md)
- [ ] It makes scenes, effects and characters
- [ ] It plays from the new character to becoming a lord, and tests a module and reports

**The game**

- Loads and draws the 554 scenes of Native, with their collision meshes, lights and fires. [Places](docs/places.md) compares five of them with the game and lists the differences
- [ ] Rivers and the sea in those scenes
- [ ] Battles, sieges and the campaign of Native, with saved games
- [ ] Prophesy of Pendor and Viking Conquest, with their files as they are
- [ ] Large battles in no more time per frame than WSE2 on the same machine

**Where it runs**

- 64-bit Windows, and a C library for 32-bit programs. On Linux and macOS it compiles and passes the tests that need no graphics card
- [ ] Played on Linux and macOS
- [ ] A download that needs no compiler

<a id="try"></a>
## Try it

You need [Rust](https://rustup.rs) and a graphics card with Vulkan 1.3, or Windows for Direct3D 11.

```sh
cargo run --release --bin openwarband-window -- examples/plugins/blockman
```

Walk with W A S D, jump with space. A click gives the mouse to the game, Escape gives it back, and Escape once more closes the window. `examples/plugins/brawl` is a fight: five men with staffs come at you, and the left button strikes. With your own copy of the game you can walk through its places:

```sh
cargo run --release --bin openwarband-window -- examples/plugins/blockman --game "C:/Games/MountBlade Warband" --scene scn_town_1_tavern
```

`--game` names the folder that holds `CommonRes`, `Textures` and `Modules`. The game generates the shape of the ground outdoors, so it is in no file: [Places](docs/places.md#ground) says how to give it.

<a id="pages"></a>
## Which page to read

| You want to | Read |
|---|---|
| Write a plugin | [Plugins in Lua](docs/script.md), then [all functions](docs/script-api.md) and the [parameters](docs/parameters.md) of the engine |
| Bring in a model or a motion | [Reading models](docs/model.md), and [the formats](docs/content.md#formats) |
| Let a figure walk, fight and fall | [Tutorial: a fighter](docs/motion-tutorial.md), then [Movement](docs/motion.md) |
| Make effects and sounds | [Effects](docs/effects.md) |
| Make surfaces that creep, glow or dissolve | [Surfaces](docs/surfaces.md) |
| Make menus, or change those of a module | [Screens](docs/screens.md) |
| Let an AI play or test | [AI interface](docs/ai.md), then [its tools](docs/ai-tools.md) |
| Know how the places of the game are drawn | [Places](docs/places.md) |
| Change a scene, compare two of them, or find mistakes in one | [Editing scenes](docs/editing.md) |
| Read or change the tables of a module | [Modules](docs/modules.md) |
| See how far a module runs | [How far modules run](docs/compatibility.md) |
| Look up how fast, how high and how steep people go in the original | [Measured numbers](docs/measurements.md) |
| Use the renderer or add to it | [Design](docs/design.md) |
| Know what comes next | [Roadmap](docs/roadmap.md), [Models, animation and effects](docs/content.md), [Picture](docs/rendering.md), [Breaking ground and walls](docs/breaking.md) |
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

`cargo build --release -p openwarband-capi` makes `openwarband_c.dll` for C and anything that can call it. The interface is in [`openwarband.h`](crates/capi/include/openwarband.h), and [`frame.c`](crates/capi/examples/frame.c) is a whole program that draws into its own Direct3D 11 texture.

<a id="test"></a>
## Test

```sh
cargo test                                      # needs neither a graphics card nor the game
OPENWARBAND_GAME=... OPENWARBAND_REFERENCE=... cargo test -- --include-ignored   # needs both, and what follows
python3 tools/docs.py                           # both languages of every page, and all links
```

`OPENWARBAND_REFERENCE` names a folder with measurements from your own game: places of props in `props` and heights of the ground in `ground`, as `crates/cli/tests/scenes.rs` describes them.

The second command also needs Windows, Visual C++, Python with numpy and Pillow, and the Vulkan validation layer. Every test on Vulkan fails if the layer is not loaded. Install the [Vulkan SDK](https://vulkan.lunarg.com/sdk/home), or copy it and set `VK_ADD_LAYER_PATH` to its `Bin` folder. The Vulkan loader ignores that variable in a program that runs as administrator.

<a id="help"></a>
## Help

| What happens | What to do |
|---|---|
| No graphics card is found | Update its driver. Vulkan needs version 1.3; on macOS that is KosmicKrisp or MoltenVK. On Windows add `--api d3d11` |
| The ground outdoors is flat | Give the heights with `--grounds`, see [Places](docs/places.md#ground) |
| A plugin does not start | The window prints the file and the line. The last version that worked goes on |
| The picture looks wrong | Start with `--validate` and add what it prints to the report |

<a id="thanks"></a>
## Thanks

Without the work of those who came before, there would be no OpenWarband.

- **Warband Script Enhancer (WSE)**, begun by cmpxchg8b and carried on by [K700](https://github.com/Ruslan-700/WSE), gave modules operations, scripts and triggers that the game did not have, and repaired faults of its engine. Its public source also shows how the original engine is built. cmpxchg8b wrote down how the original makes terrain ([TerrainGen](https://github.com/Swyter/warband-terraingen), recovered by Swyter), and a faster compiler for the module system, too.
- **[Warband Script Enhancer 2 (WSE2)](https://github.com/Ruslan-700/WSE2-Releases)** by K700 rebuilt the program of the game, and brought it hundreds of operations, scripts in Lua and a 64-bit version. It is still being developed.
- **[OpenBRF Studio](https://github.com/zhangzhao-gg/openbrf_studio)** by zhangzhao-gg reads and shows the resources of the game, and parts of OpenWarband are adapted from it.
- **Lav** and others explained every operation and its traps in `header_operations expanded`.
- **The developers of Warband modules** who gave ideas, samples and advice, and said what they need.
- **TaleWorlds Entertainment** made the game and published its module system, and so made all of this possible.

Being named here does not mean that anybody approves of OpenWarband or answers for it.

[MIT](LICENSE). Parts are adapted from [OpenBRF Studio](https://github.com/zhangzhao-gg/openbrf_studio), see [THIRD_PARTY.md](THIRD_PARTY.md). Mount & Blade is a trademark of TaleWorlds Entertainment, named here to say which game the engine is for.
