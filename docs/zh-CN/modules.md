# 模组

[README](../../README.zh-CN.md) · [路线图](roadmap.md#operations) · **模组** · [改场景](editing.md) · [来源](provenance.md) · [English](../modules.md)

战团的一个模组就是一个文件夹。里面四十来个文本文件写着兵种、物品、菜单和脚本，由模块系统编译而成。这一页讲引擎怎样读这些文件，又怎样执行里面的内容。

- [数据表](#tables)
- [怎样描述一张表](#layouts)
- [试过什么](#tried)
- [执行脚本](#scripts)
- [为什么这样做](#decisions)

<a id="tables"></a>
## 数据表

`openwarband-module` 把每张表读成一行行有名称的字段。字段可以改，列表末尾可以加行。没有改过的内容按原样写回，逐字节相同。

```rust
use openwarband_module::{Value, read};

let mut table = read("troops.txt", std::fs::read("troops.txt")?)?;
let farmer = table.row_mut("troops", 12).unwrap();
*farmer.get_mut("strength").unwrap() = Value::Whole(9);
std::fs::write("troops.txt", table.write()?)?;
```

- **行的编号不变。** 别的表和所有脚本都用“第几个”来指一个兵种或物品，所以只能加在末尾，不能插在中间。
- **列表前面的数量**会跟着加的行一起变。
- **出错时说明位置**，例如 `scripts.txt:4: scripts 第 0 项 (game_start)：……`。
- **文字按字节保存。** 有的模组在一个文件里混用几种编码。
- **也能读更早的格式**：战团以前的游戏写出的对话、物品、声音和兵种。

`module.ini` 和 `game_variables.txt` 每行一个设置。改一个值时，旁边的注释和空格不动。

[ ] 能改所有表的编辑器，和给 AI 改表的工具。

<a id="layouts"></a>
## 怎样描述一张表

每张表有一份版式，样子和文件一样，只是在写数值的地方写名称。`party_templates.txt` 的版式是：

```text
partytemplatesfile version 1
{#templates}
[templates:{id$} {name$} {flags} {menu} {faction} {personality} [members=6:{troop} (troop>=0?{least} {most} {flags} )]
]
```

读和写用的是同一份。各种记号在 `crates/module/src/layout.rs` 开头有说明，全部版式在 `crates/module/src/tables.rs`。字段的名称按照公开的模块系统。

<a id="tried"></a>
## 试过什么

九份模组，共 276 张表：Native、两种形式的《潘德的预言》、《维京征服》、1866、下克上、Persistent Kingdoms、星球大战征服和 Undead Calradia。

- 每个文件写回去都逐字节相同。
- 每个词都属于一个有名称的字段。只凭读出的值重新写，没有一个词不同。有 13 个文件的个别空格不同，因为它们是用别的工具写的。

想用别的模组来试，把它们的文件夹放进同一个文件夹，运行：

```sh
OPENWARBAND_MODULES=文件夹 cargo test -p openwarband-module -- --ignored --nocapture
```

<a id="scripts"></a>
## 执行脚本

`openwarband-script` 先把脚本编成便于执行的形式，再执行。规则以 WSE2 1.1.5.9 为准，在那里量出来的每一条都是 `crates/script/tests/scripts/rules.rs` 里的一个测试。有几条和直觉不同：

- `this_or_next` 的条件成立时，下一条操作会被跳过，它不是条件也一样。下一条是循环的开头时，跳过的是循环里的第一条。脚本结束后，这个效果会带到调用它的地方。
- `neg` 放在 `call_script` 前面不起作用，放在不会失败的操作前面会让它失败。
- 循环每一轮都重新读取终点。改循环变量不影响跑几轮。
- 除以 0 得 40000000。

现在有的操作是数、文字、位置、槽、兵种、队伍、势力、任务和笔记这几类。有了它们，Native 的 `game_start` 能跑完，也就是开一局新游戏：1.31 亿条操作，用时一秒。跑完以后，模组看得到的一切都和 WSE2 相同：全局变量、槽、兵种和随身物品、队伍和成员、关系。途中在 22 个时刻逐项比过，没有跳过任何一条操作。别的模组能跑到哪一步，看[这一页](compatibility.md)。

引擎自己随机决定的部分，例如新出现的一伙强盗有几个人，用的是 WSE2 的记录。脚本里的随机数来自做记录的那份模组副本。想用自己的 Native 重做一遍，看 `crates/module/examples/measured.rs` 和 `crates/script/tests/start/`。

- [ ] **第一个脚本以前引擎做的事**：英雄按等级得到点数，每个人穿戴好自己的东西。比较时这一步也取自记录。
- [ ] **引擎随机决定的部分**，不靠记录：新队伍的成员、附近的位置、商人进的货、队伍得到经验后谁升级。
- [ ] **其余的操作**：菜单、对话、界面、战斗。
- **只有玩家看得到、听得到的**，例如声音、一行文字、换到另一个界面，从 `Machine::take_events` 取，带着当时的数值和填好的文字。玩家的设置和按键放在 `Machine::options` 和 `Machine::keys`。
- **存档。** `Machine::save` 给出写进文件的状态，`Machine::load` 从那里继续，随机数也接着原来的走。Native 跑完 `game_start` 后是 1.6 MB。文件里写着格式的版本，也写着当时兵种、物品等的名称和次序。模组在后面加了新的，旧存档照常继续；次序变了就不读，并说出第一个对不上的名称。
- **触发器。** `Machine::event` 说出发生了什么：属于谁（例如哪个界面、哪场战斗），按 `header_triggers.py` 的编号是哪一种，带着哪些值。对应的触发器按表里的次序执行，其中一个设的结果会交还给调用的一方。
- [ ] **按时间的触发器**：每隔几小时或几秒检查一次的那些。
- **插件可以插手。** `Machine::hook_operation` 和 `Machine::hook_script` 在操作或脚本执行前先问一个函数。它可以改数值、换成别的做法，或者让它失败。`Machine::add_trigger` 加一个触发器。几个插件插手同一处时，按加入的先后依次问，第一个说“不”的算数。没有人插手的，速度不变。
- [ ] **在 Lua 里用同样的功能**，名称和 WSE2 一样：`game.hookOperation`、`game.hookScript`、`game.addTrigger`。
- **没有的操作**当作不存在，跳过去。引擎记下是哪一个、最先在哪里用到、一共用了多少次。
- **停不下来的脚本**会被中止。消息多到放不下、又没有人取走时也一样。引擎记下是哪个脚本、第几条操作、为什么。
- **一段文字**最长 1 MiB，`{...}` 套 `{...}` 最多填 32 层。更长的截掉，更深的照原样写出来。
- [ ] **状态都是普通的数据**，所以随时能存档，读出来接着走的结果一样。
- [ ] **插件可以挂钩**任何操作和脚本，游戏运行中也行。

`cargo run -p openwarband-module --example measured -- Native changed` 会做出一份模组的副本，它在开新游戏时把自己的状态写下来。副本里所有随机数都来自一个脚本，所以两个引擎跑同一份副本，可以逐行比较。

<a id="decisions"></a>
## 为什么这样做

| 问题 | 采用 | 没有采用 |
|---|---|---|
| 表在内存里是什么 | 按版式读成有名称的字段 | 每张表写一种 Rust 类型：四十个读法加四十个写法，会慢慢对不上 |
| 怎样让文件不变 | 没有改过的行直接照抄原文件 | 全部重新写：别的工具留下的空格会变 |
| 怎样证明读懂了 | 只凭读出的值重新写一遍，再比较 | 比较写回的文件：什么都没读懂也会相同 |
