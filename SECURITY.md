# Security

**English** · [简体中文](SECURITY.zh-CN.md)

Report a weakness [in private](https://github.com/Fldicoahkiin/openwarband/security/advisories/new), not in a public issue. Describe what a file, a plugin or a program on the network can do, and attach the smallest example you have. There is no fixed time for an answer.

These count as weaknesses:

- A model, picture, sound, scene, module or recording that writes outside of its own memory, or uses far more memory or time than its size justifies.
- A plugin in Lua that reads files outside of its folder or writes any, gets at memory beyond its own arrays, changes the globals or the libraries of another plugin, puts a function of its own in place of one of the engine, reaches the network, or stops the engine. People, targets and bodies are shared: every plugin that has one can write its own values into it. What `plugin.provide` passes on is a table of that plugin, and whoever gets it can change it.
- Anything that gets into the [AI interface](docs/ai.md#safety) without the token, from a web page or from another computer.

Plugins run inside the program, and nobody but its authors has examined what keeps them in. Until somebody has, only run plugins from people you trust.

Only the newest version is repaired.
