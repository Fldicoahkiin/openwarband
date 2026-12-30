# 模型、动画和特效

[README](../../README.zh-CN.md) · [路线图](roadmap.md) · **模型、动画和特效** · [Lua 插件](script.md) · [AI 接口](ai.md) · [English](../content.md)

模型、动作、特效、表面和声音都是插件文件夹里的普通文件，放进去就能用，不用转换，改了存盘就在正在运行的游戏里生效。下面让一个方块人在院子里绕圈走。

新建文件夹 `plugins/walker`，把 [`examples/figure`](../../examples/figure) 里的 `man.glb` 和 `man.lua` 复制进去，再写一个 `main.lua`：

```lua
local man = plugin.person("man.lua", 0, -6, 0, 0)     -- 照 man.lua 行动的人，站在哪里，朝哪里
man:set("speed", 1.4)
plugin.on_step(function(step) man:face(step.time / 3) end)
```

```sh
cargo run --release --bin openwarband-window -- plugins/walker
```

| 放进什么 | 插件里用 | 写法 |
|---|---|---|
| 模型，骨头由插件给出，或者摆着不动 | [`plugin.body`](script.md#model)、[`plugin.scene.add_model`](script-api.md#plugin-scene-add-model) | [模型和动作的读取](model.md) |
| 会走、会打、会倒下的人：动画图，和带动作的模型 | [`plugin.person`](script.md#people) | [教程](motion-tutorial.md)，再看[动作](motion.md) |
| 落地、爆炸、燃烧：粒子、裂纹、震动和声音 | [`plugin.effect`](script.md#effects) | [特效](effects.md) |
| 发光、溶解、鼓起来的表面 | `set_surface` | [表面](surfaces.md) |
| 单独的声音 | [`plugin.sound`](script.md#effects) | [声音](script-api.md#plugin-sound) |

<a id="files"></a>
## 存盘以后

| 改了 | 怎样生效 |
|---|---|
| 动画图 | 一秒之内，用它的人换成新的一版，接着做正在做的事 |
| 特效 | 半秒以后，下一次放出的特效用新的 |
| 表面 | 编译好以后，用它的角色一起换上 |
| 声音 | 下一次播放用新的 |
| 模型、`main.lua` | 插件重新加载 |

文件写坏了，就继续用上一个好的版本，并说明是哪个文件的哪一处、怎样改。

<a id="formats"></a>
## 支持的格式

| 种类 | 直接用 |
|---|---|
| 模型，和它自己带的动作 | GLB、glTF、FBX、PMX、SMD |
| 没有骨架的物件 | OBJ |
| [ ] 只有动作的文件 | VMD、BVH，以及不带网格的 FBX 和 GLB。现在[只能用来画图](model.md#motions) |
| 模型上的贴图 | DDS、PNG、JPEG、TGA、BMP、WebP、KTX2 |
| 粒子的图片 | PNG |
| 声音 | WAV、OGG Vorbis、MP3、FLAC |
| 战团的 BRF 和天空盒 | 随游戏和模组的[场景](places.md)读取 |
| [ ] 插件里的 BRF | 用文件路径放出一个 BRF 里的模型 |
| [ ] 自己的天空 | HDR、EXR |

模型首选 GLB：网格、骨架、蒙皮、动作、形变和贴图都在一个文件里，主流的制作软件都能导出。从网上下载的 GLB 常用的压缩和旧写法也能读，例如 Draco、meshopt、整数坐标、WebP 贴图和高光光泽材质。Blender、3ds Max 和 Maya 的工程文件要先导出成 GLB 或 FBX。每种格式读什么、读不了什么，见[格式](model.md#formats)。

<a id="skeleton"></a>
## 运行时改骨架

模型文件里的骨架是开始的样子。游戏运行时，每个角色都能单独改，下一步就生效，用同一个模型的其他角色不变。现在能做的是在动作和物理之间切换全身，见[状态](motion.md#states)的 `bones`。

- [ ] 每根骨头单独听动作、物理或代码，也能按比例混合。受伤的手臂垂下来，其余照常
- [ ] 隐藏一根骨头，它带动的皮肤就不画，也不再被打中
- [ ] 加骨头、去骨头、换上级。变出一条触手，把武器从手上移到背上
- [ ] 随时加上、去掉约束，改强弱和范围：固定、铰链、带限制的球关节、弹簧、IK、朝向目标、跟随。约束可以连着两个角色，或角色和物件，用来抓住敌人、骑在身上、被绳子拴住。受力太大时能自己断开，并发出事件
- [ ] 断肢：在一根骨头处切开，本体隐藏这一段，这一段连同当时的姿势和速度变成单独的物体，断口用一种材质封住。其余的动作继续播放，动画图知道少了哪一段，能换用别的动作
- [ ] 在动画图、层、约束和修正、身体物理、蒙皮这几步的任意两步之间，加一步自己的计算，读取和修改全部骨头的姿势，也可以换掉其中一步

<a id="body"></a>
## 身体物理

- [ ] 头发、裙摆、披风和挂件跟着身体摆动，碰到身体不会穿过去。模型文件里带着刚体和关节的，例如 PMX，直接用；没有的，在动画图里写明哪几串骨头要摆动，给出软硬、阻力和最大角度。帧率高低不影响样子，镜头远了改用便宜的算法，再远就只播动作

<a id="shaders"></a>
## 着色器

有三种写法，越往下自由度越大：

| 写法 | 写什么 | 适合 |
|---|---|---|
| 材质参数 | 在模型文件里填颜色、金属度、粗糙度和贴图，不写代码 | 大多数模型 |
| [表面函数](surfaces.md) | 一小段 WGSL，返回颜色、法线、发光、顶点位移 | 流动的黑光、溶解、风吹 |
| [画面的一步](visuals.md) | 完整的着色器和它需要的图，能用深度、法线、运动方向、灯光和阴影 | 全屏效果、特殊的渲染 |

同一份 WGSL 在 Vulkan 和 Direct3D 11 上都能用。

<a id="tuning"></a>
## 边玩边调

插件的[设置](script.md#others)，和[特效](effects.md#numbers)、[表面](surfaces.md#saving)文件里的每个数字，都能在游戏运行时改，不用另外登记。每个数字都有名称、范围、文件里的值和作用。引擎的数值也能这样改，见[参数](parameters.md)。

AI 用工具 [`values`](ai-tools.md#values) 列出和修改它们，再取回画面检查。试用的数和写在文件里的一样起作用。满意以后存回原来的文件，只写改过的几个数字，注释和排版都不动。

- [ ] 游戏里打开面板就能拖动，马上看到效果
- [ ] 动画图里的数字也列进来
- [ ] 预览程序：不进游戏，打开一个模型、动作或特效，循环播放，逐帧前进。现在模型用 [`picture`](model.md) 画成一张图，动作用 [`film`](motion.md#tools) 拍成一串图
