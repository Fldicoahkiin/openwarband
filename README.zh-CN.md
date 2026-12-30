# OpenWarband

[English](README.md) · **简体中文**

OpenWarband（简称 OWB，中文叫 Open 战团）是开发中的开源引擎，用来运行《骑马与砍杀：战团》的模组，用 Rust 写成。它和战团的关系，就像 [OpenMW](https://openmw.org/) 和《上古卷轴 3：晨风》：它是一个独立的程序，读取你自己的游戏文件，代替游戏原来的程序。它用 Vulkan 1.3 或 Direct3D 11 画出画面，运行 Lua 插件。同一台电脑上的 AI 可以通过 [MCP](docs/zh-CN/ai.md) 使用它。

**它现在还不能玩模组。** 场景、动作、特效和插件已经能用。模组脚本、菜单、战斗和战役正在做，次序见[路线图](docs/zh-CN/roadmap.md#order)。

**这是非官方项目。** 它不是由 TaleWorlds Entertainment 或 WSE、WSE2 的作者制作或认可的，也没有使用他们的代码。它不附带游戏文件。

文档写的是 OpenWarband 完成后的样子。还在做的前面有 `[ ]`。其余的都已经能用，并且测试或测量过。

- [和原版游戏的关系](#relation)
- [它能做什么](#state)
- [试一试](#try)
- [该读哪一页](#pages)
- [不开窗口的命令](#commands)
- [当作库来用](#library)
- [测试](#test)
- [遇到问题](#help)
- [致谢](#thanks)

<a id="relation"></a>
## 和原版游戏的关系

OpenWarband 需要你自己拥有的游戏，从里面读取模型、贴图、场景和文字。它不使用、不修改、也不附带游戏的程序。

| | 怎样工作 | 运行的程序 |
|---|---|---|
| WSE | 载入到游戏的程序里，在里面扩展它 | 游戏的 |
| WSE2 | 重新实现了游戏，自带程序 | WSE2 的 |
| OpenWarband | 从零写成，读取游戏的文件，自带程序 | OpenWarband 的 |

- **可以同时装着。** 游戏、WSE2 和 OpenWarband 互不影响，想用哪个就启动哪个。以后去掉 OpenWarband，游戏还是原来的样子。
- **为什么要有自己的程序：** 画面、骨架、动作和主循环都在程序内部。OpenWarband 对每一样都有自己的实现，所以能决定它们怎样工作，也能在别的系统上运行。
- **代价：** 游戏的程序做的事都要重新写一遍。战斗和战役还没有，所以完整的一局现在要用原版或 WSE2 来玩。

<a id="state"></a>
## 它能做什么

**角色**

- 能读 GLB、glTF、FBX、PMX、VMD、BVH、OBJ、SMD 和 BRF 里的模型和动作，一副骨架最多 65,536 根骨头。[模型的读取](docs/zh-CN/model.md)列出了每种格式会丢什么
- 脚本能摆放每一根骨头，每秒 60 次。同样的输入在每秒 15、60、144 张画面下，得到的骨头逐位相同
- 一个[文字文件](docs/zh-CN/motion.md)写明角色怎样动。任意两个动作相接都不跳，脚落在哪里就留在哪里
- 人会踉跄、滑退、被打飞撞墙，再从躺着的姿势爬起来。人多时挤着打一个，和[原版](docs/zh-CN/measurements.md#crowd)一样近。有一个程序不开窗口就能[拍下来](docs/zh-CN/motion-tutorial.md)
- [插件](docs/zh-CN/script.md#people)放出按这些文件行动的人，指挥他们，并得知谁打中了谁。保存文件就重新读取
- [ ] 游戏运行时改骨架：断肢、抓住敌人、把一段身体交给物理
- [ ] 头发、裙摆和披风会摆动，MMD 模型带着它们跳舞

**特效和表面**

- 痕迹、粒子、声音和镜头震动写在[一个文字文件](docs/zh-CN/effects.md)里
- 表面会蠕动、鼓起、发光、溶解，只要写[几行着色器](docs/zh-CN/surfaces.md)，每个角色有自己的数值
- [ ] 拖尾和灯光挂在骨头上
- [ ] 地面和墙能[裂开](docs/zh-CN/breaking.md)，碎块保持原来的样子，人能走进坑里

**画面**

- Vulkan 1.3 和 Direct3D 11 用同一份着色器，两边的画面[由测试比较](docs/zh-CN/design.md#checking-the-pictures)
- 软边影子、高光、环境光遮蔽和抗锯齿，用同一场景里的一千名士兵量过用时
- 亮处有光晕，眼睛会适应暗处和亮处
- [ ] 一条街的灯、水、雾和光束
- [ ] 来回反射的光、镜面反射和放大
- [ ] 光线追踪，和上百万面的模型

**做模组**

- 用 Lua 写插件，保存文件就重新加载
- 用[文字命令](docs/zh-CN/editing.md)改场景，两份场景的差别也能列成这样的命令。能查出悬空、埋住和堵路的东西，存成的文件 WSE2 也能打开
- [ ] 特效、动作和插件的每个数值，都能边玩边在面板里调
- 人[在窗口里](docs/zh-CN/editing.md#window)、AI [通过 MCP](docs/zh-CN/editing.md#ai)，改同一份场景
- [ ] WebAssembly 和动态库写的插件，和能自动装上前置的插件索引

**AI**

- 本机的 AI [通过 MCP](docs/zh-CN/ai.md) 走动、观察、截图、改数值、重放录制
- [ ] 它能做场景、特效和角色
- [ ] 它能从建角一直玩到当上领主，能测试模组并写出报告

**游戏**

- 能载入并画出 Native 的 554 个场景，带着它们的碰撞体、灯光和火焰。[场景](docs/zh-CN/places.md)拿其中五个和游戏对比，列出了差别
- [ ] 这些场景里的河流和海
- [ ] Native 的战斗、攻城和战役，能存档读档
- [ ] 《潘德的预言》和《维京征服》，直接用它们原来的文件
- [ ] 大规模战斗每帧的用时，在同一台电脑上不超过 WSE2

**在哪里运行**

- 64 位 Windows，和给 32 位程序用的 C 库。在 Linux 和 macOS 上能编译，并通过不需要显卡的测试
- [ ] 在 Linux 和 macOS 上玩
- [ ] 下载就能用，不需要编译

<a id="try"></a>
## 试一试

需要 [Rust](https://rustup.rs)，和支持 Vulkan 1.3 的显卡；在 Windows 上也可以用 Direct3D 11。

```sh
cargo run --release --bin openwarband-window -- examples/plugins/blockman
```

W A S D 走，空格跳。点一下窗口，鼠标归游戏；按 Esc 还回来，再按一次关闭窗口。`examples/plugins/brawl` 是一场打斗：五个拿棍的人朝你走来，鼠标左键打。有自己的游戏时，可以走进它的场景：

```sh
cargo run --release --bin openwarband-window -- examples/plugins/blockman --game "C:/Games/MountBlade Warband" --scene scn_town_1_tavern
```

`--game` 写游戏的文件夹，里面有 `CommonRes`、`Textures` 和 `Modules`。室外地面的形状由游戏生成，不在任何文件里，[场景](docs/zh-CN/places.md#ground)一页写了怎样提供。

<a id="pages"></a>
## 该读哪一页

| 你想 | 读 |
|---|---|
| 写插件 | [Lua 插件](docs/zh-CN/script.md)，再看[全部函数](docs/zh-CN/script-api.md)和引擎的[参数](docs/zh-CN/parameters.md) |
| 放进模型或动作 | [模型的读取](docs/zh-CN/model.md)，和[支持的格式](docs/zh-CN/content.md#formats) |
| 让角色走路、打斗、倒下 | [教程：一个会打的角色](docs/zh-CN/motion-tutorial.md)，再看[动作](docs/zh-CN/motion.md) |
| 做特效和声音 | [特效](docs/zh-CN/effects.md) |
| 做会蠕动、发光、溶解的表面 | [表面](docs/zh-CN/surfaces.md) |
| 做界面，或者改模组的界面 | [界面](docs/zh-CN/screens.md) |
| 让 AI 来玩或测试 | [AI 接口](docs/zh-CN/ai.md)，再看[它的工具](docs/zh-CN/ai-tools.md) |
| 了解游戏的场景怎样画出来 | [场景](docs/zh-CN/places.md) |
| 改场景、比较两份场景，或者检查场景里的问题 | [改场景](docs/zh-CN/editing.md) |
| 读或改模组的数据表 | [模组](docs/zh-CN/modules.md) |
| 看模组能跑到哪一步 | [模组能跑到哪一步](docs/zh-CN/compatibility.md) |
| 查原版里人走多快、跳多高、能上多陡的坡 | [量出来的数值](docs/zh-CN/measurements.md) |
| 使用或扩展渲染器 | [设计](docs/zh-CN/design.md) |
| 知道接下来做什么 | [路线图](docs/zh-CN/roadmap.md)、[模型、动画和特效](docs/zh-CN/content.md)、[画面](docs/zh-CN/rendering.md)、[裂开的地面和墙](docs/zh-CN/breaking.md) |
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

`cargo build --release -p openwarband-capi` 生成 `openwarband_c.dll`，给 C 和能调用 C 的语言用。接口在 [`openwarband.h`](crates/capi/include/openwarband.h)，[`frame.c`](crates/capi/examples/frame.c) 是一个完整的程序，画到它自己的 Direct3D 11 贴图里。

<a id="test"></a>
## 测试

```sh
cargo test                                      # 不需要显卡，也不需要游戏
OPENWARBAND_GAME=... OPENWARBAND_REFERENCE=... cargo test -- --include-ignored   # 两样都要，还要下面写的
python3 tools/docs.py                           # 每一页的两种语言，和全部链接
```

`OPENWARBAND_REFERENCE` 是一个文件夹，放着从你自己的游戏里量出的数据：`props` 是物件的位置，`ground` 是地面的高度，格式写在 `crates/cli/tests/scenes.rs` 里。

第二条命令还需要 Windows、Visual C++、带 numpy 和 Pillow 的 Python，以及 Vulkan 校验层。校验层没有载入时，Vulkan 的测试全部失败。可以安装 [Vulkan SDK](https://vulkan.lunarg.com/sdk/home)，也可以把它复制过来，用 `VK_ADD_LAYER_PATH` 指向它的 `Bin` 文件夹。以管理员身份运行的程序，Vulkan 加载器会忽略这个变量。

<a id="help"></a>
## 遇到问题

| 情况 | 怎么办 |
|---|---|
| 找不到显卡 | 更新显卡驱动。Vulkan 需要 1.3 版，在 macOS 上由 KosmicKrisp 或 MoltenVK 提供。Windows 上可以加 `--api d3d11` |
| 室外的地面是平的 | 用 `--grounds` 提供高度，见[场景](docs/zh-CN/places.md#ground) |
| 插件没有启动 | 窗口会写出文件和行号。上一个能用的版本继续运行 |
| 画面不对 | 加上 `--validate` 启动，把它写出的内容附在报告里 |

<a id="thanks"></a>
## 致谢

没有前人的努力，就没有今天的 OpenWarband。

- **Warband Script Enhancer（WSE）** 由 cmpxchg8b 创始，[K700](https://github.com/Ruslan-700/WSE) 接着维护。它给模组加上了游戏原本没有的操作、脚本和触发器，还修好了引擎的一些错误。它公开的源码也让人看懂了原版引擎的结构。cmpxchg8b 还写出了原版的地形生成（[TerrainGen](https://github.com/Swyter/warband-terraingen)，由 Swyter 找回）和更快的模块系统编译器。
- **[Warband Script Enhancer 2（WSE2）](https://github.com/Ruslan-700/WSE2-Releases)** 由 K700 开发。它重新实现了游戏的主程序，带来几百个新操作、Lua 脚本和 64 位版本。它仍在更新。
- **[OpenBRF Studio](https://github.com/zhangzhao-gg/openbrf_studio)** 由 zhangzhao-gg 开发，用来读取和展示游戏的资源，OpenWarband 有一部分代码改编自它。
- **Lav** 等人写的 `header_operations expanded`，把每个操作的含义和坑都讲清楚了。
- **战团的模组开发者们** 出主意、给样本、提建议，说出了他们需要什么。
- **TaleWorlds Entertainment** 做出了这款游戏，并公开了模块系统，才有了后来的一切。

列在这里，不表示他们认可 OpenWarband，或要为它负责。

[MIT](LICENSE)。部分代码改编自 [OpenBRF Studio](https://github.com/zhangzhao-gg/openbrf_studio)，见 [THIRD_PARTY.md](THIRD_PARTY.md)。Mount & Blade（骑马与砍杀）是 TaleWorlds Entertainment 的商标，这里只用来说明引擎适用于哪个游戏。
