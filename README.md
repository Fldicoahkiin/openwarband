# WSE3 renderer

**English** · [简体中文](README.zh-CN.md)

A renderer for Mount & Blade: Warband's own meshes, textures, skeletons and animations, written from
scratch in Rust. It draws the same picture with Vulkan 1.3 and with Direct3D 11.

- A library first. It opens no window, runs no message loop and starts no thread, so it can live
  inside another program.
- Skinning on the graphics card, with no limit on the number of bones.
- Linear HDR light with soft cascaded shadows, highlights and normal maps, light from the sky,
  ambient occlusion, fog and temporal antialiasing. Each effect has a switch.
- A [C interface](crates/capi/include/wse3.h) in one library, with textures shared between Direct3D 11
  devices.
- Scenes as JSON in, PNG and JSON out, without a window.

Scenes of the game and windows are still to come. WSE3 is a working name.

## Draw a soldier

You need Rust and your own copy of the game. `--game` names the folder that holds `CommonRes`,
`Textures` and `Modules`.

```sh
cargo run --release -- render examples/soldier.json --game "C:/Games/MountBlade Warband" --out soldier.png
cargo run --release -- render examples/soldier.json --game "C:/Games/MountBlade Warband" --out soldier-d3d11.png --api d3d11
cargo run --release -- compare soldier.png soldier-d3d11.png --diff difference.png
```

`scene` prints a scene with every field, `adapters` lists the graphics cards, and `pose` prints joint
matrices. Every command answers in JSON and exits with 1 on failure.

Direct3D 11 needs Windows. Vulkan needs a driver for version 1.3; on macOS that is KosmicKrisp or
MoltenVK.

## Use the library

```rust
let mut renderer = Renderer::new(&DeviceOptions::default())?;
let mesh = renderer.create_mesh(&MeshData { vertices, indices, dynamic: false })?;
let material = renderer.create_material(&Material::default())?;
let target = renderer.create_target(&TargetDesc { size, format: TargetFormat::Bgra8, shared: false })?;
renderer.render(target, &frame)?;
```

From C, or anything that can call it:

```c
HMODULE library = LoadLibraryA("wse3_c.dll");
wse3_get_api_function get = (wse3_get_api_function)GetProcAddress(library, "wse3_get_api");
const wse3_api *wse3 = get(WSE3_VERSION);
wse3->create_renderer(&options, &renderer);
wse3->render(renderer, target, &frame, NULL);
```

`cargo build --release -p wse3-capi` makes `wse3_c.dll`. [`frame.c`](crates/capi/examples/frame.c) is a
whole program that draws into its own Direct3D 11 texture.

[Roadmap](docs/roadmap.md) shows where WSE3 is going and in what order.
[Design](docs/design.md) explains what a frame contains, the conventions, how to add an effect or a
backend, and why the parts were chosen.

## Test

```sh
cargo test                                      # needs neither a graphics card nor the game
WSE3_GAME=... cargo test -- --include-ignored   # needs both, and what follows
```

The second also needs Windows, Visual C++, Python with numpy and Pillow, and the Vulkan validation
layer. Every test on Vulkan fails if the layer is not loaded. Install the
[Vulkan SDK](https://vulkan.lunarg.com/sdk/home), or copy it and set `VK_ADD_LAYER_PATH` to its `Bin`
folder. The Vulkan loader ignores that variable in a program that runs as administrator.

## Where the knowledge comes from

Only from game files, the published module system and public documentation. Read
[Provenance](docs/provenance.md) before you contribute.

[MIT](LICENSE). Parts are adapted from [OpenBRF Studio](https://github.com/zhangzhao-gg/openbrf_studio),
see [THIRD_PARTY.md](THIRD_PARTY.md). Not affiliated with TaleWorlds.
