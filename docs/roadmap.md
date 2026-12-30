# Roadmap

[README](../README.md) · [Design](design.md) · **Roadmap** · [Models, animation and effects](content.md) · [AI interface](ai.md) · [Plugins in Lua](script.md) · [Provenance](provenance.md) · [中文](zh-CN/roadmap.md)

OpenWarband can show scenes, characters and plugins today, but it cannot play a module. The rest gets done in the order below.

Each part first has to behave like the original. After that, authors can replace it with their own module script, Lua or native library, and AI gets the same interface over [MCP](ai.md). The finished engine is playable on Windows, Linux and macOS.

<a id="order"></a>
## Order

| | Step | Done when |
|---|---|---|
| [ ] 1 | [Operations of module scripts](#operations) | All 1,054 operations of the original and the 448 that WSE2 adds run, and the [compatibility table](compatibility.md) shows none missing for Native, Prophesy of Pendor and Viking Conquest |
| [ ] 2 | [A picture that matches the original](rendering.md#original) | Every scene of the original has been compared with the original's picture from the same spot at the same hour, and terrain, materials, fog, water, grass and trees match |
| [ ] 3 | [Enhanced picture](rendering.md#enhanced) | Each effect can be switched on by itself, and with all of them off the picture is that of step 2. Players tune it in the game and save presets, and authors can replace any step of the picture or add their own |
| [ ] 4 | [Screens](screens.md) | Native's menus, dialogs and presentations, and the screens that are hard-coded in the original, such as inventory and character, can be seen and used and have been compared with the original. A plugin can replace any of them |
| [ ] 5 | Battle | A custom battle in Native plays from start to finish, with the damage, speeds and reach [measured](measurements.md) in the original |
| [ ] 6 | Campaign | An AI plays through a game of Native by itself: new character, quests, trade, recruiting, sieges, becoming a lord, with a save and a load along the way |
| [ ] 7 | Other modules | The folder of Prophesy of Pendor is put in place, no file is changed, and the same kind of game plays through. Then Viking Conquest |
| [ ] 8 | [Compiler and other languages](#languages) | Compiling Native's source gives the same files as the official compiler, byte for byte. One operation each is added in C++, Rust and Lua, and a single module uses all three |
| [ ] 9 | [Multiplayer](#multiplayer) | A multiplayer module runs on its own server, and people on two computers play it to the end |
| [ ] 10 | Battles of ten thousand | Ten thousand people fight at 100 frames a second, with the processor, graphics card and resolution stated |
| [ ] 11 | [Editor](#editor) and [plugin index](#index) | Someone changes the data, a scene and a screen of a module in the running game, saves, and plays it. Installing a plugin from the index also installs the plugins it needs |

<a id="operations"></a>
## Operations of module scripts

Scripts, triggers, menus, dialogs and presentations are all written in operations, so they come first. Names, numbers and parameters stay as they are, and a compiled module runs without a change. Operations that modules really use are done before the rest; [Module compatibility](compatibility.md) lists what is missing.

WSE2 1.1.5.9 sets the rules, and [Modules](modules.md#scripts) explains how scripts run. When the engine meets an operation it does not have, it skips it, notes which one it was and where it first came up, and the script goes on.

- [ ] Every operation of the original and every one that [WSE2](https://github.com/Ruslan-700/WSE2-Releases) adds runs.
- [ ] `game.name(...)` in Lua calls the same operations.
- [ ] One page, written by the engine, says for each operation whether it works.
- [ ] While playing, you can see which script used an operation that is missing.
- [ ] When a new version of WSE2 adds operations, they are added here too.

<a id="fixed"></a>
## Rules hard-coded in the original

Some rules of the original sit in its program, out of reach for modules: how much health a level of Ironflesh gives, how many troops and skills there can be, what the inventory looks like. All of these will be opened up. None of the following is done yet.

- [ ] To change a number, you will edit a file.
- [ ] To change a calculation, you will replace it with a function in a module script, Lua or a native library.
- [ ] You will be able to add skills, attributes and item types without limit.
- [ ] One page will list every rule with its present value and who changed it, like the engine's [parameters](parameters.md).

<a id="languages"></a>
## Compiler and other languages

- [ ] The engine comes with a compiler for the module system that reads `module_*.py` directly, without Python installed. Errors name the file and the line.
- [ ] Only what you changed is compiled, and the running game picks it up when you save.
- [ ] A compiled module can be turned back into source.
- [ ] Native libraries in C++ or Rust and plugins in Lua can register new operations, which you write in the module system like any other. They can also call the module's scripts and read and write the same data.
- [ ] Plugins can also be compiled from C, C++ or Rust to WebAssembly, for heavy computing. One file works on all three systems, and like Lua it can only use the functions the engine gives it.

A native library has to be built for each system and can do anything the player's account can do, so installing one needs the player's consent.

<a id="multiplayer"></a>
## Multiplayer

- [ ] The multiplayer operations of the original and of WSE2 work, and modules such as Persistent Kingdoms run.
- [ ] A dedicated server without graphics runs on Windows and Linux.
- [ ] Authors define their own messages and say which data is synchronised and how often. The engine does the rest.
- [ ] A player who loses the connection can rejoin.

<a id="editor"></a>
## Editor

- [ ] Every kind of data, scenes, screens and shaders can be edited in the running game, with undo and a search for where something is used. AI uses the same commands.
- [ ] A small module contains only the lines it changes and is layered on top of a large one, with nothing to merge.
- [ ] Every value shows who changed it, and where two modules change the same thing you are told.
- [ ] Modules and plugins are never written into the game's folder. Dependencies and load order are worked out for you, and each setup is kept separate.
- [ ] An error names the module, the script and the operation it happened at.

<a id="index"></a>
## Plugin index

This is where players and authors find plugins and the plugins those need. The index is a public repository with one file per plugin, giving its name, author, license, supported engines and versions, dependencies, download address and checksum. The plugin itself stays on its author's release page, where the author can update it at any time. Plugins for WSE2 are welcome too; there, [warband-plugin-loader](https://github.com/Fldicoahkiin/warband-plugin-loader) loads them.

- [ ] Automatic checks download the file, compare checksum and manifest, make sure all dependencies are in the index, and generate a website and a list for programs.
- [ ] OpenWarband installs from that list, dependencies included. Players on WSE2 download from the website.
- [ ] A plugin with a native library has to say where its source is, and both the website and the installer point this out.
