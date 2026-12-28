# 渲染器设计

[README](../../README.zh-CN.md) · **设计** · [来源](provenance.md) · [English](../design.md)

`wse3-render` 是一个渲染库。调用方每帧描述要画什么，它用 Vulkan 或 Direct3D 11 画进调用方拥有的一张图。它不开窗口、不占消息循环、不建线程，所以在独立程序里和在别人的进程里用法相同。

| 包 | 内容 |
|---|---|
| `wse3-render` | 渲染库：设备层、资源、每帧步骤。不知道战团的存在 |
| `wse3-assets` | 战团的文件：BRF 资源包、骨架、动作、物品表和皮肤表 |
| `wse3` | 无窗口命令行。输入 JSON，写出 PNG，用 JSON 回答 |

- [取舍](#取舍)
- [调用方给什么](#调用方给什么)
- [约定](#约定)
- [资源](#资源)
- [一帧](#一帧)
- [扩展](#扩展)
- [核对画面](#核对画面)
- [目前的限制](#目前的限制)

<a id="取舍"></a>
## 取舍

### 图形接口：Vulkan 1.3 和 Direct3D 11，前面是自己写的薄层

薄层只有一个接口 `gpu::Device`，两个后端各实现一遍。Vulkan 1.3 自带动态渲染和 synchronization2，省掉了渲染通道对象和大部分屏障代码。Direct3D 11 最低要求功能级别 11_0，从这一级开始，顶点着色器能读原始缓冲、计算着色器[一定可用](https://learn.microsoft.com/en-us/windows/win32/direct3d11/overviews-direct3d-11-devices-downlevel-intro)。驱动到不了 Vulkan 1.3 的 Windows 机器由它覆盖。

| 候选 | Direct3D 11 | Vulkan | 没有选的原因 |
|---|---|---|---|
| [wgpu 31](https://github.com/gfx-rs/wgpu#supported-platforms) | 没有，[0.19 版移除](https://github.com/gfx-rs/wgpu/blob/trunk/CHANGELOG.md) | 有 | 两个必需的后端缺一个 |
| [NVRHI](https://github.com/NVIDIA-RTX/NVRHI) | 没有，只有 Direct3D 12 和 Vulkan | 有 | 同上，而且只支持 64 位 |
| [SDL GPU](https://github.com/libsdl-org/SDL/blob/main/include/SDL3/SDL_gpu.h) | 没有，只有 Direct3D 12、Vulkan、Metal | 有 | 同上 |
| [bgfx](https://github.com/bkaradzic/bgfx) | 有 | 有 | 自带一套着色器方言和编译器，没有光线追踪接口，C++ |
| [Diligent Engine](https://github.com/DiligentGraphics/DiligentEngine) | 有 | 有，含光线追踪和网格着色器 | 最接近需要。它是一个庞大的 C++ 引擎层，还带着 Direct3D 12、Metal、OpenGL 和 WebGPU，它的对象模型会变成我们对外的接口 |

自己写的代价是大约 2600 行代码要维护，同步出错要自己负责。换来的是：一帧就是一份普通数据，哪个后端都能执行；共享贴图、使用宿主的设备都不用绕过第三方库；Vulkan 的功能不会被 Direct3D 11 能表达的范围卡住。

macOS 通过转换驱动运行 Vulkan。Khronos [推荐](https://khronos.org/blog/from-portability-to-conformance-a-new-chapter-for-layered-vulkan-on-apple)在 Apple 芯片加 macOS 26 上用 KosmicKrisp，更早的系统和 Intel Mac 继续用 MoltenVK。[MoltenVK 的文档](https://github.com/KhronosGroup/MoltenVK/blob/main/Docs/MoltenVK_Runtime_UserGuide.md)列出了动态渲染、synchronization2 和间接绘制计数，正是这个渲染器需要的。

### 着色器：WGSL，经 naga 转换

一份 WGSL 源码，变成 Vulkan 用的 SPIR-V 和 Direct3D 11 用的 HLSL 5.0。系统自带的编译器 `d3dcompiler_47.dll` 再把 HLSL 编译成 DXBC。创建渲染器时编译着色器。

| 路线 | 给 Vulkan | 给 Direct3D 11 | 额外文件 |
|---|---|---|---|
| **WGSL、naga** | 直接出 SPIR-V | HLSL 5.0，再用 FXC | 无，是一个 Rust 包 |
| [Slang](http://shader-slang.org/slang/user-guide/targets.html) | 直接出 SPIR-V | HLSL，再用 FXC | 每个平台都要带 Slang 编译器 |
| HLSL、DXC 加 FXC | DXC | FXC | 要带能输出 SPIR-V 的 DXC。Windows SDK 里的那个会报 `SPIR-V CodeGen not available` |
| WGSL、naga、SPIRV-Cross | 直接出 SPIR-V | SPIR-V 转 HLSL 5.0，再用 FXC | 多一个 C++ 编译步骤 |

Slang 的语言更好，有模块、泛型和接口。着色器代码多到 WGSL 不够用时，应该换成它。只有 `shader.rs` 知道用的是哪种语言。

naga 通过 Direct3D 12 的采样器堆读取采样器，声明里带寄存器空间，FXC 编译着色器模型 5.0 时会拒绝（错误 X3721）。`shader.rs` 把这些声明改写成普通的采样器寄存器，遇到不认识的写法就报错。因此 naga 的版本是固定的。

### 语言：Rust

- naga、`ash`、`gpu-allocator` 和微软的 `windows` 绑定都是现成的包，除了链接器，编译不需要别的 SDK。
- 解析资源包要读来自 MOD 的不可信文件。越界会变成 `Err`，不会变成内存错误。
- C 接口可以给任何语言用。

另一个选择是 C++。它的图形库最多，但这里需要的 Rust 都有。

### 战团文件：自己的读取代码

[OpenBRF Studio](https://github.com/zhangzhao-gg/openbrf_studio)（MIT）读取同样的文件。它的库是为编辑器写的：贴图解码不对外，返回的是 RGBA，而显卡要的是压缩块，还总要带上更新和迁移的代码。这里的解码代码改写自它，许可证在 [THIRD_PARTY.md](../../THIRD_PARTY.md)。

<a id="调用方给什么"></a>
## 调用方给什么

资源提前建好，用句柄引用。库不会自己去找任何东西。

| 资源 | 数据 |
|---|---|
| 网格 | 内存里的顶点：位置、法线、切线、贴图坐标、颜色、四个骨头编号和权重。16 位或 32 位索引。可以是静态的，也可以是动态的，动态网格每帧都能换顶点 |
| 贴图 | DDS 文件路径、内存里的 DDS，或带各级 mip 的原始像素。标明是颜色（sRGB）还是数据 |
| 材质 | 底色贴图和法线贴图、颜色、透明方式、是否双面 |
| 目标图 | 尺寸和格式：`Rgba8`、`Bgra8` 或 `Rgba16Float`。可以选择能与别的设备共享 |

然后每帧给一个 `Frame`：

| 字段 | 内容 |
|---|---|
| `camera` | 位置；右、上、前三个轴；近平面上的左、右、下、上；近、远。视锥可以左右不对称 |
| `lights` | 任意数量的平行光和点光 |
| `sky`、`ground` | 来自上方和下方的环境光 |
| `fog`、`background`、`time` | 雾的颜色和每米密度、背景色、秒数 |
| `output` | 曝光，是否做色调映射 |
| `joints` | 这一帧所有骨架的骨骼矩阵，一个接一个 |
| `draws` | 网格、材质、世界变换、颜色、贴图偏移，以及 `joints` 中的一段 |

绘制项用起始下标和数量指明自己的骨骼矩阵，所以同一个人的各个部件共用一份矩阵，骨架有多少骨头也没有限制。列表不需要排序，网格和材质都相同的绘制项会合并成一次实例化调用。

画面尺寸属于目标图，不在每帧数据里。

`Vertex`、`Affine`、`Camera`、`Light`、`Fog`、`JointRange` 和 `Draw` 是 `repr(C)`，不含指针，C 接口可以原样传递它们的数组。`Frame`、`MeshData`、`TextureSource`、`Material`、`Alpha` 和 `TargetDesc` 是 Rust 类型，要另写对应的 C 结构体。`LightKind` 和 `Output` 里的 `bool` 也要换成整数，传入时检查。C 接口还会带版本号，并在边界上把 panic 变成错误。

`Rgba16Float` 目标图得到线性 HDR，不经过输出步骤。

<a id="约定"></a>
## 约定

- 世界坐标是右手系，Z 向上，单位是米。人物面向 +Y，右手在 +X 一侧。战团的文件就是这样存的，所以资源不用换算。
- 矩阵是三行、每行四个数，乘在列向量左边。每行第四个数是平移。
- 逆时针的三角形朝向观察者。
- 贴图坐标的原点在图片左上角。法线贴图的绿色指向图片下方。
- `Vertex::tangent.w` 是正负号，使 `cross(normal, tangent) * w` 指向图片下方。
- `Frame` 里的颜色是线性的。顶点颜色和颜色贴图是 sRGB。
- 深度是反向的：近平面为 1，远平面为 0。

左手系的宿主把变换、镜头轴和骨骼矩阵的一个轴取反，并反转三角形的绕向。

<a id="资源"></a>
## 资源

建资源时，数据先复制到显卡能读的内存，并登记一次上传。上传随下一帧一起提交，所以调用方可以把加载分摊到任意多帧。

最多有两帧同时在显卡上。每帧都变的缓冲为每一帧各留一份，写入会替换全部内容。被销毁的资源会保留到可能用到它的帧都完成。Direct3D 11 由驱动完成这两件事。

所有调用都来自同一个线程。`render` 提交后就返回，`read` 和 `wait` 会等到显卡完成。

Direct3D 11 的共享目标图是一张 `D3D11_RESOURCE_MISC_SHARED` 贴图。可以由渲染器创建并返回句柄，也可以打开调用方创建的句柄。Vulkan 后端有同样的两个调用，目前返回不支持。`VK_KHR_external_memory_win32` 可以导入同样的句柄。

<a id="一帧"></a>
## 一帧

1. **检查。** 每个句柄都存在，每段骨骼矩阵都在 `joints` 范围内，而且够网格使用。
2. **合批。** 按混合状态、材质和网格排序。半透明的最后画，由远到近。
3. **上传。** 写入帧常量、实例、骨骼矩阵和灯光。
4. **场景通道。** 顶点着色器为每个顶点混合四个骨骼矩阵，再应用实例变换。目标是 `Rgba16Float`，深度是 `Depth32Float`。
5. **输出通道。** 曝光、色调映射、sRGB 编码，写进调用方的目标图。

通道是数据：一个名字、几个附件、一份绘制调用列表。后端逐项执行。Vulkan 后端根据遇到的附件和绑定推出图像布局和屏障，Direct3D 11 后端负责解除会冲突的绑定。

显卡为 Radeon RX 6500 XT、处理器为 Ryzen 5 5600 时，发布版画 451 项绘制的一帧，占用调用线程 0.07 毫秒（Vulkan）或 0.13 毫秒（Direct3D 11），4496 项是 0.4 或 0.5 毫秒。完全不合批时，这四个数字是 0.09、0.15、0.6 和 0.7 毫秒。

蒙皮在顶点着色器里做。多个通道画同一个人物时，先用计算着色器蒙皮一次可以省去重复计算，但一千个各有一万个顶点的士兵，结果要占几百兆字节。光线追踪需要顶点在内存里，镜头附近的人物以后走那条路。

实例通过一条顶点流里的编号找到自己的数据。`SV_InstanceID` 和 `InstanceIndex` 对首个实例的处理不同，而且以后剔除着色器可以直接写这条流。

<a id="扩展"></a>
## 扩展

**加一个效果。** 写一个 WGSL 文件，在 `Renderer` 里创建它的管线，在场景通道和输出通道之间加一个通道。绑定从着色器里读出，不用另写。在 `Output` 里给它一个开关，自己做同类效果的调用方可以关掉它。

**只有一个后端有的功能。** `Capabilities` 说明设备能做什么，目前报告 `ray_query` 和 `mesh_shader`。代码询问能力，不询问是哪个后端。Direct3D 11 没有就不用，Vulkan 也不会被拖住。

**计算。** 显卡剔除需要第二种通道，里面是派发而不是绘制。要改的是 `Pass` 和 `shader.rs` 里的绑定读取。

**加一个后端。** 实现 `gpu::Device`：缓冲、贴图、管线、绑定、提交、读回。如果着色器格式既不是 SPIR-V 也不是 HLSL，在 `shader.rs` 里加上。对照测试随后就能用在它身上。

<a id="核对画面"></a>
## 核对画面

测试用游戏自己的文件，在同一块显卡上，经两个后端各画一遍士兵。

| 检查 | 限度 |
|---|---|
| 两个后端互相比较，关闭各向异性过滤 | 没有任何像素不同 |
| 同上，16 倍各向异性过滤。各个驱动的采样方式不同，透明度裁剪的边缘会有少数像素一边画、一边不画 | 平均差异小于 0.25（满分 255），差异超过 8 的像素不超过 0.3% |
| 轮廓和 `tests/reference/reference.py` 比较。这个脚本自己读取、摆姿势、投影和光栅化 | 不超过覆盖像素的 0.05% |
| 骨骼矩阵和同一个脚本比较 | 每个元素 0.00002 |
| 游戏动作里存的绑定姿势和骨架的静止姿势比较 | 1 毫米 |
| 皮肤和游戏给每根骨头的胶囊体比较 | 平均距离最多超出胶囊 4 厘米 |

比较还要求画面里有足够多被覆盖的像素，两张空图不会通过。依赖前几帧的效果在这些测试里必须关掉，或者从固定的历史开始。

仓库里没有游戏文件。这些测试标了 `ignore`，没有 `WSE3_GAME` 时运行会失败。

<a id="目前的限制"></a>
## 目前的限制

- 光照是 Lambert 加环境光。高光贴图、基于物理的材质、阴影、环境光遮蔽和时间性抗锯齿还没有。
- 每个像素都计算每一盏灯。点光很多时需要分簇。
- 只能输出到图片，还不能显示到窗口。
- C 接口已经留好位置，还没有写。
- 块压缩贴图的边长必须是 4 的倍数，这是 Direct3D 11 的要求。
- 没有切线的网格不使用法线贴图。
- 人物没有头发和胡子，脸都用皮肤表里的第一张。
- 在 64 位 Windows 上测过。macOS 的代码能编译，还没有运行过。Linux 没有编译过。
