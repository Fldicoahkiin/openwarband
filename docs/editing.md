# Editing scenes

[README](../README.md) · [Places of the game](places.md) · **Editing scenes** · [AI interface](ai.md) · [中文](zh-CN/editing.md)

People and AI change the scenes of a module with the same commands. A command is a line of text, so what was done can be read, kept in version control and done again. The scene is written as the `.sco` file that the game reads.

- [A first change](#first)
- [Commands](#commands)
- [Steps, undoing and scripts](#steps)
- [What two scenes differ in](#diff)
- [Mistakes that are found](#check)
- [In the window](#window)
- [With an AI](#ai)
- [In a module of your own](#module)
- [Files](#files)
- [What cannot be changed](#limits)
- [Why it is made this way](#decisions)

<a id="first"></a>
## A first change

`openwarband-edit` works on a copy. The files of the module stay as they are. This lists what is within six metres of a place:

```sh
openwarband-edit list scn_village_1 --game C:\Warband --grounds heights --near 159,249 --within 6
```

```text
#58 bushes08_a  164.02 249.16 9.43  5.0 m
#106 spr_cart  159.40 248.76 10.05  0.5 m
#139 small_rock  154.43 250.27 9.62  4.7 m
```

`#106` names this cart while the scene is being changed. Write a file `barrels.txt`:

```text
step barrels instead of the cart
delete #106 spr_cart
place spr_barrel at 159 248.5 ground
place spr_barrel at 159.7 248.8 ground turned 40
place spr_barrel at 159.3 248.6 ground+1.4
place entry:40 at 162 245 ground turned -120
```

```sh
openwarband-edit run scn_village_1 barrels.txt --game C:\Warband --grounds heights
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

Either all of a script is done or, if one line cannot be done, nothing, and the program names that line. The scene is written into the folder that it was started in. Put the file into `SceneObj` of a module of your own.

`--grounds` names a folder with the heights of the grounds, see [places](places.md#ground). Without it, write heights as numbers instead of `ground`.

<a id="commands"></a>
## Commands

Places are in metres, X and Y along the map and Z up. Angles are in degrees. `//` begins a remark.

| Command | Does |
|---|---|
| `place spr_barrel at 10 20 ground` | Puts something there. Props, items and plants are known by their names |
| `place entry:5 at 10 20 3.5` | An entry point and its number. `passage:2` is a passage and the number of its item in the menu |
| `… turned 35` | To the left. `turned 35 10 0` also tips it up and to the side |
| `… scaled 1.2` | `scaled 1 1 2` stretches it upwards |
| `… var1 2 var2 3` | The two free numbers of an object. `var1` of a plant says how it looks |
| `move #12 to 10 20 ground+0.5` | Half a metre above the ground. `move #12 by 0 0 -0.1` goes on from where it is |
| `turn #12 to 90`, `turn #12 by 15` | |
| `scale #12 to 1.5`, `scale #12 by 2` | |
| `replace #12 with spr_barrel` | Something else in the same place |
| `set #12 var2 7` | |
| `delete #12` | |
| `raise at 10 20 radius 8 soft 0.5 by 1.5` | Raises the ground. `soft` is the part of the radius over which it fades out. Below 0 it goes down |
| `paint path along 1 2 3 4 5 6 radius 2` | Covers the ground from point to point. `share 128` covers it by half |
| `color at 10 20 radius 8 to ff808080` | Darkens or colours the ground, as red, green and blue behind `ff` |
| `cells path 3 4 255*12 7` | Exact values for corners of the ground, from column 3 of row 4 on. `heights` and `colors` are layers too |
| `upgrade` | Brings a file of version 2 or 3 to version 4, which has a scale for each object |

After a number, the name can follow: `delete #12 spr_barrel`. If #12 is something else, the command is refused. Scripts that are written by the program always have the names, so that they cannot hit another object in a file that has changed.

<a id="arrange"></a>
### Many at once

Such a line is worked out where it stands in the script. What is done and kept are ordinary `place` commands with exact numbers, so it can be read, compared and taken back like everything else.

| Line | Does |
|---|---|
| `ring spr_barrel at 160 240 radius 8` | All around a place, one beside the other. `count 6` or `every 3` sets how many, or the metres from one to the next |
| `row spr_crude_fence_small along 150 230 160 235 175 235 beside 3 beside -3` | Along a road, here on both sides, 3 metres to the left and to the right. Without `count` or `every`, the parts of a fence meet |
| `fill pine_1,tree_6 at 200 200 radius 25 every 6` | An area with things by chance. `inside` and the corners of an area take the place of `at` |
| `place spr_barrel against #12 from 150 230` | With its back to #12, on the side that is seen from there. `against any` takes the wall that is nearest |

These can follow, in any order:

| | |
|---|---|
| `open 200 180 4` | Leaves a way free: in a ring or an area from its middle towards this place, and in a row at this place. The last number is how wide |
| `facing in`, `out`, `along`, `200 180` | Where the front points, which is the Y axis of a thing. In a ring it is `in` without this. `turned 90` is added |
| `vary turn 20`, `vary shift 0.5`, `vary scale 0.8 1.2` | A little different each time |
| `seed 2` | Other places by chance. The same seed gives the same ones |
| `tilted` | Leans with the ground. Without it, things stand upright, low enough that no corner hangs, and are left out where the ground is too steep for that |
| `ground-0.2`, `scaled 1.5` | For all of them |
| `level 4.5` | In a room: the floor below this height. Without it, that where the player starts |
| `crowded` | Also where something stands already |

Nothing is put where something stands, where somebody starts, or where nobody gets to. Each place that stays free is told, with what is there. Bushes and grass give way.

A name that the module does not have is refused, and the nearest ones are named. To put it there all the same, write its kind: `place prop:spr_later at 1 2 3`.

<a id="find"></a>
### Finding things

```sh
openwarband-edit find scn_village_1 --game C:\Warband --name fence --size 1,4
```

```text
spr_crude_fence_small  2.7x0.3x2.3
spr_crude_fence_small_b  0.2x0.2x2.3
```

This is what the module has, with its three sides in metres. `--name` takes several parts of a name, `--kind` one of prop, item and plant, and `--size` the longest side at least and at most. `openwarband-edit list` takes the same for what is in the scene, and `--near`.

Through the [AI interface](#ai), small pictures of what was found come with it.

<a id="steps"></a>
## Steps, undoing and scripts

`step` begins commands that belong together. A step is taken back as a whole and can be done again, and then the file is the same to the last byte.

In the [window](#window) and through the [AI interface](#ai), the last steps can be taken back and done again while the scene is up.

<a id="diff"></a>
## What two scenes differ in

```sh
openwarband-edit diff scn_village_1 changed.sco --game C:\Warband > changes.txt
```

```text
delete #106 spr_cart
place spr_barrel at 159 248.5 9.533999 as #794
place spr_barrel at 159.7 248.8 9.5467 turned 40 as #795
```

The answer is a script that makes the second scene out of the first one. Objects are followed by their kind and name, so one that was moved is a `move`, and not one that is gone and another that is new. What no command can change is written as a remark.

<a id="check"></a>
## Mistakes that are found

```sh
openwarband-edit check scn_village_1 --file changed.sco --since before.sco --game C:\Warband --grounds heights
```

| | What | How it is told |
|---|---|---|
| `floating` | It touches nothing that stands on the ground, not within 10 cm. Things that hold each other count together | How far it hangs above what is below it |
| `sunken` | All of it is under the ground | How far to lift it |
| `twice` | The same thing in the same place | |
| `stuck` | A quarter of it or more is in something else, and it would have to move by more than 20 cm to get out. Plants may stand in anything | Where to move it |
| `outside` | It lies beyond the ground, or an entry point is where the player cannot go | |
| `unreachable` | People who start there cannot get out, and nobody gets in. What a jump of one metre crosses keeps nobody in | |
| `blocks` | The thing that closes the way to such a point | |
| `unknown` | The module does not have it | The nearest names |

Every finding names the object and the place, and has the command that mends it where there is an obvious one. Scenes of the game have many things in them that look like mistakes and are meant so: a wall is built out of pieces that are in each other. `--since` tells only what is new.

<a id="window"></a>
## In the window

```sh
openwarband-window plugins/blockman --game C:\Warband --scene scn_village_1 --grounds heights --edit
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

A box shows where something goes, and the scene follows when the hand rests. It is loaded again for that: in a tavern nobody notices, in a large village it takes half a second. The title of the window has the last step and what came of it.

Without a name behind `--edit`, the module stays as it was, and the scene is saved into the folder `edits` beside the [key file](ai.md#connect). With `--edit MyModule` it is saved into [a module of your own](#module).

An AI with `--agent editor` can work on the scene at the same time. Both change the same one and share the list of steps, so Ctrl Z also takes back what the AI did last.

<a id="ai"></a>
## With an AI

```sh
openwarband-window plugins/blockman --game C:\Warband --scene scn_village_1 --grounds heights --agent editor
```

This lets an AI change the scene as well as play in it. How it connects is written in [AI interface](ai.md#connect). It gets three more tools:

| | |
|---|---|
| [`find`](ai-tools.md#find) | What stands in the scene, or what the module has, by name, kind, size and place. With `picture`, a sheet with a small picture of each |
| [`edit`](ai-tools.md#edit) | Runs a script of the [commands](#commands) above, or only tells what would come of it. Undoes, does again, checks, lists all changes and saves |
| [`view`](ai-tools.md#view) | A picture from any place, or a plan from above. Both can have the numbers of the objects on them, and both can show the scene before and after the last step beside each other |

`edit` answers with the faults that are new since the change, so an AI can put them right at once, and with everything that found no room. The game goes on in the changed scene: the character walks between the tents that have just been put up.

The module stays as it was. `save` writes the scene into the folder `edits` beside the key file, and the next start goes on with it.

<a id="module"></a>
## In a module of your own

Nothing is written into the modules that come with the game. Make one of your own first:

```sh
openwarband-edit copy Native MyModule --game C:\Warband
```

```text
Native: 704 files, 76 MB
10 %
...
made C:\Warband\Modules\MyModule
```

WSE2 1.1.5.9 starts such a module and plays in its changed scenes. Without a new name, only the size is told. `--light` copies only what this engine reads, without languages and sounds; the game itself does not start such a module.

`--edit MyModule` takes the scene from that module and writes it back there:

```sh
openwarband-window plugins/blockman --game C:\Warband --scene scn_village_1 --grounds heights --agent editor --edit MyModule
```

Only the person who starts the program chooses the module. An AI cannot take another one, and writes nothing but this scene in the folder `SceneObj`.

The first time a scene is written, its file from before stays beside it as `scn_village_1.sco.original`. To have it back, delete `scn_village_1.sco` and take `.original` off the other name.

<a id="files"></a>
## Files

- What was not changed is written as it was, byte for byte, also what nobody knows the meaning of.
- A file is written beside its place, read again and compared, and then put there in one go. If the power fails, the file is either the old one or the new one.
- The file from before stays beside it with `.old` at the end of its name. In [a module of your own](#module), the very first one stays as well.
- A file that could not be written as it was is not opened, so nothing in it is lost.
- WSE2 1.1.5.9 opens what is written. In four changed scenes, one of them brought up from version 2, it has shown every object by the right name in the right place, turn and size. Raised and lowered ground was within 0.8 mm of the heights before and what the file adds, and painted ground was where it belongs.

<a id="limits"></a>
## What cannot be changed

- **Where soldiers walk.** The mesh for that stays as it was. The game makes a new one in its own editor. Its meaning is not described anywhere, and a wrong one would send soldiers through walls.
- **The ground that comes from the code in `scenes.txt`.** Commands raise and paint it, and the file has only what was added. Another code gives another ground, and that is made by the game.
- **The ground of files whose code was changed afterwards.** What was painted there belongs to a ground of another size. 23 scenes of Native are like this. Their objects can be changed.
- **Files of version 1.** They do not say what their objects are.

<a id="decisions"></a>
## Why it is made this way

| Question | Taken | Not taken |
|---|---|---|
| What a change is | A command with a meaning, such as `move` | The new file: nobody can read what was done. Changes to numbers: they hit the wrong object after the next change |
| How objects are named | A number that holds while the scene is open, and the name to be sure | The position in the file: it moves when something before it is deleted. A mark in the file: the game has no place for one |
| Name or number of the table | The name decides. The running game goes by it: in 180 objects of five scenes the two disagree, and the name was right every time | The number: tables get new lines in the middle, and old files have the old numbers |
| Undoing | Every step keeps what was there before | Doing everything again from the start: slow, and what comes from rounding would add up |
| Checks | What is seen and what stops people, from the files of the module | A list of names that may float: every module has other ones |
