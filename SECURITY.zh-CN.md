# 安全

[English](SECURITY.md) · **简体中文**

发现漏洞请[私下报告](https://github.com/Fldicoahkiin/wse3/security/advisories/new)，不要发公开的 issue。写明一个文件、插件或网络上的程序能做到什么，附上最小的例子。答复的时间不固定。

下面这些算漏洞：

- 模型、图片、声音、场景、模组或录制文件写到自己的内存以外，或者占用的内存、时间远远超过它的大小该有的。
- Lua 插件读写自己文件夹以外的地方、访问网络，或者让引擎停住。
- 没有口令、从网页或从别的电脑进入 [AI 接口](docs/zh-CN/ai.md#safety)。

只修复最新的版本。
