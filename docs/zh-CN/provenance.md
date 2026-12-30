# 来源

[README](../../README.zh-CN.md) · [设计](design.md) · [场景](places.md) · **来源** · [English](../provenance.md)

OpenWarband 照原版的规则重新写成，不照画面去凑。贡献代码的人要能说清每一条规则从哪里来。

**规则从这里来，按这个次序找：**

1. 玩家自己拥有的游戏文件：资源包、贴图、文本表、场景、`module.ini`、`postfx.txt`，以及游戏和模组附带的着色器源码（`postFX.fx`、`mbsrc.fx`）。
2. TaleWorlds 公开的模块系统，和社区写的说明，例如 Lav 的 `header_operations expanded`。
3. 公开流传的源码：
   - Warband Script Enhancer 4.8.5，作者 cmpxchg8b，K700 接着维护。它写明了原版引擎的数据结构和四百多个操作。
   - [TerrainGen](https://github.com/Swyter/warband-terraingen)，作者 cmpxchg8b，由 Swyter 找回。它从地形代码生成和原版一样的地形。
   - [ModuleSystem++](https://github.com/Swyter/modulesystem-plus-plus)，作者 cmpxchg8b。
4. 上面都没有的，才在运行中的游戏里用脚本操作读出数值。量出来的数用来核对，不用来猜规则。

**怎样用：** 读懂规则以后，在这里用自己的代码写。写了哪一份的规则，就在代码里注明，并列进 [THIRD_PARTY.md](../../THIRD_PARTY.md)。

**不做的：**

- 不反编译 WSE2，也不使用它的 `.pdb`。它是闭源的，作者说过不公开源码。它公开的说明、头文件和更新记录可以用。
- 不整段照抄别人的代码。
- 不把游戏的文件、着色器和文字放进仓库，也不放用它们做出的图片。测试从 `OPENWARBAND_GAME` 指定的文件夹读取游戏。

**现在还不符合这一页的：**

- [ ] 地面的高度和种类要由玩家从自己的游戏里取，还没有照地形代码生成。
- [ ] 场景的光照、地面随视线变亮、泛光和曝光是照画面调的，还没有换成着色器源码里的公式。
- [ ] 示例里的方块人用自己的动作和人群规则，还没有照原版的动作表和 AI 来做的人。

提交合并请求时，写明文件格式规则、常数和公式的依据。
