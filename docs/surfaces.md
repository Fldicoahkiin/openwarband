# Surfaces

[README](../README.md) · [Design](design.md) · [Models, animation and effects](content.md) · [Plugins in Lua](script.md) · [Effects](effects.md) · **Surfaces** · [中文](zh-CN/surfaces.md)

A surface is a text file with one or two functions in WGSL. `surface` says how each point of a model looks, `displace` moves its corners. A plugin puts it on a material of a model, and every body has values of its own that change while the game runs.

- [From nothing to glowing cracks](#first)
- [The file](#file)
- [What the functions get and give](#types)
- [Patterns](#noise)
- [Putting it on a model](#wear)
- [Changing a file while the game runs](#saving)
- [When something is wrong](#mistakes)
- [How it works](#how)
- [Why it is built this way](#decisions)
- [How it is checked](#checks)
- [What it costs](#cost)
- [What is still being built](#limits)

<a id="first"></a>
## From nothing to glowing cracks

You need the program and a text editor. [`examples/plugins/ember`](../examples/plugins/ember) has two black boulders and everything below in its finished form. Start it, and hold E:

```sh
openwarband-window examples/plugins/ember
```

Leave it running and open `examples/plugins/ember/surfaces/ember.wgsl`. Whatever you save there is seen a moment later. Replace the whole file at each step.

**1. The material as it is.** `p.material` is what the model has. Give it back, and nothing changes:

```wgsl
fn surface(p: Point) -> Surface {
    var s = p.material;
    return s;
}
```

The plugin goes on setting `charge`. As long as the file does not have it, that does nothing.

**2. Values.** A line that begins with `//!` declares one: its name, the number it starts with, its limits, and what it is for. The functions use it by its name. While E is held, `charge` goes to 1, and the boulder turns white:

```wgsl
//! charge = 0.0, 0.0 .. 1.0   how far it is wound up

fn surface(p: Point) -> Surface {
    var s = p.material;
    s.color = mix(s.color, vec3f(1.0), charge);
    return s;
}
```

**3. A pattern.** `noise` gives hills and valleys between 0 and 1. `rest_position` is the place on the model at rest, in metres. It does not move when the body does, so the pattern sticks. With 7 in front of it there are about seven hills to a metre. Where the noise is close to its middle, there is a thin winding line, which will be the crack:

```wgsl
fn surface(p: Point) -> Surface {
    var s = p.material;
    let far = abs(noise(p.rest_position * 7.0) - 0.5);
    let crack = 1.0 - smoothstep(0.0, 0.04, far);
    s.color = mix(s.color, vec3f(1.0), crack);
    return s;
}
```

**4. Light.** `emission` is light of its own. At 1 it is as bright as white paper in the sun, and above that it glows into what is around it. The brighter a colour is, the paler the picture shows it, so an ember stays orange at 2 and is nearly white at 6:

```wgsl
//! charge = 0.0, 0.0 .. 1.0   how far it is wound up
//! ember = 1.0, 0.25, 0.03    colour of what glows in the cracks

fn surface(p: Point) -> Surface {
    var s = p.material;
    let far = abs(noise(p.rest_position * 7.0) - 0.5);
    let crack = 1.0 - smoothstep(0.0, 0.04, far);
    s.emission = ember * crack * charge * 2.0;
    return s;
}
```

**5. Movement.** `displace` gives the way that a corner goes, in metres. `v.normal` points out of the surface, and `object.time` is in seconds. `reach` is the furthest that anything may move:

```wgsl
//! charge = 0.0, 0.0 .. 1.0   how far it is wound up
//! ember = 1.0, 0.25, 0.03    colour of what glows in the cracks
//! swell = 0.05, 0 .. 0.15    metres that it swells
//! reach = 0.15

fn displace(v: Vertex) -> vec3f {
    let crawl = rough_noise(v.rest_position * 5.0 + vec3f(0.0, 0.0, object.time * 0.3));
    return v.normal * swell * charge * crawl;
}

fn surface(p: Point) -> Surface {
    var s = p.material;
    let far = abs(noise(p.rest_position * 7.0) - 0.5);
    let crack = 1.0 - smoothstep(0.0, 0.04, far);
    s.roughness = mix(0.55, 0.25, charge);
    s.emission = ember * crack * charge * 2.0;
    return s;
}
```

Its outline, its shadow and the highlights on the bumps follow. The file that came with the example goes a little further: its cracks wander, get wider and hotter as it is wound up, and differ from boulder to boulder by `object.seed`.

**6. On a model of your own.** In `main.lua` of a plugin:

```lua
local body = plugin.body("golem.glb")
body:set_surface("surfaces/ember", "stone")     -- the file, and the material of the model that gets it
plugin.on_step(function(step)
	body:set("charge", 0.5 + 0.5 * math.sin(step.time))
end)
```

Only corners can move. A model that swells needs triangles about as small as its bumps.

<a id="file"></a>
## The file

```text
//! name = start, least .. most   what it is for
//! name = red, green, blue       three numbers, for a colour
//! reach = 0.05                  metres that `displace` may move anything
```

- A value has one to four numbers, and becomes an `f32`, `vec2f`, `vec3f` or `vec4f` for the functions. The limits hold for each of its numbers. Without any, they are 0 to 1, or wider if it starts outside of that.
- What follows the numbers is for whoever tunes it. `English | 中文` gives both languages.
- `reach` is 0.1 if left out, and at most 10. A longer way is cut to it.
- A `//!` line without an equals sign is a comment like any other.

Below, anything that [WGSL](https://www.w3.org/TR/WGSL/) has can be used: functions, structures, constants and `var<private>`. Textures and buffers belong to the engine, so there are no `@group` lines and no entry points.

<a id="types"></a>
## What the functions get and give

`fn displace(v: Vertex) -> vec3f` gets a corner before it moves, and gives the way that it goes in the world.

| `Vertex` | |
|---|---|
| `rest_position`, `rest_normal` | Where it is on the model at rest, in metres, and which way the surface faces there |
| `position`, `normal` | The same in the world, now |
| `uv`, `color` | Place in the textures, and the colour of the mesh with its alpha |

`fn surface(p: Point) -> Surface` gets a point of the picture, with all of the above and these:

| `Point` | |
|---|---|
| `view` | Towards the eye. Its length is 1 |
| `material` | The surface as the model has it, with its texture |

| `Surface` | |
|---|---|
| `color` | Light that is scattered to all sides, linear, 0 to 1 |
| `alpha` | Below the limit of the material, or below 1/512, there is a hole. The shadow has the same holes |
| `normal` | Which way it faces, in the world |
| `roughness` | 0.045 for a mirror to 1 for chalk |
| `reflectance` | Share of light that is mirrored straight on. 0.04 for most things, the colour of the metal for metals |
| `emission` | Light of its own. 1 is as bright as white paper in the sun |

`object` is there in both functions:

| `object` | |
|---|---|
| `time` | Seconds that have gone by in the game |
| `seed` | 0 to 1, another one for each body |
| `position` | Where the body stands |

A number that is none, such as 0/0, becomes black, or moves nothing.

<a id="noise"></a>
## Patterns

| Function | Gives |
|---|---|
| `noise(p: vec3f) -> f32` | Smooth hills and valleys from 0 to 1, about one to each unit of length |
| `rough_noise(p: vec3f) -> f32` | The same with finer hills on the larger ones |
| `noise3(p: vec3f) -> vec3f` | Three heights that have nothing to do with each other, from -1 to 1, to push things aside |

The same place always has the same height, on every graphics card. Add `object.time` to one direction, and the pattern changes on the spot.

<a id="wear"></a>
## Putting it on a model

```lua
body:set_surface("surfaces/black_matter", "black")   -- for one material
body:set_surface("surfaces/dust")                    -- for all that have none of their own
body:set("charge", 0.8)                              -- a number
body:set("ember", { 1, 0.1, 0 })                     -- a value of several numbers
```

The same two functions are there for what `plugin.body`, `plugin.person` and `plugin.scene.add_model` give, see the [reference](script-api.md). A person has the values of his graph and of his surfaces in one place: `person:set("fear", 0.7)` can bend his back and turn his skin pale if both have a `fear`.

In a model file the material has the name that it got in Blender. In a model that is a table, a part says `material = "stone"`.

A number beyond its limits counts as the nearest that is allowed. Values that are set in `on_step` go in a straight line between two steps, like bones. In `on_frame`, they are for that picture as they are.

<a id="saving"></a>
## Changing a file while the game runs

Half a second after it was saved, the file is read and checked, and its shaders are made. Then every body that has it changes in the same picture. Bodies keep the values that they were given. How long the shaders take is under [What it costs](#cost).

The numbers that values start with can be tried out without touching the file, like those of [effects](effects.md#numbers): `ember.surfaces/ember.swell`, or `ember.surfaces/ember.ember[2]` for one of several. That counts at once for every body that has not been given a value of its own.

<a id="mistakes"></a>
## When something is wrong

The message has the file, the line and the names as you wrote them:

```text
ember/surfaces/ember.wgsl:22: no definition in scope for identifier: `blend`
  The surface from before is drawn until this is put right.
```

| Message | Usually |
|---|---|
| `the file has neither fn displace nor fn surface` | One of the two has another name |
| `displace takes or gives something else` | `displace` gives a `vec3f`, `surface` a `Surface` |
| `within a loop nobody knows how something changes from pixel to pixel` | `dpdx`, `dpdy` or `fwidth` is called in a loop. Take the difference of two places instead |
| `no surface here has a value called "chrage"` | A name in `body:set` is misspelled. The message lists the ones there are |

A loop that never ends does not stop the game. All loops of a point together get 60,000 steps, and then they are left.

<a id="how"></a>
## How it works

**Checking.** The file is compiled with nothing but the names on this page, on the processor, before a graphics card sees it. Whatever it declares gets a prefix then, so that it never meets a name of the engine, and messages get the names back.

**Drawing.** The text becomes a part of the shaders of the scene and of shadow maps. Materials with a surface are sorted, culled and lit like all others. The box around a body that decides whether it is seen grows by `reach`.

**Light on bumps.** How the height changes from pixel to pixel turns the normal, after Mikkelsen, *Bump Mapping Unparametrized Surfaces on the GPU* (2010). So `displace` does not have to give a normal.

**Motion.** Each corner is computed twice, with the values, the time and the bones of this picture and of the one before. The difference goes to antialiasing, so that a crawling surface stays sharp.

<a id="decisions"></a>
## Why it is built this way

| Decision | Instead of | Because |
|---|---|---|
| Two functions that change a few fields | A whole shader | Light, shadow, fog, history and both graphics interfaces stay the engine's business, and an old file keeps working when they change |
| WGSL | A language of our own, or HLSL | It has a specification and tools, and one text runs on Vulkan and Direct3D 11 |
| Values in lines of comments | A second file | One file to copy, and it stays valid WGSL for editors |
| Values for each body in one buffer | A material for each body | A hundred bodies with one surface are one draw call |
| Every loop has a limit | Trusting authors | A graphics card that is busy for two seconds is reset, with everything that is on it |
| The surface from before goes on after a mistake | A pink model | Whoever tunes saves often, sometimes with a line half written |
| Noise from whole numbers, computed | A texture, or sines | The same on every card, and nothing repeats |

The noise is Perlin's *Improving Noise* (2002), written anew here with a hash of its own.

<a id="checks"></a>
## How it is checked

| Check | Limit |
|---|---|
| Two bodies with one surface and different values, on both backends | Each has its own colour, to 1/500 |
| A square that is moved into the picture from outside, on both backends | It is drawn, its shadow falls where it has gone, and its motion is right to 1/1000 of the picture |
| A loop without an end, on both backends | The rest of the picture is there |
| Code behind signs that only the compiler takes for the end of a comment or for a space | Refused, with its line. If it gets past that, its loops are limited all the same, because it lies in the author's part |
| The longest statement and the deepest blocks that are allowed | Fit the 2 MB stack of an ordinary thread, up to the finished shaders |
| Every surface on this page | Compiles, in both languages |
| A file that is saved with a mistake | The surface from before stays, and the message has the right line |
| Validation layers of both backends | No message |
<a id="cost"></a>
## What it costs

Radeon RX 6500 XT with a Ryzen 5 5600, 1920 x 1080, milliseconds of the graphics card for a picture with shadows. The surface is the one of the example.

| | Without | With | |
|---|---:|---:|---|
| One boulder that fills most of the picture | 1.25 | 2.29 | Vulkan |
| | 1.34 | 2.33 | Direct3D 11 |
| A hundred boulders of 18,432 triangles | 4.10 | 10.13 | Vulkan |
| | 4.21 | 10.50 | Direct3D 11 |

- The hundred are dear because of their corners. For each, `displace` asks for noise four times, now and in the picture before, and again for each shadow map. Many bodies at a time want a simpler `displace`, or none.
- Materials without a surface cost what they did.
- Making the shaders of this file: 7 ms, and up to a second in the driver, for Vulkan. Direct3D 11 has eight parts of up to 0.3 s each, which are made side by side on half of the processor. Its compiler is told not to optimize: the driver does that anyway, the picture takes as long, and the compiler would need seven times as long.

A file has at most 64 KB, 32 values and 64 numbers. All functions together have at most 20,000 steps without loops, and a plugin at most 200 files. A statement has at most 2,000 words and signs, and blocks lie at most 100 deep within each other, where each `else if` counts as one more. Quotation marks, and signs at which a line ends without showing it, are only refused so that nothing hides from these checks.

<a id="limits"></a>
## What is still being built

- [ ] With Vulkan the game goes on while the driver makes its part. So far it waits for it.
- [ ] A surface can have pictures of its own beside those of the material.
- [ ] A surface knows the lights and what is behind it, for glass and for heat.
- [ ] A panel in the game has sliders for the values.
