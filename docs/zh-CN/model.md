# 模型和动作的读取

[README](../../README.zh-CN.md) · [模型、动画和特效](content.md) · **模型的读取** · [动作](motion.md) · [Lua 插件](script.md) · [English](../model.md)

GLB、glTF、FBX、PMX、OBJ 和 SMD 的模型放进插件的文件夹就能用，不用转换。先看引擎从一个文件里读出了什么，再不开窗口画一张图：

```sh
cargo run --release -p openwarband-model --example inspect -- --losses examples/figure/man.glb
cargo run --release -p openwarband-model --example picture -- man.png examples/figure/man.glb
```

`inspect` 列出骨头、三角形、材质、图片、形变和动作的数量，加上 `--losses` 列出[没能照原样读的内容](#losses)。`picture` 画出模型，旁边的柱子每 10 厘米一道线，能看出大小和朝向对不对。

- [放进插件](#use)
- [格式](#formats)
- [材质](#materials)
- [坐标轴和单位](#axes)
- [动作](#motions)
- [MMD 模型](#mmd)
- [丢了什么](#losses)
- [上限](#limits)
- [在 Rust 程序里用](#program)
- [加一种格式](#add)

<a id="use"></a>
## 放进插件

```lua
plugin.scene.add_model("statue.glb", 0, 5, 0, 0)          -- 摆着不动，只管画，不挡路
local golem = plugin.body("golem.glb")                     -- 骨头由插件每一步给出
local man = plugin.person("man.lua", 0, 6, 0, math.pi)     -- 自己会动，模型写在动画图 man.lua 里
```

三种用法的参数见 [`add_model`](script-api.md#plugin-scene-add-model)、[角色](script.md#model)和[人](script.md#people)，动画图的写法见[动作](motion.md)。存盘以后插件重新载入，换上新的模型。**图片单独存成文件时，改了图片要把模型也再存一次**，引擎看的是模型文件的时间；图片装在 GLB 里就没有这回事。

在游戏里，一个顶点只跟影响最大的四根骨头走。

- [ ] 在游戏里播放形变，例如表情。现在只有 `picture` 画得出来

<a id="formats"></a>
## 格式

引擎按内容认文件，扩展名写错也没关系。

| 格式 | 读什么 |
|---|---|
| GLB、glTF 2.0 | 网格、任意多骨头的蒙皮、形变、三种插值、稀疏和整数的数据、Draco、meshopt、PNG、JPEG、WebP、KTX2 和 DDS 图片、贴图坐标变换、金属度和粗糙度、高光和光泽、发光、不受光的表面 |
| FBX，二进制和文本 | 网格、蒙皮（包括双四元数）、形变、材质和内嵌的图片、带切线的曲线、各种转轴顺序、前后附加的旋转、枢轴、多段动作、只有动作的文件 |
| PMX 2.0 和 2.1 | 软体以外的全部：各种蒙皮、全部形变、骨头的顺序、IK、付与、固定轴、卡通色阶、球面贴图、描边、刚体和关节 |
| VMD | 骨头、表情、镜头、灯光、IK 开关、显示和隐藏 |
| BVH | 骨架和动作，通道的顺序任意 |
| OBJ 和 MTL | 网格和材质 |
| SMD | 骨架、动作、带权重的网格，战团的和 Valve 引擎的都行 |

常见的文件有不守格式规定的地方时，按说得通的意思读，并写进损失列表。遇到 PMD、MD3、Blender、Maya、3ds Max 的文件和压缩包，提示会说明该导出成什么。glTF 文件要求引擎不认识的扩展时拒绝读取，提示写明是哪一个。

- [ ] PMX 2.1 的软体，glTF 和 FBX 的灯光和镜头，以及 `--losses` 列出的其他内容
- [ ] SMD 文件里让脸动起来的顶点（`vertexanimation`）
- [ ] 每种格式的每个部分都用真实文件对照。下面这些只用别的程序或测试写出的文件对照过，读出来不对时请[提 issue](https://github.com/Fldicoahkiin/openwarband/issues) 并附上文件：PMX 2.1，SDEF 和 QDEF 蒙皮，不含来源自身付与的付与，带镜头、灯光或 IK 开关的 VMD，glTF 里旋转的贴图，FBX 的形变、文本文件和内嵌图片，全部的 SMD 和 OBJ

<a id="materials"></a>
## 材质

| | GLB、glTF | FBX、OBJ | PMX |
|---|---|---|---|
| 法线贴图 | 有强度，绿色朝上 | 绿色朝上 | 格式里没有 |
| 逐点的粗糙度和金属度 | 一张图：绿色是粗糙度，蓝色是金属度 | 两张灰度图合成一张 | 格式里没有 |
| 逐点的反射颜色和光泽 | 来自 `KHR_materials_pbrSpecularGlossiness` | 只有颜色，没有光泽 | 格式里没有 |
| 遮蔽 | 红色只挡住环境光 | 不读 | 格式里没有 |
| 自己发的光 | 带图 | 带图 | 格式里没有 |

GLB 和 glTF 里，图里的值和旁边的数字相乘。FBX 和 OBJ 里，有图就不看数字。

法线贴图的凹凸要知道图在表面上朝哪边走。文件带了切线就照用，没有的话用 [MikkTSpace](http://www.mikktspace.com/) 算出来，做法线贴图的程序大多也用它。身体左右共用半张图时，两边的凹凸都对。

一个材质的所有图要用同一套贴图坐标和同样的缩放。铺法和底色不同的图会被略去，并给出提示。

- [ ] 和底色铺法不同的图，例如事先算好的明暗
- [ ] FBX 的光泽图，以及到边缘就停住或者镜像、而不是从头重复的图

<a id="axes"></a>
## 坐标轴和单位

读进来以后都是 Z 朝上，单位米，人物面朝 +Y，右手在 +X。各种格式照下表换算：

| 格式 | 文件里的右手、前、上 | 单位 |
|---|---|---|
| glTF | -X、+Z、+Y | 1 米 |
| FBX | 文件里写明 | 文件里写明 |
| PMX、VMD | -X、-Z、+Y，左手系 | 0.08 米 |
| BVH | -X、+Z、+Y | 按骨架判断 |
| OBJ | -X、+Z、+Y | 1 米 |
| 战团的 SMD | +X、+Y、+Z | 0.1 米 |
| Valve 引擎的 SMD | -X、-Y、+Z | 0.0254 米 |

BVH 和 SMD 不写单位，引擎从骨架的大小猜：沿着骨头量出最远两端之间的长度，人从手到脚大约是 2.1 米，再取最接近的常用单位。取了哪个，写在损失列表里。不是人那么大的东西会猜错，存成 GLB 就写明了单位。

MMD 的一个单位取 8 厘米，常见的模型高约 20 个单位，就是 1.6 米。

<a id="motions"></a>
## 动作

[动画图](motion.md)用模型文件自己带的动作，按名字找。

- [ ] 动画图从另一个文件取动作，例如 VMD、BVH 和只有动作的 FBX。现在先在制作软件里把动作和模型存进同一个 GLB
- [ ] 把动作调整到身材比例不同或静止姿势不同的骨架上

关键帧和曲线照文件原样保留。FBX 有些动作分不开平移、旋转和缩放，按每秒 60 次取样，并写进损失列表：带枢轴又会转的骨头、上级的缩放不往下传的骨头、分在几层里的动作。

`picture` 能把另一个文件的动作放到模型上看，按名字对骨头，不按身材比例调整。BVH 文件里没有静止时的旋转，它的动作只适合同样没有的骨架：

```sh
cargo run --release -p openwarband-model --example picture -- figure.png figure.pmx --motion dance.vmd --time 2.5
```

<a id="mmd"></a>
## MMD 模型

PMX 直接读，不用减骨头，也不用合并贴图或烘成逐帧顶点。

| | 内容 | 在哪里能用 |
|---|---|---|
| 网格和贴图 | 全部 | 游戏和 `picture` |
| 骨架 | 全部骨头，包括 IK、付与（一根骨头接过另一根的一部分动作）和固定轴 | `picture`。在游戏里由插件给出骨头 |
| VMD 动作 | 骨头和表情的曲线、IK 开关 | `picture`，到游戏里见[动作](#motions) |
| [ ] 卡通色阶、球面贴图和描边 | 已经读出来，还不画 | |
| 刚体和关节 | 已经读出来，还不会摆动，见[身体物理](content.md#body) | |

- [ ] MMD 模型也能当游戏里的角色。引擎按标准的骨头名字认出头、手和脚，所以它能拿武器、戴头盔、有受击范围，也能播放原版的动作；反过来，VMD 的舞蹈也能用在别的人形模型上。认不准的地方在动画图里改

骨架按文件里的顺序计算：

1. 骨头形变先改姿势。
2. 一层一层地算，先算物理之前的骨头，再算物理之后的。每根骨头接过付与，得到位置。不管文件里谁先谁后，上级总是先算。
3. 每一层的末尾，目标在这一层的 IK 链按目标的顺序转动各节，受影响的骨头再算一遍。

IK 的规则和 MMD 一样：从链的末端到根，每一节都把末端转向目标，第 `n` 节每次最多转文件里角度的 `n` 倍。前一半的迭代里，角度碰到限制会弹回来，后一半停在限制上。只能绕一个轴转的膝盖，从一开始就只绕这个轴转。有固定轴的骨头，不管关键帧里是什么轴，都绕固定轴转同样的角度。

一条腿有脚踝和脚尖两条链时，算脚尖用的是它现在的位置。如果 MMD 用的是腿移动以前的位置，脚在个别帧里会和 MMD 不同，最多绕着脚踝到脚尖的线多转 58°。

很多 MMD 模型不允许转发或改用。发布以前先读随模型附带的说明。

<a id="losses"></a>
## 丢了什么

没有接过来的内容会逐项列出，用 `inspect --losses` 看。每一项写明是什么、因此有什么不同、文件的作者可以怎样做：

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
## 上限

超出下面的限制，或者文件写坏了，都只会得到一条报错，正在用的模型不受影响。

| | 最多 |
|---|---|
| 一个文件 | 2 GB |
| 读出来的模型占的内存 | 64 MB；文件大小的 64 倍更大时用后者，最多 2 GB |
| 骨头和其他节点 | 65,535。照[动画图](motion.md#limits)行动的人是 4,096 |
| 一个模型提到的文件 | 4,096 个。只在模型所在的文件夹和下级里找，不跟随链接 |
| 一张图片 | 任何文件都可以到 4096 × 4096。文件里每 16 个像素至少有一个字节时，可以到 8192 × 8192。单边不超过 16,384 |
| IK | 一个姿势里最多算 400 万次骨头位置。超出的链不算，并列出来 |
| 需要取样的 FBX 动作 | 第一层以外，最多经过 2000 万次动作层。超出的骨头保持静止，并列出来 |

图片里写着几处尺寸时，要全部一致。KTX2 里可以是 ETC1S、UASTC、RGBA、BC1、BC3、BC4、BC5 或 BC7。WebP 里只能有一张不动的图片。

<a id="program"></a>
## 在 Rust 程序里用

读取器是一个单独的库 `openwarband-model`，只读，不写回文件。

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

`Clip::apply` 只改动作里提到的骨头，所以几段动作可以依次叠上去，例如一段管腿，一段管脸。`Readers::open` 从文件夹里读；要从压缩包里读，实现 `Files`，再把 `Source` 交给 `Readers::read`。`Source::assume` 指定 BVH、OBJ 和 SMD 的单位和坐标轴，`Limits` 可以改前三项上限。这些限制针对一个模型和一张图片，同时读很多个的程序要自己限制数量。

| 一个 `Model` 里有 | 内容 |
|---|---|
| `nodes` | 骨头，和其他一切有位置的东西：名字、上级、静止时的变换 |
| `meshes` | 顶点、三角形、任意多套贴图坐标、每个顶点不限个数的骨头和权重，以及只记录动了哪些顶点的形状 |
| `skins`、`placements` | 哪些节点带动网格，每个网格显示在哪里 |
| `materials`、`textures`、`images` | 颜色是线性的。表面的反光保留文件里的说法：金属度和粗糙度、高光和光泽，或带指数的老式高光。图片在 `Image::decode` 以前保持压缩 |
| `morphs` | 一个控制项改变什么：形状、骨头、材质、别的形变，或对刚体的冲击 |
| `constraints` | IK、付与、固定轴，以及跟随别的模型的骨头 |
| `bodies`、`joints` | 刚体和弹簧。只读出来，不模拟 |
| `clips` | 动作，保留文件里的关键帧和曲线 |
| `about` | 版权、作者的说明，和写出文件的程序 |
| `losses` | 哪些内容和文件里不一样 |

模型交出来以前，所有编号都检查过，用模型的代码不用再查一遍。

<a id="add"></a>
## 加一种格式

实现 `Reader`，加进列表。`crates/model/tests/reader.rs` 里有这个例子的全部：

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

- [ ] 插件也能增加格式。现在要加进引擎自己的列表，在 `crates/model/src/format/mod.rs`

写的时候要做到：

- 大小由文件决定的东西，先 `source.spend` 或 `source.spend_on`，再申请内存，循环里也一样。沿着上级一路找上去这类不占内存的工作，也要先付账。
- 坐标轴和单位用 `Space`：`Space::new` 可以写任意坐标轴，`point`、`rotation` 和 `Mesh::convert` 换算数值。
- 文件里提到的其他文件，用 `source.beside` 读。
- 漏掉、改动或假设的内容，都用 `losses.add` 加 `format_args!` 记下来。文字边写边截短。
- 之后会运行 `model.checked`。错误的编号在这里报错；无穷大和不是数字的数值会修好，并列出来。

一种格式要有三种测试：真实文件和别的程序的数值对照；把每个列表重复到文件有 1 MB（`tests/limits.rs`）；随机破坏（`tests/damage.rs`）。需要真实文件的测试默认跳过，加 `--include-ignored` 运行，用这些变量指出文件在哪里：

| 变量 | 文件夹或程序 |
|---|---|
| `OPENWARBAND_MODELS` | GLB 和 FBX 文件 |
| `OPENWARBAND_MMD` | 带图片的 PMX 模型，和 VMD 动作 |
| `OPENWARBAND_BVH` | BVH 文件 |
| `OPENWARBAND_PYTHON` | 装有 numpy、trimesh 和 Pillow 的 Python。默认是 `python` |
