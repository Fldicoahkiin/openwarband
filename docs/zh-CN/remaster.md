# 代替原版的模型和贴图

[README](../../README.zh-CN.md) · [场景](places.md) · [画面包](visuals.md) · [模型的读取](model.md) · **重制包** · [English](../remaster.md)

重制包是一个文件夹，给游戏里已经有的东西换上新的模型和贴图。每个文件的名字，就是它要代替的那样东西的名字。没有对应文件的都保持原样，人走路和碰撞也和原来一样。

- [用一个重制包](#use)
- [从一只木桶开始](#first)
- [模型](#meshes)
- [人穿的和拿的](#worn)
- [大地图上的图标](#icons)
- [材质](#materials)
- [旧材质和旧贴图](#replace)
- [同时用几个](#order)
- [显存](#memory)
- [打包给玩家](#pack)
- [出错的时候](#mistakes)
- [上限](#limits)

<a id="use"></a>
## 用一个重制包

重制包就是一个插件，里面可以只有 `remaster` 文件夹。给它起个名字，放进插件文件夹：

```text
plugins/
  my-remaster/
    remaster/
      meshes/barrel.glb
      materials/old_planks/color.webp
```

它和别的插件一样，在 [`plugins.txt`](script.md#folder) 里打开、关闭和调整先后。不想装、只想看看，就写它的文件夹：

```sh
cargo run --release --bin openwarband-window -- --game "C:/Games/MountBlade Warband" --scene scn_village_1 --remaster my-remaster
cargo run --release -- place scn_village_1 --game "C:/Games/MountBlade Warband" --remaster my-remaster --out village.png
```

第二条命令画一张图，并列出哪样东西来自哪个重制包，写在 `loaded` 下的 `remaster` 里。加上 `--set remaster.on=off` 画的就是原版。窗口开着时保存一个文件，场景会重新载入，游戏在里面接着进行。

<a id="first"></a>
## 从一只木桶开始

1. **找到名字。** Native 的木桶是网格 `barrel`。[OpenWarband Remaster 的清单](https://github.com/Fldicoahkiin/openwarband-remaster/tree/main/lists)里有全部物件的名字和尺寸。
2. **建模。** 用 Blender，1 个单位是 1 米，正面朝 -Y，Z 朝上。原点和大小照原版。物体起名 `barrel`。
3. **加上更粗的几级**，做成另外的物体 `barrel.lod1` 和 `barrel.lod2`，每一级的三角形约是上一级的三分之一。
4. **材质起名** `materials/old_planks`。模型里关于材质的内容只有这个名字。
5. **导出**成 glTF 2.0，格式选 GLB，带法线和 UV，不带图片，存到 `my-remaster/remaster/meshes/barrel.glb`。
6. **画材质。** 把 `color.webp`、`normal.webp` 和 `orm.webp` 放进 `my-remaster/remaster/materials/old_planks/`。
7. **检查：**

```sh
cargo run --release -- remaster check my-remaster --game "C:/Games/MountBlade Warband"
```

它会读每一个文件，和原版比大小，列出所有问题。不写 `--game` 就不和原版比。

<a id="meshes"></a>
## 模型

`meshes/<名字>.glb` 代替叫这个名字的网格，包括它的所有部分和所有细节级别。不管游戏把它当物件、当人身上或放在场景里的物品、当马、当植物、当大地图上的图标，还是当整个房间，都会换掉。名字不分大小写。

| | |
|---|---|
| 坐标轴 | 照 glTF：Y 朝上，正面朝 +Z。Blender 导出时会自己转好 |
| 单位 | 米 |
| 细节级别 | 物体名是 `<名字>`、`<名字>.lod1` 到 `<名字>.lod4`，看起来越小就用越粗的。只有第一个必须有，但缺了后面的，远处的桶就和近处的一样费时间 |
| UV | 用第一套。V 轴指向图片下方，和 glTF 一样 |
| 切线 | 文件里没有就按 UV 算 |
| 压缩 | 能读 `EXT_meshopt_compression` 和 `KHR_draco_mesh_compression` |
| 材质 | 只看名字，以及是不是两面都看得见 |

骨架、动画和顶点颜色都不用。挡住人的仍然是原版的形状，所以人会走上去、靠上去的地方，轮廓要和原版一致。

<a id="worn"></a>
## 人穿的和拿的

名字用物品的网格名。在 `item_kinds1.txt` 里，它紧跟在网格数量后面：` itm_tutorial_spear Spear Spear 1  spear 0` 里就是 `spear`。靴子和手套的名字以 `L` 结尾时，还有一个以 `R` 结尾的网格，两边各要一个文件。投出去的东西，飞行时可能用另一个网格；剑鞘和箭袋也各是一个网格。

不用绑骨骼。把新盔甲放在原版所在的位置，手臂姿势也一样，引擎会让它的每个点跟着原版上最近那个点的骨头走。女式体型和握拳的手也这样搬过来。所以袖子、下摆和带子要贴近原版的位置。

有些物品上会画纹章。你的模型上该画纹章的那块表面，材质名就写原版的材质名，前面不加 `materials/`。`remaster check` 会把这些名字列在 `original_materials` 里。其他表面用你自己的材质。

- [ ] 脸、头发和胡子还不能重做

<a id="icons"></a>
## 大地图上的图标

名字用 `map_icons.txt` 里的网格名，比如 `player` 或 `castle_a`。原版会走动或转动的，你的模型也跟着动，做法和衣服一样。会动的图标合起来最多 200 万个点，每一帧都算。放不下的那个就站着不动，控制台里会说明。

<a id="materials"></a>
## 材质

`materials/<名字>/` 里是一种材质的几张图。模型里写 `materials/<名字>`，多少个模型共用都可以。

| 文件 | 内容 |
|---|---|
| `color` | 必须有。sRGB，不要画进光和影子。透明度低于一半的地方是洞 |
| `normal` | 切线空间的法线，绿色朝上 |
| `orm` | 红色是能照进来多少环境光，绿色是粗糙度，蓝色是 1 表示金属、0 表示其他 |
| `emission` | 表面自己发出的光 |

每张图可以是 WebP、PNG 或 KTX2。同时有几种时，先用 KTX2，再用 WebP，最后用 PNG。没有 `orm` 的表面当作比较粗糙、不是金属。

新物体的明暗照它代替的那件来算，所以颜色相同时，它和旁边的东西一样亮。高光和反射另外按粗糙度和金属度加上。原版有些墙只受一盏灯照亮，代替它们的也一样。

- [ ] `height` 还没有用上

<a id="replace"></a>
## 旧材质和旧贴图

大多数物体很久都不会有人重做。在那以前，有两种办法改变它们的样子。

**用材质换材质。** `replace.lua` 写明你的哪种材质代替游戏的哪种：

```lua
return {
	["planks"] = { material = "old_planks", metres = 2.0 },
	["planks_1"] = "old_planks",
}
```

`metres` 是图案重复一次盖住多少米，可以写 0.01 到 100。引擎会缩放每件物体的 UV，让整个表面平均下来正好是这个大小。只写名字时，UV 保持原样，适合排布和原版一样的贴图。

它用在物件和房间上。原版能看穿的地方，仍然按原版的规则看穿。人穿的和拿的不受影响。

**用图换图。** `textures/<名字>.webp` 代替游戏的同名贴图，名字里不写 `.dds`。用到那张贴图的地方都会换，衣服和武器也算。原版的规则全部不变，所以每个通道的含义要和原版那张一样。只有法线贴图例外：和这里其他的一样画成绿色朝上，引擎会转成原版规则要的样子。

<a id="order"></a>
## 同时用几个

两个重制包有同名的东西时，用排在后面的那个插件的；用 `--remaster` 写的文件夹又排在插件后面。每个名字各自这样决定。模型会在所有重制包里找材质，所以小的包可以用大包的材质，也可以换掉它们。

<a id="memory"></a>
## 显存

| 参数 | |
|---|---|
| [`remaster.on`](parameters.md) | 用不用重制包 |
| [`remaster.texture_size`](parameters.md) | 贴图最长的一边有多少像素，默认 2048 |
| [`remaster.memory`](parameters.md) | 一个场景里这些贴图一共最多多少 MB，默认 1024 |

一个场景的贴图超出这个数时，先把最大的缩小一半，直到放得下，日志里会写缩小了几张。WebP 和 PNG 的一个像素占四个字节，[下一节](#pack)的压缩文件占一个字节。自己做 KTX2 时，要把缩小的各级都存进去：没有它们的文件要解开才能缩小，解开后一个像素也占四个字节。

<a id="pack"></a>
## 打包给玩家

```sh
cargo run --release -- remaster pack my-remaster packed --size 2048
```

它把重制包重新写进空文件夹 `packed`：所有图存成 KTX2，用 BC7，法线用 BC5，最长的一边不超过 `--size`，可以写 1024、2048 或 4096。这样载入时间减半，显存只占四分之一。模型、`replace.lua` 和致谢之类的文本原样带上。每张图的宽和高都要是 4 的倍数。

<a id="mistakes"></a>
## 出错的时候

读不了的文件、缺了物体的模型、没有 `color` 的材质，都不会让游戏停下来。用到它的地方保持原版，其他的照常使用，日志里有一行写明是哪个文件、为什么。`remaster check` 能一次找出全部问题。

<a id="limits"></a>
## 上限

| | |
|---|---|
| 一个模型 | 256 MB，解开后 1 GB，每一级 400 万个三角形、256 种材质 |
| 一张图 | 256 MB，每边 4096 像素 |
| 一个文件夹 | 20,000 个文件 |
| 链接 | 插件的文件夹本身可以是指向别处的链接，里面的链接不会被打开 |

- [ ] 重制包里的树和草按物件的规则照亮，还不像原版那样四面一样亮
