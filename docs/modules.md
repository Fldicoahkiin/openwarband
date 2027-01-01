# Modules

[README](../README.md) · [Roadmap](roadmap.md#operations) · **Modules** · [Editing scenes](editing.md) · [Provenance](provenance.md) · [中文](zh-CN/modules.md)

A module for Mount & Blade: Warband is a folder. Some forty text files in it hold its troops, items, menus and scripts, as the module system compiles them. This page says how to run a module, which rules its scripts follow, and how a program of your own reads and runs one.

- [Run a module](#run)
- [How scripts run](#scripts)
- [Parties on the map](#map)
- [Limits](#limits)
- [The tables](#tables)
- [How a table is described](#layouts)
- [In a program of your own](#rust)

<a id="run"></a>
## Run a module

```sh
openwarband-window --game "C:/Games/MountBlade Warband" --module MyModule
```

The engine reads the folder in `Modules` and opens the main menu. A new game runs `game_start`, and then the triggers and presentations of the module. With `--campaign` it begins at once, without the main menu. [How far your module gets](compatibility.md) depends on the operations it uses: one that the engine does not have yet is skipped, and the script goes on with the next.

- A module that you have subscribed to in the Workshop needs no copy. Take its number: `--module 875202420`. The engine looks for it in `steamapps/workshop/content/48700` of the same Steam library, and `openwarband modules --game …` lists all modules with their numbers, names and pictures. Saved games, settings and setups are kept under this number. To change its scenes, copy it into a module of your own first.
- Texts come from the tables, or from the files in `languages` of the module, such as `languages/cns/troops.csv` with lines of `trp_player|…`. What has no translation stays as it is in the tables. `--texts de` names the folder. Without it, it is `cns` with `--language zh`, and otherwise `en`. The font and the words of the engine follow it.
- What `display_message` says goes into the log.
- `display_log_message` also writes the line into the log of the campaign, with the day as `game_get_date_text` gives it.
- A mistake in a script goes there too, with the script and the number of the operation in it: `game_start, operation 12 (str_store_string): there is no register s300 for texts`.
- [Plugins in Lua](script.md#module) call operations and scripts with `game.name(…)`, and read and write registers and global variables.
- An AI does the same with [`module`](ai-tools.md#module). It can also let hours pass on the map and see what the module does.
- `player_wounded_treshold` and `hero_wounded_treshold` of `module.ini` count, like all [parameters](parameters.md) that come from that file. What a module does not write is as in the program of version 1.174, which is not always what Native writes: `time_multiplier` is 0.15 then, and 0.25 in Native.
- `dict_save` and `array_save_file` write into `openwarband/files/MyModule`, beside the [file for agents](ai.md). `dict_load_file`, `array_load_file` and the operations that delete files look there too. Files with the ending `.wsedict` and `.wsearray` are the same as in WSE.
- `shell_open_url` asks the player before it opens the address in his browser. He sees the whole name of the server, and can agree with his own keyboard or mouse once the question has been there for a second, in a window of at least 800 by 600 pixels. Tools for an AI and recordings cannot agree for him. An address with `@` before the server or with a backslash is not opened, nor is one whose server does not fit into a line of 64 letters. Whatever he refuses is not asked about again, and after three refusals no address is. Only `http://`, `https://`, `ftp://` and `ts3server://` can be opened.
- `make_screenshot` writes into `screenshots` beside the saved games of the setup, and takes the name from its second value. JPG becomes PNG.
- `send_message_to_url` and its like send nothing. A script gets the answer of a request that has failed: `ERROR` in `s0`, or the script that it has named for that. `play_bink_file` shows nothing.
- `execute_server_console_command` runs commands that change the game on the server. Those for administrators, for throwing players out and for ending the server are left to whoever runs it.
- `str_store_module_setting` reads a section of `module_config.ini`, so a module can keep settings of its own there.
- Menus, dialogs and [presentations](screens.md) look as in the original. The pointer is free while one of them is open, and Escape goes to the scripts. An AI takes choices with `module`.
- Custom Battle in the main menu runs `game_quick_start` and opens the third presentation of the module, as in the original. What it changes is gone when a campaign begins.
- When a script sends the player into a mission, the scene opens and he walks and fights in it.
- Scripts can move the camera of a mission, change how wide it sees and cover the picture with a colour, with `mission_cam_…`. They add particles and lamps, and choose the hour, fog, rain, snow, sky and light. A torch lights what is around whoever holds it. The camera cannot tilt to a side, and a sky counts only if it is chosen before the mission starts.
- The player changes between first and third person with R.
- The map runs: parties travel, chase, flee and fight, and the player meets them. An AI rides from town to town with `module`.
- The game [draws the map](map.md).
- [ ] Tutorial in the main menu is grey and does nothing.
- [ ] The player makes a character. Until then the campaign goes on with the one of the module.
- Several people [play over a network](multiplayer.md). For somebody who plays alone, `multiplayer_is_server` fails and there are no players.

<a id="scripts"></a>
## How scripts run

Scripts follow WSE2 1.1.5.9. Some of its rules are easy to miss:

- When a condition with `this_or_next` holds, the next operation is skipped even if it is no condition. If that one begins a loop, the first operation in the loop is skipped. At the end of a script, this goes on in the script that called it.
- `neg` in front of `call_script` does nothing. In front of an operation that cannot fail, it makes the operation fail.
- A loop looks up its end again in every round. Changing its variable does not change how many rounds there are.
- `break_loop` and `continue_loop` mean the innermost loop, however many `try_begin` are in between.
- Dividing by 0 gives 40000000.
- An operation that is told to use something that is not there, such as a register above 127, does nothing. What it would have written stays as it was, and the log says what is wrong. Most conditions hold then.
- `start_presentation` opens the presentation once the script that asked for it is through.

A trigger looks at its condition when its check interval is over. If the condition holds, the consequence follows after the delay, and the trigger rests for the re-arm interval. On the map these are hours, in battles and presentations seconds.

<a id="map"></a>
## Parties on the map

Time passes on the map while the player's party is on its way, or rests after `rest_for_hours`. Meanwhile every party does what `party_set_ai_behavior` has told it:

| | |
|---|---|
| `ai_bhvr_travel_to_party` | Goes to the party in `party_set_ai_object`. In a town it is inside, and `party_get_cur_town` gives the town. With `pf_auto_remove_in_town` it is gone |
| `ai_bhvr_travel_to_point` | Goes to `party_set_ai_target_position` |
| `ai_bhvr_attack_party` | Goes after a party and fights it. The player gets `game_event_party_encounter`, and `encountered_party_is_attacker` holds |
| `ai_bhvr_patrol_location`, `ai_bhvr_patrol_party` | Goes from place to place, and is drawn back the more, the farther away it is and the smaller `party_set_ai_patrol_radius` is |
| `ai_bhvr_escort_party` | Stays beside a party |
| `ai_bhvr_avoid_party`, `ai_bhvr_driven_by_party` | Goes away from a party |
| the others | Stays where it is |

A party does something else for a while if it meets an enemy that it can beat, or one that is too strong. `get_party_ai_current_behavior` says what it does at the moment. How it decides, how far it sees, how fast it is and what happens in battles among others is on the page about the [map](map.md#speed).

Parties go around water and mountains, by the kinds of ground in `map.txt`, and ships stay on the water. A ship that is sent on land stops at the shore, and `game_on_disembark` runs.

<a id="limits"></a>
## Limits

| | |
|---|---|
| Operations of one script with all that it calls | 2,000 million, then the script is stopped |
| Scripts within each other | 256 deep, with 1,048,576 local variables in all |
| A text | 1 MiB, with `{…}` in `{…}` 32 deep |
| A text that a regular expression searches | 64 KiB |
| Dictionaries and arrays | 256 MiB together, with up to 14 dimensions. Whole numbers in them have 32 bits |
| One `sleep_ms` | 10 seconds |
| Files of a module | 64 MiB each, 1 GiB together |
| A name | 1 KiB |
| Parties on the map | 16,384, with 512 stacks each |
| Blows of one `inflict_casualties_to_party_group` | 10,000 |
| Notes about one troop, party, faction or quest | 16 |
| Lines in the message log of the campaign | 16,384 or 8 MiB, the oldest go first |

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

To change the tables of a module without a copy of it, write a [plugin that changes it](plugins.md).

[ ] An editor for all tables.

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

<a id="rust"></a>
## In a program of your own

`openwarband-script` runs a module without a window:

```rust
use openwarband_script::{Handed, Machine, Place};

let mut machine = Machine::open("Modules/MyModule".as_ref())?;
machine.begin();                                 // game_start
machine.travel(24.0);                            // a day on the map, with its triggers
let gold = machine.call("store_troop_gold", &[Handed::Number(0), Handed::Number(0)])?.values[0];
machine.event(Place::Mission(3), -28, &[0, 1, 25]);
std::fs::write("game.sav", machine.save())?;
```

`lay` of `openwarband-layers` lays plugins over a module and gives a `Folder`, which `Machine::open_translated` opens. Before a saved game is loaded, `layers_of` says which plugins it had. The module has to be laid as it says, so that all numbers mean the same.

| | |
|---|---|
| `call` | Carries out one operation, or a script with `call_script`. If it makes no sense, the error says why |
| `begin`, `travel`, `step` | Begin a campaign, let hours pass on the map, and let milliseconds pass for the whole game. While a menu or a dialog is open, no time passes on the map |
| `state.campaign.shown` | What the player has in front of him: the open `menu` with its text and `choices`, the `talk` with the last line and the `answers`, and the party that he has `met` |
| `choose`, `answer`, `proceed` | Take a choice of the menu, say something in the dialog, or go on where there is nothing to say |
| `send`, `seen` | Send the player's party to a place or a party, and list what he sees on the map: place, direction, name, icon, colour, banner and effects of each party |
| `context_menu`, `context_choice` | What the menu at a party on the map offers, and take one of it |
| `take_mission`, `back` | Whether a script has sent the player into a scene, and that he is back from there. Then the menu opens again |
| `event`, `happen`, `pass` | Tell the triggers of a place that something has happened, or that time goes by. What a trigger sets with `set_trigger_result` comes back |
| `hook_operation`, `hook_script` | Ask a function before an operation or a script. It can change the values, do something else instead, or make it fail. If several hook the same one, they are asked in the order in which they came, and the first that says no decides |
| `add_trigger` | Adds a trigger |
| `take_events` | What is meant for the player, such as a line of text or a sound, with its values and finished texts |
| `host`, `join`, `drop_player`, `close` | Open a game for several people, with or without somebody at the server, let people in and out, and end it. The operations for servers and players work with it. What goes to others comes out of `online.take_mail`, and what they send goes into `online.arrive`. The package `net` brings it over a [network](multiplayer.md) |
| `buy`, `sell`, `offers`, `hire`, `promote`, `sell_prisoners` | Trade as the windows of the original do, at the prices of the module: `game_get_item_buy_price_factor`, `game_get_join_cost`, `game_get_upgrade_cost` and so on. The module hears of it with `game_event_buy_item` and `game_event_sell_item` |
| `open_goods`, `open_people`, `dealing`, `move_thing`, `pass_thing`, `price_over`, `going`, `go_over`, `close_dealing` | The windows of things and of the party: what is open, what may go over and for how much, and what has to be answered before one closes. `settle` opens those that scripts have asked for |
| `money_text`, `item_texts`, `note`, `statistics`, `scene_name`, `mission_options` | Texts that the module writes for windows, by its scripts `game_get_…` |
| `name_player`, `show_cheats`, `command`, `url_response` | Tell the module that the player has a name, wants the menu of cheats or has typed a command, and what a server has answered |
| `hear_chat`, `hear_command`, `tell_saved`, `tell_loaded`, `may_open` | Run the scripts that WSE2 has added for chat, for commands that a server does not know, for saved games and for windows: `wse_chat_message_received`, `wse_console_command_received`, `wse_game_saved`, `wse_savegame_loaded` and `wse_window_opened` |
| `take_requests`, `answer_request` | What scripts want from web pages with `send_message_to_url_advanced`, and the answer. Whoever runs the engine decides whether to send it |
| `lua` | Runs the functions that `lua_call` names. Their results lie on the stack for `lua_to_int` and the others |
| `editing`, `touching`, `zoom` | What scripts know of the editor of scenes, how blows meet allies and props, and how closely the player looks |
| `laws` | Rules of the campaign that you may put your own in the place of: how a party is shared out among others, how much of its experience a stack gets, and what its faces are drawn from |
| `options`, `keys` | What the player has chosen and pressed |
| `save`, `load` | A saved game, with the random numbers. It still loads when the module has got more troops, items and so on behind the others. If their order has changed, it is refused, and the error names the first that differs |
| `mistakes`, `missing` | Mistakes in scripts, and operations that were skipped, each with its place |

- [ ] Hooks and triggers from Lua, under the names of WSE2: `game.hookOperation`, `game.hookScript`, `game.addTrigger`.
