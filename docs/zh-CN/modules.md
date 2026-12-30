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

[ ] 引擎按原版的规则执行脚本、触发器，以及菜单和对话的条件。模组看得到的一切都和 WSE2 1.1.5.9 一致，在那里量过的每一条都有测试。

- [ ] **没有的操作**会说一次：是哪个操作、在哪个脚本的第几条，然后当这一条不存在。结束时说明一共跳过了多少条。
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
