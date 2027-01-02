# Provenance

[README](../README.md) · [Design](design.md) · [Places](places.md) · **Provenance** · [简体中文](zh-CN/provenance.md)

OpenWarband is written anew from the rules of the original, and whoever contributes code has to be able to say where each rule comes from.

**Where the original and WSE2 behave differently, WSE2 1.1.5.9 decides.** These operations follow the original, since modules count on what it does:

| Operation | What it does here |
|---|---|
| `entering_town` (36) | Holds while the party of the player is on its way to the town and all but there, or has just come to it. In WSE2 it holds while the party is still far away. |
| `set_quest_progression` (1285) | Sets how much of the quest is done. WSE2 writes the number into the flags of the quest. |
| `team_get_hold_fire_order`, `team_get_movement_order`, `team_get_riding_order`, `team_get_weapon_usage_order` (1784–1787) | A division above 8, such as `grc_everyone`, asks for division 0. WSE2 asks for division 8, which mostly has nobody in it. |
| `team_get_gap_distance` (1828) | Gives the gap in steps from 1 to 6, which is 4 at the beginning. WSE2 gives the rank of the last soldier. |

The party of the player eats as in the original as well, and WSE2 knows neither hunger nor a place for food. So soldiers come into a battle weaker when the hunger is above 0.5: with 1.5 minus the hunger of their health. Modules with `disable_food_slot = 1` in `module.ini`, such as Native, see no difference.

<a id="sources"></a>
## Where rules come from

Look in this order:

1. Your own game files: resources, textures, text tables, scenes, `module.ini`, `postfx.txt`, and the shader source. `mbsrc.fx` covers materials, water and fog and is in the folder of Viking Conquest. `postFX.fx` covers exposure, bloom and tone and comes with both Viking Conquest and Napoleonic Wars.
2. The module system that TaleWorlds published, and what the community has written about it. For what each operation does and where it can trip you up, read `header_operations expanded` by Lav.
3. Source code that its authors have published:
   - [Warband Script Enhancer](https://github.com/Ruslan-700/WSE) 4.8.5 by cmpxchg8b, carried on by K700, for the data structures of the original engine and more than four hundred operations.
   - [TerrainGen](https://github.com/Swyter/warband-terraingen) by cmpxchg8b, recovered by Swyter. It generates the same terrain as the original from a terrain code.
   - [ModuleSystem++](https://github.com/Swyter/modulesystem-plus-plus) by cmpxchg8b, a compiler for the module system.
4. Descriptions of the programs of Warband 1.174 and WSE2 1.1.5.9. Rules that no file contains, such as those for damage, speed and the camera, are read from the programs themselves. Whoever reads it writes the rule down in their own words: when it applies, what goes in, the formula, its limits and exceptions. Whoever writes the engine works from that description and does not see the code.
5. The running game, to check a rule or to fill what is still missing. Read values out with script operations, not from pictures. [Measured numbers](measurements.md) has what has been measured so far.

For the operations that WSE2 adds, read the documentation and headers that [WSE2](https://github.com/Ruslan-700/WSE2-Releases) publishes. What they leave out or get wrong is described from the program of WSE2 in the same way.

<a id="use"></a>
## How to use them

Understand the rule first, then write your own code for it. Do not copy whole passages. Say in the code which source the rule comes from, and add it to [THIRD_PARTY.md](../THIRD_PARTY.md).

[`tools/origins.tsv`](../tools/origins.tsv) says for each number in the code where it comes from: a file of the game, a part of the descriptions of the program, published source, or a choice of this engine where the original has nothing like it. Those that begin with `open` have not been compared with the original yet, and their number only gets lower. `python3 tools/docs.py` stops at a number that is not there. The top of [`tools/origins.py`](../tools/origins.py) says how to add one.

<a id="limits"></a>
## What cannot be used

- Code of the game or of WSE2, decompiled or leaked, in the repository, in issues or in pull requests. Source, documentation, headers and changelogs that the authors publish are fine.
- Files, shaders and texts of the game do not go into the repository, and neither do pictures made with them. Tests read the game from the folder that `OPENWARBAND_GAME` names.
