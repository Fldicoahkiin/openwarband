# Modules

[README](../README.md) · [Roadmap](roadmap.md#operations) · **Modules** · [Editing scenes](editing.md) · [Provenance](provenance.md) · [中文](zh-CN/modules.md)

A module for Mount & Blade: Warband is a folder. Some forty text files in it hold its troops, items, menus and scripts, as the module system compiles them. This page says how the engine reads those files, and how it runs what is in them.

- [The tables](#tables)
- [How a table is described](#layouts)
- [What was tried](#tried)
- [Running the scripts](#scripts)
- [Why it is made this way](#decisions)

<a id="tables"></a>
## The tables

`openwarband-module` reads every table into rows with named fields. A field can be changed and rows can be added at the end of a list. What was not changed is written as it was, to the last byte.

```rust
use openwarband_module::{Value, read};

let mut table = read("troops.txt", std::fs::read("troops.txt")?)?;
let farmer = table.row_mut("troops", 12).unwrap();
*farmer.get_mut("strength").unwrap() = Value::Whole(9);
std::fs::write("troops.txt", table.write()?)?;
```

- **A row keeps its number.** Other tables and all scripts refer to a troop or an item by its place in the list. So rows are added at the end, and there is no way to put one between others.
- **The numbers in front of lists follow** when a row is added.
- **Mistakes are told with their place**, such as `scripts.txt:4: scripts 0 (game_start): …`.
- **Texts are kept as bytes.** Some modules hold texts in more than one encoding.
- **Older files are read as well**: dialogs, items, sounds and troops as games before Warband wrote them.

`module.ini` and `game_variables.txt` have a setting on each line. Changing one leaves remarks and spaces around it alone.

[ ] An editor for all tables, and tools for AI that change them.

<a id="layouts"></a>
## How a table is described

Each table has a layout, which looks like the file with names in the place of values. This is the one of `party_templates.txt`:

```text
partytemplatesfile version 1
{#templates}
[templates:{id$} {name$} {flags} {menu} {faction} {personality} [members=6:{troop} (troop>=0?{least} {most} {flags} )]
]
```

The same text serves for reading and for writing. The signs are explained at the top of `crates/module/src/layout.rs`, and all layouts are in `crates/module/src/tables.rs`. Names follow the public module system.

<a id="tried"></a>
## What was tried

Nine modules with 276 tables: Native, Pendor in two forms, Viking Conquest, 1866, Gekokujo, Persistent Kingdoms, Star Wars Conquest and Undead Calradia.

- Every file is written as it was, to the last byte.
- Every word has a field with a name. Written anew from nothing but the values, no word comes out differently. In 13 files single spaces do, since other tools have written them.

To try it with other modules, put their folders into one folder and run

```sh
OPENWARBAND_MODULES=folder cargo test -p openwarband-module -- --ignored --nocapture
```

<a id="scripts"></a>
## Running the scripts

`openwarband-script` makes scripts ready to run, and runs them. It follows WSE2 1.1.5.9: what was measured there is a test in `crates/script/tests/scripts/rules.rs`. Some of it is surprising:

- When a condition with `this_or_next` holds, the next operation is passed over even if it is no condition. If that one begins a loop, the first operation in the loop is meant. This goes on behind the end of a script.
- `neg` in front of `call_script` does nothing. In front of an operation that cannot fail, it makes the operation fail.
- A loop looks up its end again in every round. Changing its variable does not change how many rounds there are.
- Dividing by 0 gives 40000000.

So far there are operations for numbers, texts, places, slots, troops, parties, factions, quests and notes. With them `game_start` of Native runs, which begins a new game: 131 million operations in one second. Everything a module can see afterwards is as in WSE2: global variables, slots, troops and their things, parties and their members, relations. This was compared at 22 points on the way, with no operation passed over. [How far modules run](compatibility.md) says the same of other modules.

What the engine itself decides at random, such as how many bandits a new band has, was taken from the record of WSE2. The random numbers of the scripts came from the module copy that made the record. To repeat this with your own copy of Native, follow `crates/module/examples/measured.rs` and `crates/script/tests/start/`.

- [ ] **What the engine does before the first script**: heroes get points for their level, and everybody puts on what they have. The comparison takes this from the record as well.
- [ ] **What the engine decides at random**, without a record: members of new parties, places near others, what merchants offer, who rises when a party gets experience.
- [ ] **The other operations**: menus, dialogs, presentations, battles.
- **What only the player sees or hears**, such as a sound, a line of text or another screen, comes out of `Machine::take_events` with the values and the finished texts of that moment. `Machine::options` and `Machine::keys` hold what the player has chosen and pressed.
- **Saving.** `Machine::save` gives the state of a game for a file, and `Machine::load` goes on from it, with the same random numbers. After `game_start` of Native that is 1.6 MB. The file names the version of its format, and the troops, items and so on by which the numbers in it were given. If the module has got more of them behind the others, the game goes on. If the order has changed, the file is refused, and the first name that differs is told.
- **Triggers.** `Machine::event` says that something has happened: what it belongs to, such as a presentation or a battle, what kind it is by the numbers of `header_triggers.py`, and its values. The triggers for it run in the order of their table, and what one of them sets as the result comes back.
- [ ] **Triggers by time**: those that are looked at every so many hours or seconds.
- **Plugins can take part.** `Machine::hook_operation` and `Machine::hook_script` ask a function before an operation or a script runs. It can change the values, do something else instead, or make it fail. `Machine::add_trigger` adds a trigger. If several hook the same thing, they are asked in the order in which they came, and the first one that says no decides. What nobody hooks takes no longer for it.
- [ ] **The same from Lua**, under the names of WSE2: `game.hookOperation`, `game.hookScript`, `game.addTrigger`.
- **An operation that is missing** is passed over as if it were not there. The engine keeps which one it was, where it was asked for first, and how often.
- **A script that does not end** is stopped. So is one that says more than there is room for before somebody takes it. The engine keeps the script, the operation in it and the reason.
- **A text** has at most 1 MiB, and `{...}` within `{...}` is filled in up to 32 levels deep. What is beyond is cut off, or stays as it is written.
- [ ] **Everything is plain data**, so a game can be saved at any time, and goes on in the same way.
- [ ] **Plugins can hook** any operation and any script while the game runs.

`cargo run -p openwarband-module --example measured -- Native changed` makes a copy of a module that writes down its own state while a new game starts. Two engines that run it can be compared line by line, because all random numbers come from a script in the copy.

<a id="decisions"></a>
## Why it is made this way

| Question | Taken | Not taken |
|---|---|---|
| What a table is in memory | Rows with named fields, by a layout | A type in Rust for every table: forty readers and forty writers, which drift apart |
| How files stay the same | Rows that were not changed are copied from the file | Writing everything anew: spaces of other tools would change |
| What proves that a file is understood | Writing it from the values alone, and comparing | Comparing the written file: it would also be the same if nothing were understood |
