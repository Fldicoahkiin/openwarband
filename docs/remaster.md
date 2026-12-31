# Models and textures in place of the original's

[README](../README.md) · [Places](places.md) · [Visual packs](visuals.md) · [Reading models](model.md) · **Remasters** · [中文](zh-CN/remaster.md)

A remaster is a folder with new models and textures for things that the game already has. Each file has the name of what it stands in for. Whatever it has no file for stays as it is, and people walk and bump into everything as before.

- [Using one](#use)
- [A barrel, step by step](#first)
- [Models](#meshes)
- [What people wear and carry](#worn)
- [Icons on the campaign map](#icons)
- [Materials](#materials)
- [Old materials and textures](#replace)
- [Several at once](#order)
- [Memory](#memory)
- [Getting it ready for players](#pack)
- [When something is wrong](#mistakes)
- [Limits](#limits)

<a id="use"></a>
## Using one

A remaster is a plugin that may have nothing but a folder `remaster`. Put it among your plugins, under a name of its own:

```text
plugins/
  my-remaster/
    remaster/
      meshes/barrel.glb
      materials/old_planks/color.webp
```

It can be switched off and moved up or down in [`plugins.txt`](script.md#folder) as any other plugin. For a look at it without installing it, name its folder:

```sh
cargo run --release --bin openwarband-window -- --game "C:/Games/MountBlade Warband" --scene scn_village_1 --remaster my-remaster
cargo run --release -- place scn_village_1 --game "C:/Games/MountBlade Warband" --remaster my-remaster --out village.png
```

The second command draws one picture and prints what comes from which remaster, under `loaded` and `remaster`. `--set remaster.on=off` draws the original. When you save a file while the window is open, the scene is loaded again and the game goes on in it.

<a id="first"></a>
## A barrel, step by step

1. **Find the name.** The barrels of Native are the mesh `barrel`. The [lists of OpenWarband Remaster](https://github.com/Fldicoahkiin/openwarband-remaster/tree/main/lists) have the names of all props with their sizes.
2. **Model it.** Blender, 1 unit is 1 metre, the front is -Y and Z is up. Keep the origin and the size of the original. Call the object `barrel`.
3. **Add coarser versions** as further objects, `barrel.lod1` and `barrel.lod2`, each with about a third of the triangles of the one before.
4. **Name the material** `materials/old_planks`. That is all the model says about it.
5. **Export** as glTF 2.0, format GLB, with normals and UVs and without images, to `my-remaster/remaster/meshes/barrel.glb`.
6. **Paint the material.** Put `color.webp`, `normal.webp` and `orm.webp` into `my-remaster/remaster/materials/old_planks/`.
7. **Check it:**

```sh
cargo run --release -- remaster check my-remaster --game "C:/Games/MountBlade Warband"
```

This reads every file, compares the size with the original and lists what is wrong. Without `--game` it leaves out the comparison.

<a id="meshes"></a>
## Models

`meshes/<name>.glb` stands in for the mesh of that name with all its parts and all its levels of detail, wherever the game puts it up: as a prop, as an item that somebody has or that lies in a scene, as a horse, as a plant, as an icon on the campaign map, or as the room itself. Capital letters make no difference.

| | |
|---|---|
| Axes | As glTF has them: Y is up and the front is +Z. Blender's export does that by itself |
| Unit | Metres |
| Levels | Objects named `<name>`, `<name>.lod1` up to `<name>.lod4`. Coarser ones are used where the thing looks smaller. Only the first has to be there, but without the others a distant barrel costs as much as a near one |
| UVs | The first set. The V axis points down the image, as in glTF |
| Tangents | Worked out from the UVs if the file has none |
| Compression | `EXT_meshopt_compression` and `KHR_draco_mesh_compression` are read |
| Materials | Only their names count, and whether both sides are seen |

Skeletons, animations and vertex colours are not used. What stops people stays that of the original, so keep the outline where they walk or lean.

<a id="worn"></a>
## What people wear and carry

The name is that of the item's mesh. In `item_kinds1.txt` it comes right after the number of meshes: in ` itm_tutorial_spear Spear Spear 1  spear 0` it is `spear`. Boots and gloves whose name ends in `L` have a second mesh that ends in `R`, and each needs its own file. Something that is thrown may have another mesh while it flies, and a sword or a bundle of arrows has one more for its sheath or quiver.

You do not tie anything to bones. Put the new armour where the original is, with the arms in the same pose, and the engine lets each of its points follow the bones that the nearest point of the original follows. In the same way it takes over the shape for women and the closed hand. So sleeves, skirts and straps have to lie close to where the original has them.

Some items have a coat of arms painted on them. Where that belongs on yours, give the surface the name of the original's material, without `materials/` before it. `remaster check` prints these names as `original_materials`. All other surfaces keep your materials.

- [ ] Faces, hair and beards cannot be remade

<a id="icons"></a>
## Icons on the campaign map

They go by the names of the meshes in `map_icons.txt`, such as `player` or `castle_a`. If the original walks or turns, yours goes along with it, in the same way as clothes do. All icons that move have room for 2 million points together, counted in each of their frames. One that does not fit any more stands still, and the console says so.

<a id="materials"></a>
## Materials

`materials/<name>/` holds the pictures of a material. Models refer to it as `materials/<name>`, and any number of them can share it.

| File | Content |
|---|---|
| `color` | Has to be there. sRGB, without light or shadow in it. Where alpha is less than a half there is a hole |
| `normal` | Slopes in tangent space, with green pointing up |
| `orm` | Red is the share of ambient light that arrives, green how rough the surface is, blue 1 for metal and 0 for everything else |
| `emission` | Light that the surface gives off |

Each is a WebP, PNG or KTX2 file. If there are several, KTX2 counts before WebP, and WebP before PNG. Without `orm`, a surface is fairly rough and no metal.

A new object is lit by the rules of the one that it stands in for, so with the same colour it is as bright as what stands next to it. Highlights and reflections are added on top, by its roughness and metal. The original gives some walls the light of a single lamp, and their replacements get the same.

- [ ] `height` is not used

<a id="replace"></a>
## Old materials and textures

Most objects will not be remade for a long time. Two ways change how they look until then.

**A material for a material.** `replace.lua` says which of your materials stands in for which one of the game:

```lua
return {
	["planks"] = { material = "old_planks", metres = 2.0 },
	["planks_1"] = "old_planks",
}
```

`metres` is how much one repeat of its pictures covers, from 0.01 to 100. The engine stretches the UVs of each object so that this holds on average over its surface. With the name alone the UVs stay as they are, which is right for pictures that are laid out like the original ones.

It applies to props and rooms. Where something could be seen through the original, the original's rules for that stay. What people wear and carry keeps its own materials.

**A picture for a picture.** `textures/<name>.webp`, without `.dds` in the name, stands in for a texture of the game wherever it is used, on clothes and weapons too. All rules of the original stay, so its channels need the same meaning as in the original. Normal maps are the exception: write them with green pointing up like all others here, and the engine turns them into what the original's rules read.

<a id="order"></a>
## Several at once

If two remasters have something for the same name, the one whose plugin is called later wins, and folders named with `--remaster` win over plugins. This goes for each name by itself. A model finds its materials in all of them, so a small one can use the materials of a large one or put its own in their place.

<a id="memory"></a>
## Memory

| Parameter | |
|---|---|
| [`remaster.on`](parameters.md) | Whether remasters are used at all |
| [`remaster.texture_size`](parameters.md) | The longest side of a texture in pixels, 2048 at first |
| [`remaster.memory`](parameters.md) | Megabytes for all their textures in one scene, 1024 at first |

If the textures of a scene need more than that, the largest ones are halved until they fit. The log says how many. A pixel takes four bytes from WebP and PNG, and one byte from the compressed files of the [next section](#pack). A KTX2 file of your own should have all smaller sizes in it, because one without them has to be unpacked to make it smaller, and takes four bytes then too.

<a id="pack"></a>
## Getting it ready for players

```sh
cargo run --release -- remaster pack my-remaster packed --size 2048
```

This writes the remaster anew into the empty folder `packed`: all pictures as KTX2 in BC7, and normal maps in BC5, with no side longer than `--size`, which is 1024, 2048 or 4096. They load in half the time and take a quarter of the memory. Models, `replace.lua` and text files such as credits go along as they are. Both sides of every picture have to be multiples of four.

<a id="mistakes"></a>
## When something is wrong

A file that cannot be read, a model without its object, or a material without `color` never stops the game. What depends on it stays as in the original, everything else is used, and a line in the log names the file and the reason. `remaster check` finds all of them at once.

<a id="limits"></a>
## Limits

| | |
|---|---|
| A model | 256 MB, 1 GB unpacked, and in each level 4 million triangles and 256 materials |
| A picture | 256 MB, 4096 pixels on each side |
| A folder | 20,000 files |
| Links | The folder of the plugin may be a link to somewhere else. Links inside of it are not followed |

- [ ] Trees and grass from a remaster are lit like props, and not from all sides like those of the original
