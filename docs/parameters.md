# Parameters of the engine

[README](../README.md) · [Plugins in Lua](script.md) · **Parameters** · [All functions](script-api.md) · [中文](zh-CN/parameters.md)

Written by the engine from the lists in its code. Each value here can be changed while a game runs. At first it is as in the original, wherever the original has it.

| Who | How |
|---|---|
| A module | [ ] Its own files, for those that come from a file of the original |
| A plugin | [`plugin.set_parameter("crowd.around", true)`](script-api.md#plugin-set-parameter), for as long as the plugin runs |
| The player | In the file with the settings, under `engine`: `{ "engine": { "crowd.around": true } }` |
| An AI | [`values`](ai-tools.md#values) with `{ "set": { "engine.crowd.around": true } }` |

If several change the same one, the one farther down in this table counts. Of two plugins it is the one who did it last, and an AI counts as the player. [`plugin.parameters()`](script-api.md#plugin-parameters) lists them with their present values and tells who has changed them.

<a id="crowd"></a>
## `crowd`

| Parameter | At first | From, to | Where that comes from | What it does |
|---|---|---|---|---|
| `crowd.around` | off |  | set after measurements of the original | People go around each other and slow down before whoever is in the way. Without it, they walk straight on and press against each other. |
| `crowd.knocks` | off |  | chosen for this engine | Somebody who is thrown knocks over whoever stands in his way, is stopped by him, and lies on top of others. Without it, he touches only the scene and targets, and whoever he flies through is told a light push. It holds for those who are thrown from then on. |
| `crowd.press` | 4 | 0, 20 | set after measurements of the original | How hard they press: metres a second for each metre that they are too close. |
| `crowd.soft` | 0.12 | 0, 2 | set after measurements of the original | How many metres somebody gets into another one before he comes no farther. |
| `crowd.width` | 0.47 | 0, 1 | set after measurements of the original | How wide somebody is for others, as a share of his height. Two who are closer than that press each other apart. |
