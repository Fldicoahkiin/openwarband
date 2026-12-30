# Picture

[README](../README.md) · [Design](design.md) · [Roadmap](roadmap.md) · **Picture** · [Models, animation and effects](content.md) · [Effects](effects.md) · [中文](zh-CN/rendering.md)

The picture first has to match the original. Enhancements come after that and are off by default. [Design](design.md#effects) lists the effects that work today and what they cost, and [Places](places.md#compared-with-the-original) lists where the picture still differs from the original.

<a id="original"></a>
## Matching the original

Most of how the original computes its picture is written down in shader source, data tables and the published terrain algorithm. The shader source, `mbsrc.fx` and `postFX.fx`, comes with Viking Conquest; [Provenance](provenance.md#sources) lists the rest. Each part is written from those, then checked against the original's picture of the same scene, from the same camera, at the same hour.

| | Written from | When it is done |
|---|---|---|
| [ ] Outdoor terrain | The terrain code of the scene, and the algorithm in TerrainGen | Height, kinds and colours of the [ground](places.md#ground) are those of the original, and scenes with `random` in their name get new ground on every visit |
| [ ] Materials | `mbsrc.fx` | Walls, armour, skin, hair and grass have the brightness and colour of the original in the same light. Materials of modules need no change |
| [ ] Post-processing | `postFX.fx` | The module's `postfx.txt` sets exposure, bloom and tone, and the picture follows a change to the file |
| [ ] Fog | `mbsrc.fx`, `skyboxes.txt` | Its colour and density are those of the original, and `set_fog_distance` works |
| [ ] Water | `mbsrc.fx`, the terrain code, the water level in `scenes.txt` | Every scene that has a river or the sea in the original has water, and people can wade in |
| [ ] Grass and trees | `flora_kinds.txt`, the terrain code | Every tuft and every tree stands where the original has it, and grass bends in the wind |

<a id="authors"></a>
## Using your own picture

You can already change the colour, glow and shape of a material with a few lines of WGSL, see [Surfaces](surfaces.md). There are three ways to go about it, from filling in parameters to writing whole shaders, and [Shaders](content.md#shaders) says what each is good for.

- Every step of the picture has a name. A [visual pack](visuals.md) can switch one off, put its own shader in its place, or add a step between two others, and it can bring presets.
- [ ] Each scene has one set of picture settings: hour, weather, exposure, tone and fog. They can change with time and events, and people and AI can tune them while playing.
- [ ] Depth, normals, lights, shadows and the time each step takes can be shown on their own, so you can tell which step is wrong.

<a id="enhanced"></a>
## Enhanced picture

These go beyond the picture of the original and are off by default. Each can be switched on by itself, or you pick a level for your graphics card. They work with the original's materials and lights as they are, and look better with materials written for them.

| Effect | What you see | On Direct3D 11 |
|---|---|---|
| Ambient occlusion | Corners and creases are darker. In a scene: `"effects": {"ambient_occlusion": {"radius": 0.6, "strength": 1}}` | The same |
| [ ] Many lights | Every window and torch in a street gives light. The goal is 200 lights in under 3 ms on an RX 6500 XT | The same |
| [Shadows from lamps](visuals.md#lamps) | Someone beside a fire bowl casts a moving shadow on the wall, and fires without a lamp light what is around them | The same |
| [ ] Skin, hair, cloth and coated metal | Ears glow red, hair has two highlights, and silk looks different from velvet | The same |
| [ ] Faces | Faces can be shaped and show expressions, and lips match the speech. A plugin supplies the lip shapes, using the 40 in [ACWR-LipSync](https://github.com/SuWanyi1861/English-mouth-shapes-) by SuWanyi1861 (夜幕) | The same |
| [ ] Toon style | Shade ramps, outlines and sphere maps of MMD models look as they do in MMD | The same |
| [ ] Ground fog and shafts of light | Morning fog lies on the ground, and light slants in through a window | The same |
| [ ] Wet ground, snow and blood | Stone shines after rain and snow settles on whatever faces up, with no change to the textures | The same |
| [ ] Distant scenery | The engine generates what is far away | The same |
| [ ] Indirect light | Sunlight on the floor lights up the wall | Precomputed light probes, which do not follow doors and windows |
| [ ] Reflections | Armour and water mirror their surroundings | Only what is visible in the picture |
| [ ] Upscaling and frame generation | The picture is drawn at a lower resolution and scaled up to nearly full sharpness | Upscaling only |
| [ ] Ray tracing | Distant shadows have soft edges, and mirrors show things outside the picture | None; shadows from lamps, indirect light and reflections as above |
| [ ] Mesh shaders | Models with millions of triangles go straight into a scene, with no visible switching as you move | None; prepared levels of detail |
| [ ] Path tracing | The best quality, for screenshots and recorded video, and a reference for checking the other effects | None |

<a id="apis"></a>
## Vulkan and Direct3D 11

Both are here to stay and share one set of shaders. Every effect that Direct3D 11 can do is in both, and [tests compare their pictures](design.md#checking-the-pictures). For the others, it uses what the table above says. Direct3D 11 is there for Windows computers whose drivers do not reach Vulkan 1.3.
