# 改场景

[README](../../README.zh-CN.md) · [游戏里的场景](places.md) · **改场景** · [AI 接口](ai.md) · [English](../editing.md)

人和 AI 用同一套命令改模组的场景。一条命令就是一行文字，所以改过什么看得懂，能进版本管理，也能再做一遍。写出来的是游戏能读的 `.sco` 文件。

- [第一次修改](#first)
- [命令](#commands)
- [步骤、撤销和脚本](#steps)
- [两份场景差在哪里](#diff)
- [能查出的问题](#check)
- [在窗口里改](#window)
- [让 AI 来改](#ai)
- [改自己的模组](#module)
- [文件](#files)
- [不能改的](#limits)
- [为什么这样做](#decisions)

<a id="first"></a>
## 第一次修改

`openwarband-edit` 改的是副本，模组自己的文件不会动。先列出一个位置六米以内有什么：

```sh
openwarband-edit list scn_village_1 --game C:\Warband --grounds heights --near 159,249 --within 6
```

```text
#58 bushes08_a  164.02 249.16 9.43  5.0 m
#106 spr_cart  159.40 248.76 10.05  0.5 m
#139 small_rock  154.43 250.27 9.62  4.7 m
```

改场景期间，`#106` 就代表这辆推车。写一个文件 `barrels.txt`：

```text
step barrels instead of the cart
delete #106 spr_cart
place spr_barrel at 159 248.5 ground
place spr_barrel at 159.7 248.8 ground turned 40
place spr_barrel at 159.3 248.6 ground+1.4
place entry:40 at 162 245 ground turned -120
```

```sh
openwarband-edit run scn_village_1 barrels.txt --game C:\Warband --grounds heights
```

```text
barrels instead of the cart：5 条命令，5 个物件
floating: #796 spr_barrel (159.3 248.6 10.9)
    它悬空，离下面的东西 0.385 米。放下来，或者挂到别的东西上。
    move #796 spr_barrel by 0 0 -0.395
一共 1 处
已写入：scn_village_1.sco
```

第三个桶本来要搁在另外两个上面，结果悬着。把它给出的那一行加到脚本末尾，再运行一次。

脚本要么全部做完；有一行做不到，就什么也不做，并指出是哪一行。场景写进当前文件夹，把这个文件放进你自己模组的 `SceneObj`。

`--grounds` 是放着地面高度的文件夹，见[游戏里的场景](places.md#ground)。没有它，就用数字写高度，不能写 `ground`。

<a id="commands"></a>
## 命令

位置的单位是米，X、Y 沿地图，Z 向上。角度的单位是度。`//` 后面是备注。

| 命令 | 作用 |
|---|---|
| `place spr_barrel at 10 20 ground` | 在那里放一样东西。物件、物品和植物都按名称认 |
| `place entry:5 at 10 20 3.5` | 入口点和它的编号。`passage:2` 是通道，数字是它在菜单里的第几项 |
| `… turned 35` | 向左转。`turned 35 10 0` 还会向上翘、向侧面歪 |
| `… scaled 1.2` | `scaled 1 1 2` 只往高里拉 |
| `… var1 2 var2 3` | 物件的两个自由数字。植物的 `var1` 决定用哪种样子 |
| `move #12 to 10 20 ground+0.5` | 离地半米。`move #12 by 0 0 -0.1` 从现在的位置接着移 |
| `turn #12 to 90`、`turn #12 by 15` | |
| `scale #12 to 1.5`、`scale #12 by 2` | |
| `replace #12 with spr_barrel` | 同一个位置换成别的东西 |
| `set #12 var2 7` | |
| `delete #12` | |
| `raise at 10 20 radius 8 soft 0.5 by 1.5` | 抬高地面。`soft` 是边上逐渐变缓的那部分占半径多少。写负数就是压低 |
| `paint path along 1 2 3 4 5 6 radius 2` | 从一个点到下一个点刷上这种地面。`share 128` 只盖一半 |
| `color at 10 20 radius 8 to ff808080` | 把地面变暗或染色，`ff` 后面是红、绿、蓝 |
| `cells path 3 4 255*12 7` | 直接写地面各个角的值，从第 4 行第 3 列开始。`heights` 和 `colors` 也是一层 |
| `upgrade` | 把版本 2 或 3 的文件升到版本 4，每个物件才能有自己的大小 |

编号后面可以跟名称：`delete #12 spr_barrel`。#12 如果是别的东西，这条命令就不做。程序写出来的脚本总是带着名称，文件改过以后也不会改错物件。

<a id="arrange"></a>
### 一次放很多

这样的一行在脚本里轮到它时才算出来，真正做的和留下的是一条条普通的 `place` 命令，数字都写明，所以和别的命令一样看得懂、能比较、能撤销。

| 写法 | 作用 |
|---|---|
| `ring spr_barrel at 160 240 radius 8` | 围着一个位置放一圈，一个挨一个。`count 6` 指定几个，`every 3` 指定相隔几米 |
| `row spr_crude_fence_small along 150 230 160 235 175 235 beside 3 beside -3` | 沿着路放，这里是两边都放，左右各离路 3 米。不写 `count` 和 `every` 时，篱笆一段接着一段 |
| `fill pine_1,tree_6 at 200 200 radius 25 every 6` | 在一块地方随意撒开。`at` 可以换成 `inside` 加上各个角 |
| `place spr_barrel against #12 from 150 230` | 背靠 #12，放在从那个位置看得到的一面。`against any` 靠最近的墙 |

后面可以接这些，先后不限：

| | |
|---|---|
| `open 200 180 4` | 留出一条路：圈和一块地方是从中间通向这个位置，一排东西是在这个位置断开。最后一个数是多宽 |
| `facing in`、`out`、`along`、`200 180` | 正面朝哪里，正面就是物件的 Y 轴。围成一圈时，不写就是朝里。`turned 90` 在这上面再转 |
| `vary turn 20`、`vary shift 0.5`、`vary scale 0.8 1.2` | 每一个略有不同 |
| `seed 2` | 换一种随机的摆法。种子相同，结果就相同 |
| `tilted` | 顺着地面倾斜。不写就直立着放，并且放得足够低，哪个角都不悬空；地面太陡、放不平的地方就不放 |
| `ground-0.2`、`scaled 1.5` | 每一个都这样 |
| `level 4.5` | 室内：放在这个高度以下的那层地板上。不写就是玩家开始的那一层 |
| `crowded` | 已经有东西的地方也放 |

已经有东西的地方、有人从那里开始的地方、人到不了的地方，都不放。每一处没有放的都会说明，并写出那里有什么。灌木和草不算。

模组里没有的名称不会放进去，并会给出最接近的几个。一定要放，就写明种类：`place prop:spr_later at 1 2 3`。

<a id="find"></a>
### 找东西

```sh
openwarband-edit find scn_village_1 --game C:\Warband --name fence --size 1,4
```

```text
spr_crude_fence_small  2.7x0.3x2.3
spr_crude_fence_small_b  0.2x0.2x2.3
```

列出的是模组里有的东西和它的三边，单位是米。`--name` 可以写名称里的几段文字，`--kind` 写物件、物品或植物，`--size` 写最长一边最少和最多几米。`openwarband-edit list` 用同样的写法找场景里已经有的，还能加 `--near`。

通过 [AI 接口](#ai)找东西时，可以附上每样东西的小图。

<a id="steps"></a>
## 步骤、撤销和脚本

`step` 后面的命令属于同一步。一步作为整体撤销，也能重做，做完以后文件逐字节相同。

在[窗口](#window)里和通过 [AI 接口](#ai)，都可以在场景开着的时候撤销和重做最近的步骤。

<a id="diff"></a>
## 两份场景差在哪里

```sh
openwarband-edit diff scn_village_1 changed.sco --game C:\Warband > changes.txt
```

```text
delete #106 spr_cart
place spr_barrel at 159 248.5 9.533999 as #794
place spr_barrel at 159.7 248.8 9.5467 turned 40 as #795
```

得到的是一份脚本，能把第一份场景变成第二份。物件按种类和名称对应，所以移过的写成 `move`，不会写成少了一个又多了一个。命令改不了的差别写成备注。

<a id="check"></a>
## 能查出的问题

```sh
openwarband-edit check scn_village_1 --file changed.sco --since before.sco --game C:\Warband --grounds heights
```

| | 是什么 | 怎样说明 |
|---|---|---|
| `floating` | 悬空：10 厘米以内没有碰到任何立在地上的东西。互相连着的算在一起 | 离下面的东西多高 |
| `sunken` | 整个埋在地下 | 要抬高多少 |
| `twice` | 同一样东西在同一个位置放了两次 | |
| `stuck` | 有四分之一以上在别的东西里面，而且要移开 20 厘米以上才出得来。植物可以长在任何东西里 | 往哪里移 |
| `outside` | 在地面范围之外，或者入口点在玩家走不到的地方 | |
| `unreachable` | 从那里开始的人走不出来，别处的人也走不进去。跳一米高就能过去的，不算堵住 | |
| `blocks` | 堵住这种地方的那个物件 | |
| `unknown` | 模组里没有它 | 最接近的名称 |

每一条都写明是哪个物件、在哪里。有明显改法的，附上改它的命令。游戏自己的场景里，有很多看上去像问题、其实是有意的，例如一段墙由互相插着的几块拼成。加上 `--since`，只说新出现的。

<a id="window"></a>
## 在窗口里改

```sh
openwarband-window plugins/blockman --game C:\Warband --scene scn_village_1 --grounds heights --edit
```

按 Tab，游戏停下，鼠标可以自由指点。再按一次 Tab，游戏在改过的场景里接着进行。

| | |
|---|---|
| 右键，加 W A S D、Q、E | 转动视线和飞行，按住 Shift 更快 |
| 左键 | 选中鼠标指着的东西。按住不放，沿着地面移动，离地高度不变 |
| 滚轮 | 每格转 5 度，按住 Shift 转 1 度 |
| Page Up、Page Down | 升降 10 厘米，按住 Shift 是 2 厘米 |
| +、- | 放大、缩小 5% |
| F | 找模组里的东西：输入名称里的几段文字，用方向键或滚轮选。按回车或左键，放在鼠标指着的地方 |
| Ctrl D、Delete | 复制、删除 |
| Ctrl Z、Ctrl Y | 撤销、重做 |
| Ctrl S | 保存 |

线框表示东西会到哪里，手停下来以后场景跟着更新。更新要重新加载场景：在酒馆里感觉不到，在大的村子里要半秒。窗口标题写着最后一步和它的结果。

`--edit` 后面不写名称时，模组保持原样，场景保存在[口令文件](ai.md#connect)旁边的 `edits` 文件夹。写 `--edit MyModule`，就保存进[你自己的模组](#module)。

带 `--agent editor` 的 AI 可以同时改这个场景。两边改的是同一份，步骤也列在一起，所以 Ctrl Z 也会撤销 AI 刚做的那一步。

<a id="ai"></a>
## 让 AI 来改

```sh
openwarband-window plugins/blockman --game C:\Warband --scene scn_village_1 --grounds heights --agent editor
```

这样 AI 既能在场景里玩，也能改场景。怎样连接见 [AI 接口](ai.md#connect)。它多出三个工具：

| | |
|---|---|
| [`find`](ai-tools.md#find) | 按名称、种类、大小和位置，找场景里已有的或模组里能放的东西。加上 `picture`，附一张图，每样东西一个小图 |
| [`edit`](ai-tools.md#edit) | 按上面的[命令](#commands)写的脚本来改，或者只说明会怎样。还能撤销、重做、检查、列出全部改动、保存 |
| [`view`](ai-tools.md#view) | 从任何位置看的画面，或者从正上方看的平面图。两种都能标出物件的编号，也都能并排显示最后一步以前和现在 |

`edit` 会说明这次改动带来了哪些新问题，AI 可以马上改好；没有放下的东西也会列出来。游戏接着在改过的场景里进行：刚搭好帐篷，角色就能从中间走过去。

模组保持原样。`save` 把场景写进口令文件旁边的 `edits` 文件夹，下次启动从那里接着改。

<a id="module"></a>
## 改自己的模组

游戏自带的模组不会写。先复制一份自己的：

```sh
openwarband-edit copy Native MyModule --game C:\Warband
```

```text
Native：704 个文件，76 MB
10 %
...
已建好 C:\Warband\Modules\MyModule
```

这样的模组能在 WSE2 1.1.5.9 里启动，改过的场景也能进。不写新名称，就只说有多大。`--light` 只复制这个引擎要读的，不带语言和声音；这样的模组在原版游戏里启动不了。

`--edit MyModule` 从这个模组取场景，改完也写回那里：

```sh
openwarband-window plugins/blockman --game C:\Warband --scene scn_village_1 --grounds heights --agent editor --edit MyModule
```

改哪个模组只由启动程序的人决定。AI 换不了，它也只写 `SceneObj` 文件夹里的这一个场景。

第一次写某个场景时，原来的文件留在旁边，名称是 `scn_village_1.sco.original`。要还原，删掉 `scn_village_1.sco`，再把另一个文件名末尾的 `.original` 去掉。

<a id="files"></a>
## 文件

- 没有改过的内容按原样写回，逐字节相同，不知道含义的部分也一样。
- 新文件先写在旁边，读出来比较过，再一次换上去。中途断电，文件要么是旧的，要么是新的。
- 之前的一份留在旁边，名称末尾加 `.old`。[改自己的模组](#module)时，最早的一份也会留着。
- 不能按原样写回的文件不会打开，所以不会丢内容。
- 写出来的文件能在 WSE2 1.1.5.9 里打开。核对过四个改过的场景，其中一个是从版本 2 升上来的：每个物件的名称、位置、朝向和大小都对。抬高和压低的地面，和“原来的高度加上文件里增加的高度”最多差 0.8 毫米，刷过的地面也都在该在的地方。

<a id="limits"></a>
## 不能改的

- **士兵往哪里走。** 寻路网格保持原样，新的要用游戏自带的编辑器生成。它的含义没有公开的说明，写错了，士兵会穿墙。
- **由 `scenes.txt` 里的代码生成的地面。** 命令可以抬高它、给它刷颜色，文件里只记加上去的部分。换一个代码就是另一块地面，要由游戏生成。
- **代码后来改过的那些文件里的地面。** 里面刷的内容属于另一种大小的地面。原版有 23 个场景是这样，它们的物件可以改。
- **版本 1 的文件。** 里面没有写明物件是什么。

<a id="decisions"></a>
## 为什么这样做

| 问题 | 采用 | 没有采用 |
|---|---|---|
| 一次修改是什么 | 有含义的命令，例如 `move` | 新文件：看不出改了什么。改动的数字：下一次修改以后就对不上物件 |
| 怎样称呼物件 | 打开期间有效的编号，加上名称来核对 | 文件里的位置：前面删掉一个，后面全变。在文件里做记号：游戏没有地方放 |
| 按名称还是按表里的编号 | 按名称。运行中的游戏就是这样：五个场景里有 180 个物件两者不一致，每一次都是名称对 | 按编号：表的中间会加新行，旧文件里还是旧编号 |
| 撤销 | 每一步都留着原来的内容 | 从头重做一遍：慢，舍入的误差还会累积 |
| 检查 | 用模组文件里看得见的样子和挡人的形状 | 列一张允许悬空的名单：每个模组的都不一样 |
