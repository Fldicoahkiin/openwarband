# OpenWarband

[English](README.md) · **简体中文**

OpenWarband（简称 OWB，中文叫 Open 战团）是《骑马与砍杀：战团》的开源引擎，用你自己的游戏文件运行战团的模组。它用 Rust 写成。

**它还在开发，还没有一个模组能从头玩到尾。** Native 能打开主菜单，打一场自定义战斗，直到分出胜负。Native 和《潘德的预言》的新战役能走过开局，来到[大地图](docs/zh-CN/map.md)，从一座城走到另一座城。模组脚本里还有[一些操作](docs/zh-CN/compatibility.md)没有做。接下来做什么见[路线图](docs/zh-CN/roadmap.md#order)。

**文档写的是引擎完成后的样子，没做到的前面有 `[ ]`。**

<a id="state"></a>
## 现在能做什么

- 打一场 Native 的自定义战斗，步行或骑马，对手有步兵、弓箭手和骑兵，从主菜单一直到分出胜负。
- 用鼠标在战役的[大地图](docs/zh-CN/map.md)上走，有白天和黑夜，能进城再出来。
- 走进 Native 的 554 个[场景](docs/zh-CN/places.md)，光照照原版自己的着色器来算。[还差的](docs/zh-CN/places.md#limits-today)：会动的物件不动；不打开[灯的影子](docs/zh-CN/visuals.md#lamps)时，灯光会穿墙。
- 放进自己的[模型和动作](docs/zh-CN/model.md)，GLB、FBX、PMX 等格式直接读。角色怎样走、出手、被打飞再爬起来，写在[一个文本文件](docs/zh-CN/motion.md)里。
- 做[特效](docs/zh-CN/effects.md)，用几行着色器让模型的[表面](docs/zh-CN/surfaces.md)发光、溶解。
- 用 [Lua 插件](docs/zh-CN/script.md)把这些放进场景、接上按键，存盘就生效。
- 在窗口里或用文字命令[改场景](docs/zh-CN/editing.md)，查出悬空、埋进地里和堵路的东西。存成的文件能在 WSE2 里打开。
- 支持 [MCP](docs/zh-CN/ai.md) 的 AI 助手可以走动、截图、调数值、改场景。

<a id="try"></a>
## 跑起来

还没有可以下载的版本，要自己编译。先装 [Rust](https://rustup.rs) 1.99 或更新版本，Windows 上按提示装上 Visual C++ 生成工具。再在本页点 Code → Download ZIP，解压后在那个文件夹里打开终端，运行下面的命令。第一次编译会久一些。

```sh
cargo run --release --bin openwarband-window -- --game "C:/Games/MountBlade Warband" --module Native
```

`--game` 写你的游戏文件夹，里面有 `CommonRes`、`Textures` 和 `Modules`。打开的是主菜单，选自定义战斗。W A S D 走，鼠标转视角。按住左键往哪边移鼠标，就从哪边出手，松开挥出；右键格挡。按 Esc 放开鼠标，按 Alt+Enter 切换全屏。

只想走进一个场景，或者没有游戏也想试试：

```sh
cargo run --release --bin openwarband-window -- examples/plugins/blockman --game "C:/Games/MountBlade Warband" --scene scn_town_1_tavern
cargo run --release --bin openwarband-window -- examples/plugins/brawl
```

第一条让一个方块人走进酒馆，场景名在模组的 `scenes.txt` 里。第二条是在院子里和五个拿棍的人对打，不需要游戏的文件。其余选项见[运行](docs/zh-CN/script.md#run)。

显卡要支持 Vulkan 1.3。找不到显卡时先更新驱动，Windows 上可在命令最后加 `--api d3d11`。macOS 先运行 `brew install molten-vk vulkan-loader`，在一台 M1 上能画出主菜单和场景。Linux 能编译，画面还没在真机上试过，要先装什么见[参与开发](CONTRIBUTING.zh-CN.md#checks)。

出了问题请[提 issue](https://github.com/Fldicoahkiin/openwarband/issues)，附上终端的输出。画面不对时，先装 [Vulkan 校验层](CONTRIBUTING.zh-CN.md#checks)，加 `--validate` 再运行一次。

<a id="pages"></a>
## 去哪一页

| 你想 | 读 |
|---|---|
| 查自己的模组有多少操作能跑 | [模组兼容情况](docs/zh-CN/compatibility.md) |
| 用 Mod Organizer 2 装模组、排次序 | [Mod Organizer 2](docs/zh-CN/plugins.md#mod-organizer) |
| 写插件 | [Lua 插件](docs/zh-CN/script.md)，再查[全部函数](docs/zh-CN/script-api.md)和[参数](docs/zh-CN/parameters.md) |
| 放进模型或动作 | [模型的读取](docs/zh-CN/model.md)和[支持的格式](docs/zh-CN/content.md#formats) |
| 让角色走路、打斗、倒下 | [教程](docs/zh-CN/motion-tutorial.md)，再看[动作](docs/zh-CN/motion.md) |
| 做特效、声音和材质 | [特效](docs/zh-CN/effects.md)、[声音](docs/zh-CN/effects.md#sounds)、[表面](docs/zh-CN/surfaces.md) |
| 改变整个画面：影子、光和颜色 | [画面包](docs/zh-CN/visuals.md) |
| 给原版的东西换上新的模型和贴图 | [重制包](docs/zh-CN/remaster.md) |
| 改场景 | [改场景](docs/zh-CN/editing.md) |
| 看场景和原版差在哪里 | [场景](docs/zh-CN/places.md) |
| 在大地图上走，改它的样子 | [大地图](docs/zh-CN/map.md) |
| 不复制整个模组就改它的价格、兵种和脚本 | [改动模组的插件](docs/zh-CN/plugins.md) |
| 进服务器，或者自己开一个 | [和别人一起玩](docs/zh-CN/multiplayer.md) |
| 读写 `troops.txt` 这类数据表 | [模组](docs/zh-CN/modules.md) |
| 让 AI 玩、测试或改场景 | [AI 接口](docs/zh-CN/ai.md)和[它的工具](docs/zh-CN/ai-tools.md) |
| 查原版里人走多快、跳多高 | [量出来的数值](docs/zh-CN/measurements.md) |
| 看没做好的部分怎样设计 | [presentation 和其他界面](docs/zh-CN/screens.md)、[画面](docs/zh-CN/rendering.md)、[裂开的地面和墙](docs/zh-CN/breaking.md) |

<a id="relation"></a>
## 和原版、WSE2 的关系

OpenWarband 和 WSE2 一样有自己的程序，不用启动原版。它不改动原版的文件，原版和 WSE2 照常能用。做完以后，它默认和原版一样，每一块你都能用模组脚本、Lua 或动态库换成自己的。

OpenWarband 是非官方项目，和 TaleWorlds Entertainment 以及 WSE、WSE2 的作者没有关系，不含他们的代码，也不附带游戏文件。

<a id="test"></a>
## 测试和参与开发

从哪里入手、[测试](CONTRIBUTING.zh-CN.md#checks)要装什么、怎样把渲染器[装进自己的程序](CONTRIBUTING.zh-CN.md#library)，都在[参与开发](CONTRIBUTING.zh-CN.md)里。渲染器的结构见[设计](docs/zh-CN/design.md)，原版的规则从哪里查，见[来源](docs/zh-CN/provenance.md)。

<a id="thanks"></a>
## 致谢

OpenWarband 建立在这些人的工作上，列在这里不表示他们认可它：

- Warband Script Enhancer（WSE）由 cmpxchg8b 开发，[K700](https://github.com/Ruslan-700/WSE) 接着维护。它给模组加上新的操作、脚本和触发器，公开的源码让人看懂了原版引擎。
- cmpxchg8b 还重现了原版生成地形的算法（[TerrainGen](https://github.com/Swyter/warband-terraingen)，源码由 Swyter 找回），写了更快的模块系统编译器。
- [Warband Script Enhancer 2（WSE2）](https://github.com/Ruslan-700/WSE2-Releases)由 K700 开发，重写了游戏的主程序，带来几百个新操作、Lua 脚本和 64 位版本。
- [OpenBRF Studio](https://github.com/zhangzhao-gg/openbrf_studio) 由 zhangzhao-gg 开发，读取游戏资源的代码有一部分改编自它。
- Lav 等人写的 `header_operations expanded` 讲清了每个操作的含义和坑。
- 战团的模组开发者们给样本、提建议。
- TaleWorlds Entertainment 做出了这款游戏，并公开了模块系统。

[MIT](LICENSE)，改编自别人的部分见 [THIRD_PARTY.md](THIRD_PARTY.md)。Mount & Blade（骑马与砍杀）是 TaleWorlds Entertainment 的商标。
