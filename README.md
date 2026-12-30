# OpenWarband

**English** · [简体中文](README.zh-CN.md)

OpenWarband (OWB) is an open-source engine for Mount & Blade: Warband. It runs Warband modules from your own game files. It is written in Rust.

**It is still in development, and you cannot play a module in it yet.** [Some of the operations](docs/compatibility.md) in module scripts run, but scripts are not connected to the game window, so a module's menus, dialogs, battles and campaign are not there. The [roadmap](docs/roadmap.md#order) shows what comes next.

**The documentation describes the finished engine. Whatever is not done yet has `[ ]` in front of it.**

<a id="state"></a>
## What it does today

- Walk through the 554 [scenes](docs/places.md) of Native, with their collision, lights and fires. [Still missing](docs/places.md#limits-today) compared with the original: lighting and materials differ, lamps shine through walls, moving props stand still, there is no weather, and rivers and the sea have no water.
- Load your own [models and motions](docs/model.md) straight from GLB, FBX, PMX, BRF and other formats. [A text file](docs/motion.md) says how a character walks, strikes, and gets back up after being thrown.
- Make [effects](docs/effects.md), and let the [surface](docs/surfaces.md) of a model glow or dissolve with a few lines of shader.
- Put all of this into a scene and bind it to keys with [Lua plugins](docs/script.md), which reload when you save a file.
- [Edit scenes](docs/editing.md) in the window or with text commands, and find props that float, are sunk in the ground or block the way. The files you save open in WSE2.
- AI assistants that support [MCP](docs/ai.md) can walk around, take screenshots, tune values and edit scenes.

<a id="try"></a>
## Run it

There is nothing to download yet, so you build it yourself. Install [Rust](https://rustup.rs) 1.99 or later. On Windows its installer also offers the Visual C++ build tools, which you need. Then click Code → Download ZIP at the top of this page, unpack it, open a terminal in that folder and run the command below. The first run compiles everything and takes a while.

```sh
cargo run --release --bin openwarband-window -- examples/plugins/blockman
```

A window opens on a yard with a man made of blocks. Walk with W A S D and jump with space. Click the window to look around with the mouse, press Escape to release it, and press Escape again to close the window. Replace `blockman` with `brawl` and five men with staffs come at you; hit back with the left mouse button. Neither example needs the game.

If you have Warband installed, you can walk through its scenes:

```sh
cargo run --release --bin openwarband-window -- examples/plugins/blockman --game "C:/Games/MountBlade Warband" --scene scn_town_1_tavern
```

`--game` is your game folder, the one with `CommonRes`, `Textures` and `Modules` in it. Scene names are in the module's `scenes.txt`. For a scene of another module, add `--module "folder of the module"`. [Run it](docs/script.md#run) lists the other options.

Your graphics card has to support Vulkan 1.3. If none is found, update the driver first; on Windows you can also add `--api d3d11` at the end. On Linux and macOS the engine compiles, but nobody has checked its picture on a real machine yet; [Contributing](CONTRIBUTING.md#checks) says what to install first.

If something goes wrong, [open an issue](https://github.com/Fldicoahkiin/openwarband/issues) with the output in the terminal. If the picture is wrong, first install the [Vulkan validation layer](CONTRIBUTING.md#checks) and run it again with `--validate`.

<a id="pages"></a>
## Where to read on

| You want to | Read |
|---|---|
| Check how many operations of your module run | [Module compatibility](docs/compatibility.md) |
| Write a plugin | [Plugins in Lua](docs/script.md), then look things up in [all functions](docs/script-api.md) and [parameters](docs/parameters.md) |
| Bring in a model or a motion | [Reading models](docs/model.md) and [supported formats](docs/content.md#formats) |
| Make a character walk, fight and fall | The [tutorial](docs/motion-tutorial.md), then [Movement](docs/motion.md) |
| Make effects, sounds and materials | [Effects](docs/effects.md), [Sounds](docs/effects.md#sounds), [Surfaces](docs/surfaces.md) |
| Edit a scene | [Editing scenes](docs/editing.md) |
| See where scenes differ from the original | [Places](docs/places.md) |
| Read or write tables such as `troops.txt` | [Modules](docs/modules.md) |
| Have an AI play, test or edit scenes | [AI interface](docs/ai.md) and [its tools](docs/ai-tools.md) |
| Look up how fast people walk and how high they jump in the original | [Measured numbers](docs/measurements.md) |
| See the design of what is not finished | [Presentations and other screens](docs/screens.md), [Picture](docs/rendering.md), [Breaking ground and walls](docs/breaking.md) |

<a id="relation"></a>
## How it relates to Warband and WSE2

Like WSE2, OpenWarband is a program of its own, and you do not start the original. It does not change the files of the original, so the original and WSE2 keep working. Once finished, it behaves like the original by default, and you can replace any part with your own module script, Lua or native library.

OpenWarband is unofficial. It has no connection to TaleWorlds Entertainment or to the authors of WSE and WSE2, contains none of their code, and comes without game files.

<a id="test"></a>
## Test and contribute

[Contributing](CONTRIBUTING.md) says where to begin, what the [tests](CONTRIBUTING.md#checks) need, and how to use the renderer [inside your own program](CONTRIBUTING.md#library). [Design](docs/design.md) explains how the renderer is built, and [Provenance](docs/provenance.md) where to look up the rules of the original.

<a id="thanks"></a>
## Thanks

OpenWarband builds on the work of these people. Being listed here does not mean that they endorse it:

- Warband Script Enhancer (WSE) was written by cmpxchg8b and is carried on by [K700](https://github.com/Ruslan-700/WSE). It gave modules operations, scripts and triggers that the original does not have, and its public source shows how the original engine is built.
- cmpxchg8b also reproduced how the original generates terrain ([TerrainGen](https://github.com/Swyter/warband-terraingen), its source recovered by Swyter) and wrote a faster compiler for the module system.
- [Warband Script Enhancer 2 (WSE2)](https://github.com/Ruslan-700/WSE2-Releases) by K700 reimplements the game's main program, with hundreds of new operations, Lua scripts and a 64-bit version.
- [OpenBRF Studio](https://github.com/zhangzhao-gg/openbrf_studio) by zhangzhao-gg is where part of the code that reads the game's resources was adapted from.
- Lav and others explained every operation and its pitfalls in `header_operations expanded`.
- The developers of Warband modules gave samples and advice.
- TaleWorlds Entertainment made the game and published its module system.

[MIT](LICENSE). Parts adapted from others are listed in [THIRD_PARTY.md](THIRD_PARTY.md). Mount & Blade is a trademark of TaleWorlds Entertainment.
