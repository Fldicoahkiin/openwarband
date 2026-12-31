# The map of a campaign

[README](../README.md) · [Modules](modules.md#map) · [Places](places.md) · [Screens](screens.md) · **Map** · [中文](zh-CN/map.md)

Begin a new campaign, go through its first menus, and you are on the map. Ground, water, trees, icons and banners come from the files of the module. Native and Prophesy of Pendor are drawn as they are. View, light and travel follow version 1.174 of the original, and WSE2 where it does something else.

- [Controls](#controls)
- [What is drawn](#files)
- [Ground and water](#ground)
- [Day and night](#light)
- [How fast parties are](#speed)
- [Whom parties see, chase and flee](#minds)
- [Battles among others](#battles)
- [Making it yours](#yours)
- [What is a guess](#guesses)
- [Limits](#limits)
- [Still to do](#today)

<a id="controls"></a>
## Controls

| | |
|---|---|
| Left click, when the button comes up | The player's party goes there, if there is a way over land. It enters a town, and goes after another party |
| Point at a party | Shows beside the pointer who it is, what it does, its troops and its prisoners, and to whom a place belongs |
| Drag to the side with the right button, or 1 and 3 on the number pad | Turns the view |
| Wheel | Nearer and farther, by a fifth of the distance for each notch |
| W, A, S, D or the arrow keys | Moves the view over the map. It comes back to the party when you click where to go |
| Push the mouse against the left or right side of the window | Turns the view |
| Push it against the upper or lower side | Nearer and farther |
| Hold Space | The party stops, and time passes |
| Hold Space and Ctrl | Time passes ten times as fast, and the party goes on |

The view speeds up and slows down softly. Its distance alone says how far down it looks: the farther away, the steeper, until it looks from straight above. The compass at the lower left turns and tilts with it.

None of this works while a menu, a talk or another screen is open, except for the buttons on the bar below. Scripts let the view follow another party with `set_camera_follow_party`.

Camp runs `script_wse_camp_button_clicked` first. Without it, or if its result is 0, the player meets party 2, `p_camp_bandits`, as in WSE2. Reports opens the menu `reports`.

<a id="files"></a>
## What is drawn

| | Where it comes from |
|---|---|
| Ground | The triangles of `map.txt`, with a material for each [kind of terrain](#ground) |
| Trees | One for each triangle whose kind is a forest, but none in mountain forests. Their meshes go by letters from `map_tree_a`, `snow_tree_a`, `steppe_tree_a` and `desert_tree_a` on, and `module.ini` says how many there are |
| Icons | `map_icons.txt`: mesh, size, whether it casts a shadow, and where a banner stands. `parties.txt` says which way it faces |
| Shadows | Those of trees and icons, on the ground and on nothing else |
| Walking | A party on its way goes round between the times 100 and 140 of its mesh, 2.3 times in a second. One that stands has the first shape |
| Banners | The icon given with `party_set_banner_icon`. It waves within 45 units of the view |
| Extra icons | `party_set_extra_icon`, whose last four numbers count in hundredths |
| Fire and smoke | [Particles](places.md#flames) added with `party_add_particle_system` |
| Battles | The mesh `battle_icon` in place of both parties that fight. A town that is attacked is seen beside it |
| Names | Above the icons of places, in the colour of the party and in three sizes: `pf_label_large`, `pf_label_medium` and all others. `party_set_extra_text` adds a line. They stand in the scene, so what is nearer hides them |
| Numbers | Beside parties that move: how many people there are, and after a `+` how many prisoners. `pf_no_label` leaves them and names out |
| Sky | The first sky of `skyboxes.txt`, as bright as the light |

Only parties that the player [sees](#minds) are drawn. They come into sight within two minutes on the map, and fade within twelve. Those with `pf_always_visible`, such as towns, are always there.

<a id="ground"></a>
## Ground and water

Each triangle of `map.txt` has a kind, by the numbers of `header_terrain_types.py`:

| Kind | Material | Who can go there |
|---|---|---|
| Plain, forest | `map_plain` | People |
| Steppe, steppe forest | `map_steppe` | People |
| Desert, desert forest | `map_desert` | People |
| Snow, snow forest | `map_snow` | People |
| Mountain | `map_mountain` | Nobody |
| Mountain forest | `map_mountain_forest` | Nobody, unless a [parameter](parameters.md#map) says how fast they are |
| Sea, and 15 for deep water | `map_ocean` | Ships |
| River | `map_river` | Ships |
| Bridge | `map_river` below it | Both |

They lie over each other in this order: sea, mountain, steppe, plain, snow, desert, river, mountain forest. Each of them fades out over the triangles around it, so that they pass into each other. Over them lie `map_shore`, up to one and a half units from the sea, and on the water at the shore `map_foam` and `map_reverse_foam`.

The sea is darker the farther it is from land. The other colours vary by chance from place to place, always the same way, and slopes that turn away from the north-east are darker. Snow has one colour.

Materials follow the shaders of the original:

| Technique | Used for | What it does |
|---|---|---|
| `diffuse_map`, `diffuse_map_bump` | Plain, steppe, desert, snow, shore | Sun, light from the sky, and a normal map |
| `map_mountain`, `map_mountain_bump` | Mountains | Snow on high ground |
| `map_water`, `map_water_high` | Sea, rivers and foam | The second one adds waves |

How far the texture of the water is turned, and how far it moves in a second, is in `map_sea_…` and `map_river_…` of `module.ini`.

<a id="light"></a>
## Day and night

The sun goes once around the sky in a day. It is in the north at noon, 50° high, and sinks to 20° in the evening, where it stays until the morning. With the [parameter](parameters.md#map) `map.sun_moves` at 0 it always stands in the north-east, as in version 1.174 without WSE2.

Night is from 20 to 4 o'clock. WSE2 calls these hours `fDayEndHour` and `fDayStartHour`, and a module can set them in `module_config.ini`. Then the light turns to its other colours within a few seconds.

By day it hangs on two numbers from 0 to 100, for clouds and for haze: the more of them, the weaker the sun, and the more light comes from everywhere. Fog is thicker with them, and thinner the farther away the view is. Both begin at 50 and change by chance every hour; haze comes in the morning and goes in the afternoon. Scripts read and set them with `get_global_cloud_amount`, `set_global_haze_amount` and so on.

Exposure and bloom are those of `pfx_map_params` in `postfx.txt`. There are no seasons.

<a id="speed"></a>
## How fast parties are

A party goes so many units of the map in an hour:

```
2.6 × pace × (1 + 0.03 × pathfinding) × (0.975 + 0.05 × morale ÷ 100)
    ÷ (1 + 0.007 × goods ÷ (people + 3 + 4 × spare horses))
    ÷ ln(16 + free people + half of the prisoners + half of the spare horses)
    × (1 − 0.1 × hunger)
```

- **Pace** is 6.9 for a soldier on foot and 8.28 for one who rides. Heroes make 7.245 and 8.625. Each level of athletics, or of riding for those who ride, adds 0.276. Soldiers ride if they have `tf_mounted`, and heroes if they have put on a horse. Of all people together, prisoners as well, the average counts for four fifths and the slowest for one.
- **Goods** are the weight of all `itp_type_goods` in the baggage of heroes, and 50 for each unit of `carries_goods` in the flags of the party. Weapons and armour weigh nothing here.
- Morale is 70 unless a script sets it with `party_set_morale`.
- **Hunger** goes from 0 to 1. Only the party of the player has it, and only if `disable_food_slot` in `module.ini` is 0. The last place of what he wears is for food then, and each hour a soldier eats a portion in one of fifty times. Without food hunger grows by 0.03 an hour, and with food it falls by 0.03. Good food raises morale, and hunger above 0.1 costs 0.2 of it each hour. Native sets `disable_food_slot` to 1 and leaves food to its scripts.

`script_game_get_party_speed_multiplier` can change that for each party. Its result counts in hundredths. In forests 0.7 of the speed is left, and at night 0.6. Ships go 15 units an hour by day and night, whoever is on them.

Parties take the shortest way, and do not care how fast it is. An hour on the map takes four seconds, or as long as `time_multiplier` in `module.ini` says.

<a id="minds"></a>
## Whom parties see, chase and flee

A party sees as far as `seeing_range` in `module.ini`, which is 6.5 units if nothing is there. Each level of spotting adds a tenth, and at night half of it is left. A small party is only seen from nearby: one with nobody in it from 0.4 of that distance, and each soldier adds 0.02, each rider or hero 0.06. A module can hide one party from another with `script_game_check_party_sees_party`. The scripts `game_event_detect_party` and `game_event_undetect_party` hear whom the player has begun to see, and whom he has lost.

Every quarter of an hour or a little later a party weighs all enemies that it sees. It attacks if it is strong enough together with its friends nearby, and flees if it is much weaker. What counts:

| | |
|---|---|
| Strength | (level + 12)² for each soldier who can fight, in the party and in all that are attached to it |
| `party_set_courage` | 8 is usual. With 4 it has to be twice as strong to attack, and with 11 three quarters are enough |
| `party_set_aggressiveness` | How gladly it attacks. Nobody flees from a party with 0. The party of the player begins with 8, whatever `parties.txt` says |
| `banditness` in its personality, `party_set_bandit_attraction` | Bandits also go after those who have much |
| `party_set_ai_initiative` | From 0 to 100: how much it does by itself. With 0 it only follows its orders |
| `party_set_helpfulness` | How gladly it comes to help in a battle |
| `pf_default_behavior`, `pf_dont_attack_civilians`, `party_ignore_player` | Such a party stays with its orders, spares those with `pf_civilian`, or leaves the player alone |

If nothing of this is worth it, the party goes on with what `party_set_ai_behavior`, `party_set_ai_object` and `party_set_ai_target_position` have told it.

<a id="battles"></a>
## Battles among others

If a party that attacks comes within 0.3 units of another one, they fight. Others may come and help one side. The first round follows after 0.1 hours, and each later one after 0.36 to 0.72.

What happens in a round is up to the module. The engine runs triggers with `ti_simulate_battle`, and `script_game_event_simulate_battle` if none of them sets a result. The battle ends as soon as one of them sets a result other than 0. Then `script_game_event_battle_end` runs, and parties with nobody left are gone.

Losses come from `inflict_casualties_to_party_group`. Each of its blows meets somebody by chance, and fells a soldier of level 0 in one of five times, and one of level 30 in one of twelve. Of those who fall, about two thirds are dead and the others wounded. Heroes only get wounded.

Every hour one or two of a hundred wounded are well again, and heroes get back about a third of a point of health. Wound treatment makes that faster, and so does a rest in which nobody can attack. The player himself heals three times as fast if the options leave a quarter of the damage to him, and twice as fast with half of it.

<a id="yours"></a>
## Making it yours

| To change | Do this |
|---|---|
| How ground, water and trees look | Put a material or a mesh of the same name into a BRF of the module. The one loaded last counts |
| How far the map reaches, how high the view goes, how water flows, how many kinds of trees there are | The lines that `module.ini` has for it, such as `map_min_x`, `map_max_elevation` and `map_sea_speed_x` |
| How the view turns and moves, how fast parties are, how far they see, how large names are | The [parameters of `map`](parameters.md#map) |
| The bar below | `screens/map.lua` of the module, see [screens](screens.md#original) |
| Icons | `map_icons.txt`, or `party_set_icon` in scripts |

The map is loaded again after a change of trees, flowing water or the size of textures. Everything else is seen at once. A plugin does it like this:

```lua
plugin.set_parameter("map.distance", 250)   -- the view goes farther away
plugin.set_parameter("map.trees", 2)        -- twice as many trees
```

An AI travels with [`module`](ai-tools.md#module), such as `{ "go": "p_town_6" }`, and the view follows. It sees the map with [`picture`](ai-tools.md#picture).

In a program, `map::Chart` of `openwarband-stage` draws the map, and `map_light::light` gives it its light.

<a id="guesses"></a>
## What is a guess

Not everything about the map is known. These are only near to the original:

- The size of names, how high they stand, and the size and the turn of banners
- How far the shadows of trees and icons reach, and how soft they are
- Where the sign of a battle stands, and that neither names nor numbers are beside it

Water does not mirror its surroundings.

<a id="limits"></a>
## Limits

| | |
|---|---|
| Corners and triangles in `map.txt` | 4 million each |
| Icons | 10,000 kinds |
| Trees | 200,000, with 8 million corners and 8 million triangles together |

If a file cannot be read, the log names it, the map is not drawn, and everything else goes on.

<a id="today"></a>
## Still to do

- [ ] The buttons for inventory and party. Their screens are not there yet.
- [ ] The menu on a right click on a party.
- [ ] Tracks that parties leave behind.
- [ ] Sounds of icons.
- [ ] The shaders of Viking Conquest, with its seasons. Until then its water is white.
- [ ] Triggers of `map_icons.txt`, and the banners that they draw with `cur_map_icon_set_tableau_material`.
- [ ] A list to choose from if several parties are below the pointer.
- [ ] The message that the player has no food, and the health that hungry soldiers lack in battle.
