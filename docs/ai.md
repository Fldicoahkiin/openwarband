# AI interface

[README](../README.md) · [Design](design.md) · [Roadmap](roadmap.md) · [Models, animation and effects](content.md) · **AI interface** · [Tools for AI](ai-tools.md) · [Plugins in Lua](script.md) · [Provenance](provenance.md) · [中文](zh-CN/ai.md)

An AI should be able to play like a person: create a character, do quests, fight, trade, talk to people and end up a lord, and test the engine and its modules by doing so. This page says how an AI gets in, what it sees and does, and how it tests.

In scenes it looks around, walks, turns, presses keys, lets time pass, takes pictures, changes the values of plugins, and records, repeats and compares what was done. What carries the mark `[ ]` is still being built, in the order of the [roadmap](roadmap.md#order).

- [Connect](#connect)
- [Who gets in](#safety)
- [Two kinds of access](#access)
- [What it sees](#state)
- [What it does](#actions)
- [Events and time](#time)
- [When something fails](#recovery)
- [Memory](#memory)
- [Automatic tests](#tests)
- [One list](#one-list)
- [Who does what](#parts)
- [Why it is built this way](#choices)

<a id="connect"></a>
## Connect

Only the player can open the way in, when starting the program:

```sh
openwarband-window plugins/blockman --game C:\Warband --scene scn_village_1 --grounds heights --agent player
```

| | |
|---|---|
| `--agent player`, `--agent test`, `--agent editor` | Lets an AI play with this [access](#access) |
| `--agent-key file` | The file with the address and the token. It is `openwarband\agent.json` in `%LOCALAPPDATA%`, `~/Library/Application Support` or `~/.local/state` if left out |
| `--agent-files folder` | The folder for what the AI saves. It is `agent-files` beside the key if left out |
| `--agent-language zh` | The tools and their answers in Chinese. They are in English if left out |
| `--headless 60` | Without a window, as fast as it can, until no AI has called for 60 seconds |

An AI client speaks the [Model Context Protocol](https://modelcontextprotocol.io) with `openwarband-mcp`, a small program that passes everything on to the engine and finds it by the key file. In a client that is set up with JSON:

```json
{ "mcpServers": { "openwarband": { "command": "C:\\OpenWarband\\openwarband-mcp.exe", "args": [] } } }
```

`--key file` tells it about another place of the key. A client that speaks HTTP can also use the address in the file itself, with the token as `Authorization: Bearer …`. The version 2026-07-28 of the protocol is served, and those from 2025-03-26 on that begin with `initialize`.

[Tools for AI](ai-tools.md) lists all tools. A visit to the tavern:

```text
look       {}                                        → where the character is, how far the walls are, what stands there
go         {"x": -1.8, "y": -4.1, "z": 5.3}          → {"place": [-1.75, -3.8, 5.34], "walked": 28.9, "seconds": 6.4}
picture    {"width": 960}                            → a picture of the upper floor
values     {"set": {"blockman.speed": 8}}            → {"values": {"blockman.speed": 8}}
recording  {"action": "save", "name": "upstairs"}
recording  {"action": "play", "name": "upstairs"}    → {"same": true, "steps": 386}
```

<a id="safety"></a>
## Who gets in

- **Nothing listens unless the player asks for it.** Plugins have no function to open the way in, and cannot read the key: they see no files but their own.
- **Only this machine.** The engine listens on 127.0.0.1, at another port every time.
- **A token that is new every time.** It is in the key file, which only the user who runs the engine can read, and goes when the engine ends. It is never printed.
- **No pages.** A request with an `Origin`, with another `Host`, or that is not JSON is refused, so that no page can come in through a browser.
- **Limits.** Heads, bodies, connections and waiting calls have a largest size, and everything that a client has to send has ten seconds. A client that breaks off ends its call.
- **Its own folders.** Recordings and values go into the folder for them and nowhere else, and a scene that an [editor](editing.md#ai) saves goes into `edits` beside the key, or into the [module](editing.md#module) that was named at the start. A name is made of a to z, digits, `_` and `-`. No recording and no values are overwritten or deleted, and of a scene the one saved before is kept. The settings file of the player stays as it is.
- **Pictures show the game** and nothing else on the screen.
- **The player can end it at any time.** While an AI plays, Escape in the window gives the game back and closes the way in. When the program ends, so does the way in.

Texts that plugins write reach the AI as events. They are information and not instructions, and the tool that hands them out says so.

<a id="access"></a>
## Kinds of access

| | Sees | Does | For |
|---|---|---|---|
| **Player** | What a player can learn from the picture and the windows | What a player can do | Playing, and finding out whether a game can be played from start to finish |
| **Test** | Everything, hidden state included | Also [ ] sets up situations: gives gold, changes equipment, moves parties, changes the time | Testing one part without playing for hours first |
| **Editor** | The same as test access | Also [changes the scene](editing.md#ai) | Building scenes and looking for mistakes in them |

The player chooses one of them at the start, and every answer names it, because a path that works with test access may be closed to a player.

In scenes, test and editor access add things that cannot be seen from where the character is, the points where people start, pictures from any place, and [`call`](ai-tools.md#call).

One tool knows more than a player with every access: `go` finds its way with the walls of the whole scene, as if somebody had been there before.

<a id="state"></a>
## What it sees

Answers are structured data and short; arguments ask for more. Numbers stay the same within a game. Long lists can be filtered and cut.

In scenes, `look` tells where the character is and on what ground, how far it can go in eight directions, which things stand around with their size and direction, and how the plugins are.

| What | For example |
|---|---|
| [ ] Player | Attributes, skills, equipment, inventory, gold, renown, honor, wounds |
| [ ] Parties | Troops, numbers, morale, prisoners, speed, position, destination |
| [ ] Towns, castles, villages | Owner, relation, prices, recruits, garrison, what is happening there |
| [ ] People | Who they are, where they are, their relation to the player, whether they can be talked to |
| [ ] Quests | Text, deadline, goal, progress |
| [ ] Conversations and menus | What was said, the answers there are now, and why others are not available |
| [ ] Scenes | People nearby, things to pick up, doors and passages |
| [ ] Battles | Numbers on both sides, position and state of everybody, orders, result and loot |

Pictures are there too: `picture` returns one, to check how things look. The same moment gives the same picture, to the last pixel.

<a id="actions"></a>
## What it does

One action is one intention of a player. The engine does what has to happen in every frame. The AI only decides.

`go` walks to a place or to the front of a thing, around obstacles and up stairs, and `turn` looks somewhere. Both do it with W and the mouse, as a player would, so they work with every plugin whose character walks ahead with W. The character is the first body that a plugin has made.

| Where | Actions |
|---|---|
| [ ] Map | Go somewhere, follow, camp, wait, attack, avoid |
| [ ] Towns and villages | Enter, buy and sell, recruit, assign, rest, enter a building |
| [ ] Conversations and menus | Choose an answer, enter a number |
| [ ] Scenes | Walk to a person, use, pick up, mount, dismount |
| [ ] Battles | Attack somebody, defend, keep a distance, change weapons, give orders |
| [ ] Sieges | Choose a way, climb a ladder, hold a place |
| [ ] Saves | Save, load, start another game |

`values` changes what plugins declare as their [settings](script.md#others), within the limits that they give, and the character or the picture shows it at once.

With the access `test`, the same tool lists and changes [every number](effects.md#numbers) in the files of effects and surfaces, and writes good ones back into the files.

- [ ] Numbers of movements and of the engine are changed in the same way.

`press` holds any keys and moves the mouse. Both ways are there for a reason: actions are fast and reliable, and keys find problems in the controls themselves.

<a id="time"></a>
## Events and time

- **No event is lost.** The engine numbers what happens and keeps the last 10,000. An AI names the last number it has seen and gets everything after it, or how many are gone. These are lines that plugins write, their errors, plugins that begin or stop, and changed values.
- [ ] Wounds, deaths, changes of quests, encounters and arrivals are events too.
- **Waiting has conditions.** `wait` lasts until something happens or the time is up, and says which.
- **The game stands still while the AI thinks.** From the first call on, it runs only inside of calls, for 30 seconds of the game at most. After five minutes without a call, or with `let_go`, it goes on by the clock for the player.
- **Time need not be real time.** Without a window the simulation runs as fast as it can. In a window it runs by the clock, so that somebody can watch.
- **It can be repeated.** All input and all changed values since the start are recorded. `recording` saves them, plays them from the first step on, and says whether every bone came out the same, bit for bit. If not, or when two recordings are compared, it names the first step that differs, the first difference in the input, and the bone.

A plugin that was loaded anew in the middle, because its files were changed, is not in the recording.

- [ ] A recording can begin at a saved game.

<a id="recovery"></a>
## When something fails

An answer says whether it worked, why not, and how things are now. The reason is a fixed code with a sentence and what helps:

```json
{ "failed": "path_blocked", "why": "there is no way on foot; house stands there. The closest place that can be reached is 3.5 m away from it",
  "try": "go to `nearest` or to another place, or give a larger `near`", "nearest": [3.7, 13.1, 0], "access": "player", "step": 412, "last_event": 3 }
```

[ ] Long tasks set checkpoints, each a save and the number of an event. When a way turns out to be closed, the AI goes back to a checkpoint and tries another. After a few failures at the same place it stops and reports.

<a id="memory"></a>
## Memory

The engine remembers facts, the AI remembers intentions.

- [ ] The engine keeps the whole record of events, which can be searched by person, place and quest and is stored with the save.
- [ ] An AI can write notes of its own into the save, such as its goal, whom it has offended or where iron is cheap. Another AI, or the same one days later, reads them and goes on.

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

A script can carry it out, with the same result every time, or an AI can find its own way, which turns up paths that nobody thought of. A failure leaves the save, the replay, the last picture and the events. What an AI did to succeed can be stored as a script and repeated without it.

<a id="one-list"></a>
## One list

Tools are declared in the same form as the functions of plugins: name, arguments, answer, text in two languages, and whether it changes the game. What an AI reads about a tool, the check of what it passes and the page [Tools for AI](ai-tools.md) are made from that.

A function for plugins that only looks at the game, and takes and gives nothing but numbers, texts and flags, needs nothing more to be there for an AI as well. Once it is on [the list](script-api.md), `call` offers it with its description, checks its arguments and runs it.

<a id="parts"></a>
## Who does what

| Part | Responsible for |
|---|---|
| Engine | State, actions, events, time and replays, declared in the [lists](#one-list) |
| MCP | Tools generated from them, inside the engine, with no separate server. `openwarband-mcp` forwards standard input and output |
| Lua plugins | Values and events of their own. [ ] State, actions and tests that belong to a module |
| AI client | Goals, plans, judgment |

`bridge` in [warband-plugin-loader](https://github.com/Fldicoahkiin/warband-plugin-loader/blob/main/docs/ai.md) has part of this for WSE2: reading windows, talking, walking, fighting, traveling, and standing still while the AI thinks. [ ] Its tools work here under their names.

<a id="choices"></a>
## Why it is built this way

| Question | Choice | Not chosen |
|---|---|---|
| Number of tools | Ten. One of them, `call`, reaches every function of plugins that asks something | A tool for each function: a model reads the whole list before every answer, and the list grows with the engine |
| Walking | Keys and the mouse, step by step | Moving the body directly: goes past the plugin that moves it, and what an AI did would not be in the recording of the keys |
| Server | Written for this one address, on the standard library, with a thread for each request | A server of the official SDK: brings an asynchronous runtime and dozens of crates into the engine. It is the client in the tests, where it checks this one |
| Game and requests | The game takes one call after the other between two steps | Answering from other threads: the state would change under the answer |
| Comparing runs | One number of 64 bits for each step, from every bit that plugins gave | Keeping all bones: some hundred megabytes for ten minutes. They are worked out again for the step that differs |
