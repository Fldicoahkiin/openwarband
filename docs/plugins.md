# Plugins that change a module

[README](../README.md) · [Modules](modules.md) · [Lua plugins](script.md) · **Plugins that change a module** · [AI interface](ai.md) · [中文](zh-CN/plugins.md)

To change the price of a bow in Prophesy of Pendor or to add a kind of soldier, a small folder is enough, with nothing in it but the lines that you change. Several of them go together. The files of the module stay as they are to the last byte, and without the plugin everything is as before.

- [Begin with the price of a bow](#first)
- [Things have names](#names)
- [Numbers, texts and flags](#values)
- [Lists](#lists)
- [Operations in scripts and triggers](#operations)
- [Talks and menus](#talks)
- [Models, textures, sounds, scenes and translations](#files)
- [Files that are copied over a module](#import)
- [Order and conflicts](#order)
- [Setups and saved games](#setups)
- [With Mod Organizer 2](#mod-organizer)
- [All commands](#commands)
- [A module of its own](#export)
- [Mistakes](#mistakes)

<a id="first"></a>
## Begin with the price of a bow

Make a folder `dear_bow` with a file `changes.lua` in it:

```lua
return {
	itm_long_bow = { value = 900 },
}
```

Put the folder into `openwarband/plugins`. That is `%LOCALAPPDATA%\openwarband\plugins` on Windows, `~/Library/Application Support/openwarband/plugins` on macOS and `~/.local/state/openwarband/plugins` on Linux. Then ask what the bow costs now, and who says so:

```sh
openwarband layers --game C:\Warband --module "Prophesy of Pendor" who itm_long_bow.value
```

```json
{
  "path": "itm_long_bow.value",
  "now": "900",
  "steps": [
    { "module": "Native", "value": "145" },
    { "module": "Prophesy of Pendor", "value": "183" },
    { "plugin": "dear_bow", "value": "900", "file": "dear_bow/changes.lua", "line": 2 }
  ]
}
```

The game needs nothing else:

```sh
openwarband-window --game C:\Warband --module "Prophesy of Pendor"
```

The bottom of the main menu says which plugins are loaded, and so does the terminal. If there are none, it says in which folder they were looked for.

In the repository, write `cargo run --release --` for `openwarband`, and `cargo run --release --bin openwarband-window --` for `openwarband-window`. For plugins that lie elsewhere, both programs take `--plugins FOLDER`.

[`examples/changes/moon_guard`](../examples/changes/moon_guard/changes.lua) is a whole example: it changes the price of an item, adds a kind of soldier, and gives three of them to the player at the start. It works in Native, Prophesy of Pendor and Viking Conquest.

A `plugin.lua` tells others what it is and what it needs, in the same way as for [Lua plugins](script.md#folder), but as plain data that no code works out, since changes are laid before any code runs. The same goes for plugins that it `requires`. One plugin can have a `changes.lua` and code of its own in `main.lua`. Many changes can be divided into several files in a folder `module/`.

<a id="names"></a>
## Things have names

What is changed stands on the left. The start of its name says what it is, as in the module system:

| Start | What it is | Start | What it is |
|---|---|---|---|
| `itm_` | Items | `script_` | Scripts |
| `trp_` | Soldiers and people | `mnu_` | Menus |
| `fac_` | Factions | `mt_` | Mission templates |
| `p_` | Parties and towns on the map | `prsnt_` | Presentations |
| `pt_` | Party templates | `str_` | Texts |
| `qst_` | Quests | `snd_`, `track_` | Sounds, music |
| `skl_` | Skills | `mesh_`, `tableau_` | Meshes of screens, tableaus |
| `scn_` | Scenes | `anim_`, `skin_` | Actions, skins |
| `spr_` | Scene props | `psys_`, `pfx_` | Particles, picture effects |
| `icon_` | Icons on the map | `ip_` | Info pages |

- **Something that is there**: write the fields that change. The others stay.
- **Something new**: `like = "NAME"` makes it after another one, and you write what is different. `new = true` begins with nothing.
- **Something that is to go**: `remove = { "itm_a", "script_b" }`. It keeps its number and becomes empty, because scripts and saved games know things by their numbers. This is a guess: the original has no such thing. Change what still refers to it as well.
- **Two things with one name**: the first is meant, as in the module system. The second is `["itm_a#2"]`.

`show` tells which fields there are:

```sh
openwarband layers --game C:\Warband show trp_farmer
openwarband layers --game C:\Warband find bow
```

It writes them in the way in which `changes.lua` takes them, so you can copy a thing and change it.

New things always come last. A script that goes from one troop to another does not get to those that were added later.

<a id="values"></a>
## Numbers, texts and flags

```lua
return {
	itm_moon_blade = {
		like = "itm_hatchet",
		name = { en = "Moon Blade", de = "Mondklinge" },
		swing = "34|pierce",
		flags = "itp_type_one_handed_wpn|itp_primary|itp_merchandise",
		weight = 1.75,
	},
	trp_farmer = {
		upgrade = "trp_watchman",
		skills = { skl_athletics = 4 },
		proficiencies = { wpt_archery = 90 },
	},
	fac_outlaws = { relations = { fac_commoners = -0.6 } },
	str_yes = "Yes, of course.",
	["module.ini"] = { player_wounded_treshold = 20 },
}
```

| What | How |
|---|---|
| Another thing | Its name, such as `upgrade = "trp_watchman"` |
| Flags | The names of `header_*.py` of the module system with `\|` between them, or a number. One with `0x` stands in quotes: `"0x10000"` |
| Damage | `"34\|pierce"`. The others are `cut` and `blunt` |
| What the player reads | A text, or one for each language: `{ en = "…", zh = "…" }`. Other languages have the name of a folder in `languages`, such as `de`. The translations that the module has do not hide a text that was changed |
| Skills, weapon proficiencies, relations | By their names, and only those that change. A relation changes for both sides |
| Faces | `faces = { face_1 = "0x…" }`, with the code that the game shows with Ctrl+E |
| `module.ini`, `game_variables.txt` | The name of a setting and its value |

A table without names is called by its file: `["map.txt"] = { vertices = { change = { { at = 5, z = 2 } } } }`.

<a id="lists"></a>
## Lists

```lua
return {
	trp_farmer = { items = { add = { "itm_hatchet" }, remove = { "itm_knife" } } },
	pt_looters = { members = { { "trp_looter", 5, 40 }, { troop = "trp_bandit", least = 1, most = 3 } } },
}
```

- `add` and `remove` change what is there. Several plugins can do so, and all of it counts.
- Rows without these words replace the whole list.
- A row with several values has them in the order of `show`, or with their names.
- `change` changes one row: `{ at = 3, … }` by its place, counted from 0, and `{ where = { … }, … }` by what it says. Exactly one row has to fit.
- Rows with names are called by them, such as the choices `mno_…` of a menu.

A troop has room for 64 items, and a party template for 6 troops. When all places are taken, `remove` something first.

<a id="operations"></a>
## Operations in scripts and triggers

```lua
return {
	script_game_start = {
		run = {
			before = { { "assign", "$g_moon_days", 0 } },
			after = {
				{ "try_begin" },
					{ "troop_slot_eq", "trp_player", 7, 1 },
					{ "store_random_in_range", ":gold", 100, 300 },
					{ "troop_add_gold", "trp_player", ":gold" },
				{ "try_end" },
				{ "display_message", { en = "The moon is full.", de = "Es ist Vollmond." } },
			},
		},
	},
	script_moon_rises = { new = true, run = { { "val_add", "$g_moon_days", 1 } } },
	simple_triggers = {
		add = { { 24, { { "call_script", "script_moon_rises" } } } },
	},
}
```

Operations have the names and values of the module system. `":name"` is a local variable, `"$name"` a global one, `"@…"` a text, which can also have several languages, and `"reg0"`, `"s1"` and `"pos1"` are registers. `neg` and `this_or_next` stand in front: `{ "neg|eq", ":x", 1 }`.

- `run` is what is done, and `when` are the conditions. `before` puts operations in front, `after` behind, and a list without these words replaces all.
- What comes into `run` keeps to itself: a condition that fails in it only skips the rest of it, and the script goes on. What comes into `when` counts with the other conditions.
- `after` runs when the script gets to its end. One that fails before that does not get there.
- When several plugins put something in front, the first in the order runs first.
- All triggers have `run`, and those of `triggers` and of mission templates also have `when`. Items, scene props and presentations have a list `triggers`, and moments have names such as `"ti_on_init_item"`.

Triggers have no names. `where` finds one that is there, which goes on to work when the module changes and places move. `uses` is something that its operations mention:

```lua
return {
	simple_triggers = { change = { {
		where = { interval = 24, uses = "script_process_sieges" },
		interval = 12,
	} } },
}
```

<a id="talks"></a>
## Talks and menus

```lua
return {
	dialogs = { add = { {
		before = "dlga_member_chat:close_window",
		speaker = "anyone|plyr", state = "member_chat", when = {},
		text = { en = "Tell me about the moon.", de = "Erzähl mir vom Mond." },
		next_state = "moon", run = {},
	}, {
		speaker = "anyone", state = "moon", text = "It is round.", next_state = "close_window",
	} } },
	mnu_camp = { options = { mno_moon = {
		new = true, text = "Look at the moon.", run = { { "jump_to_menu", "mnu_camp" } },
	} } },
}
```

A talk takes the first line whose conditions hold, so a new one often has to come `before` another. Lines are called `dlga_STATE:NEXT_STATE`, and `find` finds them. `dialogs` also takes `change` and `remove`, and a line can stand outside of it: `["dlga_…"] = { text = "…" }`.

The choices of a menu can have a `before` as well. Passages of scenes count the choices, so in a menu with passages a new one is safer at the end. A choice that is removed keeps its place and never shows.

<a id="files"></a>
## Models, textures, sounds, scenes and translations

A plugin has the same folders as a module, and nothing has to be listed:

```text
moon_guard/
  plugin.lua
  changes.lua
  Resource/moon.brf          an archive, loaded by itself
  Textures/moon.dds
  Sounds/moon.ogg            with snd_moon = { new = true, choices = { "moon.ogg" } }
  SceneObj/scn_moon.sco      with scn_moon = { new = true, … }
  Data/flora_kinds.txt       in place of the one of the module
  languages/de/moon.csv      in lines of itm_moon_blade|Mondklinge
  map.txt                    the whole map
```

A file with the name of one in the module counts instead of it, and so does a mesh in an archive. Names of files have no spaces.

A folder that has nothing but these, such as a translation or a set of textures, is a plugin without another line. Whole tables such as `troops.txt` do not work in a plugin, and neither does a `module.ini`; `list` says so, and [`import`](#import) makes changes of them.

- [ ] The engine does not play the `Sounds` and `Music` of modules yet. Those of plugins are heard as soon as it does.

<a id="import"></a>
## Files that are copied over a module

Many small mods for Warband are a few files, such as another `troops.txt`, that replace those of the module. Two of them cannot be used together, and nobody sees what they change. `import` makes a plugin of them:

```sh
openwarband layers --game C:\Warband --module Native import "D:\Downloads\Better Troops"
```

- It compares the files with the module by names and writes only what is different into `changes.lua`. Textures, models, scenes and translations come along, and those that the module has already stay out.
- The plugin goes into the folder of the plugins and works like any other: it can be switched off, and `conflicts` says where it contradicts others. The module and the folder stay as they are.
- New things come behind those of the module, whatever number they had in the files.
- The answer says how many things are changed, new or removed. When more than half of a table is different, the files were probably made for another version of the module and would bring that one back; a note says so. Look into `changes.lua` then, and take out what does not belong to the mod.

<a id="order"></a>
## Order and conflicts

Plugins lie one over the other, and the later one covers the one before:

- Different fields of one thing all count.
- For the same field, the later plugin counts. `conflicts` lists who they are, what each says, and whose word counts.
- It is also a conflict if one adds to a list that another replaces, or changes something that another takes away.

`requires`, `after`, `before` and `conflicts` in `plugin.lua` decide on the order and on what goes together. The rest is up to the player. A plugin that lacks another one, waits in a circle, or changes something that this module does not have is left out as a whole. `list` says why, and the others work.

<a id="back"></a>
### When the game does not start with a new plugin

Each time the game gets going, the engine writes down which plugins were on, in which order, and what the files were like. If the next start fails, the main menu and the terminal of the one after it say which plugins have been switched on or off or replaced since.

```sh
openwarband layers --game C:\Warband since
openwarband layers --game C:\Warband back
```

`since` lists what is different. `back` switches and orders the plugins as they were then, and those that have come later are off. It does not bring back the older files of a plugin; `since` says when they are not the same.

A start also says when the module itself has changed, for instance by an update in the Workshop, and names the files. Older saved games and plugins that change it may not fit any more.

<a id="setups"></a>
## Setups and saved games

A setup knows which plugins are on and in which order, and has settings and saved games of its own. It lies in `openwarband/setups/MODULE/SETUP`, and another one can be taken without touching the folder of the game.

```sh
openwarband layers --game C:\Warband new hard
openwarband layers --game C:\Warband use hard
openwarband-window --game C:\Warband --setup hard
openwarband-window --game C:\Warband --load autumn
```

`--setups FOLDER` keeps all setups elsewhere. Without any it is `default`. As long as a setup has no order of its own, `plugins.txt` in the folder of the plugins counts.

A saved game knows which plugins were on and what they have added. When it goes on:

| | |
|---|---|
| All plugins are there | Nothing is different |
| One is missing | What it has added keeps its number and is empty. Values and scripts that it changed are those of the module again. Soldiers who are in a party already stay as they were |
| There is one more | It counts from now on. What it does at the beginning of a campaign has not happened |
| There is one more that puts parties on the map | It is left out of this game, and needs a new one |

The main menu lists the saved games of the setup. If plugins are missing that were on when a game was saved, it says which ones, and asks whether to load it all the same. `--load` goes on at once, and writes the same into the terminal.

A new game has no empty places, so after a plugin is gone it is as if it had never been there.

- [ ] Saving while you play. For now, `auto_save` of scripts saves, and AI does with `save` of [`module`](ai-tools.md#module).

<a id="mod-organizer"></a>
## With Mod Organizer 2

[Mod Organizer 2](https://github.com/ModOrganizer2/modorganizer/releases) (MO2) manages mods on Windows. It installs large modules and small plugins from archives, you tick them and drag them into order, and the folder of the game never changes. Each profile has its own mods, order, settings and saved games.

**Setting it up**, once:

1. Install MO2 2.5.2 or a newer version.
2. Put [`game_warband.py`](../extras/mod-organizer/game_warband.py) into `plugins\basic_games\games` in the folder of MO2, and restart MO2.
3. Make a new instance for the game Mount & Blade: Warband. The version from Steam is found by itself. For another one, choose the folder with `mb_warband.exe`.
4. In the settings, on the page Plugins, choose Mount & Blade: Warband Support Plugin and put the folder with `openwarband-window.exe` into `openwarband`. It can stay empty if that is the folder of the game. Restart MO2 once more.

**Installing mods**: drag an archive into the window of MO2, install it with a double click, and tick it on the left. Folders around it do no harm:

| In the archive | Where it goes |
|---|---|
| A folder with a `module.ini` | `Modules\ITS NAME`, a large module |
| A folder with `plugin.lua`, `changes.lua` or `remaster` | `openwarband\plugins\ITS NAME`, a plugin |
| `Modules\Native\…`, or a folder with the name of a large module that is installed | Over that module |

For everything else, MO2 opens its window for installing by hand, and you decide: for a few textures that do not say which module they are for, or for an archive that begins with `module.ini` and so has no name. Make a folder `Modules\NAME` there with a right click, and drag the files into it. The folder of a plugin may only have small letters, digits, `_` and `-` in its name, and has to be renamed there otherwise.

**Order**: what is lower on the left counts, for files as well as for what plugins change. Order and switches are changed in MO2 only, which writes them anew for the profile before each start.

**Starting**: choose OpenWarband at the top right, press Run, and choose which large module to play. The next time that one is suggested. Set `ask` to `false` in the settings if you do not want to be asked. The same list has:

- **OpenWarband: conflicts**, which tells which plugins change the same and whose word counts, as [the command `conflicts`](#commands) does.
- The **original** and **WSE2**, if they are in the folder of the game. They see large modules and files over them, and know nothing of plugins.

Saved games are on the page Saves. They lie with the profile, and a copy of a profile has a copy of them.

Changes to files of a plugin count at once while you play. A new file is only seen after another start.

- [ ] A real run in MO2.

<a id="commands"></a>
## All commands

On the command line it is `openwarband layers COMMAND`, in Lua `plugin.layers("COMMAND")`, and AI has the tool [`layers`](ai-tools.md#layers). All three have the same commands and answers. An answer is JSON, and a table in Lua.

| Command | What it does |
|---|---|
| `list` | The plugins in their order: whether each is on, how much it changes, what it adds, and why one is left out |
| `conflicts` | Which plugins change the same, what each says, and whose word counts |
| `who itm_long_bow.value` | Who has changed a value, from the original to the last plugin. It also takes a whole thing, `who trp_farmer`, or a file, `who Resource/moon.brf` |
| `show trp_farmer` | A thing or a value as it is now |
| `find bow` | Things with this text in their name or in what the player calls them |
| `on PLUGIN`, `off PLUGIN` | Switches it |
| `before PLUGIN OTHER`, `after PLUGIN OTHER` | Puts it in front of or behind another one |
| `changed` | Who has switched plugins or changed their order |
| `since`, `back` | What is different from when the game last got going, and [the plugins as they were then](#back) |
| `asked`, `agree 1`, `refuse 1` | What plugins and AI would like to change, and yes or no to one of them |
| `setups`, `new NAME`, `use NAME` | Lists the setups, makes another one like the present one, and takes one from the next start |
| `saves` | Which plugins each saved game had, and what is different now |
| `export MODULE` | [A module of its own](#export) |
| `import FOLDER` | [Makes a plugin of files that are copied over a module](#import) |

Switches and orders count from the next start.

The Lua code of a plugin can only look. `plugin.layers("off other")` changes nothing and leaves a request, which is carried out after the player has said `agree` on the command line. AI has the tool only with `test` access, and `export` and `import` need `editor`. An `import` of AI is always a request, because it names a folder anywhere on the disk; the plugin that comes of it is off. AI also only leaves a request when its command would switch on a plugin with code, or make one loadable that could not be loaded before: by switching on what it needs or off what stands in its way, by another order, or by another setup. In `asked`, `runs` says which ones they are, and `print` is a fingerprint of all their files. `agree` is only for the player. When a file has changed, the request gets another number, and the old one is void.

<a id="export"></a>
## A module of its own

```sh
openwarband layers --game C:\Warband --module "Prophesy of Pendor" export "Pendor Moon"
```

This writes a new module into `Modules` with all changes of the plugins in it. It does not need OpenWarband, and is meant for WSE2. A folder that is there is never written over. The Lua code of plugins is not in it, and the answer says which ones have some. The original only divides a line at a space, so a long Chinese text for WSE2 needs one between any two letters.

<a id="mistakes"></a>
## Mistakes

A message names the file and the line, and guesses which name was meant:

```text
dear_bow/changes.lua:2: there is no `itm_long_bwo` in `item_kinds1.txt` of the module
    Did you mean `itm_long_bow`? For a new one, write `like = "…"` or `new = true`.
```

One mistake leaves out the whole plugin, so that nothing is changed by half. The engine also looks at whether what you put into a script ends each `try_begin`, whether local variables get a value, and whether all names are there. Whole scripts of your own may have such slips, as those of modules do, and `list` notes them.

A plugin can add 200,000 rows and 128 MB at most. Each `.lua` file has up to 1 MB, and a plugin brings up to 20,000 files.
