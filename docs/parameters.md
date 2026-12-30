# Parameters of the engine

[README](../README.md) · [Plugins in Lua](script.md) · **Parameters** · [All functions](script-api.md) · [中文](zh-CN/parameters.md)

Written by the engine from the lists in its code. Each value here can be changed while a game runs. At first it is as in the original, wherever the original has it.

| Who | How |
|---|---|
| A module | In its `module.ini`, for those that come from there |
| A plugin | [`plugin.set_parameter("crowd.around", true)`](script-api.md#plugin-set-parameter), for as long as the plugin runs |
| The player | In the file with the settings, under `engine`: `{ "engine": { "crowd.around": true } }` |
| An AI | [`values`](ai-tools.md#values) with `{ "set": { "engine.crowd.around": true } }` |

If several change the same one, the one farther down in this table counts. Of two plugins it is the one who did it last, and an AI counts as the player. [`plugin.parameters()`](script-api.md#plugin-parameters) lists them with their present values and tells who has changed them.

<a id="blow"></a>
## `blow`

| Parameter | At first | From, to | Where that comes from | What it does |
|---|---|---|---|---|
| `blow.bends` | off |  | chosen for this engine | The trunk of somebody who is pushed gives way at once, before the movement that answers it gets going. |

<a id="crowd"></a>
## `crowd`

| Parameter | At first | From, to | Where that comes from | What it does |
|---|---|---|---|---|
| `crowd.around` | off |  | set after measurements of the original | People go around each other and slow down before whoever is in the way. Without it, they walk straight on and press against each other. |
| `crowd.knocks` | off |  | chosen for this engine | Somebody who is thrown knocks over whoever stands in his way, is stopped by him, and lies on top of others. Without it, he touches only the scene and targets, and whoever he flies through is told a light push. It holds for those who are thrown from then on. |
| `crowd.press` | 4 | 0, 20 | set after measurements of the original | How hard they press: metres a second for each metre that they are too close. |
| `crowd.soft` | 0.12 | 0, 2 | set after measurements of the original | How many metres somebody gets into another one before he comes no farther. |
| `crowd.width` | 0.47 | 0, 1 | set after measurements of the original | How wide somebody is for others, as a share of his height. Two who are closer than that press each other apart. |

<a id="level"></a>
## `level`

| Parameter | At first | From, to | Where that comes from | What it does |
|---|---|---|---|---|
| `level.10` | 13010 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.11` | 16161 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.12` | 19806 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.13` | 24007 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.14` | 28832 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.15` | 34362 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.16` | 40682 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.17` | 47892 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.18` | 56103 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.19` | 65441 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.2` | 600 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.20` | 77233 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.21` | 90809 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.22` | 106425 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.23` | 124371 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.24` | 144981 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.25` | 168636 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.26` | 195769 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.27` | 226879 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.28` | 262533 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.29` | 303381 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.3` | 1360 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.30` | 350164 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.31` | 412091 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.32` | 484440 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.33` | 568947 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.34` | 667638 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.35` | 782877 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.36` | 917424 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.37` | 1074494 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.38` | 1257843 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.39` | 1471851 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.4` | 2296 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.40` | 1721626 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.41` | 2070551 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.42` | 2489361 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.43` | 2992033 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.44` | 3595340 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.45` | 4319408 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.46` | 5188389 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.47` | 6231267 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.48` | 7482821 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.49` | 8984785 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.5` | 3426 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.50` | 11236531 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.51` | 14051314 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.52` | 17569892 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.53` | 21968216 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.54` | 27466220 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.55` | 34338824 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.56` | 42929680 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.57` | 53668348 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.58` | 67091784 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.59` | 83871184 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.6` | 4768 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.60` | 160204608 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.61` | 320304608 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.62` | 644046016 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.63` | 2050460032 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.7` | 6345 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.8` | 8179 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |
| `level.9` | 10297 | 0, 1000000000000000 | set after measurements of the original | The experience that this level needs. |

<a id="troop"></a>
## `troop`

| Parameter | At first | From, to | Where that comes from | What it does |
|---|---|---|---|---|
| `troop.attributes_by_level` | 1 | 0, 1000 | `attribute_points_per_level` in `module.ini` of the original | Points for attributes that a hero gets with each level. |
| `troop.baggage` | 30 | 0, 1000 | set after measurements of the original | Places for baggage without any skill. |
| `troop.baggage_by_skill` | 6 | 0, 100 | `skl_inventory_management` in `skills.txt` of the original | What each level of inventory management adds to it. |
| `troop.experience` | 100 | 1, 1000000 | chosen for this engine | Hundredths of the experience that levels need, for all of them at once. |
| `troop.health` | 35 | 1, 10000 | set after measurements of the original | Health of somebody without any strength or skill. Each point of strength adds one. |
| `troop.health_by_ironflesh` | 2 | 0, 1000 | `skl_ironflesh` in `skills.txt` of the original | What each level of ironflesh adds to it. |
| `troop.health_strength` | 50 | 0, 10000 | set after measurements of the original | Strength beyond this adds no more health. |
| `troop.proficiencies_by_level` | 10 | 0, 1000 | `weapon_points_per_level` in `module.ini` of the original | The same for proficiencies. |
| `troop.proficiency` | 60 | 0, 1000 | `skl_weapon_master` in `skills.txt` of the original | How far a proficiency can rise without weapon master. |
| `troop.proficiency_by_skill` | 40 | 0, 1000 | `skl_weapon_master` in `skills.txt` of the original | What each level of weapon master adds to it. |
| `troop.skills_by_level` | 1 | 0, 1000 | `skill_points_per_level` in `module.ini` of the original | The same for skills. |
| `troop.wounded_hero` | 15 | 0, 100 | `hero_wounded_treshold` in `module.ini` of the original | Hundredths of health below which a companion or a lord counts as wounded. |
| `troop.wounded_player` | 5 | 0, 100 | `player_wounded_treshold` in `module.ini` of the original | The same for the player. |

<a id="walk"></a>
## `walk`

| Parameter | At first | From, to | Where that comes from | What it does |
|---|---|---|---|---|
| `walk.ahead` | 0.355 | 0, 10 | set after measurements of the original | How many metres from his middle a wall stops him that he walks into, for somebody who is 1.8 m high. Taller people have more, as with the next three. |
| `walk.brakes` | off |  | chosen for this engine | He slows down before a wall. Without it, he goes on until it stops him. |
| `walk.climbs` | 0.7 | 0.1, 1 | set after measurements of the original | The share of his speed that he has on the way up a step or a slope, and for a while after that. With 1 it makes no difference. |
| `walk.first` | 0.83 | 0.1, 1 | set after measurements of the original | The share of his speed that he has for the first two seconds on his way. It takes another second to all of it. With 1 he has it from the start. |
| `walk.gains` | 7.3 | 0.1, 1000 | set after measurements of the original | How quickly somebody gets faster, in metres a second for each second. A graph that says `change` for its speed has its own. |
| `walk.head` | 1.635 | 0.1, 10 | set after measurements of the original | How many metres above the ground there has to be room for him. |
| `walk.loses` | 7 | 0.1, 1000 | set after measurements of the original | How quickly he gets slower, in the same way. |
| `walk.side` | 0.3025 | 0.01, 10 | set after measurements of the original | How many metres of room he needs to each side of his middle. |
| `walk.steepest` | 62.5 | 0, 89 | set after measurements of the original | How many degrees steep a slope may be that he gets up. |
| `walk.step` | 0.565 | 0, 10 | set after measurements of the original | How many metres a step may rise. |
| `walk.turn_gains` | 0 | 0, 1000 | chosen for this engine | How quickly his turning gets faster and slower, in radians a second for each second. With 0 it does at once. |
| `walk.turns` | 4.5 | 0, 1000 | set after measurements of the original | How fast he turns at most, in radians a second. A graph that says `turns` has its own. |
