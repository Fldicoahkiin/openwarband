# WSE3

[English](README.md) · **简体中文**

给《骑马与砍杀：战团》模组用的开放引擎，用 Rust 从零写成。它读取你自己的游戏，用 Vulkan 1.3 或 Direct3D 11 画出来，人和 AI 用同一套函数制作、游玩和测试。

WSE3 还不能玩战役：现在能走进游戏里的场景，也能运行插件，插件可以带自己的角色、特效和声音。

- [现在能做什么](#state)
- [试一试](#try)
- [该读哪一页](#pages)
- [不开窗口的命令](#commands)
- [当作库来用](#library)
- [测试](#test)
- [遇到问题](#help)

<a id="state"></a>
## 现在能做什么

| | 已经有 | 还没有 |
|---|---|---|
| 画面 | 游戏里的场景加一千名士兵，软边影子、高光、环境光遮蔽、抗锯齿 | [光晕、很多灯、水、间接光、光线追踪](docs/zh-CN/rendering.md) |
| 模型 | GLB、glTF、FBX、PMX、VMD、BVH、OBJ、SMD，和游戏自己的 BRF。最多 65,536 根骨头 | 会摆动的头发和衣服 |
| 动作 | 脚本给出每一根骨头，输入不受帧率影响 | 在插件里用[动画图](docs/zh-CN/content.md#animation)和会被打倒的人 |
| 特效 | 痕迹、粒子、声音和震动写在一个文字文件里，游戏场景里的火焰 | 会动会发光的表面、拖尾、灯光 |
| 插件 | Lua，保存文件就重新加载 | WebAssembly、插件索引 |
| AI | 通过 MCP 走动、观察、截图、改数值、重放录制 | 战斗、对话、买卖、旅行、改场景 |
| 游戏 | 原版的碰撞、楼梯和门洞 | 模组的脚本、战斗、战役 |

<a id="try"></a>
## 试一试

需要 [Rust](https://rustup.rs)，和支持 Vulkan 1.3 的显卡；在 Windows 上也可以用 Direct3D 11。

```sh
cargo run --release --bin wse3-window -- examples/plugins/blockman
```

W A S D 走，空格跳。点一下窗口，鼠标归游戏；按 Esc 还回来，再按一次关闭窗口。有自己的游戏时，可以走进它的场景：

```sh
cargo run --release --bin wse3-window -- examples/plugins/blockman --game "C:/Games/MountBlade Warband" --scene scn_town_1_tavern
```

`--game` 写游戏的文件夹，里面有 `CommonRes`、`Textures` 和 `Modules`。室外地面的形状由游戏生成，不在任何文件里，[场景](docs/zh-CN/places.md#ground)一页写了怎样提供。

<a id="pages"></a>
## 该读哪一页

| 你想 | 读 |
|---|---|
| 写插件 | [Lua 插件](docs/zh-CN/script.md)，再看[全部函数](docs/zh-CN/script-api.md) |
| 放进模型或动作 | [模型的读取](docs/zh-CN/model.md)，和[支持的格式](docs/zh-CN/content.md#formats) |
| 做特效和声音 | [特效](docs/zh-CN/effects.md) |
| 让 AI 来玩或测试 | [AI 接口](docs/zh-CN/ai.md)，再看[它的工具](docs/zh-CN/ai-tools.md) |
| 了解游戏的场景怎样画出来 | [场景](docs/zh-CN/places.md) |
| 使用或扩展渲染器 | [设计](docs/zh-CN/design.md) |
| 知道接下来做什么 | [路线图](docs/zh-CN/roadmap.md)、[模型、动画和特效](docs/zh-CN/content.md)、[画面](docs/zh-CN/rendering.md) |
| 参与开发 | [参与开发](CONTRIBUTING.zh-CN.md)和[来源](docs/zh-CN/provenance.md) |

每一页都有中文和英文。

<a id="commands"></a>
## 不开窗口的命令

```sh
cargo run --release -- place scn_village_1 --game "C:/Games/MountBlade Warband" --out village.png
cargo run --release -- render examples/soldier.json --game "C:/Games/MountBlade Warband" --out soldier.png
cargo run --release -- compare one.png another.png --diff difference.png
```

`tour` 把一个模组的全部场景载入一遍，列出缺少的东西。`scene` 输出一个场景的全部字段，`adapters` 列出显卡，`pose` 输出骨骼矩阵。加 `--api d3d11` 用 Direct3D 11 画。每个命令都用 JSON 回答，失败时退出码是 1。

<a id="library"></a>
## 当作库来用

渲染器不开窗口、不占消息循环、不建线程，可以装进别的程序里。

```rust
let mut renderer = Renderer::new(&DeviceOptions::default())?;
let mesh = renderer.create_mesh(&MeshData { vertices, indices, dynamic: false })?;
let material = renderer.create_material(&Material::default())?;
let target = renderer.create_target(&TargetDesc { size, format: TargetFormat::Bgra8, shared: false })?;
renderer.render(target, &frame)?;
```

`cargo build --release -p wse3-capi` 生成 `wse3_c.dll`，给 C 和能调用 C 的语言用。接口在 [`wse3.h`](crates/capi/include/wse3.h)，[`frame.c`](crates/capi/examples/frame.c) 是一个完整的程序，画到它自己的 Direct3D 11 贴图里。

<a id="test"></a>
## 测试

```sh
cargo test                                      # 不需要显卡，也不需要游戏
WSE3_GAME=... WSE3_REFERENCE=... cargo test -- --include-ignored   # 两样都要，还要下面写的
python3 tools/docs.py                           # 每一页的两种语言，和全部链接
```

`WSE3_REFERENCE` 是一个文件夹，放着从你自己的游戏里量出的数据：`props` 是物件的位置，`ground` 是地面的高度，格式写在 `crates/cli/tests/scenes.rs` 里。

第二条命令还需要 Windows、Visual C++、带 numpy 和 Pillow 的 Python，以及 Vulkan 校验层。校验层没有载入时，Vulkan 的测试全部失败。可以安装 [Vulkan SDK](https://vulkan.lunarg.com/sdk/home)，也可以把它复制过来，用 `VK_ADD_LAYER_PATH` 指向它的 `Bin` 文件夹。以管理员身份运行的程序，Vulkan 加载器会忽略这个变量。

<a id="help"></a>
## 遇到问题

| 情况 | 怎么办 |
|---|---|
| 找不到显卡 | 更新显卡驱动。Vulkan 需要 1.3 版，在 macOS 上由 KosmicKrisp 或 MoltenVK 提供。Windows 上可以加 `--api d3d11` |
| 室外的地面是平的 | 用 `--grounds` 提供高度，见[场景](docs/zh-CN/places.md#ground) |
| 插件没有启动 | 窗口会写出文件和行号。上一个能用的版本继续运行 |
| 画面不对 | 加上 `--validate` 启动，把它写出的内容附在报告里 |

[MIT](LICENSE)。部分代码改编自 [OpenBRF Studio](https://github.com/zhangzhao-gg/openbrf_studio)，见 [THIRD_PARTY.md](THIRD_PARTY.md)。WSE3 是独立的项目：没有使用 WSE 或 WSE2 的代码，和它们的作者以及 TaleWorlds 都没有关系。
