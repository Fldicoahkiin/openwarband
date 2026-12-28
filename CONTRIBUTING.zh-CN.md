# 参与开发

[English](CONTRIBUTING.md) · **简体中文**

- [开始之前](#start)
- [什么放在这里](#scope)
- [文档](#docs)
- [检查](#checks)
- [提交](#commits)

<a id="start"></a>
## 开始之前

先读[来源](docs/zh-CN/provenance.md)。引擎的依据是游戏文件、公开的资料，以及在运行的游戏里看得到、量得出的东西。读过游戏或它的扩展程序的反编译代码、泄露代码的人，不能在这里写引擎代码，但可以描述现象、测量、测试和写文档。

不要加入游戏、WSE2 或其他模组的文件。模型、声音和图片的许可证要允许转发，并在 [THIRD_PARTY.md](THIRD_PARTY.md) 里登记。

<a id="scope"></a>
## 什么放在这里

引擎、它的工具、它的文档，和每个只演示一件事的小示例。完整的模组和演示放在各自的仓库里，使用发布过的引擎版本。引擎、它的测试和文档都不依赖其中任何一个。

某个模组需要的功能，要么做成任何模组都能用的函数，要么留在那个模组里。

<a id="docs"></a>
## 文档

- 每一页都有中文和英文，小节、表格和例子一致。改动在同一次提交里写进两边。
- 加了给作者用的东西，就同时写明怎么用，附一个能运行的例子。
- 玩家和作者看得到的文字，例如报错、设置和工具的名称，也有两种语言。报错要写明哪个文件哪一行、哪里不对、怎样改。

<a id="checks"></a>
## 检查

```sh
cargo fmt --check
cargo clippy --workspace --all-targets
cargo test
python3 tools/docs.py
```

需要显卡的测试要准备什么，见 [README](README.zh-CN.md#test)。新的效果要在两种图形接口上比较。测试里的数值来自独立的程序或测量，不能来自引擎自己。由文件决定的数量、名字和大小，先检查再花内存和时间。

<a id="commits"></a>
## 提交

用 [Conventional Commits](https://www.conventionalcommits.org) 的写法，一次提交只包含一个能单独撤回的改动。
