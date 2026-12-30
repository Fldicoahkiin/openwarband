# Editing scenes

[README](../README.md) · [Places of the game](places.md) · **Editing scenes** · [AI interface](ai.md) · [中文](zh-CN/editing.md)

Change the scenes of a module: put props there, move and delete them, raise and paint the ground, and find what hangs in the air, lies in the ground or blocks the way. You can do it with commands in a text file, with the mouse in a window, or through an AI, and all three use the same commands. A changed scene is a `.sco` file that WSE2 opens once it is in your module.

- [A first change](#first)
- [Commands](#commands)
- [Steps and scripts](#steps)
- [Comparing two scenes](#diff)
- [Checking](#check)
- [Options of the command line](#options)
- [In the window](#window)
- [With an AI](#ai)
- [A module of your own](#module)
- [Limits](#limits)

<a id="first"></a>
## A first change

Install Rust and download the repository first, as the [README](../README.md#try) says. Where this page has `openwarband-edit`, type `cargo run --release --bin openwarband-edit --` in the repository, and the same goes for `openwarband-window`.

List what is within six metres of a place in a village:

```sh
openwarband-edit list scn_village_1 --game C:\Warband --near 159,249 --within 6
```

Each thing has a line with its number, name, place, three sides and distance. One of them is a cart, `#106 spr_cart`, at 159.40 248.76 10.05. To put three barrels in its place, write a file `barrels.txt`:

```text
step barrels instead of the cart
delete #106 spr_cart
place spr_barrel at 159 248.5 ground
place spr_barrel at 159.7 248.8 ground turned 40
place spr_barrel at 159.3 248.6 ground+1.4
place entry:40 at 162 245 ground turned -120
```

```sh
openwarband-edit run scn_village_1 barrels.txt --game C:\Warband
```

```text
barrels instead of the cart: 5 commands, 5 objects
floating: #796 spr_barrel (159.3 248.6 10.9)
    It hangs 0.385 m above what is below it. Let it down, or hang it onto something.
    move #796 spr_barrel by 0 0 -0.395
found: 1
written: scn_village_1.sco
```

The third barrel should lie on the other two and hangs above them. Add the line that it proposes to the end of the script and run it again.

The scene is written into the current folder, and the files of the module stay as they are. Put the new file into `SceneObj` of a module of your own to use it. Either all of a script is done or nothing: if a line cannot be done, the program names that line.

<a id="commands"></a>
## Commands

There is one command on each line, `//` begins a remark, and scripts are saved as UTF-8. Places are in metres, X and Y along the map and Z up. Angles are in degrees.

| Command | Does |
|---|---|
| `place spr_barrel at 10 20 ground` | Puts something on the ground. Props, items and plants are known by their names |
| `place entry:5 at 10 20 3.5` | An entry point and its number. `passage:2` is a passage and the number of its item in the menu |
| `… turned 35` | To the left. `turned 35 10 0` also tips it up and to the side |
| `… scaled 1.2` | `scaled 1 1 2` stretches it upwards. Sizes go from 0.0001 to 1000 times, and below 0 is a mirror image |
| `… var1 2 var2 3` | The two free numbers of an object, 0 if left out. `var1` of a plant says how it looks |
| `… as #900 before #12` | Its number, and the object that follows it in the file. Left out, it gets the next number and comes last |
| `move #12 to 10 20 ground+0.5` | Half a metre above the ground. `move #12 by 0 0 -0.1` goes on from where it is |
| `turn #12 to 90`, `turn #12 by 15` | Turns it to this angle, or by so much more |
| `scale #12 to 1.5`, `scale #12 by 2` | Gives it this size, or multiplies the one it has |
| `replace #12 with spr_barrel` | Something else in the same place |
| `set #12 var2 7` | Changes a free number. One that is not named stays |
| `delete #12` | Deletes it |
| `raise at 10 20 radius 8 soft 0.5 by 1.5` | Raises the ground, or lowers it if the number is below 0, by 1000 metres in all at most. `soft` is the part of the radius over which it fades out, from 0 to 1, and 0 if left out |
| `paint path along 1 2 3 4 5 6 radius 2` | Covers the ground from point to point with a kind that is named in `ground_specs.txt`. `share 128` covers it by half. Left out, it is 255 and covers it all |
| `color at 10 20 radius 8 to ff808080` | Darkens or colours the ground, as red, green and blue behind `ff` |
| `cells path 3 4 255*12 7` | Exact values for corners of the ground along X, from column 3 of row 4 on, both counted from 0. `255*12` is 255 twelve times. `heights` in metres and `colors` with eight digits are layers too, and kinds of ground go from 0 to 255 |
| `upgrade` | Brings a file of version 2 or 3 to version 4. A file of version 2 cannot hold sizes, so do this before `scaled` and `scale` |

**A number only holds while the scene is open.** Its name can follow, as in `delete #12 spr_barrel`, and then the command is refused if #12 is something else. Scripts that the program writes always have the names, so they cannot hit another object in a file that has changed.

Where the name in a file and its number in the table disagree, the name decides, as in the game. A name that the module does not have is refused, and the nearest ones are named. To put it there all the same, write its kind, which is `prop`, `item` or `plant`: `place prop:spr_later at 1 2 3`.

`raise`, `paint` and `color` take a spot with `at` or a path with `along`, and `soft`. `paint` also thins out the kinds that lie over the one that it paints.

Rooms have no terrain. There, `place` and `move` need a height as a number instead of `ground`.

Where angles cannot say exactly how something is turned, scripts from the program have `turned axes` and nine numbers: the directions of its right, its front and its upper side.

<a id="arrange"></a>
### Many at once

| Line | Does |
|---|---|
| `ring spr_barrel at 160 240 radius 8` | All around a place, one beside the other |
| `row spr_crude_fence_small along 150 230 160 235 175 235 beside 3 beside -3` | Along a road, here on both sides, 3 metres to the left and to the right. Without `beside` it is on the line itself, and the parts of a fence meet |
| `fill pine_1,tree_6 at 200 200 radius 25 every 6` | Scattered over an area. `inside` and at least three corners take the place of `at` |
| `place spr_barrel against #12 from 150 230` | With its back to #12, on the side that is seen from there. `against any` takes the nearest wall within 50 metres |

Several names have commas between them. They take turns in a ring or a row, and are chosen by chance in an area. Entry points and passages cannot be put there this way.

These can follow, in any order:

| | |
|---|---|
| `count 6`, `every 3` | How many, or the metres from one to the next. Without them, things stand side by side, by their size |
| `open 200 180 4` | Leaves a way free: in a ring or an area from its middle towards this place, and in a row at this place. The last number is how wide. It can be there several times |
| `facing in`, `out`, `along`, `200 180` | Where the front points, which is the Y axis of a thing. `in` is the middle of a ring, and the road for a row. Without this, a ring looks inwards, a row has its longer side along the road, and an area looks any way |
| `turned 90` | Is added to that |
| `vary turn 20`, `vary shift 0.5`, `vary scale 0.8 1.2` | A little different each time: up to 20 degrees to either side, up to half a metre along X and Y, and a size between the two numbers |
| `seed 2` | Other places by chance. It is 1 if left out, and the same seed gives the same ones |
| `tilted` | Leans with the ground. Without it, things stand upright, low enough that no corner hangs, and are left out where the ground is too steep for that |
| `ground-0.2`, `scaled 1.5` | For all of them |
| `level 4.5` | In a room: the floor below this height. Without it, that where the player starts |
| `crowded` | Puts them there however steep it is, whatever stands there, and whether anybody gets there or not |

Nothing is put where something stands, where somebody starts, or where nobody gets to. Bushes and grass do not count. For each place that stays free you are told why, and what is there.

Such a line is worked out when its turn comes, with the scene as the lines before it have left it. What remains are ordinary `place` commands with exact numbers, which can be compared and taken back like all others.

<a id="find"></a>
### Finding things

`find` looks through what the module has, and `list` through what is in the scene:

```sh
openwarband-edit find scn_village_1 --game C:\Warband --name fence --size 1,4
```

```text
spr_crude_fence_small  2.7x0.3x2.3
spr_crude_fence_small_b  0.2x0.2x2.3
```

Behind the name are its three sides in metres. All three are 0 for what has no mesh, such as a barrier.

<a id="steps"></a>
## Steps and scripts

`step` and a name begin commands that belong together, up to the next `step`. A step is taken back and done again as a whole, and then the file is the same to the last byte. In the [window](#window) and through an [AI](#ai) this works while the scene is up.

A scene has 50,000 objects at most. One line of `ring`, `row` or `fill` puts up to 2,000 things there, `along` and `inside` take up to 1,000 points, and a line of `cells` up to 4,096 values.

<a id="diff"></a>
## Comparing two scenes

```sh
openwarband-edit diff scn_village_1 changed.sco --game C:\Warband > changes.txt
```

```text
delete #106 spr_cart
place spr_barrel at 159 248.5 9.533999 as #794
place spr_barrel at 159.7 248.8 9.5467 turned 40 as #795
```

The answer is a script that makes the second scene out of the first one. Objects are followed by their kind and name, so one that was moved is a `move`. What no command can change is written as a remark.

In Windows PowerShell 5, `>` writes UTF-16, which `run` cannot read. Use the command prompt or PowerShell 7.

<a id="check"></a>
## Checking

```sh
openwarband-edit check scn_village_1 --file changed.sco --since before.sco --game C:\Warband
```

Every finding names the object and the place, and has the command that mends it where there is an obvious one. It goes by the meshes that are seen and by the shapes that stop people.

| | What | How it is told |
|---|---|---|
| `floating` | It touches nothing that stands on the ground, not within 10 cm, and does not float on water. Things that hold each other count together | How far it hangs above what is below it |
| `sunken` | All of it is under the ground | How far to lift it |
| `twice` | The same thing in the same place | Which one to delete |
| `stuck` | A quarter of it or more is in something else, and it would have to move by more than 20 cm to get out. Plants may stand in anything | Where to move it |
| `outside` | It lies beyond the ground, or an entry point is where the player cannot go | Where to move it |
| `unreachable` | People who start at this entry point cannot get out, and nobody gets in. What a jump of one metre crosses keeps nobody in | What is in the way |
| `blocks` | The thing that closes the way to such a point | Which entry point it cuts off |
| `unknown` | The module does not have it | The nearest names |

Scenes of the game have many things in them that look like mistakes and are meant so: a wall is built out of pieces that are in each other. With `--since` and the file from before a change, only what is new is told.

<a id="options"></a>
## Options of the command line

| Command | Does | Options of its own |
|---|---|---|
| `list SCENE` | Lists what is in a scene | `--name`, `--kind`, `--size`, `--near X,Y`, and `--within`, the metres from there, which are 20 if left out |
| `find SCENE` | Lists what the module has, with its size | `--name`, `--kind`, `--size` |
| `run SCENE SCRIPT` | Does what a script says, writes another file and tells which faults are new | `--out FILE`, which is `SCENE.sco` in the current folder if left out. `--try-out` writes nothing and only tells the faults |
| `diff SCENE OTHER` | Writes as commands what two files differ in | |
| `check SCENE` | Looks for mistakes | `--since FILE` |
| `copy MODULE NAME` | Makes a [module of your own](#module) | `--light` |

`--name` takes parts of a name with spaces between them, and all of them have to be in it. `--kind` is `prop`, `item`, `plant`, `entry` or `passage`. `--size 1,4` is the longest side in metres, at least and at most.

Every command needs `--game`, or the environment variable `OPENWARBAND_GAME`. `--module` is the module of the scene, `Native` if left out. `--file` takes this scene file instead of the one in the module. `--language en` or `zh` is for the messages, which otherwise are in the language of the system.

<a id="window"></a>
## In the window

```sh
openwarband-window examples/plugins/blockman --game C:\Warband --scene scn_village_1 --edit
```

Tab stops the game and frees the pointer. Tab again, and the game goes on in the changed scene.

| | |
|---|---|
| Right button, with W A S D, Q and E | Looks around and flies, faster with Shift |
| Left button | Takes what the pointer is on. Held down, it moves that along the ground, as high above it as before |
| Wheel | Turns it by 5 degrees, with Shift by 1 |
| Page Up, Page Down | Lifts and lowers it by 10 cm, with Shift by 2 |
| +, - | Makes it 5 % larger or smaller |
| F | Finds things of the module: type parts of the name, choose with the arrows or the wheel. Enter or the left button puts it where the pointer is |
| Ctrl D, Delete | Copies it, deletes it |
| Ctrl Z, Ctrl Y | Takes the last step back, does it again |
| Ctrl S | Saves |
| Escape | Lets go of what was taken, or closes the search |

A box shows where something goes. When the hand rests, what it did becomes a step and the scene is loaded again, which takes a moment in a large village. The title of the window has the last step and what came of it.

Without a name behind `--edit`, the scene is saved beside the [key file for AI](ai.md#connect), for example as `edits/scenes/Native/scn_village_1.sco`. The next start goes on with it, and the module stays as it was. With `--edit MyModule` it is saved into [a module of your own](#module). The folder of the plugins has to stand before `--edit`.

With `--agent editor`, an AI can work on the scene at the same time. Both share the list of steps, so Ctrl Z also takes back what the AI did last.

<a id="ai"></a>
## With an AI

```sh
openwarband-window examples/plugins/blockman --game C:\Warband --scene scn_village_1 --agent editor
```

This lets an AI change the scene as well as play in it. How it connects is written in [AI interface](ai.md#connect). It gets three more tools:

| | |
|---|---|
| [`find`](ai-tools.md#find) | What stands in the scene, or what the module has, by name, kind, size and place. With `picture`, a sheet with a small picture of each |
| [`edit`](ai-tools.md#edit) | Runs a script of the [commands](#commands) above, or only tells what would come of it. Undoes, does again, checks, lists all changes and saves |
| [`view`](ai-tools.md#view) | A picture from any place, or a plan from above. Both can have the numbers of the objects on them, and both can show the scene before and after the last step beside each other |

`edit` answers with the faults that are new and with everything that found no room, so an AI can put them right at once. The game goes on in the changed scene: the character walks between the tents that have just been put up.

`save` writes the scene where Ctrl S in the window does, as `--edit` says.

<a id="module"></a>
## A module of your own

Nothing is written into the modules that come with the game: `Native`, `Napoleonic Wars`, `Viking Conquest` and `Ogniem i Mieczem`. Make a copy of your own first:

```sh
openwarband-edit copy Native MyModule --game C:\Warband
```

```text
Native: 704 files, 76 MB
10 %
...
made C:\Warband\Modules\MyModule
```

WSE2 1.1.5.9 starts such a module and plays in its changed scenes. Without a new name, only the size is told. A folder that is there already is not written over. `--light` copies only what this engine reads, without languages and sounds, and the game itself does not start such a module.

`--edit MyModule` takes the scene from that module and writes it back there:

```sh
openwarband-window examples/plugins/blockman --game C:\Warband --scene scn_village_1 --agent editor --edit MyModule
```

Only the person who starts the program chooses the module. An AI cannot take another one, and writes nothing but this scene in the folder `SceneObj`.

Each time a scene is saved, the file from before stays beside it with `.old` at the end of its name. The first time, the original also stays as `scn_village_1.sco.original`. To have it back, delete `scn_village_1.sco` and take `.original` off the other name.

<a id="limits"></a>
## Limits

What was not changed is written as it was, byte for byte. A file that could not be written as it was is not opened, so nothing in it is lost.

These cannot be changed:

- Where soldiers walk. The mesh for that stays as it was. After moving walls and houses, make a new one in the editor of the game.
- The code of the terrain. Commands change the `.sco` and not `scenes.txt`, and `raise` adds to the ground that comes from the code.
- The ground of a scene whose code got another size later. What is painted in its file belongs to the old size. Save it once in the editor of the game first. 23 scenes of Native are like this, and their objects can be changed.
- Files of version 1. They do not say what their objects are.
