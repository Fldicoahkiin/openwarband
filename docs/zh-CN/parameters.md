# 引擎的参数

[README](../../README.zh-CN.md) · [Lua 插件](script.md) · **参数** · [全部函数](script-api.md) · [English](../parameters.md)

这一页由引擎按代码里的清单写出来。这里的每个值都可以在游戏运行时改。原版有的，开始时都和原版一样。

| 谁 | 怎样改 |
|---|---|
| 模组 | [ ] 用它自己的文件，限于来自原版文件的那些 |
| 插件 | [`plugin.set_parameter("crowd.around", true)`](script-api.md#plugin-set-parameter)，插件运行期间有效 |
| 玩家 | 在设置文件的 `engine` 下面写：`{ "engine": { "crowd.around": true } }` |
| AI | 用 [`values`](ai-tools.md#values)，写 `{ "set": { "engine.crowd.around": true } }` |

几方都改了同一个时，表里靠下的算。两个插件都改了时，后改的算；AI 算作玩家。[`plugin.parameters()`](script-api.md#plugin-parameters) 列出现在的值，也说明是谁改的。

<a id="crowd"></a>
## `crowd`

| 参数 | 开始时 | 范围 | 从哪里来 | 作用 |
|---|---|---|---|---|
| `crowd.around` | 关 |  | 照原版量出来的结果定的 | 人会绕开别人，前面有人挡着就慢下来。不开时照直走，互相挤。 |
| `crowd.knocks` | 关 |  | 引擎自己定的 | 被打飞的人会撞倒挡在路上的人，自己也被挡住，还会压在别人身上。不开时他只碰场景和 target，被他穿过的人只收到轻轻一推。对之后被打飞的人起作用。 |
| `crowd.press` | 4 | 0, 20 | 照原版量出来的结果定的 | 挤得多用力：每近一米，每秒推开多少米。 |
| `crowd.soft` | 0.12 | 0, 2 | 照原版量出来的结果定的 | 一个人往另一个人身上挤，挤进多少米以后就再也挤不动。 |
| `crowd.width` | 0.47 | 0, 1 | 照原版量出来的结果定的 | 一个人对别人来说有多宽，按身高算。两个人比这更近时互相挤开。 |
