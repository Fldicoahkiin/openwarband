# 改场景

[README](../../README.zh-CN.md) · [游戏里的场景](places.md) · **改场景** · [AI 接口](ai.md) · [English](../editing.md)

这里可以改模组的场景：放物件、移动、删除，抬高地面，刷地面，再查出悬空、埋进地里和堵路的东西。可以用文字命令改，可以在窗口里用鼠标改，也可以交给 AI，三种用的是同一套命令。改好的场景存成 `.sco`，放进模组就能在 WSE2 里打开。

- [第一次修改](#first)
- [命令](#commands)
- [步骤和脚本](#steps)
- [比较两份场景](#diff)
- [检查](#check)
- [命令行的选项](#options)
- [在窗口里改](#window)
- [让 AI 来改](#ai)
- [改自己的模组](#module)
- [限制](#limits)

<a id="first"></a>
## 第一次修改

先照 [README](../../README.zh-CN.md#try) 装好 Rust，下载仓库。这一页写 `openwarband-edit` 的地方，在仓库里运行时写成 `cargo run --release --bin openwarband-edit --`，`openwarband-window` 也一样。

列出村子里一个位置六米以内有什么：

```sh
openwarband-edit list scn_village_1 --game C:\Warband --near 159,249 --within 6
```

每样东西占一行，依次是编号、名称、位置、三边的大小和离那里多远。其中有一辆推车，`#106 spr_cart`，位置是 159.40 248.76 10.05。写一个文件 `barrels.txt`，把它换成三个桶：

```text
step barrels instead of the cart
delete #106 spr_cart
place spr_barrel at 159 248.5 ground
place spr_barrel at 159.7 248.8 ground turned 40
place spr_barrel at 159.3 248.6 ground+1.4
place entry:40 at 162 245 ground turned -120
```

```sh
openwarband-edit run scn_village_1 barrels.txt --game C:\Warband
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

场景写进当前文件夹，模组自己的文件不会动。把写出的文件放进你自己模组的 `SceneObj` 就能用。脚本要么全部做完，要么什么也不做：有一行做不到时，会指出是哪一行。

<a id="commands"></a>
## 命令

一行一条命令，`//` 后面是备注，脚本存成 UTF-8。位置的单位是米，X、Y 沿地图，Z 向上。角度的单位是度。

| 命令 | 作用 |
|---|---|
| `place spr_barrel at 10 20 ground` | 在地面上放一样东西。物件、物品和植物都按名称认 |
| `place entry:5 at 10 20 3.5` | 入口点和它的编号。`passage:2` 是通道，数字是它在菜单里的第几项 |
| `… turned 35` | 向左转。`turned 35 10 0` 还会向上翘、向侧面歪 |
| `… scaled 1.2` | `scaled 1 1 2` 只往高里拉。大小在 0.0001 到 1000 倍之间，负数是镜像 |
| `… var1 2 var2 3` | 物件的两个自由数字，不写是 0。植物的 `var1` 决定用哪种样子 |
| `… as #900 before #12` | 指定编号，以及在文件里排在哪个物件前面。不写就取下一个编号，排在最后 |
| `move #12 to 10 20 ground+0.5` | 离地半米。`move #12 by 0 0 -0.1` 从现在的位置接着移 |
| `turn #12 to 90`、`turn #12 by 15` | 转到这个角度，或者再转这么多 |
| `scale #12 to 1.5`、`scale #12 by 2` | 缩放到这么大，或者在现在的大小上再乘 |
| `replace #12 with spr_barrel` | 同一个位置换成别的东西 |
| `set #12 var2 7` | 改自由数字，没写的那个不变 |
| `delete #12` | 删除 |
| `raise at 10 20 radius 8 soft 0.5 by 1.5` | 抬高地面，负数是压低，累计不超过 1000 米。`soft` 是边上逐渐变缓的那部分占半径多少，0 到 1，不写是 0 |
| `paint path along 1 2 3 4 5 6 radius 2` | 从一个点到下一个点刷上这种地面，名称见 `ground_specs.txt`。`share 128` 只盖一半，不写是 255，全部盖住 |
| `color at 10 20 radius 8 to ff808080` | 把地面变暗或染色，`ff` 后面是红、绿、蓝 |
| `cells path 3 4 255*12 7` | 直接写地面各个角的值，从第 3 列第 4 行开始沿 X 写，都从 0 数起。`255*12` 是连着 12 个 255。`heights`（米）和 `colors`（八位颜色）也是一层，地面的种类是 0 到 255 |
| `upgrade` | 把版本 2 或 3 的文件升到版本 4。版本 2 的文件存不下大小，用 `scaled` 和 `scale` 以前要先升 |

**编号只在这次打开期间有效。** 编号后面跟上名称，例如 `delete #12 spr_barrel`，#12 如果是别的东西，这条命令就不做。程序写出来的脚本总是带着名称，拿到改过的文件上用也不会改错物件。

文件里的名称和它在表里的编号对不上时，以名称为准，游戏也是这样认的。模组里没有的名称不会放进去，并会给出最接近的几个。一定要放，就写明种类：`place prop:spr_later at 1 2 3`。种类有 `prop`、`item` 和 `plant`。

`raise`、`paint` 和 `color` 都能用 `at` 写一个点，或用 `along` 写一条路，也都能写 `soft`。`paint` 会同时减淡盖在这种地面上面的其他种类。

室内没有地形，`place` 和 `move` 不能写 `ground`，要用数字写高度。

程序写脚本时，朝向如果用角度写不准，会写成 `turned axes` 加九个数，依次是物件的右、前、上三个方向。

<a id="arrange"></a>
### 一次放很多

| 写法 | 作用 |
|---|---|
| `ring spr_barrel at 160 240 radius 8` | 围着一个位置放一圈，一个挨一个 |
| `row spr_crude_fence_small along 150 230 160 235 175 235 beside 3 beside -3` | 沿着路放，这里是两边都放，左右各离路 3 米。不写 `beside` 就放在线上，篱笆一段接着一段 |
| `fill pine_1,tree_6 at 200 200 radius 25 every 6` | 在一块地方随意撒开。`at` 可以换成 `inside` 加上各个角，至少三个 |
| `place spr_barrel against #12 from 150 230` | 背靠 #12，放在从那个位置看得到的一面。`against any` 靠 50 米内最近的墙 |

写几个名称时用逗号隔开。一圈和一排里它们轮流出现，撒开时随机选。入口点和通道不能这样放。

后面可以接这些，先后不限：

| | |
|---|---|
| `count 6`、`every 3` | 放几个，或者相隔几米。都不写时按东西的大小一个挨一个 |
| `open 200 180 4` | 留出一条路：圈和一块地方是从中间通向这个位置，一排东西是在这个位置断开。最后一个数是多宽，可以写几处 |
| `facing in`、`out`、`along`、`200 180` | 正面朝哪里，正面就是物件的 Y 轴。`in` 在一圈里朝中间，在一排里朝着路。不写时，一圈朝里，一排让长的一边沿着路，撒开的随意朝 |
| `turned 90` | 在这个朝向上再转 |
| `vary turn 20`、`vary shift 0.5`、`vary scale 0.8 1.2` | 每一个略有不同：左右各转最多 20 度，沿 X 和 Y 各挪最多半米，大小在两个数之间 |
| `seed 2` | 换一种随机的摆法，不写是 1。种子相同，结果就相同 |
| `tilted` | 顺着地面倾斜。不写就直立着放，并且放得足够低，哪个角都不悬空；地面太陡、放不平的地方就不放 |
| `ground-0.2`、`scaled 1.5` | 每一个都这样 |
| `level 4.5` | 室内：放在这个高度以下的那层地板上。不写就是玩家开始的那一层 |
| `crowded` | 不管那里陡不陡、有没有东西、人到不到得了，都放 |

已经有东西的地方、有人从那里开始的地方、人到不了的地方，都不放，灌木和草不算东西。没有放的每一处都会说明原因，写出那里有什么。

这样的一行轮到它时才算，用的是前面各行做完以后的场景。留下的是一条条写明数字的 `place` 命令，和别的命令一样能比较、能撤销。

<a id="find"></a>
### 找东西

`find` 找模组里能放的东西，`list` 找场景里已经有的：

```sh
openwarband-edit find scn_village_1 --game C:\Warband --name fence --size 1,4
```

```text
spr_crude_fence_small  2.7x0.3x2.3
spr_crude_fence_small_b  0.2x0.2x2.3
```

名称后面是三边的大小，单位是米。没有网格的东西，例如空气墙，三边都是 0。

<a id="steps"></a>
## 步骤和脚本

`step 名称` 后面的命令属于同一步，直到下一个 `step`。一步作为整体撤销和重做，重做以后文件逐字节相同。在[窗口](#window)里和通过 [AI](#ai)，都可以在场景开着的时候撤销和重做。

一个场景最多 50,000 个物件。`ring`、`row`、`fill` 一行最多放 2,000 个，`along` 和 `inside` 后面最多 1,000 个点，`cells` 一行最多 4,096 个值。

<a id="diff"></a>
## 比较两份场景

```sh
openwarband-edit diff scn_village_1 changed.sco --game C:\Warband > changes.txt
```

```text
delete #106 spr_cart
place spr_barrel at 159 248.5 9.533999 as #794
place spr_barrel at 159.7 248.8 9.5467 turned 40 as #795
```

得到的是一份脚本，能把第一份场景变成第二份。物件按种类和名称对应，移过的写成 `move`。命令改不了的差别写成备注。

Windows PowerShell 5 里的 `>` 会存成 UTF-16，`run` 读不了，请改用命令提示符或 PowerShell 7。

<a id="check"></a>
## 检查

```sh
openwarband-edit check scn_village_1 --file changed.sco --since before.sco --game C:\Warband
```

每一条都写明是哪个物件、在哪里。有明显改法的，附上改它的命令。检查按物件看得见的网格和挡人的形状来算。

| | 是什么 | 怎样说明 |
|---|---|---|
| `floating` | 悬空：10 厘米以内没有碰到任何立在地上的东西，也不浮在水上。互相连着的算在一起 | 离下面的东西多高 |
| `sunken` | 整个埋在地下 | 要抬高多少 |
| `twice` | 同一样东西在同一个位置放了两次 | 删掉其中一个 |
| `stuck` | 有四分之一以上在别的东西里面，而且要移开 20 厘米以上才出得来。植物可以长在任何东西里 | 往哪里移 |
| `outside` | 在地面范围之外，或者入口点在玩家走不到的地方 | 移到哪里 |
| `unreachable` | 从这个入口点开始的人走不出来，别处的人也走不进去。跳一米高就能过去的，不算堵住 | 挡路的是谁 |
| `blocks` | 堵住这种地方的那个物件 | 去哪个入口点的路 |
| `unknown` | 模组里没有它 | 最接近的名称 |

原版的场景里，有很多看上去像问题、其实是有意的，例如一段墙由互相插着的几块拼成。加上 `--since` 和改动以前的文件，就只说新出现的。

<a id="options"></a>
## 命令行的选项

| 命令 | 作用 | 自己的选项 |
|---|---|---|
| `list 场景` | 列出场景里有什么 | `--name`、`--kind`、`--size`、`--near X,Y`、`--within`，最后一个是离那里最多几米，不写是 20 |
| `find 场景` | 列出模组里能放的东西和大小 | `--name`、`--kind`、`--size` |
| `run 场景 脚本` | 按脚本改，写进另一个文件，并说出新出现的问题 | `--out 文件`，不写是当前文件夹里的 `场景.sco`。`--try-out` 什么也不写，只说会有哪些问题 |
| `diff 场景 另一份` | 用命令写出两份的差别 | |
| `check 场景` | 检查 | `--since 文件` |
| `copy 模组 新名称` | 复制出[自己的模组](#module) | `--light` |

`--name` 写名称里的几段文字，用空格隔开，全部都要有。`--kind` 是 `prop`、`item`、`plant`、`entry` 或 `passage`。`--size 1,4` 写最长一边最少和最多几米。

每个命令都要 `--game`，也可以写在环境变量 `OPENWARBAND_GAME` 里。`--module` 是场景所在的模组，不写是 `Native`。`--file` 不用模组里的场景文件，改用这一份。`--language zh` 或 `en` 是消息用的语言，不写就跟随系统。

<a id="window"></a>
## 在窗口里改

```sh
openwarband-window examples/plugins/blockman --game C:\Warband --scene scn_village_1 --edit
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
| Esc | 放开选中的东西，或者关掉找东西的框 |

线框表示东西会到哪里。手停下来以后，刚才的改动记成一步，场景重新加载，大的村子会顿一下。窗口标题写着最后一步和它的结果。

`--edit` 后面不写名称时，场景保存在 [AI 口令文件](ai.md#connect)旁边，例如 `edits/scenes/Native/scn_village_1.sco`，下次启动从那里接着改，模组保持原样。写 `--edit MyModule`，就保存进[你自己的模组](#module)。插件的文件夹要写在 `--edit` 前面。

加上 `--agent editor`，AI 可以同时改这个场景。两边的步骤列在一起，所以 Ctrl Z 也会撤销 AI 刚做的那一步。

<a id="ai"></a>
## 让 AI 来改

```sh
openwarband-window examples/plugins/blockman --game C:\Warband --scene scn_village_1 --agent editor
```

这样 AI 既能在场景里玩，也能改场景。怎样连接见 [AI 接口](ai.md#connect)。它多出三个工具：

| | |
|---|---|
| [`find`](ai-tools.md#find) | 按名称、种类、大小和位置，找场景里已有的或模组里能放的东西。加上 `picture`，附一张图，每样东西一个小图 |
| [`edit`](ai-tools.md#edit) | 按上面的[命令](#commands)写的脚本来改，或者只说明会怎样。还能撤销、重做、检查、列出全部改动、保存 |
| [`view`](ai-tools.md#view) | 从任何位置看的画面，或者从正上方看的平面图。两种都能标出物件的编号，也都能并排显示最后一步以前和现在 |

`edit` 会说出这次改动带来的新问题和没有放下的东西，AI 可以马上改好。游戏接着在改过的场景里进行：刚搭好帐篷，角色就能从中间走过去。

`save` 把场景存到哪里，和窗口里的 Ctrl S 一样，由 `--edit` 决定。

<a id="module"></a>
## 改自己的模组

`Native`、`Napoleonic Wars`、`Viking Conquest` 和 `Ogniem i Mieczem` 是原版的模组，不会往里面写。先复制一份自己的：

```sh
openwarband-edit copy Native MyModule --game C:\Warband
```

```text
Native：704 个文件，76 MB
10 %
...
已建好 C:\Warband\Modules\MyModule
```

这样的模组能在 WSE2 1.1.5.9 里启动，改过的场景也能进。不写新名称，就只说有多大。已经有同名的文件夹时不会覆盖。`--light` 只复制这个引擎要读的，不带语言和声音，这样的模组在原版游戏里启动不了。

`--edit MyModule` 从这个模组取场景，改完也写回那里：

```sh
openwarband-window examples/plugins/blockman --game C:\Warband --scene scn_village_1 --agent editor --edit MyModule
```

改哪个模组只由启动程序的人决定。AI 换不了，它也只写 `SceneObj` 文件夹里的这一个场景。

每次保存，之前的一份留在旁边，名称末尾加 `.old`。第一次写某个场景时，原来的文件另外留下，名称是 `scn_village_1.sco.original`。要还原，删掉 `scn_village_1.sco`，再把另一个文件名末尾的 `.original` 去掉。

<a id="limits"></a>
## 限制

没有改过的内容按原样写回，逐字节相同。不能按原样写回的文件不会打开，所以不会丢内容。

这些改不了：

- 士兵往哪里走。寻路网格保持原样，挪动了墙和房子以后，要用游戏自带的编辑器重新生成。
- 地形代码。命令只改 `.sco`，不改 `scenes.txt`。`raise` 的高度加在代码生成的地面上。
- 地形代码后来改过大小的场景，它的地面。文件里刷的内容属于另一种大小，要先在游戏自带的编辑器里存一次。原版有 23 个场景是这样，它们的物件可以改。
- 版本 1 的文件。里面没有写明物件是什么。
