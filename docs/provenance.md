# Provenance

[README](../README.md) · [Design](design.md) · [Places](places.md) · **Provenance** · [简体中文](zh-CN/provenance.md)

The code of WSE3 is written without knowledge of how Warband or WSE2 work inside. Whoever contributes
code has to be able to say where each piece of knowledge came from.

The owner of this repository also maintains
[warband-plugin-loader](https://github.com/Fldicoahkiin/warband-plugin-loader), which works inside of
WSE2 and needs such knowledge. The two are kept apart: whoever has worked on the inside of WSE2 writes
no engine code here. They wrote documentation, build scripts and plans, and measured the running game,
for example the heights of the ground.

**Do not use, and do not contribute if you have used them for the same subject:**

- Disassembled or decompiled code of Warband, WSE or WSE2, their `.pdb` files, and memory layouts or
  addresses taken from them.
- The shader files that ship with Warband or WSE2, compiled or as source.
- Repositories and posts that pass on any of the above.

**Fine to use:**

- Game files that a player owns: archives, textures, text tables, scenes.
- The module system that TaleWorlds published.
- Public descriptions of file formats, and open source tools whose licence allows it. Name them in the
  code, and list adapted code in [THIRD_PARTY.md](../THIRD_PARTY.md).
- What the game shows on screen, and what can be measured from it.

**What goes into the repository:** no game files, shaders or texts, and no pictures made from them.
Tests read the game from a folder named by `WSE3_GAME`. A shader's name in a material is data; its
contents are not to be opened.

Say in the pull request what a file format rule, constant or formula is based on.
