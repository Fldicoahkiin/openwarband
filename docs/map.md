# The map of a campaign

[README](../README.md) · [Modules](modules.md#map) · [Places](places.md) · [Screens](screens.md) · **Map** · [中文](zh-CN/map.md)

Begin a new campaign, go through its first menus, and you are on the map. Ground, water, trees, icons and banners come from the files of the module. Native and Prophesy of Pendor are drawn as they are. How parties travel and fight is on the page about [modules](modules.md#map).

- [Controls](#controls)
- [What is drawn](#files)
- [Ground and water](#ground)
- [Day and night](#light)
- [Making it yours](#yours)
- [What is a guess](#guesses)
- [Limits](#limits)
- [Still to do](#today)

<a id="controls"></a>
## Controls

| | |
|---|---|
| Left click | The player's party goes there. It enters a town, and pursues another party |
| Point at a party | Shows beside the pointer who it is, to whom it belongs, and its troops |
| Hold the right button | Turns the view, and tilts it up and down |
| Hold the middle button | Drags the map |
| Wheel, plus and minus of the number pad | Nearer and farther |
| W, A, S, D or the arrow keys, or the pointer at the edge of the window | Moves the view over the map. It comes back to the party when you click where to go |
| Hold Space | Waits there while time passes |
| Hold Ctrl | Time passes faster |

None of this works while a menu, a talk or another screen is open, except for the buttons on the bar below. Scripts let the view follow another party with `set_camera_follow_party`.

Camp runs `script_wse_camp_button_clicked` first. Without it, or if its result is 0, the player meets party 2, `p_camp_bandits`, as in WSE2. Reports opens the menu `reports`.

<a id="files"></a>
## What is drawn

| | Where it comes from |
|---|---|
| Ground | The triangles of `map.txt`, with a material for each [kind of terrain](#ground) |
| Trees | Triangles whose kind is a forest. Their meshes go by letters from `map_tree_a`, `snow_tree_a`, `steppe_tree_a` and `desert_tree_a` on, and `module.ini` says how many there are |
| Icons | `map_icons.txt`: mesh, size, whether it casts a shadow, and where a banner stands |
| Walking | If the mesh of an icon has shapes for several moments, a party on its way goes round from the second one on, and one that stands has the first |
| Banners | The icon given with `party_set_banner_icon`, always waving |
| Extra icons | `party_set_extra_icon`, whose last four numbers count in hundredths |
| Fire and smoke | [Particles](places.md#flames) added with `party_add_particle_system` |
| Battles | The mesh `battle_icon` above two parties that fight |
| Names | Above the icon, in the colour of the party, in three sizes: `pf_label_large`, `pf_label_medium` and all others. Parties that move have their number of people behind it, `pf_show_faction` adds a line with the faction, and `party_set_extra_text` another one. `pf_no_label` leaves the name out |

Only parties that the player sees are drawn: those that stay in their place, such as towns, are always there, and others have to be within sight, which reaches farther with the skill for spotting.

<a id="ground"></a>
## Ground and water

Each triangle of `map.txt` has a kind, by the numbers of `header_terrain_types.py`:

| Kind | Material |
|---|---|
| Plain, forest | `map_plain` |
| Steppe, steppe forest | `map_steppe` |
| Desert, desert forest | `map_desert` |
| Snow, snow forest | `map_snow` |
| Mountain, mountain forest | `map_mountain`, `map_mountain_forest` |
| Sea | `map_ocean`, with `map_foam` over it along the shore |
| River, water below a bridge | `map_river`, `map_bridge` |

Where two kinds meet, the later one lies over the earlier one, and fades out over one triangle from the corners that they share. Land beside the sea has `map_shore` over it.

Materials follow the shaders of the original:

| Technique | Used for | What it does |
|---|---|---|
| `diffuse_map`, `diffuse_map_bump` | Plain, steppe, desert, snow, shore | Sun, light from the sky, and a normal map |
| `map_mountain`, `map_mountain_bump` | Mountains | Snow on high ground |
| `map_water`, `map_water_high` | Sea, rivers and foam | The second one adds waves |

How far the texture of the water is turned, and how far it moves in a second, is in `map_sea_…` and `map_river_…` of `module.ini`.

<a id="light"></a>
## Day and night

The sun goes with the hour from the east over the south to the west. The colours of the light are in `skyboxes.txt`, in one line for the night, one for dawn and dusk, and one for the day, and pass into each other. Exposure and bloom are those of `pfx_map_params` in `postfx.txt`. Scripts change clouds and haze with `set_global_cloud_amount` and `set_global_haze_amount`.

<a id="yours"></a>
## Making it yours

| To change | Do this |
|---|---|
| How ground, water and trees look | Put a material or a mesh of the same name into a BRF of the module. The one loaded last counts |
| How far the map reaches, how high the view goes, how water flows, how many kinds of trees there are | The lines that `module.ini` has for it, such as `map_min_x`, `map_max_elevation` and `map_sea_speed_x` |
| How fast the view turns, how near it goes, how dense trees are, how near a party has to be to the pointer | The [parameters of `map`](parameters.md#map) |
| The bar below | `screens/map.lua` of the module, see [screens](screens.md#original) |
| Icons | `map_icons.txt`, or `party_set_icon` in scripts |

The map is loaded again after a change of trees, flowing water or the size of textures. Everything else is seen at once. A plugin does it like this:

```lua
plugin.set_parameter("map.farthest", 1.4)   -- the view goes farther away
plugin.set_parameter("map.trees", 1.0)      -- twice as many trees
```

An AI travels with [`module`](ai-tools.md#module), such as `{ "go": "p_town_6" }`, and the view follows. It sees the map with [`picture`](ai-tools.md#picture).

In a program, `map::Chart` of `openwarband-stage` draws the map, and `map_light::light` gives it its light.

<a id="guesses"></a>
## What is a guess

The original does not publish these. They have a suitable value here, and all of them can be changed:

- The field of view, its tilt, its distance from the ground, and how fast it turns, moves and zooms
- How many times faster time passes with Ctrl, how fast icons walk, and how near the pointer has to be to towns and parties
- How far a texture of the ground reaches, how dense and how large trees are, how wide shores and foam are
- The size of names, where the buttons on the bar are, and when each part of the day begins
- Kind 15 counts as sea, and variants of the ground in WSE2 have the usual materials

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

- [ ] The buttons for notes, inventory, character and party. Their screens are not there yet.
- [ ] The menu on a right click on a party.
- [ ] Tracks that parties leave behind.
- [ ] Sounds of icons.
- [ ] The shaders of Viking Conquest, with its seasons. Until then its water is white.
- [ ] Banners that scripts draw.
