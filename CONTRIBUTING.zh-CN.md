# 参与开发

[English](CONTRIBUTING.md) · **简体中文**

<a id="start"></a>
## 从哪里开始

接下来做什么，按[路线图](docs/zh-CN/roadmap.md#order)的先后。动手前先读[来源](docs/zh-CN/provenance.md)：每条规则都要有依据，游戏本身的代码，不管是反编译的还是泄露的，都不收。

现在排在最前面的是模组脚本的操作。[模组兼容情况](docs/zh-CN/compatibility.md)列出模组用得最多、引擎还没有的操作。它们的编号、名称和参数已经写在 `crates/script/src/operations.txt` 里，还要写它们做什么。按种类写进同一个文件夹，并登记到同一个文件的 `OPERATIONS` 表里：兵种的操作写在 `crates/script/src/troops.rs`，就登记到 `troops.rs` 的表。新开一个文件时，把它的表加进 `crates/script/src/lib.rs` 的 `OPERATIONS`。测试放在 `crates/script/tests/scripts/`。

<a id="code"></a>
## 代码的规矩

引擎分成一个个包，都在 `crates/` 下。一个包只用同一层和下面几层的，所以渲染库不知道战团的存在，插件只看得见 `play` 给的函数。

| 从上到下 | 包 |
|---|---|
| 程序 | `window` 窗口，`server` 不带窗口的联机服务器，`cli` 命令行，`capi` 给 C 用的渲染库 |
| 接口 | `play` 步骤、输入和 Lua 插件，`net` 联机，`site` 摆好要玩的场景，`edit` 改场景，`agent` 给 AI 的工具，`mcp` 协议 |
| 引擎 | `stage` 场景，`mission` 场景里的人、马和队伍，`motion` 动作，`effects` 特效，`screens` 界面，`script` 模组脚本，`layers` 叠在模组上的插件和它们的清单 |
| 基础 | `render` 渲染，`surface` 作者写的表面，`visuals` 画面包，`remaster` 代替原版的模型和贴图，`assets` 游戏文件，`module` 数据表，`terrain` 地形，`model` 模型，`sound` 声音，`table` 文本文件和参数，`luajit`，`words` 中英文字，`version` 版本 |

- 公开的函数只声明一次，写明名称、类型、说明和会不会改变游戏。Lua 函数在 `crates/play/src/plugin/registry.rs`，AI 的工具在 `crates/agent/src/tools.rs`，参考文档从这里生成。
- 公开的函数只增加，不改含义。含义要变时用新的名字，旧的继续能用。
- 模拟按固定的步长推进，随机数有种子，输入是数据。同样的开头和输入要得到同样的结果，测试、重放和 AI 都靠这一点。
- 代码里的数要有出处：游戏的文件、原版的程序、公开的源码，或者原版没有、由引擎自己定的。都列在 [`tools/origins.tsv`](tools/origins.tsv)。照着量出来的结果凑出的数不算出处。
- 文件里写的数量、名字和大小，先检查，再花内存和时间。
- 玩家和作者看得到的文字，例如报错、设置和工具的说明，都有中文和英文。Rust 里用 `say!` 写，见 [`crates/words`](crates/words/src/lib.rs)；`prelude.lua` 里用 `say(en, zh, …)`。报错写明哪个文件哪一行、哪里不对、怎样改。

<a id="checks"></a>
## 测试

编译需要 [Rust](https://rustup.rs)。Windows 上还要 Visual C++，Linux 上还要 `libasound2-dev` 和 `libudev-dev`，macOS 的 Vulkan 由 KosmicKrisp 或 MoltenVK 提供。提交前运行这四条，不需要显卡，也不需要游戏：

```sh
cargo fmt --check
cargo clippy --workspace --all-targets
cargo test
python3 tools/docs.py
```

合并请求会在 GitHub 上再检查一遍，测试在 Windows、Linux 和 macOS 上各跑一次。

其余的测试会用显卡画图，或者和原版比较，要在 Windows 上运行。在 PowerShell 里：

```powershell
$env:OPENWARBAND_GAME = "C:/Games/MountBlade Warband"
$env:OPENWARBAND_REFERENCE = "C:/reference"
cargo test -- --include-ignored
```

| 要准备的 | 说明 |
|---|---|
| `OPENWARBAND_GAME` | 你的游戏文件夹 |
| `OPENWARBAND_REFERENCE` | 从你自己的游戏里量出的数据，放什么、什么格式写在 `crates/cli/tests/scenes.rs` 开头 |
| Python | 带 numpy 和 Pillow，用来算对照的画面 |
| Vulkan 校验层 | 装 [Vulkan SDK](https://vulkan.lunarg.com/sdk/home)，或者把它复制过来，用 `VK_ADD_LAYER_PATH` 指向它的 `Bin` 文件夹。macOS 见[下面](#macos-layer) |

**校验层没有载入时，Vulkan 的测试全部失败。** 以管理员身份运行的程序会忽略 `VK_ADD_LAYER_PATH`。

<a id="macos-layer"></a>
macOS 上用 Homebrew 装校验层，并在启动测试的那个 shell 里设好下面的变量。经 `/bin/sh` 运行的脚本会丢掉最后一个。不要把 Homebrew 的其他文件夹放进去，否则有窗口的程序会在 macOS 的图片库里崩溃。

```bash
brew install molten-vk vulkan-loader vulkan-validationlayers
export VK_LAYER_PATH=$(brew --prefix vulkan-validationlayers)/share/vulkan/explicit_layer.d
export DYLD_LIBRARY_PATH=$(brew --prefix vulkan-validationlayers)/lib
cargo test -p openwarband-render -- --ignored
```

测试里的数值来自独立的程序或测量，不能来自引擎自己。

新的画面效果先在 Vulkan 上做，再和 [Direct3D 11](docs/zh-CN/rendering.md#apis) 比较画面，并量用时，用同样的几个镜头：站着一千名士兵的村子、酒馆和城镇。代码怎样接进渲染器，见[设计](docs/zh-CN/design.md#extending)。

<a id="commands"></a>
## 不开窗口画图

命令行程序 `openwarband` 适合检查画面和写脚本。每个命令都用 JSON 回答，失败时退出码是 1；加 `--api d3d11` 用 Direct3D 11 画。

```sh
cargo run --release -- place scn_village_1 --game "C:/Games/MountBlade Warband" --out village.png
cargo run --release -- render examples/soldier.json --game "C:/Games/MountBlade Warband" --out soldier.png
cargo run --release -- compare one.png another.png --diff difference.png
```

`place` 画一个场景，它的选项和回答见[场景](docs/zh-CN/places.md#draw-a-place)。`tour` 把一个模组的场景全部载入一遍，列出缺少的东西。`scene` 输出一个场景的全部字段，`adapters` 列出显卡，`pose` 输出骨骼矩阵。

<a id="library"></a>
## 把渲染器装进自己的程序

渲染器是一个单独的库，不开窗口、不占消息循环、不建线程。

```rust
let mut renderer = Renderer::new(&DeviceOptions::default())?;
let mesh = renderer.create_mesh(&MeshData { vertices, indices, dynamic: false })?;
let material = renderer.create_material(&Material::default())?;
let target = renderer.create_target(&TargetDesc { size, format: TargetFormat::Bgra8, shared: false })?;
renderer.render(target, &frame)?;
```

C 和能调用 C 的语言用 `openwarband_c.dll`，由 `cargo build --release -p openwarband-capi` 生成，接口在 [`openwarband.h`](crates/capi/include/openwarband.h)，规则见[设计](docs/zh-CN/design.md#c-interface)。[`frame.c`](crates/capi/examples/frame.c) 是一个完整的程序，画到它自己的 Direct3D 11 贴图里。

<a id="scope"></a>
## 什么放在这个仓库

引擎、它的工具和文档，还有每个只演示一件事的小例子。完整的模组和演示放在各自的仓库里，引擎、测试和文档都不依赖它们。某个模组需要的功能，做成任何模组都能用的函数，做不成的留在那个模组里。

不要加入游戏、WSE2 或其他模组的文件。模型、声音和图片的许可证要允许转发，并在 [THIRD_PARTY.md](THIRD_PARTY.md) 里登记。

<a id="docs"></a>
## 文档

页面写给用它的人看：能做什么、怎样写、会得到什么、有什么限制。为什么这样做写在提交说明里，影响整个引擎的写进[设计](docs/zh-CN/design.md)。

每一页都有中文和英文，小节、表格和例子一致，改动在同一次提交里写进两边。

文档写引擎完成后的样子，读者可能去试、但还没做到的，前面加 `[ ]`。谁做完，谁在同一次提交里去掉它。加了给作者用的东西，同时写明怎么用，附一个能运行的例子。

<a id="commits"></a>
## 提交

动手做一批操作以前，先在 [issue](https://github.com/Fldicoahkiin/openwarband/issues) 里说一声，免得两个人做同一批。

用 [Conventional Commits](https://www.conventionalcommits.org) 的写法，一次提交只包含一个能单独撤回的改动。合并请求里写明文件格式、常数和公式的依据，可以用哪些见[来源](docs/zh-CN/provenance.md)。
