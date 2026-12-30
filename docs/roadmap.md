# Roadmap

[README](../README.md) · [Design](design.md) · **Roadmap** · [Models, animation and effects](content.md) · [AI interface](ai.md) · [Plugins in Lua](script.md) · [Provenance](provenance.md) · [中文](zh-CN/roadmap.md)

The aim of OpenWarband is an open-source engine that runs modules of Mount & Blade: Warband from the player's own game files, on Windows, Linux and macOS, with one public interface for plugins and AI. It is to Warband what [OpenMW](https://openmw.org/) is to The Elder Scrolls III: Morrowind. This page says in which order it gets there.

First it behaves like the original, then every part of it is opened for authors to change.

- [Layers](#layers)
- [One list of functions](#registry)
- [Graphics](#graphics)
- [Plugins](#plugins)
- [Operations of module scripts](#operations)
- [The compiler, and other languages](#languages)
- [Multiplayer](#multiplayer)
- [Rules that the original has built in](#fixed)
- [A place to publish plugins](#index)
- [What people need to make and share modules](#ecosystem)
- [What comes over from existing projects](#existing)
- [Order](#order)
- [What is done before OpenWarband is announced](#release)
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

The plugin system is part of the engine and is there as soon as OpenWarband is installed. [warband-plugin-loader](https://github.com/Fldicoahkiin/warband-plugin-loader) is a separate project for WSE2, which cannot load plugins by itself.

Both use the same kind of plugin: the same folder, manifest and Lua. A plugin that keeps to the documented interface runs in either. A plugin that works in only one of them says so in its manifest, the way the field `wse2` does today.

| Approach | Result |
|---|---|
| **Part of the engine, with the plugin format of the WSE2 loader** | One thing less to install, plugins reach the whole interface of the engine, and authors write them once |
| One loader for both engines | Almost half of it exists to get into WSE2 from outside, which OpenWarband has no use for |
| A new plugin format for OpenWarband | No burden from the past, but every existing plugin has to be rewritten |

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

In WSE2 the connection replaces functions of the engine or uses Lua, and the loader opens all dynamic libraries. That stays as it is. In OpenWarband the engine offers events, and nothing has to be replaced. The core has one set of tests, which runs in both and has to give the same numbers.

<a id="operations"></a>
## Operations of module scripts

Module scripts are written in operations, such as spawning somebody or playing an animation. The original has 1,054 of them, and [WSE2](https://github.com/Ruslan-700/WSE2-Releases) adds 447.

- [ ] Every operation of the original works.
- [ ] As many as possible of the operations that WSE2 adds work, with all of them as the goal.
- [ ] Names, numbers and parameters stay the same, so a module that is already compiled runs as it is. `game.name(...)` in Lua calls the same operations.
- [ ] A page lists which operations work. It is generated from the engine, so it always says what is true.
- [ ] When a module uses an operation that is missing, the engine names the operation and the script it is in, and does not quit.
- [ ] When a new version of WSE2 adds operations, the list follows.

What each operation means comes from public descriptions and source code, see [Provenance](provenance.md), and is checked with the scripts of real modules. What modules really use comes first. [How far modules run](compatibility.md) says how much is there.

<a id="languages"></a>
## The compiler, and other languages

- [ ] The compiler of the module system is part of the engine. It reads the `module_*.py` of the author without Python being installed, and writes the same files as the official one, byte for byte. A mistake is reported with its file and line. Only what has changed is compiled, and the running game uses it as soon as it is saved.
- [ ] A compiled module can be turned back into source.
- [ ] Native libraries in C++ and Rust and plugins in Lua can add operations, which are written in the module system like those of the original. They can call scripts of the module, and read and write the same data. One module can use several of these together.
- [ ] AI can look up and call every operation, script, table and trigger through the same interface.
- [ ] Scripts are compiled to machine code, for battles of thousands.

<a id="multiplayer"></a>
## Multiplayer

- [ ] The operations for multiplayer of the original and of WSE2 are there, and modules such as Persistent Kingdoms run.
- [ ] A server without a picture runs on Windows and Linux.
- [ ] Authors define messages of their own and say which data is shared and how often. The engine does the rest.
- [ ] Whoever loses the connection can come back into the game.

<a id="fixed"></a>
## Rules that the original has built in

Some rules of the original are inside of its program, where a module cannot reach them: how much health a level of Ironflesh adds, how many troops and skills there can be, what the inventory looks like. In OpenWarband they can be changed like the rules of the module itself.

- [ ] Every such rule has a name and a default, which is the value of the original. A number is changed in a file, without code.
- [ ] A function of your own replaces the way that something is worked out. It can be written as a module script, in Lua or as a native library.
- [ ] Skills, attributes and types of items can be added without a limit.
- [ ] One page lists the rules, their values, and who changed them.

<a id="index"></a>
## A place to publish plugins

Players and authors need a place to find plugins and what they depend on, as the mods of The Elder Scrolls have.

It is an index in a public repository, with one file for each plugin: its name, author, license, the engines and versions it works with, its dependencies, the address of the download and the checksum. The plugin itself stays on its author's release page. Automatic checks download the file, compare the checksum and the manifest, make sure that all dependencies are in the index, and generate a website and a list for programs. OpenWarband installs plugins from that list, dependencies included. Players of WSE2 download them from the website.

| Approach | Result |
|---|---|
| **An index, with files at their authors** | No server, authors can update at any time, and every change is on record |
| A website of our own for uploads | Easiest for authors, but somebody has to pay, review and deal with stolen work for years |
| Existing mod sites only | There today, but they cannot install dependencies or check versions |

A plugin with a dynamic library can do anything the player's account can do. It has to say where its source is, and both the website and the installation point that out.


<a id="ecosystem"></a>
## What people need to make and share modules

Over more than ten years, authors and players of Skyrim have filled the gaps below with many separate tools. In OpenWarband they are planned as parts of the engine, so that they work on the same data through the same interface.

| | What they use there | In OpenWarband |
|---|---|---|
| [ ] Extending the engine without breaking at every update | SKSE, Address Library | [One list of functions](#registry), to which functions are added and in which none changes its meaning |
| [ ] Using several modules together | Plugins that the game stacks | A small module contains only the lines that it changes and is laid over a large one, without merging the two |
| [ ] Seeing who changed what, and where two collide | xEdit | Every value says who changed it, and a place that two modules change is pointed out |
| [ ] Installing, ordering and taking away | Mod Organizer 2, LOOT | Modules and plugins never write into the folder of the game. Order and dependencies are worked out, and every setup is kept apart |
| [ ] An editor | Creation Kit | Every kind of data, scenes, screens and shaders are changed in the running game, with undo and a search for references. AI uses the same commands |
| [ ] Screens and settings | SkyUI, MCM | Screens are written with the public interface, and every parameter that a plugin registers has a place in the settings by itself |
| [ ] Replacing movements, and choosing them by conditions | Nemesis, Pandora, Open Animation Replacer | A [text file](motion.md) says when which movement is used. It works as soon as it is saved, and nothing has to be generated |
| [ ] Replacing the whole picture | ENB, Community Shaders | Every step of the picture can be exchanged for a shader of the author, and steps can be added in between |
| [ ] Physics of hair, cloth and bodies | HDT-SMP | Part of the engine, described next to the model |
| [ ] Faces, lips and expressions | RaceMenu | The engine deforms faces and plays tracks over time. The shapes of the lips come from a plugin with the 40 shapes of [ACWR-LipSync](https://github.com/SuWanyi1861/English-mouth-shapes-) by SuWanyi1861（夜幕） |
| [ ] Things far away | DynDOLOD | The engine makes them itself |
| [ ] Knowing whose fault an error is | Crash Logger | The report names the module, the script and the line |

Every line of the table gets a demonstration that runs.

<a id="existing"></a>
## What comes over from existing projects

| What exists | Where it is | In OpenWarband |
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

The loader and its plugins for WSE2 stay maintained and get fixes. New features go into OpenWarband.

<a id="order"></a>
## Order

Every step ends at something that can be checked, and the next one starts after that.

| | Step | Done when |
|---|---|---|
| 1 | Rendering | A scene of the original with a thousand soldiers looks the same in Vulkan and Direct3D 11, and has been compared with the original from the same place |
| 2 | Scenes | Terrain, props, collision and camera. Every scene of the original can be entered, and the ground is as high as in the original |
| [ ] 3 | [Animation and effects](content.md) | There is a window, input and a main loop, and a character runs, jumps, fights, is hit and falls in a scene. Any two actions follow each other without a jump in pose or speed, checked by tests. A change to a file of an animation, effect or shader shows within a second. A PMX model with more than two hundred bones dances to a VMD file with its expressions and skirt moving, and its bones are where MMD puts them. An arm is cut off in a fight, the cut is closed, the arm falls, and the other actions go on |
| [ ] 4 | Tables and module scripts | Every table of a module is written back byte for byte as it was read. Scripts run, and after a new game has started, troops, factions, parties and variables hold the same values as in the original. Every [operation](#operations) that they use is there |
| [ ] 5 | User interface | The menus, dialogs and presentations of Native are shown and can be used, and have been compared with pictures of the original. The screens that the original has built in, such as inventory and character, are written with the public interface, and a plugin can replace any of them |
| [ ] 6 | Battle | A custom battle plays from start to finish. Damage, speeds and reach match measurements of the original. The charge formula plugin gives the same results in both engines |
| [ ] 7 | Campaign | An AI plays a whole game alone: character, quests, trade, recruiting, sieges, becoming a lord, with a save and a load on the way |
| [ ] 8 | Other modules | The folder of Prophesy of Pendor is put in place, no file is changed, and it gets through the same game. Viking Conquest follows |
| [ ] 9 | Ten thousand people | A battle of ten thousand runs at 100 pictures a second on a machine that is named |
| [ ] 10 | Editor and index of plugins | [Everything that people need to make and share modules](#ecosystem) is there |
| [ ] 11 | Multiplayer | A module for multiplayer runs with a server of its own, and people on two computers play it to the end |
| [ ] 12 | Vehicle physics | The plugin passes all of its own verification scenes with the same numbers as in WSE2 |

Step 3 is made together with an action module, which says what it needs and shows whether it is good to use. From step 4 on, an AI plays through every step over [MCP](ai.md) to check it.

<a id="release"></a>
## What is done before OpenWarband is announced

The code is public all the time. OpenWarband is announced when every line is done. Each is confirmed by a person or an AI who took no part in making it and only follows the documentation.

| | Done when |
|---|---|
| [ ] Characters | Somebody downloads a model with movements and follows a tutorial to a figure that walks, fights and is knocked down |
| [ ] Skeletons | Examples that run show a limb cut off in a fight, an enemy being held, and a part of the body handed over to physics. Hair and skirts of an MMD model move while it dances |
| [ ] Effects and shaders | Surfaces that move and glow, trails and hits are written as text files and seen within a second of saving |
| [ ] Picture | The [first group](rendering.md#order) is complete |
| [ ] Editing scenes | People do it in the window and AI over MCP, in the same scene, as [Editing scenes](editing.md) says |
| [ ] AI | Plays from the new character to becoming a lord, and can test a small part and report on it |
| [ ] The original and modules | Native, Prophesy of Pendor and Viking Conquest can be played from the start, and saved games go on. A module that depends on operations of WSE2 can be played without compiling it again |
| [ ] Plugins | The charge formula plugin works on both engines. Plugins are found in an index, and what they need is installed with them |
| [ ] Platforms | Somebody has played on a real machine with Windows, with Linux and with macOS |
| [ ] Stability | Four hours of play without a stop and without getting slower. 500 changes of scene in a row use no more memory, on the card either. No broken model, plugin or file of a module ends the program. If it does end, it leaves a report that people can read, and the game goes on after the next start |
| [ ] Speed | Battles with the same number of people are no slower than in WSE2 |
| [ ] Documentation | Every page and every message is in English and in Chinese, and somebody has succeeded with every tutorial |
| [ ] Installing | Download, unpack, name the folder of the game and play, without compiling |

Vehicle physics moves after that.

<a id="physics"></a>
## What vehicle physics needs from the engine

Vehicle physics does all of its computing in a dynamic library that exchanges data through a C interface and never touches the game's memory. The core can move as it is, and only the layer that connects it to the game is replaced. Before step 6 the list of functions has to contain what it uses:

- A call into the plugin before and after every simulation step, with the length of the step.
- The triangles of the ground and the buildings in an area.
- Creating, moving and removing props, with position and rotation set by the plugin in every step.
- Position, speed and collision shape of people and horses, and a way to hurt them and knock them down.
- Props that stop people and horses, and that people can stand on while they move.
- Taking over keys from the player and controlling the camera.
- Playing sounds and particles, and drawing lines for debugging.

<a id="rules"></a>
## Where rules and numbers come from

From the files of the game first, then from the published module system and from source code that circulates in public. Only what none of these say is read out of the running game, and used to check. Nothing is adjusted until it looks similar. [Provenance](provenance.md) lists the sources.

Every such rule is the default and can be replaced: how terrain is made from its code, how a material is lit, how damage is worked out, what the AI decides. Authors and AI do so through the same public interface.
