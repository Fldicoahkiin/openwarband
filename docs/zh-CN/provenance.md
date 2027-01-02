# 来源

[README](../../README.zh-CN.md) · [设计](design.md) · [场景](places.md) · **来源** · [English](../provenance.md)

OpenWarband 照原版的规则重新写成，贡献代码的人要说得清每条规则从哪里来。

**原版和 WSE2 的行为不一致时，以 WSE2 1.1.5.9 为准。** 下面这些操作照原版，因为剧本依赖原版的结果：

| 操作 | 在这里做什么 |
|---|---|
| `entering_town`（36） | 玩家的部队正前往这座城镇、已经快到了，或者刚刚到达时成立。WSE2 在部队还离得很远时成立。 |
| `set_quest_progression`（1285） | 设定任务完成了多少。WSE2 把数值写进任务的标志。 |
| `team_get_hold_fire_order`、`team_get_movement_order`、`team_get_riding_order`、`team_get_weapon_usage_order`（1784–1787） | 大于 8 的兵团编号（例如 `grc_everyone`）读 0 号兵团的命令。WSE2 读 8 号兵团，那里通常没有人。 |
| `team_get_gap_distance`（1828） | 给出间隔的档次，1 到 6，开始时是 4。WSE2 给出最后一名士兵站在第几排。 |

玩家部队吃饭和挨饿也照原版，WSE2 没有饥饿，也没有食物栏位。因此饥饿超过 0.5 时，士兵上场的生命只有上限的（1.5 − 饥饿）倍。`module.ini` 里写了 `disable_food_slot = 1` 的模组（例如 Native）看不出区别。

<a id="sources"></a>
## 规则从哪里取

按这个次序找：

1. 你自己的游戏文件：资源包、贴图、文本表、场景、`module.ini`、`postfx.txt`，还有着色器的源码。`mbsrc.fx` 写着材质、水和雾，在《维京征服》的文件夹里；`postFX.fx` 写着曝光、光晕和色调，《维京征服》和《拿破仑战争》都带着它。
2. TaleWorlds 公开的模块系统，和社区写的说明。每个操作做什么、有什么坑，看 Lav 的 `header_operations expanded`。
3. 作者公开发布的源码：
   - [Warband Script Enhancer](https://github.com/Ruslan-700/WSE) 4.8.5，作者 cmpxchg8b，K700 接着维护。原版引擎的数据结构和四百多个操作看它。
   - [TerrainGen](https://github.com/Swyter/warband-terraingen)，作者 cmpxchg8b，由 Swyter 找回。它从地形代码生成和原版一样的地形。
   - [ModuleSystem++](https://github.com/Swyter/modulesystem-plus-plus)，作者 cmpxchg8b，是模块系统的编译器。
4. 战团 1.174 和 WSE2 1.1.5.9 程序的规则说明。伤害、速度、镜头这类文件里没有写的规则，从程序本身读出来。读程序的人用自己的话写下规则：什么时候算、用到什么、公式、上下限和例外；写引擎的人只看这份说明，不看代码。
5. 运行中的游戏：用来核对规则，或补上还缺的。用脚本操作读出数值，不照画面估计。已经量过的在[量出来的数值](measurements.md)里。

WSE2 加的操作，看 [WSE2](https://github.com/Ruslan-700/WSE2-Releases) 公开的说明和头文件，那里没写或写错的，同样从 WSE2 的程序里读成规则说明。

<a id="use"></a>
## 怎样用

先读懂规则，再写自己的代码，不整段照抄。代码里注明规则来自哪一份，并列进 [THIRD_PARTY.md](../../THIRD_PARTY.md)。

[`tools/origins.tsv`](../../tools/origins.tsv) 写明代码里的每个数从哪里来：游戏的文件、程序说明的哪一部分、公开的源码，或者原版没有、由引擎自己定的。以 `open` 开头的还没有照原版核对，只会越来越少。有数没写进去，`python3 tools/docs.py` 就不通过。怎样添加，见 [`tools/origins.py`](../../tools/origins.py) 开头。

<a id="limits"></a>
## 不能用的

- 游戏和 WSE2 的代码，不管是反编译的还是泄露的，都不放进仓库、议题和拉取请求。作者公开的源码、说明、头文件和更新记录可以用。
- 仓库里不放游戏的文件、着色器和文字，也不放用它们做出的图片。测试从 `OPENWARBAND_GAME` 指定的文件夹读取游戏。
