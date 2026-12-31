# Third-party material

Crates are listed in `Cargo.lock` and keep their own licences.

<a id="openbrf-studio"></a>
## OpenBRF Studio

<https://github.com/zhangzhao-gg/openbrf_studio>

Adapted in `crates/assets` (archives, skeletons, tables, outfits) and in `crates/render/src/dds.rs`
(channel masks).

```text
MIT License

Copyright (c) 2026 zhangzhao-gg and Flacier

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Khronos PBR Neutral tone mapper

<https://github.com/KhronosGroup/ToneMapping>

`crates/render/src/shaders/output.wgsl` implements the formula of this specification. Copyright 2024
The Khronos Group Inc., [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).

## mab-tools

<https://github.com/Swyter/mab-tools>

`crates/assets/src/sco.rs` follows the layout in the templates `mab_sco_file.bt` and
`mab_sco_file_old.bt`. They are in the public domain.

## warband-terraingen

<https://github.com/Swyter/warband-terraingen>

`crates/terrain` follows the rules of this generator by cmpxchg8b, from 2012, which Swyter recovered. The
two tables of numbers in `crates/terrain/src/noise.rs` are from it. It names no licence.

## Warband Script Enhancer

<https://github.com/Ruslan-700/WSE>

What the operations with numbers from 2800 on do in `crates/script` follows version 4.8.5, by cmpxchg8b and K700:
texts, dictionaries, arrays, registers for numbers with digits behind the point, and the files of dictionaries and
arrays, which both can read. It names no licence.

## header_operations expanded

Lav has described every operation of the module system. `crates/script` follows these descriptions where the
original has none.

## Module system of Warband and headers of WSE2

<https://github.com/Ruslan-700/WSE2-Releases>

The names of flags, slots, skills, keys and so on in `crates/layers/src/constants.txt`, with their numbers, are
those of `header_*.py` in the module system 1.171 that TaleWorlds published, and of the headers that WSE2 adds to
it. How `crates/layers` begins the names of things, and what it puts where an author leaves a field out, follows
`process_*.py` of the same module system. Neither names a licence.

## Basic games of Mod Organizer 2

<https://github.com/ModOrganizer2/modorganizer-basic_games>, MIT

`extras/mod-organizer/game_warband.py` is written against its `BasicGame`, after the example of its games.

## mmd-anim

<https://github.com/yohawing/mmd-anim>

The numbers that were measured in MikuMikuDance, in `crates/model/tests/mmd.rs`, are from its tests.
`crates/model/src/rig.rs` follows the rules of grants and IK that its source describes. MIT License,
Copyright (c) 2026 Yohawing.

The text of the licence is the same as [above](#openbrf-studio).

## LuaJIT

<https://luajit.org/>

`openwarband-window`, and every program that is built from `crates/play`, contains LuaJIT, which runs the
plugins. [`luajit-src`](https://github.com/mlua-rs/luajit-src-rs) brings the source, and
[`mlua`](https://github.com/mlua-rs/mlua) connects it to Rust. A copy of such a program has to come
with these notices:

- LuaJIT: Copyright (C) 2005-2026 Mike Pall
- Lua 5.1 and 5.2, of which LuaJIT includes code: Copyright (C) 1994-2012 Lua.org, PUC-Rio
- luajit-src: Copyright (c) 2020-2025 Aleksandr Orlenko
- mlua: Copyright (c) 2019-2021 A. Orlenko, Copyright (c) 2017 rlua

All of them are under the MIT License, whose text is the same as [above](#openbrf-studio). LuaJIT also
includes dlmalloc by Doug Lea, which is in the public domain.

## Window, keyboard and gamepads

| Crate | Used for | Licence |
|---|---|---|
| [winit](https://github.com/rust-windowing/winit) | Window, keyboard, mouse | Apache-2.0 |
| [gilrs](https://gitlab.com/gilrs-project/gilrs) | Gamepads | MIT or Apache-2.0 |
| [ash-window](https://github.com/ash-rs/ash), [raw-window-handle](https://github.com/rust-windowing/raw-window-handle) | Pictures in the window | MIT or Apache-2.0 |

gilrs includes the table of gamepads from
[SDL_GameControllerDB](https://github.com/mdqinc/SDL_GameControllerDB), Copyright (C) 1997-2025 Sam
Lantinga, under the zlib License.

## Playing online

| Crate | Used for | Licence |
|---|---|---|
| [quinn-proto](https://github.com/quinn-rs/quinn) | Connections, by the protocol QUIC | MIT or Apache-2.0 |
| [rustls](https://github.com/rustls/rustls) | Encryption of connections | Apache-2.0, ISC or MIT |
| [rustls-webpki](https://github.com/rustls/webpki) | Signatures of certificates | ISC |
| [ring](https://github.com/briansmith/ring) | Ciphers and random numbers | Apache-2.0 and ISC |
| [rcgen](https://github.com/rustls/rcgen) | The key and the certificate of each player and server | MIT or Apache-2.0 |

<a id="symphonia"></a>
## Symphonia

<https://github.com/pdeljanov/Symphonia>

`crates/sound` uses it unchanged to decode WAV, OGG Vorbis, MP3 and FLAC. It is under the
[Mozilla Public License 2.0](https://mozilla.org/MPL/2.0/): a program that contains it has to say where
its source can be had, which is the address above and [crates.io](https://crates.io/crates/symphonia),
in the version that `Cargo.lock` names. The licence does not reach the rest of the program.

## Rapier

<https://github.com/dimforge/rapier>

`crates/motion` uses it unchanged for bodies and joints, with
[Parry](https://github.com/dimforge/parry), [nalgebra](https://github.com/dimforge/nalgebra) and
[simba](https://github.com/dimforge/simba) from the same authors. All of them are by Sébastien Crozet
and others, under the [Apache License 2.0](https://www.apache.org/licenses/LICENSE-2.0). A copy of a
program that contains them has to come with the text of that licence.
