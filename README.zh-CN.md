# WSE3 渲染器

[English](README.md) · **简体中文**

用 Rust 从零写的渲染器，直接读取《骑马与砍杀：战团》自己的网格、贴图、骨架和动作。Vulkan 1.3 和 Direct3D 11 画出同样的画面。

- 首先是一个库。它不开窗口、不占消息循环、不建线程，可以装进别的程序里。
- 蒙皮在显卡上算，骨头数量没有上限。
- 线性 HDR 光照：边缘柔和的分级阴影、高光和法线贴图、天空光、环境光遮蔽、雾、时间性抗锯齿。每一项都有开关。
- 一个动态库里的 [C 接口](crates/capi/include/wse3.h)，可以和别的 Direct3D 11 设备共享贴图。
- 不用窗口：输入 JSON 场景，输出 PNG 和 JSON 结果。

游戏场景和窗口显示还没有做。WSE3 是暂定的名字。

## 画一个士兵

需要 Rust 和你自己的游戏。`--game` 指向含有 `CommonRes`、`Textures` 和 `Modules` 的文件夹。

```sh
cargo run --release -- render examples/soldier.json --game "C:/Games/MountBlade Warband" --out soldier.png
cargo run --release -- render examples/soldier.json --game "C:/Games/MountBlade Warband" --out soldier-d3d11.png --api d3d11
cargo run --release -- compare soldier.png soldier-d3d11.png --diff difference.png
```

`scene` 打印一份写全所有字段的场景，`adapters` 列出显卡，`pose` 打印骨骼矩阵。每条命令都用 JSON 回答，失败时退出码为 1。

Direct3D 11 只能在 Windows 上用。Vulkan 需要支持 1.3 的驱动，macOS 上是 KosmicKrisp 或 MoltenVK。

## 使用渲染库

```rust
let mut renderer = Renderer::new(&DeviceOptions::default())?;
let mesh = renderer.create_mesh(&MeshData { vertices, indices, dynamic: false })?;
let material = renderer.create_material(&Material::default())?;
let target = renderer.create_target(&TargetDesc { size, format: TargetFormat::Bgra8, shared: false })?;
renderer.render(target, &frame)?;
```

从 C 或任何能调用 C 的语言：

```c
HMODULE library = LoadLibraryA("wse3_c.dll");
wse3_get_api_function get = (wse3_get_api_function)GetProcAddress(library, "wse3_get_api");
const wse3_api *wse3 = get(WSE3_VERSION);
wse3->create_renderer(&options, &renderer);
wse3->render(renderer, target, &frame, NULL);
```

`cargo build --release -p wse3-capi` 生成 `wse3_c.dll`。[`frame.c`](crates/capi/examples/frame.c) 是一个完整的程序，画进它自己的 Direct3D 11 贴图。

[路线图](docs/zh-CN/roadmap.md)写着 WSE3 要做成什么、按什么顺序做。
[设计文档](docs/zh-CN/design.md)说明一帧要给哪些数据、坐标约定、怎样加新效果和新后端，以及每一部分为什么这样选。

## 测试

```sh
cargo test                                      # 不需要显卡和游戏
WSE3_GAME=... cargo test -- --include-ignored   # 两样都要，还要下面这些
```

第二条还需要 Windows、Visual C++、装有 numpy 和 Pillow 的 Python，以及 Vulkan 校验层。校验层没有载入时，所有 Vulkan 测试都会失败。可以安装 [Vulkan SDK](https://vulkan.lunarg.com/sdk/home)，也可以只复制文件，再把 `VK_ADD_LAYER_PATH` 设成它的 `Bin` 文件夹。以管理员身份运行的程序里，Vulkan 加载器会忽略这个变量。

## 知识从哪里来

只来自游戏文件、公开的模块系统和公开的文档。贡献之前请读[来源](docs/zh-CN/provenance.md)。

[MIT 许可证](LICENSE)。部分代码改写自 [OpenBRF Studio](https://github.com/zhangzhao-gg/openbrf_studio)，见 [THIRD_PARTY.md](THIRD_PARTY.md)。与 TaleWorlds 没有关系。
