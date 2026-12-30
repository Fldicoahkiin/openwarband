# Provenance

[README](../README.md) · [Design](design.md) · [Places](places.md) · **Provenance** · [简体中文](zh-CN/provenance.md)

OpenWarband is based on the sources below. Whoever contributes code has to be able to say where each piece
of knowledge came from.

**Do not use in contributions:**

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
Tests read the game from a folder named by `OPENWARBAND_GAME`. A shader's name in a material is data; its
contents are not to be opened.

**Numbers that were measured.** The light of places comes from pictures of the running game that were
taken for it. The curve for the brightness of the ground by the angle of view is a fit to eight of
them. [Places](places.md#ground) has the numbers of each picture next to the curve. Shaders of that
kind are common, and none was looked at for it. The distances of letters and
lines, the line ends and the order of parts of [screens](screens.md#rules) were read from pictures of the
running original too, with a presentation that was written for it.

Say in the pull request what a file format rule, constant or formula is based on.
