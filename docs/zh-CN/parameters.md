# 引擎的参数

[README](../../README.zh-CN.md) · [Lua 插件](script.md) · **参数** · [全部函数](script-api.md) · [English](../parameters.md)

这一页由引擎按代码里的清单写出来。这里的每个值都可以在游戏运行时改。原版有的，开始时都和原版一样。

| 谁 | 怎样改 |
|---|---|
| 模组 | 写在它的 `module.ini` 里，限于从那里来的 |
| 插件 | [`plugin.set_parameter("crowd.around", true)`](script-api.md#plugin-set-parameter)，插件运行期间有效 |
| 玩家 | 在设置文件的 `engine` 下面写：`{ "engine": { "crowd.around": true } }` |
| AI | 用 [`values`](ai-tools.md#values)，写 `{ "set": { "engine.crowd.around": true } }` |

几方都改了同一个时，表里靠下的算。两个插件都改了时，后改的算；AI 算作玩家。[`plugin.parameters()`](script-api.md#plugin-parameters) 列出现在的值，也说明是谁改的。

<a id="blow"></a>
## `blow`

| 参数 | 开始时 | 范围 | 从哪里来 | 作用 |
|---|---|---|---|---|
| `blow.bends` | 关 |  | 引擎自己定的 | 挨推的人躯干立刻顺着力弯一下，不等应对的动作开始。 |

<a id="crowd"></a>
## `crowd`

| 参数 | 开始时 | 范围 | 从哪里来 | 作用 |
|---|---|---|---|---|
| `crowd.around` | 关 |  | 照原版量出来的结果定的 | 人会绕开别人，前面有人挡着就慢下来。不开时照直走，互相挤。 |
| `crowd.knocks` | 关 |  | 引擎自己定的 | 被打飞的人会撞倒挡在路上的人，自己也被挡住，还会压在别人身上。不开时他只碰场景和 target，被他穿过的人只收到轻轻一推。对之后被打飞的人起作用。 |
| `crowd.press` | 4 | 0, 20 | 照原版量出来的结果定的 | 挤得多用力：每近一米，每秒推开多少米。 |
| `crowd.soft` | 0.12 | 0, 2 | 照原版量出来的结果定的 | 一个人往另一个人身上挤，挤进多少米以后就再也挤不动。 |
| `crowd.width` | 0.47 | 0, 1 | 照原版量出来的结果定的 | 一个人对别人来说有多宽，按身高算。两个人比这更近时互相挤开。 |

<a id="troop"></a>
## `troop`

| 参数 | 开始时 | 范围 | 从哪里来 | 作用 |
|---|---|---|---|---|
| `troop.baggage` | 30 | 0, 1000 | 照原版量出来的结果定的 | 没有技能时随身能放多少格物品。 |
| `troop.baggage_by_skill` | 6 | 0, 100 | 原版 `skills.txt` 里的 `skl_inventory_management` | 物品管理每一级加多少格。 |
| `troop.health` | 35 | 1, 10000 | 照原版量出来的结果定的 | 没有任何力量和技能时的生命值。每点力量加一。 |
| `troop.health_by_ironflesh` | 2 | 0, 1000 | 原版 `skills.txt` 里的 `skl_ironflesh` | 铁骨每一级加多少生命值。 |
| `troop.health_strength` | 50 | 0, 10000 | 照原版量出来的结果定的 | 力量超过这个数，生命值不再增加。 |
| `troop.proficiency` | 60 | 0, 1000 | 原版 `skills.txt` 里的 `skl_weapon_master` | 没有武器掌握时，熟练度最高能升到多少。 |
| `troop.proficiency_by_skill` | 40 | 0, 1000 | 原版 `skills.txt` 里的 `skl_weapon_master` | 武器掌握每一级加多少。 |
| `troop.wounded_hero` | 15 | 0, 100 | 原版 `module.ini` 里的 `hero_wounded_treshold` | 同伴和领主的生命低于百分之多少算受伤。 |
| `troop.wounded_player` | 5 | 0, 100 | 原版 `module.ini` 里的 `player_wounded_treshold` | 玩家低于百分之多少算受伤。 |

<a id="walk"></a>
## `walk`

| 参数 | 开始时 | 范围 | 从哪里来 | 作用 |
|---|---|---|---|---|
| `walk.ahead` | 0.355 | 0, 10 | 照原版量出来的结果定的 | 迎面的墙在离身体中间多少米处把他挡住，按身高 1.8 米算。人更高时按比例变大，下面三个也是。 |
| `walk.brakes` | 关 |  | 引擎自己定的 | 快到墙时先慢下来。不开时一直走到被墙挡住。 |
| `walk.climbs` | 0.7 | 0.1, 1 | 照原版量出来的结果定的 | 上台阶和上坡时，以及之后的一会儿，还有多少速度。写 1 就是不受影响。 |
| `walk.first` | 0.83 | 0.1, 1 | 照原版量出来的结果定的 | 上路头两秒只有多少速度，1 是全部。之后再用一秒加到全部。写 1 就是一开始便用全部速度。 |
| `walk.gains` | 7.3 | 0.1, 1000 | 照原版量出来的结果定的 | 加速有多快：每秒快多少米每秒。动画图给速度写了 `change` 时按图里的。 |
| `walk.head` | 1.635 | 0.1, 10 | 照原版量出来的结果定的 | 头顶离地多少米以内不能有东西挡着。 |
| `walk.loses` | 7 | 0.1, 1000 | 照原版量出来的结果定的 | 减速有多快，写法同上。 |
| `walk.side` | 0.3025 | 0.01, 10 | 照原版量出来的结果定的 | 身体中间往两边各要多少米的空。 |
| `walk.steepest` | 62.5 | 0, 89 | 照原版量出来的结果定的 | 能上多少度的坡。 |
| `walk.step` | 0.565 | 0, 10 | 照原版量出来的结果定的 | 一级台阶最高多少米能上去。 |
| `walk.turn_gains` | 0 | 0, 1000 | 引擎自己定的 | 转身加快和放慢有多快：每秒变多少弧度每秒。写 0 就是立刻变。 |
| `walk.turns` | 4.5 | 0, 1000 | 照原版量出来的结果定的 | 转身最快每秒多少弧度。动画图写了 `turns` 时按图里的。 |
