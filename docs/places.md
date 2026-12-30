# Places of the game

[README](../README.md) · [Design](design.md) · **Places** · [Provenance](provenance.md) · [简体中文](zh-CN/places.md)

A scene of Warband is a list of names and numbers. This page says how it becomes a picture: what the
files hold, what they leave open and what fills the gap, how it is loaded, and how far the result is
from the original.

Files are read in `openwarband-assets`. Everything else here lives in
`openwarband-stage`, which the command line `openwarband` and the window `openwarband-window` share. The renderer library
gets meshes, textures, lights and draws, and never learns that there is a game.

- [Draw a place](#draw-a-place)
- [What the files hold](#what-the-files-hold)
- [Ground](#ground)
- [What stops people](#what-stops-people)
- [Grass](#grass)
- [Levels of detail](#levels-of-detail)
- [Light](#light)
- [Flames and smoke](#flames)
- [Soldiers](#soldiers)
- [Loading](#loading)
- [What the game itself does not have](#what-is-missing)
- [Compared with the original](#compared-with-the-original)
- [Checks](#checks)
- [What is still being built](#limits-today)

<a id="draw-a-place"></a>
## Draw a place

```sh
openwarband place scn_village_1 --out village.png                       # from the first entry point, at noon
openwarband place scn_town_1_tavern --entry 1 --hour 22 --out tavern.png
openwarband place scn_village_1 --eye=164.7,244.8,11.8 --toward=0.88,0.47,0 --grounds heights --out village.png
openwarband place scn_village_1 --soldiers 1000 --soldiers-at 195,252 --grounds heights --out army.png
openwarband tour --grounds heights > places.json                        # every place of the module, one by one
```

The answer is JSON:

| Field | Contents |
|---|---|
| `place` | Props, plants, tufts of grass, lights, particle systems and how many of them are drawn, where the ground comes from, and notes on what else was left out |
| `missing` | What the scene asks for and the game does not have, with how often |
| `loaded` | Meshes, triangles, textures, megabytes, milliseconds, frames that the uploads took |
| `passes`, `milliseconds` | Calls and triangles of each pass, time on the processor and on the graphics card |
| `culled` | With `occlusion_culling`: instances that were tested, and those that were drawn |

`--print` writes the scene as JSON, and `--with FILE` puts fields of your own over it, down to single
fields of `effects` or `place`.

<a id="what-the-files-hold"></a>
## What the files hold

| File | What is read |
|---|---|
| `scenes.txt` | Name, whether it is a room, mesh of the room, code of the ground, height of the water, mesh of the hills around it |
| `SceneObj/*.sco`, versions 1 to 4 | Objects with place, axes, scale and variation; what was painted on the ground. The mesh for soldiers' paths is skipped |
| `scene_props.txt` | Mesh, collision body, flags, start-up script |
| `flora_kinds.txt` | Meshes of each plant, where it grows, how densely |
| `ground_specs.txt` | Material of each kind of ground, the bare ground under it, metres that a texture covers |
| `skyboxes.txt` | Sky mesh, direction and colour of the sun, ambient light, fog |
| `particle_systems.txt` | Mesh, rate, life, speed, colours and sizes of flames, sparks and smoke |

- **Names count, not numbers.** Files keep both, and tables have changed since the scenes were saved.
- Props marked `sokf_invisible` are barriers for the editor. They are counted and not drawn, and still [stop people](#what-stops-people).
- Negative scales mirror a prop. It then uses a mesh with turned triangles, so that culling still
  removes the back.
- Lights, flames and smoke belong to props whose start-up script adds them. The scripts are run for
  that purpose with the few operations that decide on them: arithmetic, comparisons, blocks, the scale of the prop, the
  time of day, `set_current_color`, `set_position_delta`, `add_point_light`,
  `particle_system_add_new`. Any other operation is
  listed in `notes` with its number.
- Files come with modules that anyone can make. Counts are checked against the length of the file, a
  ground has at most 512 corners along an edge and 32 layers, and the name of a scene cannot lead to
  another folder. The scripts of a prop run at most 10,000 operations, and those of a scene a million:
  the longest of the game has 22.

<a id="ground"></a>
## Ground

The game generates grounds from a code, by rules that no file contains. So the shape is an input:
`--grounds` names a folder that a player makes with their own game, and without it the ground is flat.
`notes` and `ground` in the answer say which one it is.

`index.json` in the folder has a line for each scene with `scene`, `cell` in metres, `columns` and
`rows`. `<scene>.f32` holds the height of every corner, X first, as little-endian floats. `<scene>.u8`
holds a byte for every square: 1 if its fold runs from (x, y) to (x + 1, y + 1), 0 for the other one.

What lies where is generated as well. `<scene>.kinds` holds it, if the line in `index.json` names the
`kinds` that it is about: for every corner three bytes of an sRGB colour that everything is multiplied
with, and then one byte for the share of each of these kinds. Whoever makes such a file takes pictures
of the running game from straight above, with every texture of the ground exchanged for one plain colour.

| Part | Source |
|---|---|
| Kinds of ground, with their share at every corner | `<scene>.kinds`. A kind that the scene file has much more of has been painted since, and lies over that |
| The same without that file | What is painted in the scene file. Elsewhere a **guess**: turf, steppe, snow or desert, by the climate of the ground's code, over a mean share of 0.42 of bare ground that rises and falls within some ten metres |
| Texture and normal map of each kind | `ground_specs.txt` and the material |
| Size of a texture | 40 metres divided by the number in `ground_specs.txt`, with its top towards +Y. Steppe comes again after 13.35 m, and turf after 12.15 |
| Where kinds meet | Shares of the colours as sRGB has them, and not of their light |
| Brightness | By the angle of view, as below |

The ground is split into pieces of 24 squares, and squares with the same kinds share a mesh. A
material shows one surface and up to three over it, with their shares in a mask. Where a square has
more kinds, those that are seen least are left out.

Whoever plays makes both files with their own game. None of them is in the repository or in a package.
The 13 scenes whose names have `random` in them get other ground each time that somebody enters, so no such
file can fit them.

- [ ] A tool that makes `<scene>.kinds` from such pictures.
- [ ] The shape of the ground and what lies on it are worked out from the code of the scene, and the folder is not needed any more.

**The angle of view.** The ground of the original is brightest for who looks along it, and prop and tree
in the same light are not. This was measured in eight pictures of three places at noon. Each pixel of the
ground has the light of the original divided by that of the texture there, which the table puts in the
same spot, and by the light of sun, sky and shadow. What is left depends on the angle and not on the
distance: at 17 to 23 degrees it is 0.72 at five metres,
and 0.75 to 0.92 at fifty, where only a few slopes are seen like that.

| Degrees above the ground | 4 | 6 | 9 | 12 | 15 | 18 | 21 | 24 | 28 | 31 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Arena, three views | 1.18 | 1.10 | 0.98 | 0.86 | 0.77 | 0.72 | 0.72 | 0.72 | 0.72 | |
| Village, from the houses | | 0.99 | 0.96 | 0.88 | 0.79 | 0.75 | 0.73 | 0.70 | 0.72 | |
| Village, below the mill | | 1.06 | 0.99 | 0.85 | 0.78 | 0.77 | 0.74 | 0.72 | 0.70 | 0.71 |
| Battlefield, two views | 1.10 | 1.08 | 0.98 | 0.88 | 0.78 | 0.76 | 0.73 | 0.71 | 0.72 | |
| 1.33 (1 - sine)^1.75, and at least 0.72 | 1.19 | 1.08 | 0.98 | 0.88 | 0.78 | 0.72 | 0.72 | 0.72 | 0.72 | 0.72 |

The eighth view, up a slope full of tall grass that stands elsewhere here, falls in the same way and is
darker by a fifth.

<a id="what-stops-people"></a>
## What stops people

The game has two shapes for most things: the mesh that is seen, and a simpler one that people and arrows meet. The second is called a collision body, and the tables say which one belongs to what. `solid::Solid` puts them together for a place:

| | Body | Where it is named |
|---|---|---|
| The room | One for each of the 214 rooms of Native | `scenes.txt` |
| Props | 717 of 1,046 kinds have one | `scene_props.txt` |
| Plants | Every tree, and rocks and larger bushes: 114 of 204 variations | `flora_kinds.txt` |
| Ground | The ground itself | `--grounds` |

- **No body, no obstacle.** What has none in the table is carpets, food, flags, smoke, houses in the distance, and grass. The visible mesh is never used instead.
- **Barriers** that only the editor shows have bodies and stop people. The four `spr_ai_limiter` do not: they are for soldiers whom the game leads.
- **The edge.** The player is stopped 24 metres before the edge of a generated ground. `get_scene_boundaries` answers that in the running game for each of the 333 grounds that were measured, whatever `scenes.txt` says. In rooms the limits of `scenes.txt` hold.
- **Stairs are slopes.** The bodies of stairs have no steps: most rise by 30 to 45 degrees, some by 55.
- Balls and capsules in bodies become triangles with twelve sides, which are off by 1.7 % of the radius: five millimetres for a tree trunk 60 cm thick.
- Faces, balls and capsules carry two numbers each that nobody has explained. They are the same on everything that Native uses, or are only set on furniture, so nothing here depends on them.

A person needs as much room here as in the original: a gap of 60.5 cm between two walls and 1.635 m under a beam. A wall ahead stops the middle of the body 35.5 cm away. People get over 56.5 cm and up slopes of 62.5 degrees. Each number lies between what passes and what does not in the [measurements](measurements.md#walking). Scenes are built for just these limits: with steps of 45 cm and slopes of 57 degrees, people cannot walk to those parts of `scn_town_10_walls`, `scn_castle_38_exterior` and `scn_multi_scene_10` where the defenders or the other side start. In all 554 scenes nobody gets beyond the edge.

<a id="grass"></a>
## Grass

Trees and bushes are in the scene file. Kinds that `flora_kinds.txt` calls grass are not: the game
sows them around the player. Here a patch of 12 metres is one mesh, and the same place always has the
same grass.

Where a kind may grow, on which ground and how densely, is in the table. How tufts stand together is a
**guess** that fits pictures of three scenes. Those show the kinds that the table guarantees, and one
more kind in one of the three; which scenes have one, and which, is a guess as well.

Leaves and grass are lit as if they faced straight up, as the game's materials ask for. They stand in the
shadow of others and of themselves, which lets [some light through](#light).

<a id="levels-of-detail"></a>
## Levels of detail

Meshes named `name.lod1` to `name.lod4` are coarser versions of `name`. Which one is drawn depends on
the radius of the mesh on the picture, in halves of its height:

| Level | 0 | 1 | 2 | 3 | 4 | Not drawn |
|---|---:|---:|---:|---:|---:|---:|
| Used below | | 0.12 | 0.05 | 0.022 | 0.011 | 0.0015 |

The limits are our choice. They keep props of the five compared places from changing shape visibly.
A level that does not exist leaves its share to the next finer one. The same holds for everything that
people wear. `detail` in a scene moves all limits: with 2, things have to look half as large.

<a id="light"></a>
## Light

`day::light` takes the sun, ambient light, sky and fog of an hour from `skyboxes.txt`. The table has no
units. What its numbers come to was measured in pictures of the original without bloom, where each
surface shows its texture times its light, cut off at white. So the picture is made without a tone curve.

| Factor | Value | Measured on |
|---|---|---|
| Sun | The table's number | Some twenty materials in two villages, most of them within a tenth |
| Ambient light | 1.66, 1.47, 1.37 of the table | The same in the shade |
| Colours of corners | Linear for sun and lamps. In ambient light their sRGB value to the power of 1.5 instead of 2.2 | Dark corners of rooms and houses |
| The sky itself | 1.5 of its colours, which are light as they are stored, times two to the power of the exponents | Sky in nine views, within 3.4 of 255 |
| Leaves of trees, of bushes | They show 0.46 and 0.61 of the sun. 0.18 and 0.28 of that comes through what shades them | Trees and bushes in two villages |
| Ambient light in rooms | 0.125 | Six views of a tavern and a castle |
| A lamp of 100 % | 22 W/sr, fading with the square of the distance. One of 374 % has 3.74 times that | The same |
| Rugs of straw | Twice as bright in a room as the rest says, and as bright out of doors | The one in the tavern, and two on a meadow. Nobody knows why |
| Bloom | [Strength 0.25, spread 2](design.md#bloom) | Halo around trees and towers in seven views |

**Which lamp.** Walls and other large pieces, whose materials have the shader `bump_static`, get the light
of a single lamp: the one that shines brightest on the place where the piece is put up. Everything else
gets all of them. This is why the hall of the first castle is bright on one side and dark on the other,
though it has a lamp on each.

The eye [adapts](design.md#bloom) outside of what such places show: below -7.5 and above -2 in rooms,
below -5 and above -0.5 under the open sky by day. A night may be as dark as -9.

- [ ] The settings of a module's `postfx.txt` decide on exposure and bloom.

The skies come as pairs of images with a high range: colours, and exponents of two with a scale and a
bias in the sky's material. `module_skyboxes.py` of the public module system names these fields. The sun
is painted a quarter of a turn from where the table has it, in every sky. The game turns the sky by that
much, and so it is done here.

<a id="flames"></a>
## Flames and smoke

They are [particles](effects.md) like any other. `particle_systems.txt` says how many there are, how
long they live and how their colour, size and alpha change, and the public module system names the
columns. Pictures of the first tavern and the first castle settled what the names leave open:

| | |
|---|---|
| Brightness of what adds light | 2.5 times the numbers of its texture, taken as light without the curve of a picture. That is right for flames, whose texture reaches 255, and for the glow around them, which has at most 54 |
| Gravity | A share of 9.81 m/s². Negative numbers rise |
| Damping | Drag per second |
| The box that particles start in | Its numbers count to both sides from the middle |
| Turbulence | Eddies of that size that push with that many m/s² |

All of it has burned for six seconds when a place is first drawn. Then it goes on in steps of 1/60 s,
so the same run always looks the same. Beyond 200 m nothing burns. The twelve sources of the tavern take
0.03 ms on the graphics card at 2160 x 1369.

<a id="soldiers"></a>
## Soldiers

`army` in a scene, or `--soldiers`, puts soldiers of the module around a place. Each is a random kind
from `troops.txt` with armour, boots and a weapon, wears one of the pieces that the table allows for
each part of the body, and has an action that suits the weapon, at a moment of its own. The dice are
the same every time. Nobody stands inside the box of a prop or on ground steeper than 40 degrees.

A thousand of them in `scn_village_1`, at 1920 x 1080 with every effect, on a Radeon RX 6500 XT with a
Ryzen 5 5600. Milliseconds, median of five runs of 300 frames. *Thread* is the time inside `render`.
Posing the thousand takes another 2 ms on 12 threads.

| Seen from | Draws | Vulkan, thread / card | Direct3D 11, thread / card |
|---|---:|---:|---:|
| Among them | 9,089 | 2.9 / 8.7 | 4.3 / 9.1 |
| A hill 110 m away | 7,763 | 2.3 / 7.9 | 3.6 / 8.3 |
| Behind a slope, 75 m away | 8,707 | 2.6 / 6.5 | 4.0 / 6.5 |

Between the two backends, no pixel differs by more than 5 of 255 without anisotropic filtering. Each
driver takes the samples of that filter its own way: with 16 of them the mean difference is 0.29, and
1.1 % of the pixels, most of them leaves, differ by more than 8.

<a id="loading"></a>
## Loading

A scene is first put together as a catalog of meshes, materials and textures, each of them once. Then:

1. As many threads as the processor has read files, decode meshes and check textures. Textures stay in
   the blocks that the graphics card reads.
2. The calling thread takes finished work in the order of the catalog, whichever thread was first. So
   the same scene always gets the same handles and the same order of draws.
3. After a share of time for uploads, 4 ms unless `--upload` says otherwise, it draws a frame and goes
   on in the next.

Work that waits is limited, so memory does not grow when uploads are slower than reading. A damaged
file is listed under `missing`, and the scene goes on without it.

Milliseconds from the finished catalog to the last upload, median of five runs, with files that the
system has in memory. Opening the game, which reads the lists of all archives, takes another 72 ms once.

| Place | Meshes | Textures | Megabytes | Vulkan | Direct3D 11 | Megabytes with `TexturesHD` |
|---|---:|---:|---:|---:|---:|---:|
| `scn_town_1_arena` | 254 | 23 | 26 | 19 | 58 | 31 |
| `scn_quick_battle_scene_1` | 486 | 64 | 63 | 40 | 120 | 81 |
| `scn_village_1` | 1,073 | 47 | 95 | 62 | 185 | 103 |
| `scn_town_1_tavern` | 31 | 19 | 15 | 12 | 37 | 16 |
| `scn_castle_1_interior` | 22 | 15 | 10 | 9 | 30 | 11 |

A texture of `TexturesHD` is taken instead of the one in `Textures` with the same name. The times are
those without that folder.

Vulkan keeps to the 4 ms that a frame may spend on uploads, with 4.6 ms at most. Direct3D 11 does not:
now and then the driver holds a single call that makes a texture for some 14 ms. It is not the
same texture from one run to the next.

<a id="what-is-missing"></a>
## What the game itself does not have

`openwarband tour` loads all 554 places of Native one after the other on one device and draws each of them,
on both backends, without an error or a message of the validation layers. 333 have measured heights,
213 are rooms, 5 are open and have none, and 3 have neither ground nor room.

Nothing stays behind: after `scn_town_1_arena` was loaded and freed 400 times on one device, memory on
the card and the number of handles are what they were after the first time, and the memory of the
process stays between 654 and 692 MB. `--rounds` repeats a tour like that.

What Native asks for and does not have:

| | |
|---|---|
| Scene files | 19 declared scenes without one: reserved places, ends of lists, camps, `scn_field_3` to `scn_field_5`, `scn_water`, `scn_dhorak_keep`, `scn_multi_scene_21` |
| Items | 19 names of older versions, such as `itm_arming_sword` and `itm_battle_shield`, in 23 places |
| Plants | 12 names, among them `tree_2` in 25 places and `oak` in 7 |
| Others | The mesh `outer_terrain_plain_1` in 2 places and the texture `waterbump` in 7 |

In 23 places the painted layers belong to a ground of another size than the measured one. They are left
out, and `notes` says so.

<a id="compared-with-the-original"></a>
## Compared with the original

Fifteen views of five places, next to pictures of the original from the same camera at noon. Shapes,
places of props and plants, and shadows agree. The mean difference of a picture is 2 to 5 of 255 in rooms, 5
to 6 in the arena, 5 to 12 on the battlefield, and 10 to 13 in the village, where bushes and grass stand
elsewhere.

What differs in the picture:

| Place | Difference | Why |
|---|---|---|
| All under the open sky | Turf is a little greener under the sun | Not known. From straight above, in even light, the colours agree |
| | The light around the sky is a little bluer | The original's halo has less blue than its sky |
| | Glow and smoke have other edges | The original adds and mixes the numbers of the picture, and not light |
| `scn_village_1` | Bushes stand elsewhere, and there is less tall grass on the slope | Grass is sown by our own dice |
| | Shadows of trees reach a little further to one side | The original's lie 20 cm off, away from what throws them |
| `scn_quick_battle_scene_1` | Grass grows on the open ground in front, where the original has none | Same dice |
| `scn_town_1_arena` | Five trees outside the wall are missing | Their names are not in `flora_kinds.txt`. The original shows no tree where one of them would stand in view |
| | Tufts of dry grass stand elsewhere | Same dice |
| `scn_town_1_tavern` | Flames have other shapes | Our own dice |
| `scn_castle_1_interior` | The player is missing | Only the place is drawn |

<a id="checks"></a>
## Checks

| Check | Limit |
|---|---|
| 503 props and 110 entry points of five scenes against the running game | 0.1 mm in place, 0.00001 in direction |
| Sizes of all props of four more scenes against the running game | 0.0005 |
| Height of the ground at 67 entry points that the game puts on it, in two scenes | 1 mm |
| The same at 46 points of the village, where the two measurements disagree with each other | 7 cm |
| Every scene file of Native | Read to its last byte |
| A thousand soldiers in the village, on both backends | Without anisotropic filtering: mean difference 0.02 of 255, and no pixel by more than 8 |
| The same with and without occlusion culling, on each backend | No pixel differs, and fewer than half of the tested instances are drawn |
| 45 arenas and taverns one after the other on one device | No error, no message |
| The painted sun of two skies against the direction of the light in the table | 10 degrees |
| Kinds that are painted in the scene file against those that the pictures from above show, at 4,278 corners of three scenes | Where all of a corner is painted, 0.92 to 1 of it is seen |
| The ground from straight above against the original, in 20 pictures of three scenes with an even light | 1.8 of 255 on the average, and 0.8 in the arena |
| Colours that [scripts are told](script.md#scene) against pictures of the same square metre in white light, at 272 points of four places | Half of them within 10 %, four fifths within 20 % |

<a id="limits-today"></a>
## What is still being built

- [ ] Rivers and the sea. Neither the height of a river nor its shape is in a file.
- [ ] Particles that burst now and then, and those that are whole things, such as the pieces of a gourd.
- [ ] Smoke takes the light around it, and is dark at night.
- [ ] Props move, and their scripts do more than add lights and flames.
- [ ] Lamps cast shadows, and do not shine through walls.
- [ ] Clouds, rain and snow.
- [ ] Grass bends in the wind, and grows where it does in the original.
- [ ] Soldiers stand under arches and in yards. Now a box around each prop keeps them out.
