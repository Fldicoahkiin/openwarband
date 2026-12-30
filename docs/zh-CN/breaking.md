# 裂开的地面和墙

[README](../../README.zh-CN.md) · [设计](design.md) · [Lua 插件](script.md) · [特效](effects.md) · [表面](surfaces.md) · **裂开** · [English](../breaking.md)

- [ ] 这一页的功能都还没有做，下面写的是做好以后的样子。

插件用一个函数砸开地面、墙和屋顶。碎块的顶面还是原来那块表面，断口露出里面的材料，中间陷下去，边缘翘起来，人能走进坑里，墙能打穿。

- [砸一下](#break)
- [裂法](#kinds)
- [碎成什么样](#look)
- [坑里能走](#solid)
- [墙](#walls)
- [留多久，怎样存](#keep)
- [查哪里裂了](#ask)
- [限制](#limits)

<a id="break"></a>
## 砸一下

```lua
local crater = plugin.scene.break_at(x, y, z, {
	radius = 2.05,          -- 米，0.35 到 6
	force = 0.8,            -- 0 到 1：多深，翘得多高
	way = { 0, 0, -1 },     -- 往哪个方向打，不写时垂直打进表面
	seed = 7,               -- 同样的种子得到同样的一次
	kind = "breaks/stone",  -- 裂法。不写时看那里是什么地面、什么材质
	solid = true,           -- 坑也能踩，不写就是 true
	stays = 60,             -- 秒。不写时一直留到上限
})
if crater then crater:remove() end
```

`radius` 超出范围时取最近的允许值。要更大的一片，就挨着砸几处。同一个地方可以再砸，会在已经碎的表面上接着碎。

有些地方不会裂。这时只放裂法里写的特效，`break_at` 返回 nil 和原因：

| 原因 | 什么时候 |
|---|---|
| `"thin"` | 不到 5 厘米厚：栅栏、门板、布、旗子 |
| `"plant"` | 树、灌木和草 |
| `"moving"` | 人、马，和插件用 `plugin.body` 做的东西 |
| `"nothing"` | 半径以内没有表面 |

<a id="kinds"></a>
## 裂法

裂法是一个文件，例如 `breaks/stone.lua`，写法和[特效](effects.md)一样，存盘以后下一次就用新的：

```lua
return {
	pieces = "plates",                 -- 怎样分块，见下面的表
	size = { 0.25, 0.7 },              -- 碎块多大，米。中间的小，外面的大
	thick = 0.18,                      -- 碎块多厚
	deep = 0.35,                       -- 力度是 1 时，坑深是半径的多少
	rim = 0.12,                        -- 边缘翘起，也是半径的多少
	hard = 1.0,                        -- 越硬，打穿墙的次数越多
	inside = "surfaces/stone_inside",  -- 断口的样子，一个表面函数
	effect = "effects/stone_dust",     -- 同时放的特效：尘土、碎屑、声音、震动
}
```

| `pieces` | 怎样分块 | 引擎自带的 |
|---|---|---|
| `"plates"` | 硬边的板，中间小，外面大 | `stone`：石板、岩石、碎石地 |
| `"clods"` | 圆钝的土块 | `earth`：草地、泥地、村里的地、路 |
| `"courses"` | 砌石和砖，沿着砖缝断 | `masonry`：城墙和石头房子 |
| `"planks"` | 长条，顺着贴图的长边断开 | `boards`：木墙和木地板 |
| `"none"` | 不分块，只陷下去，边缘堆起来 | `snow` 和 `sand`，两种的坡度、颜色和扬起的尘不同 |
| `"tiles"` | 屋顶的瓦，一片片滑落 | 以后加 |
| `"thatch"` | 茅草顶，塌陷，草秆散开 | 以后加 |

用 `"courses"` 时，写明一张贴图上有几层砖、每层几块，例如 `courses = 8, stones = 4`，碎块才对得上贴图里画的砖缝。不写就按米分块，不对缝。

`break_at` 不写 `kind` 时，按[脚下是什么](script.md#scene)来选，物件看材质的名称。插件可以加自己的裂法，也可以给自己的材质指定一种。

断口用[表面函数](surfaces.md)画，里面的样子完全由作者写，也能随时间变化。函数里能用到原来表面的平均颜色，让土的断口和周围的泥地配得上。

<a id="look"></a>
## 碎成什么样

- 碎块的顶面从原来的表面上切下来，贴图、颜色、法线贴图和地面种类都不变，没有碎的地方也不变。
- 整个过程约 0.1 秒。中间的碎块陷下去、朝中心斜，外圈的翘起来、朝外斜，都搁在一整片坑底上。小碎石会弹、会滚、会停，有影子。
- 压在上面的草和小植物一起消失。
- 砸在两种地面或两个物件的交界处时，按击中的那一点来分块，每块碎片的顶面和断口各用自己原来的材料，所以石板路旁边的泥地露出来的还是土。
- 和击中的面夹角超过 60 度的表面不碎，砸地面不会带上旁边的墙。
- 两处重叠超过一半时，合成一个坑。

参数相同，碎出来的样子就相同，和帧率、显卡、系统无关。

<a id="solid"></a>
## 坑里能走

人顺着坑底走下去，翻过边缘走出来。边缘翘得不会比人能迈过的高，也没有能卡住脚的缝。砸下去时站在上面的人，跟着地面落到坑底。

`scene.ground`、`scene.ray`、`scene.walk` 和特效里会弹的碎屑，碰到的都是碎以后的样子。`scene.surface` 说出断口的材料。

<a id="walls"></a>
## 墙

一面墙要打几次才穿，看它多厚，和裂法里的 `hard`。每打一次坑就深一些，打穿以后能看见后面，也能走过去。打穿的那一下，洞正上方没有东西托着的碎片掉下来，墙的其余部分和房子不动。

要让整段墙倒掉，由插件接着做。任何插件打出的裂口都会通知：

```lua
plugin.on_break(function(crater, now)
	-- now.deep 和 now.thick：打进去多深，墙有多厚。now.through：这一下打穿了
	if now.through and now.hole.radius > 1.5 then collapse(crater, now.hole) end
end)
local now = crater:state()      -- 随时可以问，内容一样
```

`now.hole` 有洞的中心 `x`、`y`、`z` 和半径 `radius`。

<a id="keep"></a>
## 留多久，怎样存

写 `stays`，过这么多秒就收掉。写 `stays_within`，这么多米以内有人看就留着。两个都不写就一直留着，直到超过上限，这时先收掉最旧的，不报错。上限是[参数](parameters.md)，玩家和插件都能调：

| | 默认 | 最多调到 |
|---|---:|---:|
| 几处 | 64 | 256 |
| 合计面积 | 600 平方米 | 2,400 平方米 |

`plugin.scene.broken()` 给出一小段文字，存起来，以后用 `plugin.scene.break_again(text)` 放回来，结果一模一样。文字里是每一次的位置、大小、力度、方向、种子和裂法，放回来时按原来的顺序再做一遍。

<a id="ask"></a>
## 查哪里裂了

```lua
for _, crater in ipairs(plugin.scene.breaks(x, y, z, 10)) do
	print(crater.x, crater.y, crater.z, crater.radius, crater.kind, crater.deep, crater.through)
end
```

这里列出一个位置十米以内的裂口，近的在前。AI 也能用 [`call`](ai-tools.md#call) 调用它。

<a id="limits"></a>
## 限制

- 坑不管水。水是一个平面，坑底低于水面时，坑里会露出水，离岸边多远都一样。
- 只有不动的东西能裂。车、门和插件自己移动的东西不行。
- 引擎不计算整座房子的受力，房子不会整座倒塌，见[墙](#walls)。
