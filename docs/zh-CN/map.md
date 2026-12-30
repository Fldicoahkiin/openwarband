# 大地图

[README](../../README.zh-CN.md) · [模组](modules.md#map) · [场景](places.md) · [界面](screens.md) · **大地图** · [English](../map.md)

开始新战役，走完开局的菜单，就来到大地图。地形、水、树、图标和旗帜都来自模组自己的文件，Native 和《潘德的预言》不用改就能画。队伍怎样赶路和交战，见[模组](modules.md#map)。

- [操作](#controls)
- [画的是什么](#files)
- [地形和水](#ground)
- [白天和黑夜](#light)
- [改成你的](#yours)
- [推断出来的](#guesses)
- [上限](#limits)
- [还在做的](#today)

<a id="controls"></a>
## 操作

| | |
|---|---|
| 点左键 | 玩家的队伍去那里。点城镇就进城，点别的队伍就追上去 |
| 指着队伍 | 指针旁边显示它是谁、属于谁、有哪些兵 |
| 按住右键 | 转动镜头，向上向下改变俯角 |
| 按住中键 | 拖动地图 |
| 滚轮、小键盘的加号和减号 | 拉近和拉远 |
| W、A、S、D 或方向键，指针放在窗口边缘 | 镜头在地图上移动。再点一个去处，镜头回到队伍上 |
| 按住空格 | 原地等，时间照走 |
| 按住 Ctrl | 时间走得更快 |

菜单、对话或别的屏打开时，这些都不起作用，下面那一条上的按钮除外。脚本用 `set_camera_follow_party` 让镜头跟着另一支队伍。

“扎营”先执行 `script_wse_camp_button_clicked`，它没有或结果是 0 时，玩家遇到 2 号队伍 `p_camp_bandits`，和 WSE2 一样。“报告”打开菜单 `reports`。

<a id="files"></a>
## 画的是什么

| | 从哪里来 |
|---|---|
| 地形 | `map.txt` 的三角形，材质按[地形的种类](#ground)选 |
| 树 | 种类是森林的三角形，网格从 `map_tree_a`、`snow_tree_a`、`steppe_tree_a`、`desert_tree_a` 起按字母排，各用几种写在 `module.ini` |
| 图标 | `map_icons.txt`：网格、大小、要不要影子，和旗帜插在哪里 |
| 走路 | 图标的网格有几个时刻的形状时，走着的队伍从第二个起循环，站着的用第一个 |
| 旗帜 | `party_set_banner_icon` 给的图标，一直在飘 |
| 附加的图标 | `party_set_extra_icon`，它的后四个数按百分之一算 |
| 火和烟 | `party_add_particle_system` 加的[粒子](places.md#flames) |
| 战斗 | 交战的两支队伍上方放网格 `battle_icon` |
| 名称 | 用队伍的颜色写在图标上方，大小分三种：`pf_label_large`、`pf_label_medium` 和其余的。会走的队伍后面有人数，`pf_show_faction` 加一行势力，`party_set_extra_text` 再加一行，`pf_no_label` 不写 |

只画玩家看得见的队伍：城镇这类不动的总在，会走的要在视野里，侦察技能越高看得越远。

<a id="ground"></a>
## 地形和水

`map.txt` 里每个三角形有一个种类，编号见 `header_terrain_types.py`：

| 种类 | 材质 |
|---|---|
| 平原、森林 | `map_plain` |
| 草原、草原上的森林 | `map_steppe` |
| 沙漠、沙漠里的树 | `map_desert` |
| 雪地、雪地里的森林 | `map_snow` |
| 山、有森林的山 | `map_mountain`、`map_mountain_forest` |
| 海 | `map_ocean`，靠岸的一圈再盖上 `map_foam` |
| 河、桥下的水 | `map_river`、`map_bridge` |

两种地面相接时，靠后的那种盖在靠前的上面，从共用的角上往外一个三角形慢慢变淡。陆地靠海的一圈盖上 `map_shore`。

材质照原版自己的着色器画：

| Technique | 用在 | 特点 |
|---|---|---|
| `diffuse_map`、`diffuse_map_bump` | 平原、草原、沙漠、雪地、岸边 | 太阳、天空的光和法线贴图 |
| `map_mountain`、`map_mountain_bump` | 山 | 高处有雪 |
| `map_water`、`map_water_high` | 海、河和浪花 | 后一种多一层波纹 |

水的贴图转多少度、每秒移动多少，写在 `module.ini` 的 `map_sea_…` 和 `map_river_…`。

<a id="light"></a>
## 白天和黑夜

太阳跟着时刻从东边经过南边走到西边。光的颜色来自 `skyboxes.txt`，夜里、清晨和黄昏、白天各一行，中间慢慢过渡。曝光和泛光用 `postfx.txt` 的 `pfx_map_params`。脚本用 `set_global_cloud_amount` 和 `set_global_haze_amount` 改变云和雾。

<a id="yours"></a>
## 改成你的

| 想改 | 怎样改 |
|---|---|
| 地面、水和树的样子 | 在模组的 BRF 里放同名的材质或网格，后加载的算 |
| 地图伸到哪里、镜头的高度、水流、树有几种 | `module.ini` 里原来就有的那几行，例如 `map_min_x`、`map_max_elevation`、`map_sea_speed_x` |
| 镜头转多快、拉多近、树有多密、名称离多远能点中 | [`map` 的参数](parameters.md#map) |
| 下面那一条 | 模组的 `screens/map.lua`，写法见[界面](screens.md#original) |
| 图标 | `map_icons.txt`，或用脚本的 `party_set_icon` |

树、水流和贴图的大小改了以后，地图重新加载一次，其他的马上看到。插件这样改：

```lua
plugin.set_parameter("map.farthest", 1.4)   -- 能拉得更远
plugin.set_parameter("map.trees", 1.0)      -- 树多一倍
```

AI 用 [`module`](ai-tools.md#module) 走地图，写 `{ "go": "p_town_6" }`，镜头跟着过去；用 [`picture`](ai-tools.md#picture) 看画面。

写程序时，`openwarband-stage` 的 `map::Chart` 画地图，`map_light::light` 给它光。

<a id="guesses"></a>
## 推断出来的

原版没有公开这些，这里先用一个合适的数，都能改：

- 镜头的视角、俯角、离地面多远，和转动、移动、拉近的速度
- 按住 Ctrl 快几倍，图标走路的快慢，城镇和队伍多大范围能点中
- 一张地面贴图铺多大，树有多密、多大，岸边和浪花有多宽
- 名称的大小，下面那一条上各个按钮的位置，每一段时辰从几点开始
- 种类 15 当作海，WSE2 的地面变体用原来的材质

水面不映出周围。

<a id="limits"></a>
## 上限

| | |
|---|---|
| `map.txt` 的角和三角形 | 各 400 万 |
| 图标 | 10,000 种 |
| 树 | 200,000 棵，一共 800 万个角和 800 万个三角形 |

文件读不出来时，日志写明是哪一个，地图不画，其他的照常运行。

<a id="today"></a>
## 还在做的

- [ ] 笔记、物品、角色和部队的按钮。它们的屏还没有做。
- [ ] 在队伍上点右键的菜单。
- [ ] 队伍走过留下的脚印。
- [ ] 图标的声音。
- [ ] 《维京征服》自己的着色器，包括季节。在那以前，它的水是白的。
- [ ] 用脚本画的旗帜。
