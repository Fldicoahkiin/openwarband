# Provenance

[README](../README.md) · [Design](design.md) · [Places](places.md) · **Provenance** · [简体中文](zh-CN/provenance.md)

OpenWarband is written anew from the rules of the original, and whoever contributes code has to be able to say where each rule comes from.

**Where the original and WSE2 behave differently, WSE2 1.1.5.9 decides.**

<a id="sources"></a>
## Where rules come from

Look in this order:

1. Your own game files: resources, textures, text tables, scenes, `module.ini`, `postfx.txt`, and the shader source. `mbsrc.fx` covers materials, water and fog and is in the folder of Viking Conquest. `postFX.fx` covers exposure, bloom and tone and comes with both Viking Conquest and Napoleonic Wars.
2. The module system that TaleWorlds published, and what the community has written about it. For what each operation does and where it can trip you up, read `header_operations expanded` by Lav.
3. Source code that its authors have published:
   - [Warband Script Enhancer](https://github.com/Ruslan-700/WSE) 4.8.5 by cmpxchg8b, carried on by K700, for the data structures of the original engine and more than four hundred operations.
   - [TerrainGen](https://github.com/Swyter/warband-terraingen) by cmpxchg8b, recovered by Swyter. It generates the same terrain as the original from a terrain code.
   - [ModuleSystem++](https://github.com/Swyter/modulesystem-plus-plus) by cmpxchg8b, a compiler for the module system.
4. Descriptions of the program of Warband 1.174. Rules that no file contains, such as those for damage, speed and the camera, are read from the program itself. Whoever reads it writes the rule down in their own words: when it applies, what goes in, the formula, its limits and exceptions. Whoever writes the engine works from that description and does not see the code.
5. The running game, to check a rule or to fill what is still missing. Read values out with script operations, not from pictures. [Measured numbers](measurements.md) has what has been measured so far.

For the operations that WSE2 adds, read the documentation and headers that [WSE2](https://github.com/Ruslan-700/WSE2-Releases) publishes. What they leave out is measured in the running WSE2.

<a id="use"></a>
## How to use them

Understand the rule first, then write your own code for it. Do not copy whole passages. Say in the code which source the rule comes from, and add it to [THIRD_PARTY.md](../THIRD_PARTY.md).

<a id="limits"></a>
## What cannot be used

- Code of the game itself, decompiled or leaked, in the repository, in issues or in pull requests.
- WSE and WSE2 beyond what their authors publish. They are not decompiled, and the `.pdb` of WSE2 is not used. Published source, documentation, headers and changelogs are fine.
- Files, shaders and texts of the game do not go into the repository, and neither do pictures made with them. Tests read the game from the folder that `OPENWARBAND_GAME` names.
