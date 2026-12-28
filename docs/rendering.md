# Where the picture goes

[README](../README.md) · [Design](design.md) · [Roadmap](roadmap.md) · **Picture** · [Models, animation and effects](content.md) · [Effects](effects.md) · [中文](zh-CN/rendering.md)

What the picture still gets, in which order, and when each part counts as done. The effects that exist, and what they cost, are in [Design](design.md).

- [Principles](#principles)
- [Order](#order)
- [What authors control](#authors)
- [Why in this order](#choices)

<a id="principles"></a>
## Principles

- **Modules of the original look better without a change.** New effects work with the materials and lights of the original, and better with new materials.
- **Everything can be turned off** on its own, and a level is chosen for the graphics card. The picture stays complete without it.
- **Vulkan leads.** Whatever Direct3D 11 can do exists on both. For the rest, the tables say what it does instead.
- **The cost of every addition is measured** with the same views: the village with a thousand soldiers, the tavern and the town.

<a id="order"></a>
## Order

### First: on both graphics interfaces

| Effect | What is seen | Done when |
|---|---|---|
| [ ] Bloom, exposure, tone | Bright spots spread softly, and the eye adapts between indoors and outdoors | Compared with pictures of the original that have bloom. Dark parts do not turn grey |
| [ ] Many lights | The windows and torches of a street really light it | 200 lights in less than 3 ms on an RX 6500 XT |
| [ ] Shadows of point lights | A person beside a fire bowl casts a moving shadow on the wall | The nearest lights have shadows, and changing between them does not jump |
| [ ] Skin, hair, cloth, coated metal | Ears glow red, hair has two highlights, silk and velvet differ | The standard material extensions of GLB are read and compared with public pictures |
| [ ] Toon style | Shade ramps, outlines and sphere maps of MMD models | Compared with MMD, same model and pose |
| [ ] Water | Depth, reflections, waves at the shore, and people can wade in | Every scene of the original with water can be drawn |
| [ ] Fog and shafts of light | Morning fog lies on the ground, light falls through a window | No stripes and no flicker while walking |
| [ ] Wet ground, snow and blood | Stone shines after rain, snow lies on what faces up | Textures of the models stay as they are |

### Second: light that bounces

| Effect | What is seen | On Direct3D 11 |
|---|---|---|
| [ ] Indirect light | Sunlight on the floor lights the wall. Rooms need no false ambient light | Points worked out in advance, which do not follow doors and windows |
| [ ] Reflections | Armour and water mirror what is around them | Only what is visible in the picture |
| [ ] Upscaling and added frames | A smaller picture is drawn and enlarged, close to the full size | Upscaling, no added frames |

### Third: for new graphics cards, on Vulkan only

| Effect | What is seen | On Direct3D 11 |
|---|---|---|
| [ ] Ray traced shadows, reflections and indirect light | Distant shadows get soft edges, mirrors show what is outside of the picture | The methods above |
| [ ] Mesh shaders and automatic detail | Models with millions of triangles go straight into a scene without visible steps | Prepared levels of detail |
| [ ] Path tracing | The best quality for screenshots and films, and the reference that other methods are checked against | None |

<a id="authors"></a>
## What authors control

- **Material parameters, surface functions and passes of their own** are described under [Shaders](content.md#shaders). What each step above adds, such as indirect light, reflections and the density of fog, becomes available to all three.
- **One set of picture settings for a scene**: hour, weather, exposure, tone and fog, which can change with time and events. The values are registered in one place, and people and AI can tune them while playing.
- **Replacing what the engine does**: every step, such as shadows, fog and output colour, has a name. A plugin can turn it off and put in its own.
- **Seeing each step**: depth, normals, lights, shadows and the time of each step can be shown on their own, so that a fault can be traced to its step.

<a id="choices"></a>
## Why in this order

| Way | Result |
|---|---|
| **First what everybody sees, then what only new cards can do** | Modules of the original look better at once, for most players. The data for indirect light and reflections is used again by ray tracing |
| Start with ray tracing | Screenshots improve fastest. Entry-level cards cannot run it, and the ordinary methods have to be written anyway |
| Take the renderer of an existing engine | Many effects at once. The files of the original, the way of writing plugins and the exact comparisons would have to give way to it |
