# Contributing

**English** · [简体中文](CONTRIBUTING.zh-CN.md)

- [Before you start](#start)
- [What belongs here](#scope)
- [Documentation](#docs)
- [Checks](#checks)
- [Commits](#commits)

<a id="start"></a>
## Before you start

Read [Provenance](docs/provenance.md). The engine is written from game files, published documents and what can be seen and measured in the running game. Decompiled or leaked code of the game or of its extenders does not go in.

Never add files of the game, of WSE2 or of modules. Models, sounds and pictures need a licence that allows them to be passed on, and an entry in [THIRD_PARTY.md](THIRD_PARTY.md).

<a id="scope"></a>
## What belongs here

The engine, its tools, its documentation, and small examples that show one thing each. Whole modules and demonstrations live in repositories of their own and use a released version of the engine. The engine, its tests and its pages do not depend on any of them.

A need of one module becomes a function that any module can use, or it stays in that module.

<a id="docs"></a>
## Documentation

- Every page exists in English and in Chinese, with the same sections, tables and examples. A change goes into both in the same commit.
- Pages describe the engine as it is going to be. What works is simply described. Whatever a reader could try and is still being built carries the mark `[ ]`. Both languages carry the same marks, and whoever finishes something takes its mark away in the same commit.
- Whoever adds something that authors use also writes how to use it, with an example that runs.
- Texts that players and authors see, such as errors, settings and the names of tools, exist in both languages too. An error says which file and line, what is wrong and what to do. Rust writes them with `say!`, see [`crates/words`](crates/words/src/lib.rs), and `prelude.lua` with `say(en, zh, …)`.

<a id="checks"></a>
## Checks

```sh
cargo fmt --check
cargo clippy --workspace --all-targets
cargo test
python3 tools/docs.py
```

[README](README.md#test) says what the tests with a graphics card need. A new effect is compared on both graphics interfaces. Numbers in tests come from an independent program or a measurement, never from the engine itself. Whatever a file decides, such as counts, names and sizes, is checked before memory or time is spent on it.

<a id="commits"></a>
## Commits

[Conventional Commits](https://www.conventionalcommits.org), one change that can be taken back on its own per commit.
