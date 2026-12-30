# 表面

[README](../../README.zh-CN.md) · [设计](design.md) · [模型、动画和特效](content.md) · [Lua 插件](script.md) · [特效](effects.md) · **表面** · [English](../surfaces.md)

一个表面就是一个文字文件，里面有一两个 WGSL 函数。`surface` 决定模型上每一点的样子，`displace` 移动它的顶点。插件把它换给模型的某个材质，每个角色有自己的数值，游戏运行时随时能改。

- [从零做出发光的裂缝](#first)
- [文件](#file)
- [函数收什么、返回什么](#types)
- [花纹](#noise)
- [换到模型上](#wear)
- [游戏运行时改文件](#saving)
- [写错的时候](#mistakes)
- [工作原理](#how)
- [为什么这样做](#decisions)
- [怎样检查](#checks)
- [花多少时间](#cost)
- [还在做的](#limits)

<a id="first"></a>
## 从零做出发光的裂缝

需要这个程序和一个文字编辑器。[`examples/plugins/ember`](../../examples/plugins/ember) 里有两块黑色的石头，下面要做的都已经做好。运行它，按住 E：

```sh
openwarband-window examples/plugins/ember
```

让它开着，打开 `examples/plugins/ember/surfaces/ember.wgsl`。保存以后很快就能看到变化。每一步都把整个文件换掉。

**1. 原来的材质。** `p.material` 是模型自己的材质。原样返回，什么都不变：

```wgsl
fn surface(p: Point) -> Surface {
    var s = p.material;
    return s;
}
```

插件会继续设置 `charge`。文件里没有它的时候，不起作用。

**2. 数值。** 以 `//!` 开头的一行登记一个数值：名称、开始的值、范围和作用。函数里直接用它的名称。按住 E 时 `charge` 升到 1，石头变白：

```wgsl
//! charge = 0.0, 0.0 .. 1.0   蓄力到什么程度

fn surface(p: Point) -> Surface {
    var s = p.material;
    s.color = mix(s.color, vec3f(1.0), charge);
    return s;
}
```

**3. 花纹。** `noise` 给出 0 到 1 之间起伏的高低。`rest_position` 是模型静止时这一点的位置，单位是米。角色怎么动它都不变，所以花纹贴在身上。乘上 7，一米里大约有七个起伏。噪声接近中间值的地方是一条弯曲的细线，用来当裂缝：

```wgsl
fn surface(p: Point) -> Surface {
    var s = p.material;
    let far = abs(noise(p.rest_position * 7.0) - 0.5);
    let crack = 1.0 - smoothstep(0.0, 0.04, far);
    s.color = mix(s.color, vec3f(1.0), crack);
    return s;
}
```

**4. 光。** `emission` 是它自己发的光。1 和阳光下的白纸一样亮，再往上就会晕开，照进周围。颜色越亮，画面上越发白：炭火在 2 倍时还是橙色，到 6 倍就快成白色了：

```wgsl
//! charge = 0.0, 0.0 .. 1.0   蓄力到什么程度
//! ember = 1.0, 0.25, 0.03    裂缝里透出的颜色

fn surface(p: Point) -> Surface {
    var s = p.material;
    let far = abs(noise(p.rest_position * 7.0) - 0.5);
    let crack = 1.0 - smoothstep(0.0, 0.04, far);
    s.emission = ember * crack * charge * 2.0;
    return s;
}
```

**5. 动起来。** `displace` 返回顶点移动多少，单位是米。`v.normal` 朝表面外，`object.time` 是秒。`reach` 是任何一点最多移动多少：

```wgsl
//! charge = 0.0, 0.0 .. 1.0   蓄力到什么程度
//! ember = 1.0, 0.25, 0.03    裂缝里透出的颜色
//! swell = 0.05, 0 .. 0.15    鼓起多少米
//! reach = 0.15

fn displace(v: Vertex) -> vec3f {
    let crawl = rough_noise(v.rest_position * 5.0 + vec3f(0.0, 0.0, object.time * 0.3));
    return v.normal * swell * charge * crawl;
}

fn surface(p: Point) -> Surface {
    var s = p.material;
    let far = abs(noise(p.rest_position * 7.0) - 0.5);
    let crack = 1.0 - smoothstep(0.0, 0.04, far);
    s.roughness = mix(0.55, 0.25, charge);
    s.emission = ember * crack * charge * 2.0;
    return s;
}
```

轮廓、阴影和鼓包上的高光都跟着变。例子原来的文件多做了几步：裂缝会弯，蓄力时变宽、变热，用 `object.seed` 让每块石头不一样。

**6. 换到自己的模型上。** 在插件的 `main.lua` 里：

```lua
local body = plugin.body("golem.glb")
body:set_surface("surfaces/ember", "stone")     -- 文件，和要换掉的材质
plugin.on_step(function(step)
	body:set("charge", 0.5 + 0.5 * math.sin(step.time))
end)
```

能移动的只有顶点。要鼓起来的模型，三角形要和鼓包差不多大小。

<a id="file"></a>
## 文件

```text
//! 名称 = 开始的值, 最小 .. 最大   作用
//! 名称 = 红, 绿, 蓝               三个数，用作颜色
//! reach = 0.05                    `displace` 最多移动多少米
```

- 一个数值由一到四个数组成，在函数里是 `f32`、`vec2f`、`vec3f` 或 `vec4f`。范围对每个数都有效。不写范围就是 0 到 1，开始的值在这以外时放宽到它。
- 数字后面的文字给调参数的人看。`English | 中文` 同时写两种语言。
- `reach` 不写时是 0.1，最大 10。移动得更远会被截到这里。
- 没有等号的 `//!` 行只是普通注释。

下面可以用 [WGSL](https://www.w3.org/TR/WGSL/) 的全部写法：函数、结构、常量和 `var<private>`。贴图和缓冲区归引擎管，所以没有 `@group` 这样的行，也没有入口函数。

<a id="types"></a>
## 函数收什么、返回什么

`fn displace(v: Vertex) -> vec3f` 收到移动以前的顶点，返回它在世界里移动多少。

| `Vertex` | |
|---|---|
| `rest_position`、`rest_normal` | 模型静止时它在哪里，单位是米；那里的表面朝哪边 |
| `position`、`normal` | 现在在世界里的位置和朝向 |
| `uv`、`color` | 贴图上的位置，和网格的颜色，带不透明度 |

`fn surface(p: Point) -> Surface` 收到画面上的一点，有上面的全部，还有：

| `Point` | |
|---|---|
| `view` | 朝向眼睛，长度是 1 |
| `material` | 模型自己的表面，已经带上贴图 |

| `Surface` | |
|---|---|
| `color` | 向四面八方散射的光，线性，0 到 1 |
| `alpha` | 低于材质的界限或 1/512 时是洞，阴影里也有同样的洞 |
| `normal` | 在世界里朝哪边 |
| `roughness` | 0.045 是镜子，1 是粉笔 |
| `reflectance` | 正面看时反射多少光。大多数东西是 0.04，金属用金属的颜色 |
| `emission` | 自己发的光。1 和阳光下的白纸一样亮 |

两个函数里都有 `object`：

| `object` | |
|---|---|
| `time` | 游戏里过了多少秒 |
| `seed` | 0 到 1，每个角色不同 |
| `position` | 角色站在哪里 |

算出来不是数字，例如 0/0 时，颜色当作黑色，位移当作不动。

<a id="noise"></a>
## 花纹

| 函数 | 给出 |
|---|---|
| `noise(p: vec3f) -> f32` | 0 到 1 的平滑起伏，每单位长度大约一个 |
| `rough_noise(p: vec3f) -> f32` | 大的起伏上再加细的 |
| `noise3(p: vec3f) -> vec3f` | 三个互不相干的高低，-1 到 1，用来推歪别的东西 |

同一个位置的高低总是一样，在任何显卡上都一样。把 `object.time` 加到一个方向上，花纹就在原地变化。

<a id="wear"></a>
## 换到模型上

```lua
body:set_surface("surfaces/black_matter", "black")   -- 换给一个材质
body:set_surface("surfaces/dust")                    -- 换给其余没有单独指定的
body:set("charge", 0.8)                              -- 一个数
body:set("ember", { 1, 0.1, 0 })                     -- 由几个数组成的数值
```

`plugin.body`、`plugin.person` 和 `plugin.scene.add_model` 给出的对象都有这两个函数，见[参考](script-api.md)。人把动画图和表面的数值放在一起：两边都有 `fear` 时，`person:set("fear", 0.7)` 能让他弯下腰，同时脸色发白。

模型文件里，材质的名称就是在 Blender 里起的名称。用表写的模型，在部件里写 `material = "stone"`。

超出范围的数按最近的允许值算。`on_step` 里设置的数值，两步之间像骨头一样按直线补出；`on_frame` 里设置的，原样用于这一帧。

<a id="saving"></a>
## 游戏运行时改文件

保存半秒以后，引擎读取并检查文件，编译着色器。编译好以后，用它的角色在同一帧全部换上。已经设置的数值不变。编译要多久见[花多少时间](#cost)。

数值开始时的数字可以不动文件直接试用，和[特效](effects.md#numbers)里的一样：`ember.surfaces/ember.swell`，几个数里的一个写成 `ember.surfaces/ember.ember[2]`。还没有单独设置过这个数值的角色马上都用新的。

<a id="mistakes"></a>
## 写错的时候

消息里有文件、行号，和你写的名称：

```text
ember/surfaces/ember.wgsl:22: no definition in scope for identifier: `blend`
  改好以前，继续用上一个好的表面。
```

| 消息 | 通常是 |
|---|---|
| `文件里既没有 fn displace，也没有 fn surface` | 函数的名称写错了 |
| `displace 的参数或结果不对` | `displace` 返回 `vec3f`，`surface` 返回 `Surface` |
| `循环里不能问一个值在相邻像素之间怎样变` | 循环里用了 `dpdx`、`dpdy` 或 `fwidth`。改用两个位置相减 |
| `这里的表面没有叫 "chrage" 的数值` | `body:set` 里的名称写错了。消息会列出有哪些 |

写了停不下来的循环，游戏也不会卡住：一个点的全部循环合起来最多 60,000 步，到了就跳出。

<a id="how"></a>
## 工作原理

**检查。** 文件先在处理器上编译，只能用到这一页上的名称，通过以后才交给显卡。它声明的每个名称都会加上前缀，不会和引擎的名称相撞；消息里再换回原来的名称。

**绘制。** 这段文字成为场景着色器和阴影着色器的一部分。换了表面的材质，排序、剔除和光照都和别的材质一样。决定角色看不看得见的盒子会加大 `reach`。

**鼓包上的光。** 由高低在相邻像素之间的变化得到新的法线，方法来自 Mikkelsen 的 *Bump Mapping Unparametrized Surfaces on the GPU*（2010）。所以 `displace` 不用给出法线。

**运动。** 每个顶点算两次：一次用这一帧的数值、时间和骨头，一次用上一帧的。差别交给抗锯齿，蠕动的表面也保持清晰。

<a id="decisions"></a>
## 为什么这样做

| 选择 | 没有选的 | 原因 |
|---|---|---|
| 两个函数，只改几项 | 整个着色器 | 光照、阴影、雾、历史画面和两种图形接口仍归引擎管，以后改动时旧文件照样能用 |
| WGSL | 自创语言，或 HLSL | 有公开的规范和工具，一份文字同时用于 Vulkan 和 Direct3D 11 |
| 数值写在注释行里 | 另写一个文件 | 只要复制一个文件，编辑器里也仍是正确的 WGSL |
| 所有角色的数值放在一个缓冲区 | 每个角色一份材质 | 一百个角色用同一个表面，只要一次绘制 |
| 每个循环都有上限 | 相信作者 | 显卡忙上两秒就会被重置，上面的东西全部丢失 |
| 写错以后继续用上一个好的 | 模型变成粉红色 | 调整的人经常保存，有时一行只写了一半 |
| 用整数算出来的噪声 | 贴图，或正弦函数 | 每种显卡上都一样，而且不重复 |

噪声是 Perlin 的 *Improving Noise*（2002），在这里重新写成，散列函数是自己的。

<a id="checks"></a>
## 怎样检查

| 检查 | 要求 |
|---|---|
| 两个角色用同一个表面、不同的数值，两种图形接口 | 各有各的颜色，误差不到 1/500 |
| 一个方块从画面外移进来，两种图形接口 | 画得出来，阴影落在移动以后的地方，运动方向误差不到画面的 1/1000 |
| 停不下来的循环，两种图形接口 | 画面的其余部分都在 |
| 藏在特殊符号后面的代码，只有编译器把那个符号当作注释结束或空格 | 拒绝，并指出行号。就算漏过去，它的循环也照样有上限，因为它写在作者的那一段里 |
| 允许的最长语句和最深的语句块 | 普通线程 2 MB 的栈够用，一直到着色器做好 |
| 这一页上的每个表面 | 两种语言的都能编译 |
| 保存了写错的文件 | 原来的表面不变，消息里的行号正确 |
| 两种图形接口的验证层 | 没有消息 |

<a id="cost"></a>
## 花多少时间

Radeon RX 6500 XT，Ryzen 5 5600，1920×1080，带阴影的一帧在显卡上的毫秒数。表面用的是例子里的那个。

| | 不用 | 用 | |
|---|---:|---:|---|
| 一块石头占满大半个画面 | 1.25 | 2.29 | Vulkan |
| | 1.34 | 2.33 | Direct3D 11 |
| 一百块石头，每块 18,432 个三角形 | 4.10 | 10.13 | Vulkan |
| | 4.21 | 10.50 | Direct3D 11 |

- 一百块贵在顶点。每个顶点的 `displace` 要算四次噪声，这一帧和上一帧各算一遍，每张阴影图还要再算。很多角色同时用时，`displace` 要写得简单些，或者不写。
- 没有换表面的材质花的时间不变。
- 编译这个文件：Vulkan 要 7 毫秒，加上驱动里最多一秒。Direct3D 11 有八个部分，每个最多 0.3 秒，同时在一半的处理器核心上编译。它的编译器不做优化：驱动自己会优化一遍，画面用时一样，而编译器来做要多花六倍时间。

一个文件最多 64 KB、32 个数值、64 个数字。所有函数合起来，不算循环最多 20,000 步。一个插件最多用 200 个文件。一条语句最多 2,000 个词和符号，语句块最多套 100 层，每个 `else if` 也算一层。引号，和看不出来却会让一行结束的符号，都不能用，这样没有东西能躲过这些检查。

<a id="limits"></a>
## 还在做的

- [ ] 用 Vulkan 时，驱动编译它那一部分，游戏继续运行。现在会等它。
- [ ] 表面可以有自己的贴图，不只是材质原有的。
- [ ] 表面能知道灯光和它后面有什么，用来做玻璃和热浪。
- [ ] 游戏里有面板，能拖动这些数值。
