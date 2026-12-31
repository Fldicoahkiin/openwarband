# 大地图

[README](../../README.zh-CN.md) · [模组](modules.md#map) · [场景](places.md) · [界面](screens.md) · **大地图** · [English](../map.md)

开始新战役，走完开局的菜单，就来到大地图。地形、水、树、图标和旗帜都来自模组自己的文件，Native 和《潘德的预言》不用改就能画。镜头、光照和行军照原版 1.174，WSE2 和它不同的地方照 WSE2。

- [操作](#controls)
- [画的是什么](#files)
- [地形和水](#ground)
- [白天和黑夜](#light)
- [队伍走多快](#speed)
- [看得见谁，追谁，躲谁](#minds)
- [别人之间的战斗](#battles)
- [改成你的](#yours)
- [推断出来的](#guesses)
- [上限](#limits)
- [还在做的](#today)

<a id="controls"></a>
## 操作

| | |
|---|---|
| 点左键，松开时算 | 陆地走得通时，玩家的队伍去那里。点城镇就进城，点别的队伍就追上去 |
| 指着队伍 | 指针旁边显示它是谁、在做什么、有哪些兵和俘虏，指着城镇和村庄时显示属于谁 |
| 按住右键左右拖，或小键盘的 1 和 3 | 转动镜头 |
| 滚轮 | 拉近和拉远，一格是现在距离的五分之一 |
| W、A、S、D 或方向键 | 镜头在地图上移动。再点一个去处，镜头回到队伍上 |
| 鼠标顶着窗口左边或右边往外推 | 转动镜头 |
| 顶着上边或下边往外推 | 拉近和拉远 |
| 按住空格 | 队伍停下，时间照走 |
| 按住空格和 Ctrl | 时间快十倍，队伍接着走 |

镜头慢慢加速，也慢慢停下。往下看多少只由距离决定：越远越往下，一直到正上方。左下角的指南针跟着转，也跟着倾斜。

菜单、对话或别的屏打开时，这些都不起作用，下面那一条上的按钮除外。脚本用 `set_camera_follow_party` 让镜头跟着另一支队伍。

“扎营”先执行 `script_wse_camp_button_clicked`，它没有或结果是 0 时，玩家遇到 2 号队伍 `p_camp_bandits`，和 WSE2 一样。“报告”打开菜单 `reports`。

<a id="files"></a>
## 画的是什么

| | 从哪里来 |
|---|---|
| 地形 | `map.txt` 的三角形，材质按[地形的种类](#ground)选 |
| 树 | 种类是森林的三角形，每个一棵，山林没有。网格从 `map_tree_a`、`snow_tree_a`、`steppe_tree_a`、`desert_tree_a` 起按字母排，各用几种写在 `module.ini` |
| 图标 | `map_icons.txt`：网格、大小、有没有影子，和旗帜插在哪里。朝哪个方向写在 `parties.txt` |
| 影子 | 树和图标的影子，只落在地上，不落在别的东西上 |
| 走路 | 走着的队伍在网格的时间 100 到 140 之间循环，每秒 2.3 轮。站着的用第一个形状 |
| 旗帜 | `party_set_banner_icon` 给的图标，离镜头 45 个单位以内会飘 |
| 附加的图标 | `party_set_extra_icon`，它的后四个数按百分之一算 |
| 火和烟 | `party_add_particle_system` 加的[粒子](places.md#flames) |
| 战斗 | 用网格 `battle_icon` 代替交战的两支队伍。被攻打的城镇还在，和它一起显示 |
| 名称 | 写在城镇、村庄这类地方的图标上方，用队伍的颜色，大小分三种：`pf_label_large`、`pf_label_medium` 和其余的。`party_set_extra_text` 加一行。它们立在场景里，近处的东西会挡住它们 |
| 人数 | 写在会走的队伍旁边，有俘虏时后面加 `+` 和俘虏的人数。带 `pf_no_label` 的，名称和人数都不写 |
| 天空 | `skyboxes.txt` 的第一个天空，跟着光变亮变暗 |

只画玩家[看得见](#minds)的队伍。它们在地图上的两分钟里显出来，十二分钟里消失。带 `pf_always_visible` 的总在，例如城镇。

<a id="ground"></a>
## 地形和水

`map.txt` 里每个三角形有一个种类，编号见 `header_terrain_types.py`：

| 种类 | 材质 | 谁能走 |
|---|---|---|
| 平原、森林 | `map_plain` | 人 |
| 草原、草原上的森林 | `map_steppe` | 人 |
| 沙漠、沙漠里的树 | `map_desert` | 人 |
| 雪地、雪地里的森林 | `map_snow` | 人 |
| 山 | `map_mountain` | 都不能 |
| 山林 | `map_mountain_forest` | 都不能，除非用[参数](parameters.md#map)写明走多快 |
| 海，15 是深水 | `map_ocean` | 船 |
| 河 | `map_river` | 船 |
| 桥 | 下面是 `map_river` | 都能 |

它们按这个次序一层盖一层：海、山、草原、平原、雪地、沙漠、河、山林。每一层在四周的三角形上慢慢变淡，互相过渡。再上面是离海一个半单位以内的 `map_shore`，和岸边水面上的 `map_foam`、`map_reverse_foam`。

海离陆地越远越暗。别的颜色各处随机地有些不同，每次都一样；背着东北的坡更暗。雪只有一种颜色。

材质照原版自己的着色器画：

| Technique | 用在 | 特点 |
|---|---|---|
| `diffuse_map`、`diffuse_map_bump` | 平原、草原、沙漠、雪地、岸边 | 太阳、天空的光和法线贴图 |
| `map_mountain`、`map_mountain_bump` | 山 | 高处有雪 |
| `map_water`、`map_water_high` | 海、河和浪花 | 后一种多一层波纹 |

水的贴图转多少度、每秒移动多少，写在 `module.ini` 的 `map_sea_…` 和 `map_river_…`。

<a id="light"></a>
## 白天和黑夜

太阳一天绕天空一圈。正午在北边，高 50 度，傍晚降到 20 度，夜里一直这么高。[参数](parameters.md#map) `map.sun_moves` 写 0 时，它一直在东北边，和没有 WSE2 的 1.174 一样。

20 点到 4 点是夜晚。WSE2 把这两个钟点叫 `fDayEndHour` 和 `fDayStartHour`，模组可以写在 `module_config.ini` 里。到了这时，光在几秒里换成另一种颜色。

白天的光看两个 0 到 100 的数，云和霾：越多，太阳越弱，四周来的光越多，雾也越浓。镜头离得越远雾越淡。两个数从 50 开始，每小时随机变一点；霾早上来，下午散。脚本用 `get_global_cloud_amount`、`set_global_haze_amount` 等读和改它们。

曝光和泛光用 `postfx.txt` 的 `pfx_map_params`。没有季节。

<a id="speed"></a>
## 队伍走多快

队伍一小时走这么多个地图单位：

```
2.6 × 步速 × (1 + 0.03 × 向导) × (0.975 + 0.05 × 士气 ÷ 100)
    ÷ (1 + 0.007 × 货重 ÷ (人数 + 3 + 4 × 备用马))
    ÷ ln(16 + 自由的人 + 俘虏的一半 + 备用马的一半)
    × (1 − 0.1 × 饥饿)
```

- **步速**：步行的士兵 6.9，骑马的 8.28；英雄是 7.245 和 8.625。每一级跑动加 0.276，骑马的看骑术。所有人连俘虏在内，平均数占五分之四，最慢的人占五分之一。士兵带 `tf_mounted` 算骑马，英雄装备了马才算。
- **货重**：英雄包里所有 `itp_type_goods` 的重量，加上队伍标志里 `carries_goods` 每个单位 50。武器和盔甲在这里没有重量。
- 士气是 70，脚本用 `party_set_morale` 改。
- **饥饿**从 0 到 1，只有主角的队伍有，而且 `module.ini` 里的 `disable_food_slot` 是 0 时才变。这时主角装备的最后一格是食物，每小时每个士兵有五十分之一的机会吃掉一份。没有食物时饥饿每小时加 0.03，有食物时减 0.03。食物好，士气升；饥饿超过 0.1，士气每小时降 0.2。Native 把 `disable_food_slot` 写成 1，食物由脚本管。

`script_game_get_party_speed_multiplier` 可以再给每支队伍乘一个数，它的结果按百分之一算。在森林里是 0.7 倍，夜里是 0.6 倍。船不分昼夜，不管上面是谁，一小时走 15 个单位。

队伍走最短的路，不管那条路快不快。地图上的一小时是四秒，或者照 `module.ini` 的 `time_multiplier`。

<a id="minds"></a>
## 看得见谁，追谁，躲谁

队伍能看 `module.ini` 的 `seeing_range` 那么远，没有写时是 6.5 个单位。侦察每一级多十分之一，夜里减半。人少的队伍走近了才看得见：一个人也没有时是这个距离的 0.4，每个步兵加 0.02，每个骑兵或英雄加 0.06。模组用 `script_game_check_party_sees_party` 让一支队伍看不见另一支。玩家开始看见谁、谁走出了视野，会告诉脚本 `game_event_detect_party` 和 `game_event_undetect_party`。

每隔一刻钟多一点，队伍把看得见的敌人都掂量一遍。连附近的朋友在内够强就进攻，弱得多就逃。看这些：

| | |
|---|---|
| 强弱 | 每个能打的士兵算 (等级 + 12)²，依附在它身上的队伍也算 |
| `party_set_courage` | 通常是 8。4 要强一倍才进攻，11 有四分之三那么强就够 |
| `party_set_aggressiveness` | 多想进攻。没有人躲 0 的队伍。玩家的队伍一开始是 8，不管 `parties.txt` 写什么 |
| 性格里的 `banditness`、`party_set_bandit_attraction` | 强盗也追油水多的 |
| `party_set_ai_initiative` | 0 到 100，自己拿多少主意。0 时只照吩咐做 |
| `party_set_helpfulness` | 多愿意加入别人的战斗 |
| `pf_default_behavior`、`pf_dont_attack_civilians`、`party_ignore_player` | 只照吩咐做；放过带 `pf_civilian` 的；不理玩家 |

都不值得时，队伍接着做 `party_set_ai_behavior`、`party_set_ai_object`、`party_set_ai_target_position` 吩咐的事。

<a id="battles"></a>
## 别人之间的战斗

进攻的队伍离对方不到 0.3 个单位时开战，别的队伍可以来帮其中一边。第一轮在 0.1 小时以后，再往后每隔 0.36 到 0.72 小时一轮。

一轮里发生什么由模组决定。引擎先执行 `ti_simulate_battle` 的触发器，它们没有设结果时再执行 `script_game_event_simulate_battle`。其中一个把结果设成 0 以外的数，战斗就结束，然后执行 `script_game_event_battle_end`，一个人也不剩的队伍消失。

伤亡来自 `inflict_casualties_to_party_group`。每次打击随机碰到一个人，打倒 0 级士兵的机会是五分之一，30 级是十二分之一。倒下的大约三分之二死了，其余受伤。英雄只会受伤。

每小时一百个伤兵里有一两个伤好，英雄恢复大约三分之一点生命。疗伤技能让这更快，别人不能来打的休息也是。选项里玩家受到的伤害是四分之一时，主角快两倍，是一半时快一倍。

<a id="yours"></a>
## 改成你的

| 想改 | 怎样改 |
|---|---|
| 地面、水和树的样子 | 在模组的 BRF 里放同名的材质或网格，后加载的算 |
| 地图伸到哪里、镜头的高度、水流、树有几种 | `module.ini` 里原来就有的那几行，例如 `map_min_x`、`map_max_elevation`、`map_sea_speed_x` |
| 镜头怎样转和移动、队伍走多快、看多远、名称多大 | [`map` 的参数](parameters.md#map) |
| 下面那一条 | 模组的 `screens/map.lua`，写法见[界面](screens.md#original) |
| 图标 | `map_icons.txt`，或用脚本的 `party_set_icon` |

树、水流和贴图的大小改了以后，地图重新加载一次，其他的马上看到。插件这样改：

```lua
plugin.set_parameter("map.distance", 250)   -- 镜头可以拉得更远
plugin.set_parameter("map.trees", 2)        -- 树多一倍
```

AI 用 [`module`](ai-tools.md#module) 走地图，写 `{ "go": "p_town_6" }`，镜头跟着过去；用 [`picture`](ai-tools.md#picture) 看画面。

写程序时，`openwarband-stage` 的 `map::Chart` 画地图，`map_light::light` 给它光。

<a id="guesses"></a>
## 推断出来的

大地图还有不清楚的地方。这些只是和原版相近：

- 名称的大小和高低，旗帜的大小和朝向
- 树和图标的影子能画多远，边缘多软
- 战斗的标记立在哪里，旁边不写名称和人数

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

- [ ] 物品和部队的按钮。它们的屏还没有做。
- [ ] 在队伍上点右键的菜单。
- [ ] 队伍走过留下的脚印。
- [ ] 图标的声音。
- [ ] 《维京征服》自己的着色器，包括季节。在那以前，它的水是白的。
- [ ] `map_icons.txt` 的触发器，和它们用 `cur_map_icon_set_tableau_material` 画的旗帜。
- [ ] 指针下有好几支队伍时，弹出列表让玩家选。
- [ ] 主角没有食物时的提示，和饿着的士兵上场时少掉的生命。
