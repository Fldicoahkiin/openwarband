# 模型和动作的读取

[README](../../README.zh-CN.md) · [设计](design.md) · [模型、动画和特效](content.md) · **模型的读取** · [来源](provenance.md) · [English](../model.md)

`openwarband-model` 把 GLB、glTF、FBX、PMX、VMD、BVH、OBJ 和 SMD 读成同一种内部的样子。动画、物理和绘制只认这种样子，不问文件原来是什么格式。

- [读一个模型，摆一个姿势](#use)
- [一个模型由什么组成](#form)
- [格式](#formats)
- [坐标轴和单位](#axes)
- [动作](#motions)
- [MMD 骨架](#mmd)
- [丢了什么](#losses)
- [没有检查过的文件](#limits)
- [加一种格式](#add)
- [怎样检验](#checks)
- [要多久](#time)
- [为什么这样选](#decisions)
- [用到的库和许可证](#libraries)
- [还在做的](#missing)

<a id="use"></a>
## 读一个模型，摆一个姿势

```rust
use openwarband_model::{Readers, Rig};

let readers = Readers::default();
let model = readers.open("figure.pmx")?;
let motion = readers.open("dance.vmd")?;

// 按名字把动作对到模型上。对不上的列在 `binding.losses` 里。
let (clip, binding) = motion.clips[0].bind(&motion, &model);

let rig = Rig::new(&model);
let mut pose = model.rest();
clip.apply(&model, 2.5, &mut pose);
let solved = rig.solve(&pose);
```

`solved.nodes` 是每根骨头的矩阵，`solved.morphs` 是每个形变的权重，`solved.shapes` 是每个网格要用的形状。`Skin::matrices` 把它们变成显卡蒙皮用的矩阵。`Model::deform` 在处理器上做同样的事，每个顶点受多少根骨头影响都可以。

`Readers::open` 从文件夹里读。要从压缩包里读，实现 `Files`，再把 `Source` 交给 `Readers::read`。

`crates/model/examples` 里有两个程序：`inspect` 列出文件里有什么，`picture` 用 `openwarband-render` 画出模型。

```text
cargo run --release -p openwarband-model --example inspect -- --losses models
cargo run --release -p openwarband-model --example picture -- figure.png figure.pmx --motion dance.vmd --time 2.5
```

<a id="form"></a>
## 一个模型由什么组成

| 部分 | 内容 |
|---|---|
| `nodes` | 骨头，和其他一切有位置的东西：名字、上级、静止时的变换。最多 65,535 个 |
| `meshes` | 顶点、三角形、任意多套贴图坐标、每个顶点不限个数的骨头和权重，以及只记录动了哪些顶点的形状 |
| `skins`、`placements` | 哪些节点带动网格，每个网格显示在哪里 |
| `materials`、`textures`、`images` | 颜色是线性的。表面的反光保留文件里的说法：金属度和粗糙度、高光和光泽，或带指数的老式高光。图片在 `Image::decode` 以前保持压缩 |
| `morphs` | 一个控制项改变什么：形状、骨头、材质、别的形变，或对刚体的冲击 |
| `constraints` | IK、付与（一根骨头接过另一根的一部分动作）、固定轴，以及跟随别的模型的骨头 |
| `bodies`、`joints` | 刚体和弹簧。只读出来，不模拟 |
| `clips` | 动作，保留文件里的关键帧和曲线 |
| `about` | 版权、作者的说明，和写出文件的程序 |
| `losses` | 哪些内容和文件里不一样 |

模型交出来以前，所有编号都检查过。用模型的代码不用再查一遍。

<a id="formats"></a>
## 格式

读取器按内容认文件，扩展名写错也没关系。

| 格式 | 读什么 |
|---|---|
| GLB、glTF 2.0 | 网格、任意多骨头的蒙皮、形变、三种插值、稀疏和整数的数据、Draco、meshopt、PNG、JPEG、WebP、KTX2 和 DDS 图片、贴图坐标变换、金属度和粗糙度、高光和光泽、发光、不受光的表面 |
| FBX，二进制和文本 | 网格、蒙皮（包括双四元数）、形变、材质和内嵌的图片、带切线的曲线、各种转轴顺序、前后附加的旋转、枢轴、多段动作、只有动作的文件 |
| PMX 2.0 和 2.1 | 软体以外的全部：各种蒙皮、全部形变、骨头的顺序、IK、付与、固定轴、卡通色阶、球面贴图、描边、刚体和关节 |
| VMD | 骨头、表情、镜头、灯光、IK 开关、显示和隐藏 |
| BVH | 骨架和动作，通道的顺序任意 |
| OBJ 和 MTL | 网格和材质 |
| SMD | 骨架、动作、带权重的网格，战团的和 Valve 引擎的都行 |

常见的文件有不守格式规定的地方时，按说得通的意思读，并写进损失列表。遇到 PMD、MD3、Blender、Maya、3ds Max 的文件和压缩包，提示会说明该导出成什么。

<a id="materials"></a>
### 画面上看得见材质的哪些部分

| | GLB、glTF | FBX、OBJ | PMX |
|---|---|---|---|
| 法线贴图 | 有强度，绿色朝上 | 绿色朝上 | 格式里没有 |
| 逐点的粗糙度和金属度 | 一张图：绿色是粗糙度，蓝色是金属度 | 两张灰度图合成一张 | 格式里没有 |
| 逐点的反射颜色和光泽 | 来自 `KHR_materials_pbrSpecularGlossiness` | 只有颜色，没有光泽 | 格式里没有 |
| 遮蔽 | 红色只挡住环境光 | 不读 | 格式里没有 |
| 自己发的光 | 带图 | 带图 | 格式里没有 |

图里的值和旁边的数字相乘。FBX 和 OBJ 里，有图就不看数字。

凹凸要知道图在表面上朝哪边走。文件带了切线就照用。没有的话，用 [MikkTSpace](http://www.mikktspace.com/) 算出来，这是 glTF 指定的办法，做法线贴图的程序大多也用它。切线跟着骨头转。身体左右共用半张图时，两边的凹凸都对。

一个角在一个材质的所有图里是同一个位置。有自己的贴图坐标或自己的缩放、和底色铺法不同的图会被略去，并给出提示。

<a id="axes"></a>
## 坐标轴和单位

结果用[渲染器](design.md)的坐标：右手系，Z 朝上，单位米，人物面朝 +Y，右手在 +X。

| 格式 | 文件里的右手、前、上 | 单位 |
|---|---|---|
| glTF | -X、+Z、+Y | 1 米 |
| FBX | 文件里写明 | 文件里写明 |
| PMX、VMD | -X、-Z、+Y，左手系 | 0.08 米 |
| BVH | -X、+Z、+Y | 按骨架判断 |
| OBJ | -X、+Z、+Y | 1 米 |
| 战团的 SMD | +X、+Y、+Z | 0.1 米 |
| Valve 引擎的 SMD | -X、-Y、+Z | 0.0254 米 |

BVH、SMD 和 OBJ 不写单位。前两种，读取器沿着骨头量出骨架上最远两端之间的长度，人从手到脚大约是 2.1 米，再取最接近的常用单位。这个长度不随姿势改变，所以模型和它的动作得到同一个单位。不是人那么大的东西，用 `Source::assume` 指定单位和坐标轴。取了哪个单位，写在损失列表里。

MMD 的一个单位取 8 厘米，常见的模型高约 20 个单位，就是 1.6 米。

<a id="motions"></a>
## 动作

一段动作给每个会动的节点一条轨道，关键帧照文件原样保留：阶梯、直线、带切线的三次曲线、VMD 的曲线，以及 FBX 那种关键帧两侧各有一个手柄的曲线。旋转也保留文件里的写法，四元数或绕三个轴的角度。所以动作可以再编辑而没有损失，占的内存也不超过文件本身需要的。

`Clip::apply` 把姿势改成某一刻的样子，动作里没有提到的部分不动。所以几段动作可以依次叠上去，例如一段管腿，一段管脸。

`Clip::bind` 按名字把一副骨架的动作换到另一副上。它不会按身材比例或不同的静止姿势调整。BVH 文件里没有静止时的旋转，所以它的动作只适合同样没有的骨架。

FBX 有些动作分不开平移、旋转和缩放：带枢轴又会转的节点、上级的缩放不往下传的节点、分在几层里的动作。这些按每秒 60 次取样，并写进损失列表。

<a id="mmd"></a>
## MMD 骨架

`Rig::solve` 按文件里的顺序计算骨架：

1. 骨头形变先改姿势。
2. 一层一层地算，先算物理之前的骨头，再算物理之后的。每根骨头接过付与，得到位置。不管文件里谁先谁后，上级总是先算。
3. 每一层的末尾，目标在这一层的 IK 链按目标的顺序转动各节，受影响的骨头再算一遍。

IK 的做法和 MMD 一样：从链的末端到根，每一节都把末端转向目标，第 `n` 节每次最多转文件里角度的 `n` 倍。前一半的迭代里，角度碰到限制会弹回来，后一半停在限制上。只能绕一个轴转的膝盖，从一开始就只绕这个轴转。

有固定轴的骨头，不管关键帧里是什么轴，都绕固定轴转同样的角度。

### 和别的程序对照

[mmd-anim](https://crates.io/crates/mmd-anim) 的作者在 MMD 9.32 里量过 15 条链，和一个目标已经到位的例子，数值写在它的测试里。全部相差不到 0.001 个 MMD 单位或弧度。

两个模型配四段舞蹈，和紧跟 MMD 做法的 mmd-anim 对照：

| | 位置 | 旋转 |
|---|---|---|
| 关掉 IK | 最多差 0.016 厘米 | 最多差 0.024° |
| 打开 IK，脚以外 | 最多差 0.76 厘米 | 最多差 1.07° |
| 打开 IK，脚 | 同上 | 通常一样。有些帧里，脚绕着脚踝到脚尖的线多转了一些，最多 58° |

脚的差别原因已经清楚。一条腿有两条链，一条管脚踝，一条管脚尖。mmd-anim 算第二条时，用的是第一条把腿移动以前脚尖的位置。换成这个做法，脚的差别不超过 0.64°。这里用的是脚尖现在的位置，脚和腿保持一致：在差别最明显的那一帧舞蹈里，两个模型的脚摆得一样；换成另一种做法，其中一个的脚踝会向旁边折过去。如果 MMD 自己确实是那种做法，这些帧在 MMD 里看起来会不同。

<a id="losses"></a>
## 丢了什么

读取器把没有接过来的内容逐项列出。每一项写明是什么、因此有什么不同、文件的作者可以怎样做：

```text
missing: the image `spa\skin.png` (entity not found). The surface has its plain colour. Keep the folders of the model together.
```

| 种类 | 意思 |
|---|---|
| unread | 文件里有，模型里没有 |
| changed | 换了一种形式，或依据了某个假设 |
| repaired | 文件不守格式的规定 |
| missing | 文件提到的东西找不到 |

相同的项只计数，不重复。超过 256 种以后，其余合成一项，写明数量。

<a id="limits"></a>
## 没有检查过的文件

模型从哪里来的都有。文件的任何一处都可能是错的，也可能是故意写错的。结果只会是报错或一个模型，不会崩溃，不会算个没完，也不会超过允许的内存。

| 限制 | 默认 |
|---|---|
| 一个文件 | 2 GB |
| 读出来的模型 | 64 MB；文件大小的 64 倍更大时用后者，最多 2 GB |
| 节点 | 65,535 |
| 一个模型提到的文件 | 4,096 个。每个只读一次，只在模型所在的文件夹和下级里找 |
| 一张图片的像素 | 任何文件都可以到 4096 x 4096。文件里每 16 个像素至少有一个字节时，可以到 8192 x 8192。单边不超过 16,384 |
| 解开一张图片用的内存 | 每个像素 32 字节，另加放表格的 8 MB |
| IK | 一个姿势里最多算 400 万次骨头位置。超出的链不算，并列出来 |
| 需要取样的 FBX 动作 | 第一层以外，最多经过 2000 万次动作层。超出的节点保持静止，并列出来 |

`Limits` 可以改前三项。读取器先付账，再申请内存，所以 1 KB 的文件声称有十亿个顶点时会马上报错。不占内存的工作，例如沿着上级一路找上去，也要付账。

**图片。** 模型的贴图一般最细就是 4096 x 4096；8192 x 8192 的照片或手绘贴图，文件远大于所需的 4 MB。内存对所有格式一样。实际用得最多的是把四种颜色依次存放的 JPEG，每个像素 19 字节；`tests/images.rs` 测量每种格式最不利的写法。WebP 和 KTX2 在几处写着尺寸，解开以前要全部一致。

只放行认识的写法。KTX2 里可以是 ETC1S、UASTC、RGBA、BC1、BC3、BC4、BC5 或 BC7，压缩方式要和它对应。WebP 里只能有一张不动的图片，各部分按规范里的顺序排列；会动的拒绝读取。交给解码器的，只有核对过的那一段。glTF 文件要求未知的扩展时拒绝读取。提示会写明不认识的是什么。

这些限制针对一个模型和一张图片。同时读很多个的程序，要自己限制数量。

别的库里的解码器中途崩溃时，读取器返回错误。原来的模型继续使用。

<a id="add"></a>
## 加一种格式

实现 `Reader`，加进列表。插件和库自带的读取器用同一个办法：

```rust
struct Triangles;

impl Reader for Triangles {
    fn name(&self) -> &str { "TRI" }
    fn extensions(&self) -> &[&str] { &["tri"] }

    fn recognize(&self, source: &Source) -> Certainty {
        if source.bytes.starts_with(b"TRI1") { Certainty::Yes } else { Certainty::No }
    }

    fn read(&self, source: &Source) -> Result<Model> { /* … */ }
}

readers.add(Triangles);
```

完整的例子在 `crates/model/tests/reader.rs`。要做到：

- 大小由文件决定的东西，先 `source.spend` 或 `source.spend_on`，循环里也一样。
- 坐标轴和单位用 `Space`：`Space::new` 可以写任意坐标轴，`point`、`rotation` 和 `Mesh::convert` 换算数值。
- 文件里提到的其他文件，用 `source.beside` 读。
- 漏掉、改动或假设的内容，都用 `losses.add` 加 `format_args!` 记下来。文字边写边截短。
- 之后会运行 `model.checked`。错误的编号在这里报错；无穷大和不是数字的数值会修好，并列出来。

一种格式要有三种测试：真实文件和别的程序的数值对照；把每个列表重复到文件有 1 MB（`tests/limits.rs`）；随机破坏（`tests/damage.rs`）。

<a id="checks"></a>
## 怎样检验

没有一个测试拿这个库自己的输出当答案。

| 格式 | 文件 | 对照 | 最大差别 |
|---|---|---|---|
| glTF | three.js、Babylon.js 和 Khronos 的 31 个 GLB | `tests/reference/gltf.py`，按规范用 numpy 写成 | 骨头是尺寸的 1e-6，顶点是 7e-7 |
| Draco、meshopt、KTX2 | 其中 6 个 | Google、meshoptimizer 和 Binomial 的 C++ 库 | 尺寸的 7e-7，图片逐位相同 |
| FBX | Mixamo 的 2 个文件 | `tests/reference/fbx.py`，按公开的格式说明用 numpy 写成，关键帧上和之间都比 | 4e-6 米 |
| FBX 的枢轴、转轴顺序和不往下传的缩放 | 测试里生成 | ufbx 自己的求值 | 2e-5 米 |
| PMX | 2 个模型 | mmd-anim 的解析器；它还写出 2.1 版，包含各种蒙皮、形变和关节 | 没有 |
| VMD | 4 段舞蹈和一段镜头 | mmd-anim，见[上文](#mmd) | |
| BVH | 一段 455 帧的动作捕捉 | `tests/reference/bvh.py` | 1e-6 米 |
| OBJ | trimesh 写出的 3 个模型 | 解析器 tobj | 1e-5 米 |

同一个模型的两种格式，读出来要一样：

| 模型 | 格式 | 最大差别 |
|---|---|---|
| 三个带动作的人物 | GLB，和脚本写出的 SMD、BVH | 4e-6 米 |
| 一个 MMD 模型和一段舞蹈，以及它的 62 个顶点形变 | PMX 加 VMD，和 mmd-anim 写出的 FBX | 1e-5 米 |
| 三件物品 | GLB，和 trimesh 写出的 OBJ | 1e-5 米 |

`tests/limits.rs` 把每种格式的每个列表、每种引用重复到文件有 1 MB，有单独的、很深的、很多的，也有一个模型配一段动作的。没有一个文件能超过 3 秒，或自身大小的 160 倍。ufbx 的内存不在这个计数里，它有自己的上限：模型还剩多少额度，结果和工作内存就各不超过多少。`tests/images.rs` 对图片做同样的事。`tests/damage.rs` 随机破坏真实文件：21 个模型和动作、10 张图片，每个 2,500 种破坏，结果都是报错或读出来，没有崩溃。

文件不在仓库里，所以需要它们的测试默认跳过：

| 变量 | 文件夹或程序 |
|---|---|
| `OPENWARBAND_MODELS` | GLB 和 FBX 文件 |
| `OPENWARBAND_MMD` | 带图片的 PMX 模型，和 VMD 动作 |
| `OPENWARBAND_BVH` | BVH 文件 |
| `OPENWARBAND_PYTHON` | 装有 numpy、trimesh 和 Pillow 的 Python。默认是 `python` |

```text
cargo test --release -p openwarband-model -- --include-ignored
cargo test --release -p openwarband-model --features official --test official -- --ignored
```

第二行会编译 C++ 的解码器，需要 CMake。它们用动态库形式的 C++ 运行库，所以在 Windows 上要加 `RUSTFLAGS="-C target-feature=-crt-static"`，并用单独的 target 文件夹。

<a id="time"></a>
## 要多久

发布版，单线程，四次里最快的一次，文件已在系统缓存里。图片读进来但不解开。

| 格式 | 文件 | 内容 | 用时 |
|---|---|---|---|
| GLB | 3.3 MB | 16,340 个顶点，67 个节点，18 秒动作，4 张图片 | 5.1 毫秒 |
| 用 Draco 的 GLB | 4.1 MB | 193,125 个顶点，214 个节点 | 91 毫秒 |
| 用 meshopt 和 KTX2 的 GLB | 0.3 MB | 4,368 个顶点，52 个形变 | 5.1 毫秒 |
| FBX | 3.7 MB | 35,440 个顶点，69 个节点，19 秒动作 | 35 毫秒 |
| 只有动作的 FBX | 1.6 MB | 65 个节点，20 秒动作 | 11 毫秒 |
| PMX | 4.4 MB | 28,529 个顶点，164 根骨头，57 个形变，22 张图片 | 8.0 毫秒 |
| VMD | 20.1 MB | 469 根骨头，12 秒，每帧都有关键帧 | 26 毫秒 |
| BVH | 0.2 MB | 19 个关节，15 秒 | 1.1 毫秒 |
| OBJ | 3.3 MB | 22,438 个顶点，3 张图片 | 21 毫秒 |
| SMD | 10.9 MB | 16,340 个顶点，65 根骨头 | 69 毫秒 |

在 AMD Ryzen 5 5600 上测得。

<a id="decisions"></a>
## 为什么这样选

**内部保留文件的曲线，不存逐帧的姿势。** 逐帧取样会让读取器简单些，代价是丢掉两帧之间曲线的形状，每根骨头每一帧都要占内存，动作以后也没法再编辑。为此，动作要认识五种曲线。

**材质保留文件里的说法。** 读的时候统一换成金属度和粗糙度，渲染器可以少处理一种情况，但换算以后回不去，老式材质的样子也会变。`openwarband-render` 自己有高光的换算。

**glTF 不用 `gltf` 这个库。** 它的检查会拒绝需要未知扩展的文件，Draco、meshopt 和 KTX2 也要调用的一方自己处理。用 serde 读 JSON 的代码量和绕开这些差不多，还能在使用内存以前先计数。

**FBX 用 ufbx。** 这种格式没有公开的规范。[ufbx](https://github.com/ufbx/ufbx) 能读很多版本的二进制和文本文件，直到现在的程序写出的。它只有一个 C 文件，许可证是 MIT 或公有领域，任何 C 编译器都能编译。Autodesk 自己的 SDK 不开源，只给 C++ 用。Rust 的 `fbxcel` 和 `fbx-reader` 只读出文件的树，曲线、枢轴和蒙皮要自己处理。

**OBJ 也用 ufbx，SMD 和 BVH 自己写。** 后两种都是一行一行的文字，难处在于各家的习惯不同，这一点没有哪个库能替我们决定。

**从网上来的数据，用 Rust 写的解码器。** 对测试过的文件，`draco-core`、`meshopt-pure` 和 `basisu` 的结果和 C++ 的库一样。它们不需要 CMake，出错时是能接住的 panic，不会破坏内存。C++ 的版本留在测试里。

**PMX、VMD 和 MMD 骨架自己写。** `mmd-anim` 两样都有，许可证是 MIT。但它有自己的模型和坐标轴，也只计算自己的那种形式，用它就要在引擎里走两条骨架的路。它在测试里当对照。

**不写回文件。** 读取器为游戏服务。要修改文件的工具，还需要读取器漏掉的那些内容。

<a id="libraries"></a>
## 用到的库和许可证

| 库 | 用途 | 许可证 |
|---|---|---|
| ufbx | FBX、OBJ | MIT 或公有领域 |
| draco-core | Draco | Apache-2.0 |
| meshopt-pure | meshopt | MIT |
| basisu | KTX2 里的 Basis Universal | Apache-2.0 |
| ruzstd | KTX2 里的 Zstandard | MIT |
| image | PNG、JPEG、WebP、TGA、BMP | MIT 或 Apache-2.0 |
| bevy_mikktspace | 切线 | MIT 或 Apache-2.0，加上 Zlib |
| encoding_rs | 名字里的 Shift-JIS 和 GB 18030 | MIT 或 Apache-2.0，以及 BSD-3-Clause |
| serde、serde_json | JSON | MIT 或 Apache-2.0 |
| glam | 向量和矩阵 | MIT 或 Apache-2.0 |
| thiserror | 错误 | MIT 或 Apache-2.0 |

只在测试里用：mmd-anim（MIT）、tobj（MIT），以及打开 `official` 功能时的 draco_decoder、meshopt 和 basis-universal（MIT 或 Apache-2.0）。

默认用到的库里，只有 ufbx 不是 Rust。

<a id="missing"></a>
## 还在做的

- [ ] 头发和裙摆会摆动。刚体和关节已经读出来，等着接上物理。
- [ ] 把动作调整到身材比例不同或静止姿势不同的骨架上。
- [ ] PMX 2.1 的软体，glTF 和 FBX 的灯光和镜头，以及读取器列出的其他内容。
- [ ] 和材质的底色铺法不同的图，例如事先算好的明暗。
- [ ] FBX 的光泽图，以及到边缘就停住或者镜像、而不是从头重复的图。
- [ ] SMD 文件里让脸动起来的顶点（`vertexanimation`）。
- [ ] 每种格式的每个部分都用真实文件对照。下面这些没有找到真实文件，只和别的程序或测试写出的文件对照过：PMX 2.1、球面蒙皮（SDEF 和 QDEF）、不含来源自身付与的付与、带镜头、灯光或 IK 开关的 VMD、glTF 里旋转的贴图，FBX 的形变、文本文件和内嵌图片，以及全部的 SMD 和 OBJ。解开 ETC1S 图片要多少内存，只用一张真实图片量过，没有造出最不利的写法。
