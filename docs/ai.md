# AI interface

[README](../README.md) · [Design](design.md) · [Roadmap](roadmap.md) · [Models, animation and effects](content.md) · **AI interface** · [Plugins in Lua](script.md) · [Provenance](provenance.md) · [中文](zh-CN/ai.md)

An AI should be able to play like a person: create a character, do quests, fight, trade, talk to people and end up a lord, and test the engine and its modules by doing so. This page says what the interface offers and which part is responsible for what. It starts with step 4 of the [roadmap](roadmap.md#order), and every later step adds what is new in it.

- [Two kinds of access](#access)
- [What it sees](#state)
- [What it does](#actions)
- [Events and time](#time)
- [When something fails](#recovery)
- [Memory](#memory)
- [Automatic tests](#tests)
- [Who does what](#parts)

<a id="access"></a>
## Two kinds of access

| | Sees | Does | For |
|---|---|---|---|
| **Player** | What a player can learn from the picture and the windows | What a player can do | Playing, and finding out whether a game can be played from start to finish |
| **Test** | Everything, hidden state included | Also sets up situations: gives gold, changes equipment, moves parties, changes the time | Testing one part without playing for hours first |

A connection has one of the two, and the player allows it. A report says which one was used, because a path that works with test access may be closed to a player.

<a id="state"></a>
## What it sees

Answers are structured data, and numbers stay the same within a game. Long lists can be filtered and paged, so that an AI is not handed thousands of parties at once.

| What | For example |
|---|---|
| Player | Attributes, skills, equipment, inventory, gold, renown, honor, wounds |
| Parties | Troops, numbers, morale, prisoners, speed, position, destination |
| Towns, castles, villages | Owner, relation, prices, recruits, garrison, what is happening there |
| People | Who they are, where they are, their relation to the player, whether they can be talked to |
| Quests | Text, deadline, goal, progress |
| Conversations and menus | What was said, the answers there are now, and why others are not available |
| Scenes | People nearby, things to pick up, doors and passages, places that can be reached |
| Battles | Numbers on both sides, position and state of everybody, orders, result and loot |

Pictures are there too: one command returns one picture, to check how things look.

<a id="actions"></a>
## What it does

One action is one intention of a player. The engine does what has to happen in every frame, such as walking around obstacles, timing a block or following somebody who moves. The AI only decides.

| Where | Actions |
|---|---|
| Map | Go somewhere, follow, camp, wait, attack, avoid |
| Towns and villages | Enter, buy and sell, recruit, assign, rest, enter a building |
| Conversations and menus | Choose an answer, enter a number |
| Scenes | Walk to a person or place, use, pick up, mount, dismount |
| Battles | Attack somebody, defend, keep a distance, change weapons, give orders |
| Sieges | Choose a way, climb a ladder, hold a place |
| Saves | Save, load, start another game |

The same things can be done with keys and the mouse. Both are there for a reason: actions are fast and reliable, and keys find problems in the windows themselves.

<a id="time"></a>
## Events and time

- **No event is lost.** The engine numbers what happens: wounds, deaths, changes of quests, encounters, arrivals, script errors. An AI names the last number it has seen and gets everything after it.
- **Waiting has conditions.** `wait` lasts until something happens or the time is up, and says which.
- **The game stands still while the AI thinks.** The simulation advances in fixed steps, so the length of a pause changes nothing.
- **Time need not be real time.** Without a window the simulation runs as fast as it can.
- **It can be repeated.** The save at the start, the seed and all input go into one file, and replaying it gives the same result.

<a id="recovery"></a>
## When something fails

Every action answers with three things: whether it worked, why not, and how things are now. The reason is a fixed code with a sentence, such as `not_enough_gold`, `path_blocked` or `interrupted_by_battle`.

Long tasks set checkpoints, each a save and the number of an event. When a way turns out to be closed, the AI goes back to a checkpoint and tries another. After a few failures at the same place it stops and reports.

<a id="memory"></a>
## Memory

The engine remembers facts, the AI remembers intentions.

- The engine keeps the whole record of events, which can be searched by person, place and quest and is stored with the save.
- An AI can write notes of its own into the save, such as its goal, whom it has offended or where iron is cheap. Another AI, or the same one days later, reads them and goes on.

<a id="tests"></a>
## Automatic tests

A test says where it starts, what has to be reached, how long it may take, and what has to be true all the way:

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

<a id="parts"></a>
## Who does what

| Part | Responsible for |
|---|---|
| Engine | State, actions, events, time and replays, all of them functions in the [one list](roadmap.md#registry) |
| MCP | Tools generated from that list, inside the engine, with no separate server. A small program forwards standard input and output |
| Lua plugins | State, actions and tests that belong to a module |
| AI client | Goals, plans, judgment |

`bridge` in [warband-plugin-loader](https://github.com/Fldicoahkiin/warband-plugin-loader/blob/main/docs/ai.md) has part of this for WSE2: reading windows, talking, walking, fighting, traveling, and standing still while the AI thinks. These tools keep their names and behavior in WSE3.
