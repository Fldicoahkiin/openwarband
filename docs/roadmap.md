# Roadmap

[README](../README.md) · [Design](design.md) · **Roadmap** · [Models, animation and effects](content.md) · [AI interface](ai.md) · [Plugins in Lua](script.md) · [Provenance](provenance.md) · [中文](zh-CN/roadmap.md)

The aim of WSE3 is an open-source engine that runs modules of Mount & Blade: Warband from the player's own game files, on Windows, Linux and macOS, with one public interface for plugins and AI. This page says in which order it gets there.

- [Layers](#layers)
- [One list of functions](#registry)
- [Graphics](#graphics)
- [Plugins](#plugins)
- [Operations of module scripts](#operations)
- [A place to publish plugins](#index)
- [What comes over from existing projects](#existing)
- [Order](#order)
- [What is done before WSE3 is announced](#release)
- [What vehicle physics needs from the engine](#physics)
- [Where rules and numbers come from](#rules)

<a id="layers"></a>
## Layers

```text
Programs   game · headless
Plugins    Lua · dynamic libraries with a C interface
Interface  one list that generates Lua functions, the C header, MCP tools and the reference
Engine     scenes · battle · campaign · user interface · sound · module scripts
Base       rendering · game files · collision queries
```

A layer uses only the ones below it. The renderer does not know about Warband, and plugins see nothing below the interface.

The simulation advances in fixed steps, random numbers have a seed, and input is data. The same start and the same input give the same result. Tests, replays and AI all rely on that.

<a id="registry"></a>
## One list of functions

Every public function and event of the engine is declared once: its name, the types of its parameters and results, a description, whether it changes the game, and whether the player has to allow it. Everything else is generated from that list.

| Approach | Result |
|---|---|
| **One list, generated bindings** | Lua, C, MCP and the documentation always agree. A new function appears everywhere |
| Bindings written by hand for each language | The three drift apart, and the documentation goes stale first |
| Direct access to objects inside the engine | The quickest way to open it, but every internal change breaks plugins |

A public function never changes its meaning. A different meaning gets a new name.

<a id="graphics"></a>
## Graphics

Vulkan and Direct3D 11 are both maintained for good, and Vulkan decides how good the picture can get.

A new effect starts in Vulkan. What Direct3D 11 can do as well exists in both, and automatic tests compare them. What it cannot, such as ray tracing and mesh shaders, is there in Vulkan only, and Direct3D 11 uses something simpler. Vulkan leads because it reaches everything a new graphics card can do and runs on Windows, Linux and macOS. Direct3D 11 is for computers whose drivers are too old.

The next steps of the picture come in [three groups](rendering.md#order), one at a time, alongside the steps below.

<a id="plugins"></a>
## Plugins

The plugin system is part of the engine and is there as soon as WSE3 is installed. [warband-plugin-loader](https://github.com/Fldicoahkiin/warband-plugin-loader) is a separate project for WSE2, which cannot load plugins by itself.

Both use the same kind of plugin: the same folder, manifest and Lua. A plugin that keeps to the documented interface runs in either. A plugin that works in only one of them says so in its manifest, the way the field `wse2` does today.

| Approach | Result |
|---|---|
| **Part of the engine, with the plugin format of the WSE2 loader** | One thing less to install, plugins reach the whole interface of the engine, and authors write them once |
| One loader for both engines | Almost half of it exists to get into WSE2 from outside, which WSE3 has no use for |
| A new plugin format for WSE3 | No burden from the past, but every existing plugin has to be rewritten |

Plugins such as `creatures` and `machines` remain folders of their own that can be updated and switched off separately.

### Three kinds of plugins

| Written in | Good for | Safety | Platforms |
|---|---|---|---|
| Lua | Gameplay, rules, windows | Has only the functions the engine offers | One file for all |
| WebAssembly, compiled from C, C++ or Rust | Heavy computing | The same, and apart from the game's memory | One file for all |
| Dynamic library | Functions of the operating system, or libraries that exist | Can do anything the player's account can do, and needs the player's consent | One for each |

For a compiled plugin, WebAssembly is the first choice: one file runs on Windows, Linux and macOS, and its mistakes cannot damage the game. It is somewhat slower than a dynamic library, which is why those remain.

All three go to the same places and are loaded automatically: `plugins/` for every module, `Modules/<module>/plugins/` for one. They can be added, updated and removed while the game runs. A plugin changes listed [parameters](content.md#tuning) and events and never the program of the engine, so several of them work together, and where two change the same thing it can be seen which.

When a public function gets a better replacement, the old one keeps working and there are instructions for moving over.

### Dynamic libraries for both engines

One package supports both engines and has two layers:

| | Contains | In the two engines |
|---|---|---|
| Core | The computing itself: rigid bodies, the charge formula, the settings file | The same code, which does not know where it runs |
| Connection | Gets data from the engine and hands back results | One for each engine, and thin |

In WSE2 the connection replaces functions of the engine or uses Lua, and the loader opens all dynamic libraries. That stays as it is. In WSE3 the engine offers events, and nothing has to be replaced. The core has one set of tests, which runs in both and has to give the same numbers.

<a id="operations"></a>
## Operations of module scripts

Module scripts are written in operations, such as spawning somebody or playing an animation. The original has 1,054 of them, and [WSE2](https://github.com/Ruslan-700/WSE2-Releases) adds 447.

- [ ] Every operation of the original works.
- [ ] As many as possible of the operations that WSE2 adds work, with all of them as the goal.
- [ ] Names, numbers and parameters stay the same, so a module that is already compiled runs as it is. `game.name(...)` in Lua calls the same operations.
- [ ] A page lists which operations work. It is generated from the engine, so it always says what is true.
- [ ] When a module uses an operation that is missing, the engine names the operation and the script it is in, and does not quit.
- [ ] When a new version of WSE2 adds operations, the list follows.

What modules really use comes first: the `scripts.txt` of ten modules together use 781 operations, all of them from the original. Those of WSE2 are ordered by how much the modules that depend on it use them. What an operation means comes from public descriptions, is checked in the running game and is kept by an automatic test. For an operation that only makes sense inside WSE2, the list says what to use here.

<a id="index"></a>
## A place to publish plugins

Players and authors need a place to find plugins and what they depend on, as the mods of The Elder Scrolls have.

It is an index in a public repository, with one file for each plugin: its name, author, license, the engines and versions it works with, its dependencies, the address of the download and the checksum. The plugin itself stays on its author's release page. Automatic checks download the file, compare the checksum and the manifest, make sure that all dependencies are in the index, and generate a website and a list for programs. WSE3 installs plugins from that list, dependencies included. Players of WSE2 download them from the website.

| Approach | Result |
|---|---|
| **An index, with files at their authors** | No server, authors can update at any time, and every change is on record |
| A website of our own for uploads | Easiest for authors, but somebody has to pay, review and deal with stolen work for years |
| Existing mod sites only | There today, but they cannot install dependencies or check versions |

A plugin with a dynamic library can do anything the player's account can do. It has to say where its source is, and both the website and the installation point that out.


<a id="existing"></a>
## What comes over from existing projects

| What exists | Where it is | In WSE3 |
|---|---|---|
| Plugin manifest, dependencies and order, shared hooks, settings, data that follows the save, reloading | `loader/` in [warband-plugin-loader](https://github.com/Fldicoahkiin/warband-plugin-loader) | Part of the engine, with the same Lua code. Plugins that use only the [documented interface](https://github.com/Fldicoahkiin/warband-plugin-loader/blob/main/docs/writing-plugins.md) run unchanged |
| `creatures`: creatures and mounts with their own skeletons, paired actions, facial expressions | The same repository, Lua | The format of the cards and the behavior stay. The engine plays any skeleton itself, so actions are no longer replaced |
| `machines`: machines whose parts have collision | The same repository, Lua | As above |
| `prop_rigs`, `limits`: skeletons for scene props, more bones | The same repository, DLLs for WSE2 | Part of the engine, no plugin needed |
| `bridge`: MCP tools | The same repository, Lua and a DLL | The tools keep their names and behavior, and more come from the list of functions |
| `engine`: the inside of the engine by name | The same repository, a DLL for WSE2 | Replaced by the list of functions |
| Import of GLB, FBX and SMD | [OpenBRF Studio](https://github.com/zhangzhao-gg/openbrf_studio) | The editor keeps writing BRF for the engine to read. The engine also reads these formats [directly](content.md#formats) |
| Charge damage formula | [warband-charge-formula](https://github.com/Fldicoahkiin/warband-charge-formula) | Formula and settings file stay and are shared by both engines. The engine offers the event of a horse running into somebody |
| Rigid body physics for vehicles | [warband-vehicle-physics](https://github.com/Fldicoahkiin/warband-vehicle-physics) | The physics core stays and is shared by both engines. Moved last, see [below](#physics) |

The loader and its plugins for WSE2 stay maintained and get fixes. New features go into WSE3.

<a id="order"></a>
## Order

Every step ends at something that can be checked, and the next one starts after that.

| | Step | Done when |
|---|---|---|
| 1 | Rendering | A scene of the original with a thousand soldiers looks the same in Vulkan and Direct3D 11, and has been compared with the original from the same place |
| 2 | Scenes | Terrain, props, collision and camera. Every scene of the original can be entered, and the ground is as high as in the original |
| [ ] 3 | [Animation and effects](content.md) | There is a window, input and a main loop, and a character runs, jumps, fights, is hit and falls in a scene. Any two actions follow each other without a jump in pose or speed, checked by tests. A change to a file of an animation, effect or shader shows within a second. A PMX model with more than two hundred bones dances to a VMD file with its expressions and skirt moving, and its bones are where MMD puts them. An arm is cut off in a fight, the cut is closed, the arm falls, and the other actions go on |
| [ ] 4 | Scripts, interface, plugins, MCP | Module scripts run, with every [operation](#operations) they use. The example plugins of the loader run. An AI walks through a scene over [MCP](ai.md) and reads what is around it. The index of plugins is online and dependencies install themselves |
| [ ] 5 | Battle | A custom battle plays from start to finish. Damage, speeds and reach match measurements of the original. The charge formula plugin gives the same results in both engines |
| [ ] 6 | Campaign | An AI plays a whole game alone: character, quests, trade, recruiting, sieges, becoming a lord, with a save and a load on the way |
| [ ] 7 | Other modules | Prophesy of Pendor and Viking Conquest get through the same game |
| [ ] 8 | Speed | Large battles take less time per frame than in WSE2 on the same machine |
| [ ] 9 | Vehicle physics | The plugin passes all of its own verification scenes with the same numbers as in WSE2 |

Step 3 is made together with an action module, which says what it needs and shows whether it is good to use. MCP is there from step 4, and from then on an AI plays through every step to check it. Multiplayer is not in this table.

<a id="release"></a>
## What is done before WSE3 is announced

The code is public all the time. WSE3 is announced when every line is done. Each is confirmed by a person or an AI who took no part in making it and only follows the documentation.

| | Done when |
|---|---|
| [ ] Characters | Somebody downloads a model with movements and follows a tutorial to a figure that walks, fights and is knocked down |
| [ ] Skeletons | Examples that run show a limb cut off in a fight, an enemy being held, and a part of the body handed over to physics. Hair and skirts of an MMD model move while it dances |
| [ ] Effects and shaders | Surfaces that move and glow, trails and hits are written as text files and seen within a second of saving |
| [ ] Picture | The [first group](rendering.md#order) is complete |
| [ ] Editing scenes | People do it in the window and AI over MCP, in the same scene. By [commands in a file](editing.md) it can be done already |
| [ ] AI | Plays from the new character to becoming a lord, and can test a small part and report on it |
| [ ] The original and modules | Native, Prophesy of Pendor and Viking Conquest can be played from the start, and saved games go on. A module that depends on operations of WSE2 can be played without compiling it again |
| [ ] Plugins | The charge formula plugin works on both engines. Plugins are found in an index, and what they need is installed with them |
| [ ] Platforms | Somebody has played on a real machine with Windows, with Linux and with macOS |
| [ ] Stability | Four hours of play without a stop and without getting slower. 500 changes of scene in a row use no more memory, on the card either. No broken model, plugin or file of a module ends the program. If it does end, it leaves a report that people can read, and the game goes on after the next start |
| [ ] Speed | Large battles are no slower than in WSE2 |
| [ ] Documentation | Every page and every message is in English and in Chinese, and somebody has succeeded with every tutorial |
| [ ] Installing | Download, unpack, name the folder of the game and play, without compiling |

Vehicle physics moves after that.

<a id="physics"></a>
## What vehicle physics needs from the engine

Vehicle physics does all of its computing in a dynamic library that exchanges data through a C interface and never touches the game's memory. The core can move as it is, and only the layer that connects it to the game is replaced. By steps 2 to 5 the list of functions has to contain what it uses:

- A call into the plugin before and after every simulation step, with the length of the step.
- The triangles of the ground and the buildings in an area.
- Creating, moving and removing props, with position and rotation set by the plugin in every step.
- Position, speed and collision shape of people and horses, and a way to hurt them and knock them down.
- Props that stop people and horses, and that people can stand on while they move.
- Taking over keys from the player and controlling the camera.
- Playing sounds and particles, and drawing lines for debugging.

<a id="rules"></a>
## Where rules and numbers come from

What is in the files is read from the files. What is not, such as damage, movement speeds and the generation of terrain, is measured in the running original. The method and the data go into the repository, followed by a rule that fits them and a note of its error. [Provenance](provenance.md) says what may be used.
