# Renderer design

[README](../README.md) · **Design** · [Provenance](provenance.md) · [简体中文](zh-CN/design.md)

`wse3-render` is a renderer library. It draws what the caller describes each frame, on Vulkan or
Direct3D 11, into an image the caller owns. It opens no window, runs no message loop and starts no
thread, so it works the same inside a standalone program and inside another program's process.

| Crate | Contents |
|---|---|
| `wse3-render` | The library: device layer, resources, frame. Knows nothing about Warband |
| `wse3-assets` | Warband files: BRF archives, skeletons, actions, item and skin tables |
| `wse3` | Headless command line. Takes JSON, writes PNG, answers in JSON |

- [Choices](#choices)
- [What the caller gives](#what-the-caller-gives)
- [Conventions](#conventions)
- [Resources](#resources)
- [One frame](#one-frame)
- [Extending](#extending)
- [Checking the pictures](#checking-the-pictures)
- [Limits today](#limits-today)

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

The cost of our own layer is about 2,600 lines to maintain, and we own the synchronisation bugs. In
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

naga reads samplers through a Direct3D 12 sampler heap, declared with register spaces that FXC
rejects for shader model 5.0 (error X3721). `shader.rs` rewrites those declarations to ordinary
sampler registers and fails if it meets a form it does not know. The naga version is pinned for that
reason.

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
| Material | Base colour and normal textures, colour, alpha mode, culling |
| Target | Size and format: `Rgba8`, `Bgra8`, or `Rgba16Float`. Optionally shareable with another device |

Then for each frame, one `Frame` value:

| Field | Contents |
|---|---|
| `camera` | Position; right, up and forward axes; left, right, bottom, top at the near distance; near; far. The frustum may be off-centre |
| `lights` | Any number of directional and point lights |
| `sky`, `ground` | Ambient radiance from above and below |
| `fog`, `background`, `time` | Fog colour and density per metre, clear colour, seconds |
| `output` | Exposure, and whether to apply the tone curve |
| `joints` | Joint matrices of every skeleton in the frame, one after another |
| `draws` | Mesh, material, world transform, colour, texture offset, and a range of `joints` |

A draw names its joints as a first index and a count, so the parts of one character share one set of
matrices, and nothing limits how many joints a skeleton has. The list needs no order: draws that
share a mesh and a material become one instanced call.

The size of the picture belongs to the target, not to the frame.

`Vertex`, `Affine`, `Camera`, `Light`, `Fog`, `JointRange` and `Draw` are `repr(C)` without pointers,
so a C interface can pass arrays of them through unchanged. `Frame`, `MeshData`, `TextureSource`,
`Material`, `Alpha` and `TargetDesc` are Rust types and need C counterparts. So do `LightKind` and the
`bool` in `Output`, as integers that are checked on the way in. That interface will also carry a
version number and turn a panic into an error at the boundary.

An `Rgba16Float` target receives linear HDR and skips the output pass.

<a id="conventions"></a>
## Conventions

- Right-handed world, Z up, metres. Characters face +Y with their right hand towards +X. These are
  the axes in Warband's files, so assets need no conversion.
- Matrices are three rows of four numbers, applied to column vectors. The fourth number of a row is
  the translation.
- Counter-clockwise triangles face the viewer.
- UV origin is the top left of the image. Normal map green points down the image.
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

A shared Direct3D 11 target is a `D3D11_RESOURCE_MISC_SHARED` texture. The renderer either creates it
and returns the handle, or opens a handle the caller made. The Vulkan backend has the same two calls
and reports them as unsupported; `VK_KHR_external_memory_win32` can import the same handles.

<a id="one-frame"></a>
## One frame

1. **Check.** Every handle exists, every joint range is inside `joints` and long enough for its mesh.
2. **Batch.** Sort draws by blend state, material and mesh. Transparent draws go last, far to near.
3. **Upload.** Write the frame constants, instances, joints and lights.
4. **Scene pass.** The vertex shader blends four joint matrices per vertex and applies the instance
   transform. The target is `Rgba16Float`, depth is `Depth32Float`.
5. **Output pass.** Exposure, tone curve, sRGB encoding, into the caller's target.

Passes are data: a name, attachments, a list of draw calls. A backend walks the list. The Vulkan one
derives image layouts and barriers from the attachments and bindings it meets; the Direct3D 11 one
unbinds what would conflict.

On a Radeon RX 6500 XT with a Ryzen 5 5600, a release build spends 0.07 ms (Vulkan) or 0.13 ms
(Direct3D 11) of the calling thread on a frame of 451 draws, and 0.4 or 0.5 ms on one of 4,496. With
no two draws sharing a mesh and material call, these become 0.09, 0.15, 0.6 and 0.7 ms.

Skinning runs in the vertex shader. Skinning once in a compute shader saves work when several passes
draw the same character, but a thousand soldiers of ten thousand vertices would need several hundred
megabytes for the result. Ray tracing needs the vertices in memory and will take that route for the
characters near the camera.

An instance finds its data through a vertex stream of indices. `SV_InstanceID` and `InstanceIndex`
disagree about the first instance, and a culling shader can later write that stream directly.

<a id="extending"></a>
## Extending

**An effect.** Write a WGSL file, create its pipeline in `Renderer`, and add a pass between the scene
and the output. Bindings are read from the shader. Give it a switch in `Output`, so a caller that does
its own version can turn it off.

**A feature only one backend has.** `Capabilities` says what the device offers; `ray_query` and
`mesh_shader` are reported today. Code asks for the capability, never for the backend. Direct3D 11
runs without it, and Vulkan is not held back.

**Compute.** GPU culling needs a second kind of pass, with dispatches instead of draws. `Pass` and
the reflection in `shader.rs` are the two places that change.

**A backend.** Implement `gpu::Device`: buffers, textures, pipelines, bindings, submit, read back.
Add the shader format to `shader.rs` if it is neither SPIR-V nor HLSL. The comparison test then runs
against it.

<a id="checking-the-pictures"></a>
## Checking the pictures

The tests draw soldiers from the game's own files, on one graphics card, through both backends.

| Check | Limit |
|---|---|
| Backends against each other, without anisotropic filtering | No pixel differs |
| The same with 16x anisotropic filtering, which each driver samples its own way. A few pixels at alpha-tested edges change sides | Mean difference below 0.25 of 255; at most 0.3 % of pixels differ by more than 8 |
| Outline against `tests/reference/reference.py`, which reads, poses, projects and rasterises on its own | At most 0.05 % of the covered pixels |
| Joint matrices against the same script | 0.00002 per element |
| Bind pose stored in the game's animations against the skeleton at rest | 1 mm |
| Skin against the capsules that the game gives each bone | Mean distance at most 4 cm outside the capsule |

A comparison also requires a minimum share of covered pixels, so two empty pictures do not pass.
Effects that depend on earlier frames have to be off, or run from a fixed history, in these tests.

The game's files are not in the repository. These tests are marked `ignore`, and fail when they are
run without `WSE3_GAME`.

<a id="limits-today"></a>
## Limits today

- Lighting is Lambert with ambient. Specular maps, physically based materials, shadows, ambient
  occlusion and temporal antialiasing are not there yet.
- Every light is evaluated for every pixel. Many point lights will need clustering.
- Output goes to images. The library cannot present to a window.
- The C interface is designed for and not written.
- Block compressed textures need edges that are multiples of 4, as Direct3D 11 does.
- A mesh without tangents ignores its normal map.
- People have no hair or beard, and everyone has the first face of their skin.
- Tested on 64-bit Windows. The macOS code compiles and has not run; Linux has not been compiled.
