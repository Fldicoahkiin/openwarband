# WSE3

**English** · [简体中文](README.zh-CN.md)

An open engine for modules of Mount & Blade: Warband, written from scratch in Rust. It reads your own copy of the game, draws with Vulkan 1.3 or Direct3D 11, and lets people and AI build, play and test through the same functions.

WSE3 does not run a campaign yet: you can walk through the places of the game, and run plugins with figures, effects and sounds of their own.

- [What works](#state)
- [Try it](#try)
- [Which page to read](#pages)
- [Commands without a window](#commands)
- [Use it as a library](#library)
- [Test](#test)
- [Help](#help)

<a id="state"></a>
## What works

| | Works | Still to come |
|---|---|---|
| Picture | Scenes of the game with a thousand soldiers, soft shadows, highlights, ambient occlusion, antialiasing | [Bloom, many lights, water, indirect light, ray tracing](docs/rendering.md) |
| Models | GLB, glTF, FBX, PMX, VMD, BVH, OBJ, SMD, and BRF of the game. Up to 65,536 bones | Hair and clothes that swing |
| Movement | Scripts that give every bone, with input that does not depend on the frame rate | [Animation graphs](docs/content.md#animation) and people who are knocked down, in plugins |
| Effects | Marks, particles, sounds and shaking from one text file, fire of the game's places | Surfaces that move and glow, trails, lights |
| Plugins | Lua, reloaded when a file is saved | WebAssembly, an index of plugins |
| AI | Walks, looks, takes pictures, changes values, repeats a recording, over MCP | Fights, talks, trades, travels, edits scenes |
| Game | Collision of the original, stairs and doorways | Scripts of modules, battles, the campaign |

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
