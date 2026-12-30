# Provenance

[README](../README.md) · [Design](design.md) · [Places](places.md) · **Provenance** · [简体中文](zh-CN/provenance.md)

OpenWarband is written again after the rules of the original. It is not adjusted until it looks similar. Whoever contributes code has to be able to say where each rule comes from.

**Rules come from here, in this order:**

1. The files of the game that the player owns: resources, pictures, text tables, scenes, `module.ini`, `postfx.txt`, and the source of shaders that comes with the game and with modules (`postFX.fx`, `mbsrc.fx`).
2. The module system that TaleWorlds has published, and what the community has written about it, such as `header_operations expanded` by Lav.
3. Source code that circulates in public:
   - Warband Script Enhancer 4.8.5 by cmpxchg8b, carried on by K700. It describes the data of the original engine and more than four hundred operations.
   - [TerrainGen](https://github.com/Swyter/warband-terraingen) by cmpxchg8b, recovered by Swyter. It makes the terrain of the original from a terrain code.
   - [ModuleSystem++](https://github.com/Swyter/modulesystem-plus-plus) by cmpxchg8b.
4. Only what none of these say is read out of the running game with operations of scripts. Such numbers check a rule. They are not used to guess one.

**How they are used:** first the rule is understood, then code of our own is written for it. The code names its source, and [THIRD_PARTY.md](../THIRD_PARTY.md) lists it.

**What is not done:**

- WSE2 is not decompiled, and its `.pdb` is not used. It is closed, and its author has said that the source stays private. What it publishes, such as headers, explanations and the list of changes, may be used.
- No code of others is copied wholesale.
- No files, shaders or texts of the game go into the repository, and no pictures made with them. Tests read the game from the folder that `OPENWARBAND_GAME` names.

**What does not follow this page yet:**

- [ ] Players have to take height and kind of the ground from their own game. It is not made from the terrain code yet.
- [ ] The light of scenes, ground that gets brighter at a flat angle, bloom and exposure were adjusted to pictures. They are not the formulas from the source of the shaders yet.
- [ ] The figures of the examples have movements and rules for crowds of their own. People who follow the table of actions and the AI of the original are not there yet.

Say in the pull request what a file format rule, constant or formula is based on.
