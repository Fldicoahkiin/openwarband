# Contributing

**English** · [简体中文](CONTRIBUTING.zh-CN.md)

<a id="start"></a>
## Where to begin

Work follows the order of the [roadmap](docs/roadmap.md#order). Before you start, read [Provenance](docs/provenance.md): every rule needs a source, and code of the game itself, decompiled or leaked, is not accepted.

Operations of module scripts come first at the moment. [Module compatibility](docs/compatibility.md) lists the ones that modules use most and the engine does not have. Their numbers, names and parameters are already in `crates/script/src/operations.txt`. What they do still has to be written. It goes into the same folder by kind and is registered in the `OPERATIONS` table of the same file: an operation on troops is written in `crates/script/src/troops.rs` and registered in the table of `troops.rs`. If you start a new file, add its table to `OPERATIONS` in `crates/script/src/lib.rs`. Tests go into `crates/script/tests/scripts/`.

<a id="code"></a>
## Rules for the code

The engine is split into crates, all of them in `crates/`. A crate uses only its own layer and the ones below, so the renderer knows nothing of Warband, and plugins see only the functions that `play` gives them.

| From top to bottom | Crates |
|---|---|
| Programs | `window`, `server` for playing online without one, `cli` for the command line, `capi` for the renderer in C |
| Interface | `play` for steps, input and Lua plugins, `net` for playing online, `site` for putting up the scene that is played, `edit` for editing scenes, `agent` for the tools of AI, `mcp` for the protocol |
| Engine | `stage` for scenes, `mission` for the people, horses and teams in them, `motion`, `effects`, `screens`, `script` for module scripts, `layers` for plugins over a module and their manifests |
| Base | `render`, `surface` for surfaces that authors write, `visuals` for visual packs, `remaster` for models and textures in place of the original's, `assets` for game files, `module` for data tables, `terrain`, `model`, `sound`, `table` for text files and parameters, `luajit`, `words` for text in both languages, `version` |

- A public function is declared once, with its name, its types, a description, and whether it changes the game. Lua functions are in `crates/play/src/plugin/registry.rs` and the tools for AI in `crates/agent/src/tools.rs`, and the reference pages are generated from there.
- Public functions are added and never change their meaning. A new meaning gets a new name, and the old function keeps working.
- The simulation advances in fixed steps, random numbers have a seed, and input is data. The same start and the same input must give the same result, because tests, replays and AI rely on it.
- A number in the code has an origin: a file of the game, the program, published source, or a choice of this engine where the original has nothing like it. [`tools/origins.tsv`](tools/origins.tsv) lists them. Numbers that fit what somebody has measured are no origin.
- Check the counts, names and sizes in a file before you spend memory or time on them.
- Text that players and authors see, such as errors, settings and descriptions of tools, exists in English and Chinese. Rust writes it with `say!`, see [`crates/words`](crates/words/src/lib.rs), and `prelude.lua` with `say(en, zh, …)`. An error names the file and line, what is wrong, and how to fix it.

<a id="checks"></a>
## Tests

To build, you need [Rust](https://rustup.rs), plus Visual C++ on Windows, or `libasound2-dev` and `libudev-dev` on Linux. On macOS, Vulkan comes from KosmicKrisp or MoltenVK. Run these four before you commit. They need neither a graphics card nor the game:

```sh
cargo fmt --check
cargo clippy --workspace --all-targets
cargo test
python3 tools/docs.py
```

GitHub checks every pull request again and runs the tests on Windows, Linux and macOS.

The remaining tests draw on the graphics card or compare with the original, and run on Windows. In PowerShell:

```powershell
$env:OPENWARBAND_GAME = "C:/Games/MountBlade Warband"
$env:OPENWARBAND_REFERENCE = "C:/reference"
cargo test -- --include-ignored
```

| What you need | Notes |
|---|---|
| `OPENWARBAND_GAME` | Your game folder |
| `OPENWARBAND_REFERENCE` | Data measured in your own game. The top of `crates/cli/tests/scenes.rs` says what goes in and in which format |
| Python | With numpy and Pillow, to compute the pictures that results are compared with |
| Vulkan validation layer | Install the [Vulkan SDK](https://vulkan.lunarg.com/sdk/home), or copy it and point `VK_ADD_LAYER_PATH` at its `Bin` folder. On macOS, see [below](#macos-layer) |

**Without the validation layer, every Vulkan test fails.** Programs that run as administrator ignore `VK_ADD_LAYER_PATH`.

<a id="macos-layer"></a>
On macOS, install the layer with Homebrew and set these variables in the shell that starts the tests. A script that runs with `/bin/sh` loses the last one. Put no other folder of Homebrew into it: programs with a window then crash in the picture library of macOS.

```bash
brew install molten-vk vulkan-loader vulkan-validationlayers
export VK_LAYER_PATH=$(brew --prefix vulkan-validationlayers)/share/vulkan/explicit_layer.d
export DYLD_LIBRARY_PATH=$(brew --prefix vulkan-validationlayers)/lib
cargo test -p openwarband-render -- --ignored
```

Numbers in tests come from an independent program or a measurement, never from the engine itself.

Build a new picture effect on Vulkan first, compare its picture with [Direct3D 11](docs/rendering.md#apis), and measure its cost from the same few views: the village with a thousand soldiers, the tavern and the town. [Design](docs/design.md#extending) explains how to connect it to the renderer.

<a id="commands"></a>
## Drawing without a window

The command line program `openwarband` is for checking pictures and for scripts. Every command answers in JSON and exits with 1 if it fails. Add `--api d3d11` to draw with Direct3D 11.

```sh
cargo run --release -- place scn_village_1 --game "C:/Games/MountBlade Warband" --out village.png
cargo run --release -- render examples/soldier.json --game "C:/Games/MountBlade Warband" --out soldier.png
cargo run --release -- compare one.png another.png --diff difference.png
```

`place` draws a scene; [Places](docs/places.md#draw-a-place) has its options and what it answers. `tour` loads every scene of a module and lists what is missing. `scene` prints a scene with all its fields, `adapters` lists the graphics cards, and `pose` prints joint matrices.

<a id="library"></a>
## Using the renderer in your own program

The renderer is a library of its own. It opens no window, runs no message loop and starts no threads.

```rust
let mut renderer = Renderer::new(&DeviceOptions::default())?;
let mesh = renderer.create_mesh(&MeshData { vertices, indices, dynamic: false })?;
let material = renderer.create_material(&Material::default())?;
let target = renderer.create_target(&TargetDesc { size, format: TargetFormat::Bgra8, shared: false })?;
renderer.render(target, &frame)?;
```

C, and any language that can call C, uses `openwarband_c.dll`, which `cargo build --release -p openwarband-capi` builds. Its interface is in [`openwarband.h`](crates/capi/include/openwarband.h), and [Design](docs/design.md#c-interface) has the rules. [`frame.c`](crates/capi/examples/frame.c) is a complete program that draws into its own Direct3D 11 texture.

<a id="scope"></a>
## What belongs in this repository

The engine, its tools and documentation, and small examples that each show one thing. Complete modules and demos live in their own repositories, and the engine, its tests and its documentation depend on none of them. If one module needs something, it becomes a function any module can use, or it stays in that module.

Do not add files of the game, of WSE2 or of other modules. Models, sounds and pictures need a license that allows redistribution, and an entry in [THIRD_PARTY.md](THIRD_PARTY.md).

<a id="docs"></a>
## Documentation

A page is for the people who use it: what they can do, how to write it, what they get and where the limits are. The reasons go into the commit message, or into [Design](docs/design.md) if they concern the whole engine.

Every page exists in English and Chinese with the same sections, tables and examples. A change goes into both in one commit.

Pages describe the finished engine. Anything a reader might try that does not work yet gets a `[ ]` in front, and whoever finishes it removes the mark in the same commit. If you add something for authors, also explain how to use it, with an example that runs.

<a id="commits"></a>
## Commits

Before you start on a batch of operations, say so in an [issue](https://github.com/Fldicoahkiin/openwarband/issues), so that two people do not do the same ones.

Follow [Conventional Commits](https://www.conventionalcommits.org), with one change per commit that can be reverted on its own. In the pull request, name the basis of every file format, constant and formula; [Provenance](docs/provenance.md) says what you can use.
