# Renderer design

[README](../README.md) · **Design** · [Places](places.md) · [Plugins in Lua](script.md) · [Provenance](provenance.md) · [简体中文](zh-CN/design.md)

`openwarband-render` is a renderer library. It draws what the caller describes each frame, on Vulkan or
Direct3D 11, into an image the caller owns. It opens no window, runs no message loop and starts no
thread, so it works the same inside a standalone program and inside another program's process.

| Crate | Contents |
|---|---|
| `openwarband-render` | The library: device layer, resources, frame. Knows nothing about Warband |
| `openwarband-capi` | The library for C: `openwarband_c.dll` and [`openwarband.h`](../crates/capi/include/openwarband.h) |
| `openwarband-assets` | Warband files: BRF archives, skeletons, actions, scenes and the tables behind them |
| `openwarband-stage` | [Places](places.md) and people of the game on the renderer: the ground, props, plants, lights, sky, and what stops people |
| `openwarband` | A headless command line that takes JSON, writes PNG and answers in JSON |
| `openwarband-play` | Steps, input, questions to the ground and walls, and [plugins in Lua](script.md). Draws nothing |
| `openwarband-window` | A window that runs plugins and shows what they do |
| `openwarband-agent` | What an [AI](ai.md) can see and do in the game, and the [list of its tools](ai-tools.md) |
| `openwarband-edit` | [Changes, compares and checks](editing.md) the scenes of a module |
| `openwarband-mcp` | The way in for it, over MCP on this machine, and a small program that forwards standard input and output |
| `openwarband-luajit` | Builds LuaJIT so that a script without end can be stopped |

- [Choices](#choices)
- [What the caller gives](#what-the-caller-gives)
- [Conventions](#conventions)
- [Resources](#resources)
- [C interface](#c-interface)
- [One frame](#one-frame)
- [Leaving out what cannot be seen](#leaving-out-what-cannot-be-seen)
- [Light and material](#light-and-material)
- [Effects](#effects)
- [Extending](#extending)
- [Checking the pictures](#checking-the-pictures)
- [What is still being built](#limits-today)

<a id="choices"></a>
## Choices

### Graphics API: Vulkan 1.3 and Direct3D 11, behind our own thin layer

The layer has one trait, `gpu::Device`, with two implementations. Vulkan 1.3 supplies dynamic
rendering and synchronization2, which remove render pass objects and most of the barrier code.
Direct3D 11 needs feature level 11_0, the first with raw buffers in vertex shaders and compute as a
[guaranteed feature](https://learn.microsoft.com/en-us/windows/win32/direct3d11/overviews-direct3d-11-devices-downlevel-intro);
it covers Windows machines whose driver stops short of Vulkan 1.3.

| Candidate | Direct3D 11 | Vulkan | Why it was set aside |
|---|---|---|---|
| [wgpu 31](https://github.com/gfx-rs/wgpu#supported-platforms) | No. [Removed in 0.19](https://github.com/gfx-rs/wgpu/blob/trunk/CHANGELOG.md) | Yes | One of the two required backends is missing |
| [NVRHI](https://github.com/NVIDIA-RTX/NVRHI) | No. Direct3D 12 and Vulkan | Yes | Same, and 64-bit only |
| [SDL GPU](https://github.com/libsdl-org/SDL/blob/main/include/SDL3/SDL_gpu.h) | No. Direct3D 12, Vulkan, Metal | Yes | Same |
| [bgfx](https://github.com/bkaradzic/bgfx) | Yes | Yes | Own shader dialect and compiler, no ray tracing interface, C++ |
| [Diligent Engine](https://github.com/DiligentGraphics/DiligentEngine) | Yes | Yes, with ray tracing and mesh shaders | The closest fit. A large C++ engine layer that also carries Direct3D 12, Metal, OpenGL and WebGPU; its object model would become our public surface |

The cost of our own layer is about 4,000 lines to maintain, and we own the synchronisation bugs. In
return the frame is plain data that either backend executes, shared images and host devices need no
detour through a library, and Vulkan features are not held to what Direct3D 11 can express.

macOS runs Vulkan through a translation driver. Khronos
[recommends KosmicKrisp](https://khronos.org/blog/from-portability-to-conformance-a-new-chapter-for-layered-vulkan-on-apple)
on Apple silicon with macOS 26, and keeps MoltenVK for older systems and Intel Macs.
[MoltenVK](https://github.com/KhronosGroup/MoltenVK/blob/main/Docs/MoltenVK_Runtime_UserGuide.md)
lists dynamic rendering, synchronization2 and draw indirect count, which is what this renderer needs.

### Shaders: WGSL through naga

One WGSL source becomes SPIR-V for Vulkan and HLSL 5.0 for Direct3D 11. The system compiler,
`d3dcompiler_47.dll`, turns the HLSL into DXBC. Shaders compile when the renderer is created.

| Route | For Vulkan | For Direct3D 11 | Extra files |
|---|---|---|---|
| **WGSL, naga** | SPIR-V directly | HLSL 5.0, then FXC | None. A Rust crate |
| [Slang](http://shader-slang.org/slang/user-guide/targets.html) | SPIR-V directly | HLSL, then FXC | The Slang compiler for every platform |
| HLSL, DXC and FXC | DXC | FXC | A DXC build with SPIR-V output. The one in the Windows SDK reports `SPIR-V CodeGen not available` |
| WGSL, naga, SPIRV-Cross | SPIR-V directly | SPIR-V to HLSL 5.0, then FXC | A C++ build step |

Slang has the better language: modules, generics, interfaces. It is the one to move to if shader
code outgrows WGSL, and only `shader.rs` knows which language is in use.

Two things about naga's output need care, and `shader.rs` handles both. The naga version is pinned
for that reason.

- It reads samplers through a Direct3D 12 sampler heap, declared with register spaces that FXC
  rejects for shader model 5.0 (error X3721). `shader.rs` rewrites those declarations to ordinary
  sampler registers and fails if it meets a form it does not know.
- It gives every structure and array the memory layout it has in buffers, which Vulkan forbids on
  variables ([wgpu issue 7696](https://github.com/gfx-rs/wgpu/issues/7696)). The shaders build a
  structure in the expression that returns it, and `shader.rs` rejects a source that declares such a
  variable.

### Language: Rust

- naga, `ash`, `gpu-allocator` and Microsoft's `windows` bindings are all crates; the build needs no
  SDK beyond the linker.
- Archive parsing takes untrusted files from mods. Bounds errors become `Err`, not memory errors.
- A C interface serves callers in any language.

C++ was the alternative. It has the most graphics libraries, and none of those needed here are
missing in Rust.

### Warband files: our own reader

[OpenBRF Studio](https://github.com/zhangzhao-gg/openbrf_studio) (MIT) reads the same files. Its
library is built around an editor: it keeps the texture decoder private, returns textures as RGBA
instead of the compressed blocks a GPU wants, and always brings its updater and transfer code. The
decoders here are adapted from it, with its licence in [THIRD_PARTY.md](../THIRD_PARTY.md).

<a id="what-the-caller-gives"></a>
## What the caller gives

Resources are made ahead of time and named by handles. The library never looks for anything on its
own.

| Resource | Data |
|---|---|
| Mesh | Vertices in memory: position, normal, tangent, UV, colour, four joints with weights. 16 or 32-bit indices. Static, or dynamic with vertices that can be replaced every frame |
| Texture | A DDS file path, DDS bytes, or raw pixels with mip levels. Marked as colour (sRGB) or data |
| Material | Textures of base colour, normals, reflectance, occlusion and light of its own; colour, reflectance and roughness; how steep the normals are; metal and roughness for each point, as glTF has them; how it covers what is behind it; up to three surfaces that lie over it, with their shares in a mask; culling, whether it casts and receives shadows; how much it shows of direct light and lets through where it is in the shadow; how much the colours of corners count for ambient light; how bright it is by the angle that it is seen at |
| Target | Size and format: `Rgba8`, `Bgra8`, or `Rgba16Float`. Optionally shareable with another device |

Then for each frame, one `Frame` value:

| Field | Contents |
|---|---|
| `camera` | Position; right, up and forward axes; left, right, bottom, top at the near distance; near; far. The frustum may be off-centre |
| `lights`, `only_light` | Any number of directional and point lights. A draw can have one point light of its own instead of all |
| `sky`, `ground` | Ambient radiance from above and below |
| `sky_map` | A panorama that lights the scene, in addition to the two colours, and can be its backdrop. How bright it looks and how much it lights are two numbers |
| `fog`, `background`, `time` | Fog colour and density per metre, clear colour, seconds |
| `effects` | A switch for each [effect](#effects), with its settings |
| `output` | Exposure, contrast, saturation, an eye that [adapts](#bloom), and one of three tone curves: none, Khronos PBR Neutral, or that of film, which turns bright colours pale and shows a light of your choice as white |
| `joints` | Joint matrices of every skeleton in the frame, one after another |
| `draws` | Mesh, material, world transform, colour, texture offset, and a range of `joints` |
| `order` | Whether transparent draws are sorted far to near, or drawn in the caller's order |
| `previous`, `index` | Transforms and joints of the frame before, and a number that goes up by one |
| `occlusion_culling` | Whether to leave out [what others hide](#leaving-out-what-cannot-be-seen) |

A draw names its joints as a first index and a count, so the parts of one character share one set of
matrices. Vertices name joints with 16 bits: a skeleton has up to 65,536, and a draw with more is an
error. The list needs no order: draws that share a mesh and a material become one instanced call. It
costs least to arrange when it keeps its order from frame to frame.

The size of the picture belongs to the target, not to the frame.

An `Rgba16Float` target receives linear HDR with the light of bloom in it. Exposure, contrast and the
tone curve are left to whoever takes it from there.

<a id="conventions"></a>
## Conventions

- Right-handed world, Z up, metres. Characters face +Y with their right hand towards +X. These are
  the axes in Warband's files, so assets need no conversion.
- Matrices are three rows of four numbers, applied to column vectors. The fourth number of a row is
  the translation.
- Counter-clockwise triangles face the viewer.
- UV origin is the top left of the image. Normal map green points down the image. A normal map holds
  red, green and blue, or alpha and green with nothing in blue, as DXT5 is often used.
- `Vertex::tangent.w` is the sign that makes `cross(normal, tangent) * w` point down the image.
- Colours in a `Frame` are linear. Vertex colours and colour textures are sRGB.
- Depth is reversed: 1 at the near plane, 0 at the far plane.

A left-handed host converts by negating one axis of its transforms, camera axes and joints, and
reversing its triangle winding.

<a id="resources"></a>
## Resources

Creating a resource copies its data to memory the GPU can read and records the upload. The uploads go
out with the next frame, so loading can be spread over as many frames as the caller likes.

Up to two frames are in flight. Buffers that change every frame keep one copy per frame in flight,
and a write replaces the whole contents. A destroyed resource stays alive until the frames that may
use it have finished. Direct3D 11 does both inside the driver.

Every call comes from one thread. `render` returns after submitting; `read` and `wait` block until
the GPU is done.

Creating the renderer compiles every shader: about 0.1 s with Vulkan once the driver has them in its
cache and 0.5 s before, and 1 s with Direct3D 11. A plugin does that on a loading screen.

A shared Direct3D 11 target is a `D3D11_RESOURCE_MISC_SHARED` texture. The renderer either creates it
and returns the handle, or opens a handle the caller made. The Vulkan backend has the same two calls
and reports them as unsupported; `VK_KHR_external_memory_win32` can import the same handles.

`create_screen` takes a window of the caller, and `show` copies a `Bgra8` target into it on the graphics
card. The caller makes the window, runs its messages and keeps it alive.

<a id="c-interface"></a>
## C interface

`openwarband_c.dll` exports `openwarband_get_api(version)`. It returns a table of functions, so a
program loads the library with `LoadLibrary` and links to nothing. `openwarband_build()` gives the version
and the commit as text, for reports of problems.
[`frame.c`](../crates/capi/examples/frame.c) is a whole program, with its own Direct3D 11 device.

| | |
|---|---|
| **Version** | The upper 16 bits change when programs have to be built again, the lower 16 when something is added. A library answers `NULL` to a version it cannot serve |
| **Structures** | Those that may grow start with `struct_size`. What an older program does not know keeps its default. Version 1.1 added surfaces over a material, surfaces without shadows, half float textures, the third tone curve, a separate light of the sky map, and occlusion culling. Version 1.2 added bloom, contrast, saturation, the light that is shown as white, and an eye that adapts |
| **Layout** | Fixed-width integers, floats and pointers. Choices and switches are `uint32_t`, checked on the way in. The header is generated from the Rust declarations, and a test fails when they differ |
| **Errors** | A function returns 0 or a code. `last_error` has the text |
| **Panics** | Caught at the boundary and returned as `OPENWARBAND_ERROR_INTERNAL`. The renderer can then only be destroyed |
| **Threads** | Calls from another thread than the creator's return an error. The library starts none |
| **Runtime** | The Visual C++ runtime is linked in. The library needs nothing but Windows |

What the Rust library does is in the table: static and dynamic meshes, textures from files or
memory, every effect, both ways to share a Direct3D 11 target, images of a frame's layers, and
timings. Only `create_screen`, `show`, sheets and `render_over` are not.

<a id="one-frame"></a>
## One frame

First the frame is checked: every handle exists, every joint range is inside `joints` and long enough
for its mesh, every setting makes sense. Then draws outside of the view and of every cascade are left
out, and the rest is sorted by state, material and mesh.

| Pass | Writes | Runs |
|---|---|---|
| `sky` | Blurred copies of the sky map, for each roughness and for diffuse light | Once for each sky map |
| `shadow 0` to `shadow 3` | A depth map for each cascade, 2048 x 2048 | With shadows |
| `cull` | The draws that the depth of the frame before does not hide | With occlusion culling |
| `scene` | HDR colour and depth. With ambient occlusion or temporal antialiasing also ambient light, normals and motion | Always |
| `cull again`, `scene again` | Tiles of the depth so far, and the draws that they do not hide after all | With occlusion culling |
| `occlusion`, `occlusion blur`, `compose` | Share of ambient light that arrives, then colour with ambient light | With ambient occlusion |
| `transparent` | Transparent draws over the composed colour | With ambient occlusion or temporal antialiasing. Otherwise they are part of `scene` |
| `strokes` | Triangles that change with every picture. They read the depth of the scene, to fade in front of surfaces or to be painted onto them | With `Over::strokes` |
| `temporal` | Colour blended with the frame before | With temporal antialiasing |
| `adaptation` | How bright the picture is on the whole, and how far the eye has got used to it | With `adaptation` in the output |
| `bloom` | What is brighter than white, in smaller and smaller images and back | With bloom |
| `output` | Exposure, bloom, contrast, tone curve, sRGB, into the caller's target | For 8-bit targets |
| `sheets` | Flat pieces over the finished picture, for menus and texts. They are mixed as the numbers of the screen, like the menus of the game. A sheet stays on the card until it is replaced | With `Over::sheets` |

Passes are data: a name, attachments and a list of draw calls, or a name and a list of compute
shaders. A backend walks the list. The Vulkan one derives image layouts and barriers from the
attachments and bindings it meets, and puts a barrier between any two compute shaders; the Direct3D 11
one unbinds what would conflict.

Skinning runs in the vertex shader. Skinning once in a compute shader saves work when several passes
draw the same character, but a thousand soldiers of ten thousand vertices would need several hundred
megabytes for the result. Ray tracing needs the vertices in memory and will take that route for the
characters near the camera.

An instance finds its data through a vertex stream of indices. `SV_InstanceID` and `InstanceIndex`
disagree about the first instance, and the culling shader writes that stream directly.

<a id="leaving-out-what-cannot-be-seen"></a>
## Leaving out what cannot be seen

**Outside of the view: on the processor.** A box around each draw, which follows its joints, is tested
against the planes of the camera and of each cascade. This takes about 0.06 microseconds for each draw.
Recording a call takes 0.2 with Vulkan and 0.5 with Direct3D 11, and only the processor can leave a
call out. With culling on the graphics card alone, every mesh would need a call in every pass, most of
them for nothing.

**Behind something else: on the graphics card**, since the depth that decides never leaves it. It has
two rounds, so nothing that is seen can be missing:

1. The boxes of all opaque draws in the view are tested against the depth of the frame before. What is
   not hidden there is drawn.
2. The depth so far is reduced to tiles of 8 pixels, each with its farthest depth, and to tiles of
   twice the size five times over. What the first round left out is tested against these, and drawn if
   it is not hidden after all.

A box is hidden if its nearest point lies behind the farthest depth of the up to four tiles that it
touches. Compute shaders write the list of instances and the numbers of each draw call. They keep the
instances in their order by summing up before they write, instead of handing out places to whoever is
first. So a frame is the same picture every time, and the same picture as without culling.

There is one exception that no order of work can mend. Direct3D 11 drivers draw with a shader as soon as
they can, go on improving it on threads of their own, and then swap it. The two may round the last bit
another way: on a Radeon, one pixel of 518,400 differed by 1 of 255 in the first picture of a program
that the driver had never seen. `steady` in the options of a device keeps the driver from having such
threads. The calling thread then takes about 1.4 times as long, so it is for tests and for pictures that
are compared, not for playing. Vulkan compiles everything before it draws.

Whether it pays depends on what is hidden. A thousand soldiers in a village, 1920 x 1080, every effect,
Radeon RX 6500 XT, milliseconds of the card for the whole frame, median of five runs:

| Seen from | Opaque draws in the view | Drawn | Vulkan, off and on | Direct3D 11, off and on |
|---|---:|---:|---:|---:|
| Among them, finest meshes | 5,930 | 2,583 | 12.0 → 11.2 | 12.5 → 11.7 |
| A hill 110 m away, finest meshes | 6,387 | 1,329 | 9.6 → 8.1 | 10.1 → 8.6 |
| Behind a slope, 75 m away, finest meshes | 7,233 | 1,181 | 8.7 → 7.0 | 8.9 → 7.1 |
| Among them, with [levels of detail](places.md#levels-of-detail) | 5,925 | 2,564 | 8.6 → 8.7 | 9.1 → 9.2 |
| The hill, with levels of detail | 6,381 | 1,318 | 7.0 → 7.1 | 7.3 → 7.4 |
| Behind the slope, with levels of detail | 7,227 | 1,176 | 5.7 → 5.8 | 5.7 → 5.8 |

The two rounds cost 0.3 ms of the card, and 0.1 ms of the thread with Vulkan and 0.2 to 0.5 ms with
Direct3D 11. So it pays for meshes with many
triangles, and not for crowds whose far soldiers are coarse already. It is off unless a frame asks for
it.

<a id="light-and-material"></a>
## Light and material

A surface has a base colour, a **reflectance** (the share of light it mirrors straight back, 0.04 for
anything but metal) and a **roughness**. The highlight is Cook-Torrance with the GGX distribution,
height-correlated Smith masking and Schlick's Fresnel term. What is not mirrored is diffuse.

A material can say how much of its surface is **metal**, and which colour that reflects. Metal has no
colour but that of its reflection, so the colours of vertices and draws are multiplied with it, as
glTF asks. They never touch the reflectance of the rest. Materials of the game have no metal part: a
colour there is paint, such as that of a team, and leaves the highlight as it is.

`Finish::Metallic` is for models that come from glTF. There a surface has one colour, for paint and for metal
alike. Where it is metal, it reflects that colour and nothing else comes back from it. Green of the texture
is multiplied with the roughness, and blue with the share of metal.

Surfaces that lie over another one mix its colour and normal before any light is worked out, by the
shares in a mask. The ground of the game's scenes is made that way.

### From the game's materials

The game describes a highlight by a colour and an exponent, and a texture that scales the colour. The
[OpenBRF Studio](https://github.com/zhangzhao-gg/openbrf_studio) reader names both fields. The
conversion reads them as the classic highlight `color * cos^exponent`, with the cosine between the
normal and the half vector. That reading is an assumption. Drawn with the direction of the sun that
the shadows in pictures of the original show, highlights lie in the same places and look about as
wide as they do there.

`from_highlight` keeps two things the same, with `p` for the exponent:

- **The peak.** GGX and a normalised `cos^p` are equally high in the middle when `alpha^2 = 2 / (p + 2)`.
  Roughness is the square root of `alpha`.
- **The energy.** Seen from straight above, light from the whole hemisphere comes back as
  `color * 8 / (p + 2) * (1 - 2^(-(p + 2) / 2))`. The reflectance is that, divided by what the masking
  lets through: `1 - alpha^2 * (1.77 - 1.085 * alpha)`, a fit to the integral.

Of 114 materials with such a texture, none is more than 1.1 % off in energy.

Three rules belong to the game and live in `openwarband-stage`:

- A material without the texture gets the 0.04 of ordinary surfaces, as the game shows no highlight.
- Steel in the game's textures often comes out brighter than any metal. Reflectance is limited to 0.6,
  about that of iron and steel, without a change of colour.
- Skin materials keep an aged face and its normal map in the slots of the second texture and of the
  highlight. They get 0.04 as well.

### Sky

A `SkyMap` is a panorama with rows of equal height: the middle of the image is towards +Y, the right
half towards +X, the top row straight up. It adds diffuse light and, with highlights on, reflections.

The game's own skies cover the upper half only and run the other way around, with rows that are
stretched towards the horizon. `openwarband-stage` unfolds them by the texture coordinates of the sky
mesh, and can put their pairs of images together to a high range.

<a id="effects"></a>
## Effects

Each can be turned off for a caller that has its own.

| Effect | How | Settings |
|---|---|---|
| Normal maps | Tangent space, from red, green and blue | |
| Highlights | As above. Off, surfaces are Lambert | |
| Shadows | Of the first directional light that asks for them. Up to four cascades, split between even steps and a constant ratio. Edges are filtered with 24 samples on a disc that follows the slope of the surface | Distance 80 m, 4 cascades, 2048 texels, softness 2 cm |
| Ambient occlusion | Horizons in the depth image along two lines per pixel, after Jimenez et al., "Practical Realtime Strategies for Accurate Indirect Occlusion", 2016. Darkens ambient light only | Radius 0.6 m, strength |
| Temporal antialiasing | Eight shifts within a pixel, a history that follows the motion of every point, cut off at the colours around the pixel | |
| [Bloom](#bloom) | Light above white spreads through images of half the size, a quarter and so on, after Jimenez, "Next Generation Post Processing in Call of Duty: Advanced Warfare", 2014 | Strength 0.25, spread 2 |

**Shadows do not crawl** when the camera moves. A cascade covers a sphere, whose size depends on the
frustum alone, and its centre moves by whole texels.

**Temporal antialiasing needs `Previous`**: the transform of each draw and all joints of the frame
before. Without it a frame is drawn as if the effect were off, and starts a new history. Leave it out
after a cut.

**Transparent draws** blend, add or multiply. They are sorted by the distance of their origins, or
drawn as given. Blended ones that write depth cast shadows where they cover by at least half.

A blended surface that writes depth, such as a card with blades of grass on it, is drawn in two parts.
What covers at least half blends and writes depth, and the rest, its edges, only blends. Pixels below
`margin` are left out, and clear ones always are. So the empty parts of a card hide neither the grass
behind it nor dust and marks, and its edges stay soft.

| Way | What comes of it |
|---|---|
| **In two parts** | Soft edges that hide nothing. Such surfaces are drawn twice: the grass of the village takes 0.6 to 0.9 ms more at 2160 x 1369 |
| In one, without what is below a margin | Cheap. Pixels of an edge that can hardly be seen still write depth, and leave a line around it in the dust behind |
| In one, with only what covers at least half | Cheap, and blades of grass have hard edges |

<a id="bloom"></a>
**Bloom begins at white**, after the exposure. A picture with nothing brighter is the same with and
without it, to the last bit, so dark parts do not turn grey. The brightest channel decides, and embers
glow that are only brighter than white in red. No colour of a point counts for more than 2, or
the disc of the sun, hundreds of times as bright as white, would fill the picture. The width of the halo
was measured around trees and towers in pictures of the original, where its middle spread is 1.75 % of
the height of the picture.

**The eye gets used to a place** in `adaptation` seconds, and three times as slowly to a darker one. It
measures the mean of the logarithm of brightness. As long as that lies between `dark` and `bright`, in
steps of twice as much light with white at 0, nothing changes at all. So an ordinary view keeps the
exposure that was chosen for the place, and only the way from a yard into a cellar is followed. After a
cut it sees at once.

| Way | What comes of it |
|---|---|
| **A range in which nothing changes** | A place looks the same in every direction, and pictures can be compared. Somebody has to say what is ordinary there |
| Always towards middle grey, as in photography | Needs no numbers. A night is as bright as a day, and looking up at the sky darkens the street |
| A fixed exposure | Costs nothing. Cellars are black, or yards white |

**Contrast** turns brightness around middle grey, which is 0.18, and leaves the hue.

Time per frame on a Radeon RX 6500 XT with a Ryzen 5 5600, 1280 x 720, release build, median of three
runs of 400 frames. *Thread* is the calling thread inside `render`, *card* is
the sum of the passes by timestamp queries.

| On, thread / card in ms | Vulkan, 451 draws | Direct3D 11, 451 draws | Vulkan, 4,496 draws | Direct3D 11, 4,496 draws |
|---|---:|---:|---:|---:|
| None | 0.07 / 0.3 | 0.13 / 0.3 | 0.54 / 1.5 | 0.61 / 1.6 |
| Normal maps | 0.07 / 0.3 | 0.15 / 0.3 | 0.53 / 1.5 | 0.60 / 1.6 |
| Highlights | 0.07 / 0.3 | 0.14 / 0.4 | 0.53 / 1.5 | 0.60 / 1.6 |
| Sky map | 0.07 / 0.3 | 0.14 / 0.4 | 0.54 / 1.6 | 0.61 / 1.7 |
| Shadows | 0.12 / 1.0 | 0.25 / 1.0 | 0.74 / 4.3 | 0.88 / 4.4 |
| Ambient occlusion | 0.11 / 0.7 | 0.17 / 0.8 | 0.56 / 2.1 | 0.62 / 2.2 |
| Temporal antialiasing | 0.11 / 0.5 | 0.17 / 0.6 | 0.71 / 1.8 | 0.76 / 2.0 |
| All, with a sky map | 0.19 / 1.9 | 0.33 / 1.9 | 0.94 / 5.8 | 1.07 / 5.9 |

Bloom takes another 0.24 ms and the eye 0.12 ms at 2160 x 1369, whatever is in the picture.

Shadows cost the most. With 4,496 draws, the four depth maps take 2.3 ms and reading them another
0.5 ms. Fewer cascades or a shorter distance help first. Of the thread's time with 4,496 draws and no
effect, half goes into the boxes that follow the joints and into copying the draws, a third into writing
the lists to memory that the card reads, and a tenth into recording the 24 calls that come of them.

<a id="extending"></a>
## Extending

**An effect.** Write a WGSL file, create its pipeline in `Renderer`, and add a pass between the scene
and the output. Bindings are read from the shader. Give it a switch in `Effects`, so a caller that does
its own version can turn it off.

**Surfaces of authors.** `openwarband-surface` reads and checks a [file](surfaces.md) without a graphics card.
`SurfaceCode::new` puts it into the shaders of the scene and of shadow maps, on any thread, and
`Renderer::create_surface` takes them. A material names the surface, and `Frame::values` has the values of
each draw. Lines of the engine's shaders that begin with `//@` are only there for such materials, so all
others cost what they did.

**A feature only one backend has.** `Capabilities` says what the device offers; `ray_query` and
`mesh_shader` are reported today. Code asks for the capability, never for the backend. Direct3D 11
runs without it, and Vulkan is not held back.

**A compute shader.** `Device::create_compute` makes its pipeline, with bindings read from the shader,
and `Steps::compute` adds a pass of them. Buffers of the kinds `Work` and `Arguments` can be written by
a shader and then feed instances and draws. `cull.rs` uses all of it.

**A backend.** Implement `gpu::Device`: buffers, textures, pipelines, bindings, submit, read back.
Add the shader format to `shader.rs` if it is neither SPIR-V nor HLSL. The comparison test then runs
against it.

<a id="checking-the-pictures"></a>
## Checking the pictures

The tests draw soldiers from the game's own files, on one graphics card, through both backends.

| Check | Limit |
|---|---|
| Backends against each other, without anisotropic filtering and effects | No pixel differs |
| The same with 16x anisotropic filtering, which each driver samples its own way. A few pixels at alpha-tested edges change sides | Mean difference below 0.25 of 255; at most 0.3 % of pixels differ by more than 8 |
| Outline against `tests/reference/reference.py`, which reads, poses, projects and rasterises on its own | At most 0.05 % of the covered pixels |
| Backends against each other with every effect, a sky, and all three kinds of transparency | Mean difference below 0.1; at most 0.1 % of pixels differ by more than 8 |
| Joint matrices against the same script | 0.00002 per element |
| 60 bones measured in the running game | 2 mm, 1 degree |
| Shadow on the ground against the figure projected along the light by the script | At most 3 % of its pixels, none further than 4 pixels from the edge |
| Motion of every pixel of a running soldier, with a moving camera, against the script | Mean error 0.02 pixels |
| Highlights of 12 surfaces and lights against the published model in double precision | 0.5 % |
| Converted materials against the integral of both models | 3 % of the energy |
| Cascades against the published split and the corners of the view, over 24 camera positions | Corners inside with room for the filter; points stay in place between texels |
| A picture from the C program against one from Rust, on Vulkan and by both ways to share with Direct3D 11 | No byte differs |
| Occlusion culling on and off, while a wall slides past a hundred squares, and with a thousand soldiers in a village | No pixel differs |
| The last of 65,536 joints moves its vertices | Exact |
| Normals of a leaning square that is stretched and mirrored against their slope | 0.002 |
| Bloom on and off, in a picture with 48 colours up to white | No byte differs |
| Light that bloom adds around a square | Falls evenly to all sides within 3 %, and 85 to 105 % of it arrives |
| A light of two pixels that moves in 16 steps | The light around it changes by at most 15 % |
| Contrast, saturation, the light that is shown as white, and an eye in front of walls of -7 and 0, against values by hand | 1, 1, 1 and 3 of 255 |
| Bind pose stored in the game's animations against the skeleton at rest | 1 mm |
| Skin against the capsules that the game gives each bone | Mean distance at most 4 cm outside the capsule |

[Places](places.md#checks) lists the checks of whole scenes.

A comparison also requires a minimum share of covered pixels, so two empty pictures do not pass.
Tests with temporal antialiasing draw a fixed number of frames from an empty history.

Every test on Vulkan runs with the validation layer, its synchronisation checks included, and fails if
the layer is not loaded or has anything to say. One test leaves out a barrier on purpose and expects
the layer to notice.

The game's files are not in the repository. These tests are marked `ignore`, and fail when they are
run without `OPENWARBAND_GAME`.

<a id="limits-today"></a>
## What is still being built

- [ ] More than one light casts shadows, point lights too.
- [ ] The C interface has what a material says about direct light, corners, the angle of view, metal and roughness for each point, occlusion and light of its own, the one light of a draw, and surfaces of authors with their values.
- [ ] Many lights cost little: each pixel only looks at those that reach it.
- [ ] Transparent surfaces leave their motion, and stay sharp when they move.
- [ ] Transparent draws and shadow maps leave out what is hidden behind something else.
- [ ] Meshes without tangents get them, and show their normal map.
- [ ] People have hair and beards, and faces of their own.
- [ ] Run on real machines with Linux and macOS, and with graphics cards of all makers. So far the pictures come from one card on Windows, in programs of 64 and of 32 bits.

Two things stay as they are:

- Block compressed textures need edges that are multiples of 4, because Direct3D 11 does.
- Next to the ambient light, the sun of the original is about half as strong as `Data/skyboxes.txt` says. The table gives no units, so [Places](places.md#light) uses factors that were measured.
