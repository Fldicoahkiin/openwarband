# AI interface

[README](../README.md) · [Roadmap](roadmap.md) · **AI interface** · [Tools for AI](ai-tools.md) · [Editing scenes](editing.md) · [Plugins in Lua](script.md) · [中文](zh-CN/ai.md)

An AI assistant that speaks the [Model Context Protocol](https://modelcontextprotocol.io) can enter a scene, look around, walk, press keys, take pictures and change the values of plugins. It can also [change the scene](editing.md#ai). What it did can be recorded, played again and compared, which helps to test plugins and modules.

- [ ] Later an AI plays a whole game as a person does: it creates a character, does quests, fights, trades, talks to people and ends up a lord. The [roadmap](roadmap.md#order) has the order.

Contents:

- [Connect](#connect)
- [Three kinds of access](#access)
- [Who gets in](#safety)
- [What it sees](#state)
- [What it does](#actions)
- [Events and time](#time)
- [Recording and playing again](#recording)
- [When something fails](#recovery)
- [Memory](#memory)
- [Automatic tests](#tests)
- [Functions of plugins](#one-list)

<a id="connect"></a>
## Connect

First build the small program that sits between the AI and the game. It ends up in `target/release`:

```sh
cargo build --release --bin openwarband-mcp
```

Then start the game with `--agent`. Only the player can open the way in, and only like this. Without Warband, leave out `--game` and `--scene`, and the AI walks around in a yard:

```sh
openwarband-window examples/plugins/blockman --game C:\Warband --scene scn_village_1 --agent player
```

In the repository, type `cargo run --release --bin openwarband-window --` for `openwarband-window`.

Last, add `openwarband-mcp` to the AI client, with its full path as `command`. In a client that is set up with JSON:

```json
{ "mcpServers": { "openwarband": { "command": "C:\\OpenWarband\\openwarband-mcp.exe", "args": [] } } }
```

Once it is connected, a visit to the tavern looks like this:

```text
look       {}                                        → where the character is, how far the walls are, what stands there
go         {"x": -1.8, "y": -4.1, "z": 5.3}          → {"place": [-1.75, -3.8, 5.34], "walked": 28.9, "seconds": 6.4}
picture    {"width": 960}                            → a picture of the upper floor
values     {"set": {"blockman.speed": 8}}            → {"values": {"blockman.speed": 8}}
recording  {"action": "save", "name": "upstairs"}
recording  {"action": "play", "name": "upstairs"}    → {"same": true, "steps": 386}
```

[Tools for AI](ai-tools.md) has the arguments and answers of every tool.

These can be added when the game is started:

| | |
|---|---|
| `--agent player`, `--agent test`, `--agent editor` | Lets an AI play with this [access](#access) |
| `--agent-key file` | The file with the address and the token, `openwarband/agent.json` if left out. It is in `%LOCALAPPDATA%` on Windows, in `~/Library/Application Support` on macOS, and in `$XDG_STATE_HOME` or `~/.local/state` on Linux |
| `--agent-files folder` | The folder for the recordings and values that the AI saves. It is `agent-files` beside the key if left out |
| `--agent-language zh` | The tools and their answers in Chinese. They are in English if left out |
| `--headless 60` | Without a window, as fast as it can, until no AI has called for 60 seconds |

`openwarband-mcp` finds the game by the key file. If that is somewhere else, add `--key file` to its arguments. A client that speaks HTTP can also use the address in the file itself, with the token as `Authorization: Bearer …`. The version 2026-07-28 of the protocol is served, and those from 2025-03-26 on that begin with `initialize`.

<a id="access"></a>
## Three kinds of access

| | Sees | Does | For |
|---|---|---|---|
| `player` | What a player can learn from the picture and the windows | What a player can do | Playing, and finding out whether a game can be played from start to finish |
| `test` | Everything, with hidden things and entry points | Also takes pictures from any place, changes the numbers of effects and of the engine, and uses [`call`](ai-tools.md#call) | Testing one part directly |
| `editor` | The same as `test` | Also [changes the scene](editing.md#ai) | Building scenes and looking for mistakes in them |

Every answer names the access. A path that works with `test` may be closed to a player. With every access, `go` knows more than a player: it finds its way with the walls of the whole scene, as if somebody had been there before.

- [ ] `test` also sets up situations, so that nobody has to play for hours first: it gives gold, changes equipment, moves parties and changes the time.

<a id="safety"></a>
## Who gets in

- Nothing listens without `--agent`. Plugins have no function to open the way in, and cannot read the token.
- Only this machine can connect. The engine listens on 127.0.0.1, with another port and another token every time. The token is only in the key file, which nobody but the user who runs the engine can read, and which is deleted when the engine ends.
- No page gets in through a browser. A request with an `Origin`, with another `Host`, or that is not JSON is refused.
- The headers of a request have 16 KB at most and its body 1 MB. There are at most 16 connections and 4 waiting calls. A request has to arrive within ten seconds, and a client that breaks off ends its call.
- An AI only writes into folders of its own. Recordings and values go into `--agent-files`, up to 1000 of each, and none is overwritten or deleted. A name has at most 64 characters out of a to z, digits, `_` and `-`. A scene that an `editor` saves goes into `edits` beside the key, or into the [module](editing.md#module) that was named at the start, and the one saved before is kept. With `test`, good numbers can be written back into the effect and surface files of a plugin. The settings file of the player stays as it is.
- Pictures show the game and nothing else on the screen.
- Escape in the window gives the game back to the player and closes the way in.

Texts that plugins write reach the AI as events. They are information, and an AI should not take them for instructions. The tool that hands them out says so as well.

<a id="state"></a>
## What it sees

`look` tells where the character is and on what ground, how far it can go in eight directions, which things stand around with their size and direction, and how the plugins are. `picture` returns a picture, and the same moment gives the same one to the last pixel.

Answers are structured data and short, and arguments ask for more. Numbers stay the same within a game. Long lists can be filtered and cut.

[ ] What it has to see to play a game is still missing:

| What | For example |
|---|---|
| Player | Attributes, skills, equipment, inventory, gold, renown, honor, wounds |
| Parties | Troops, numbers, morale, prisoners, speed, position, destination |
| Towns, castles, villages | Owner, relation, prices, recruits, garrison, what is happening there |
| People | Who they are, where they are, their relation to the player, whether they can be talked to |
| Quests | Text, deadline, goal, progress |
| Conversations and menus | What was said, the answers there are now, and why others are not available |
| Scenes | People nearby, things to pick up, doors and passages |
| Battles | Numbers on both sides, position and state of everybody, orders, result and loot |

<a id="actions"></a>
## What it does

- `go` walks to a place or to the front of a thing, around obstacles and up stairs, and `turn` looks somewhere. Both use W and the mouse, as a player would, so the character of the plugin has to walk ahead with W. The character is the first body that a plugin has made.
- `press` holds any keys and moves the mouse, to test the controls themselves.
- `values` changes what plugins declare as their [settings](script.md#others), within the limits that they give, and it shows at once. With `test` it also changes [every number](effects.md#numbers) in the files of effects and surfaces and the [parameters](parameters.md) of the engine, and writes good numbers back into the files of plugins.

[ ] What it has to do to play a game is still missing. One action is one intention of a player, and the engine does what has to happen in every frame:

| Where | Actions |
|---|---|
| Map | Go somewhere, follow, camp, wait, attack, avoid |
| Towns and villages | Enter, buy and sell, recruit, assign, rest, enter a building |
| Conversations and menus | Choose an answer, enter a number |
| Scenes | Walk to a person, use, pick up, mount, dismount |
| Battles | Attack somebody, defend, keep a distance, change weapons, give orders |
| Sieges | Choose a way, climb a ladder, hold a place |
| Saves | Save, load, start another game |

- [ ] `values` also changes the numbers in the files of movements.
- [ ] `bridge` in [warband-plugin-loader](https://github.com/Fldicoahkiin/warband-plugin-loader/blob/main/docs/ai.md) reads windows, talks, walks, fights and travels in WSE2. Its tools work here under the same names.

<a id="time"></a>
## Events and time

**From the first call on, the game only runs inside of calls,** and stands still while the AI thinks. One call lets at most 30 seconds of the game go by, and calls are handled one after the other. After five minutes without a call, or with `let_go`, the game goes on by the clock for the player. In a window, calls run by the clock too, so that somebody can watch. With `--headless` they run as fast as they can.

`wait` lasts until something happens or the time is up, and says which.

`events` tells what has happened: lines that plugins write, their errors, plugins that begin or stop, and changed values. Each event has a number, and the engine keeps the last 10,000. An AI names the last number it has seen and gets everything after it, or how many are gone.

- [ ] Wounds, deaths, changes of quests, encounters and arrivals are events too.

<a id="recording"></a>
## Recording and playing again

All input and all changed values are recorded from the start. `recording` saves them, plays them from the first step on, and says whether every bone came out the same, bit for bit. If not, or when two recordings are compared, it names the first step that differs, the first difference in the input, and the bone. [The same result every time](script.md#same) says how plugins have to be written for that.

If the files of a plugin change in the middle, its new start is not in the recording.

Where the player agreed that a page is opened in his browser, a recording goes on in the same way and opens nothing.

- [ ] A recording can begin at a saved game.

<a id="recovery"></a>
## When something fails

The answer then has a fixed code in `failed`, the reason in `why`, what helps in `try`, and how things are now:

```json
{ "failed": "path_blocked", "why": "there is no way on foot; house stands there. The closest place that can be reached is 3.5 m away from it",
  "try": "go to `nearest` or to another place, or give a larger `near`", "nearest": [3.7, 13.1, 0], "access": "player", "step": 412, "last_event": 3 }
```

- [ ] Long tasks can set checkpoints, each a save and the number of an event. When a way turns out to be closed, the AI goes back to one and tries another. After a few failures at the same place it stops and reports.

<a id="memory"></a>
## Memory

[ ] The engine keeps the whole record of events with the save, to be searched by person, place and quest. An AI can write notes of its own into the save, such as its goal, whom it has offended or where iron is cheap. Another AI, or the same one days later, reads them and goes on.

<a id="tests"></a>
## Automatic tests

[ ] A test says where it starts, what has to be reached, how long it may take, and what has to be true all the way:

```toml
name = "sell iron in Tihr"
start = "saves/trader.sav"
access = "player"
goal = "gold >= 2000"
limit_days = 20

[always]
script_errors = 0
party_size = ">= 5"
```

A script that carries it out gets the same result every time. An AI finds its own way, which turns up paths that nobody thought of, and what it did to succeed can be stored as a script and repeated without it. A failure leaves the save, the recording, the last picture and the events.

<a id="one-list"></a>
## Functions of plugins

With `test`, an AI can use [`call`](ai-tools.md#call) on every [function of plugins](script-api.md) that only looks at the game and takes and gives nothing but numbers, texts and flags, such as asking what the ground under a place is. Without the name of a function, it lists all of them with their descriptions.

- [ ] Modules can declare state, actions and tests of their own for an AI.
