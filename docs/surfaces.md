# Surfaces

[README](../README.md) · [Models, animation and effects](content.md) · [Plugins in Lua](script.md) · [Effects](effects.md) · **Surfaces** · [中文](zh-CN/surfaces.md)

A surface is a text file with one or two functions in [WGSL](https://www.w3.org/TR/WGSL/) that make a model glow, change colour, dissolve or swell. `surface` says how each point of the model looks, and `displace` moves its corners. A plugin puts it on a material of a model. Every body has values of its own that can change while the game runs.

- [From nothing to glowing cracks](#first)
- [The file](#file)
- [What the functions get and give](#types)
- [Patterns](#noise)
- [Putting it on a model](#wear)
- [Changing a file while the game runs](#saving)
- [When something is wrong](#mistakes)
- [Limits and cost](#limits)

<a id="first"></a>
## From nothing to glowing cracks

[`examples/plugins/ember`](../examples/plugins/ember) has two black boulders and everything below in its finished form. Start it, and hold E:

```sh
cargo run --release --bin openwarband-window -- examples/plugins/ember
```

Leave it running and open `examples/plugins/ember/surfaces/ember.wgsl`. Replace the whole file at each step below. Whatever you save is seen a moment later.

<a id="as-it-is"></a>
### 1. The material as it is

`p.material` is what the model has. Give it back, and nothing changes:

```wgsl
fn surface(p: Point) -> Surface {
    var s = p.material;
    return s;
}
```

The plugin goes on setting `charge`. As long as the file does not have it, that does nothing.

<a id="values"></a>
### 2. Values

A line that begins with `//!` declares one: its name, the number it starts with, its limits, and what it is for. The functions use it by its name. While E is held, `charge` goes to 1, and the boulder turns white:

```wgsl
//! charge = 0.0, 0.0 .. 1.0   how far it is wound up

fn surface(p: Point) -> Surface {
    var s = p.material;
    s.color = mix(s.color, vec3f(1.0), charge);
    return s;
}
```

<a id="pattern"></a>
### 3. A pattern

`noise` gives hills and valleys between 0 and 1. `rest_position` is the place on the model at rest, in metres. It does not move when the body does, so the pattern sticks. With 7 in front of it there are about seven hills to a metre. Where the noise is close to its middle, there is a thin winding line, which will be the crack:

```wgsl
fn surface(p: Point) -> Surface {
    var s = p.material;
    let far = abs(noise(p.rest_position * 7.0) - 0.5);
    let crack = 1.0 - smoothstep(0.0, 0.04, far);
    s.color = mix(s.color, vec3f(1.0), crack);
    return s;
}
```

<a id="light"></a>
### 4. Light

`emission` is light of its own. At 1 it is as bright as white paper in the sun, and above that it blooms. The brighter a colour is, the paler the picture shows it, so an ember stays orange at 2 and is nearly white at 6:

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

<a id="moving"></a>
### 5. Movement

`displace` gives the way that a corner goes, in metres. `v.normal` points out of the surface, and `object.time` is in seconds. `reach` is the furthest that anything may move:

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

<a id="own"></a>
### 6. On a model of your own

In `main.lua` of a plugin:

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
- A name has up to 40 letters without accents, digits and `_`, and does not begin with a digit. Nothing else in the file can have the same name.
- What follows the numbers is for whoever tunes it. `English | 中文` gives both languages.
- `reach` is 0.1 if left out, and at most 10. A longer way is cut to it. Whether a body is in the picture is judged with `reach` added on every side, so take no more than you need.
- A `//!` line without an equals sign is a comment like any other.

Below come the functions, with the functions, structures, constants and `var<private>` of WGSL. Textures and buffers belong to the engine, so there are no marks such as `@group` and no entry points. Quotation marks are refused too, and so are signs at which a line ends without showing it.

- [ ] A surface can have pictures of its own beside those of the material

<a id="types"></a>
## What the functions get and give

`fn displace(v: Vertex) -> vec3f` gets a corner before it moves, and gives the way that it goes in the world. It does not have to care about normals: the engine takes the light on the bumps from how high they are.

| `Vertex` | Type | |
|---|---|---|
| `rest_position`, `rest_normal` | `vec3f` | Where it is on the model at rest, in metres, and which way the surface faces there |
| `position`, `normal` | `vec3f` | The same in the world, now |
| `uv` | `vec2f` | Place in the textures |
| `color` | `vec4f` | The colour of the mesh with its alpha |

`fn surface(p: Point) -> Surface` gets a point of the picture, with all of the above and these:

| `Point` | Type | |
|---|---|---|
| `view` | `vec3f` | Towards the eye. Its length is 1 |
| `material` | `Surface` | The surface as the model has it, with its textures and its normal map |

| `Surface` | Type | |
|---|---|---|
| `color` | `vec3f` | Light that is scattered to all sides, linear, 0 to 1 |
| `alpha` | `f32` | Below the limit of the material, or below 1/512, there is a hole. The shadow has the same holes |
| `normal` | `vec3f` | Which way it faces, in the world |
| `roughness` | `f32` | 0.045 for a mirror to 1 for chalk |
| `reflectance` | `vec3f` | Share of light that is mirrored straight on. 0.04 for most things, the colour of the metal for metals |
| `emission` | `vec3f` | Light of its own. 1 is as bright as white paper in the sun |

`object` is there in both functions:

| `object` | Type | |
|---|---|---|
| `time` | `f32` | Seconds that have gone by in the game |
| `seed` | `f32` | 0 to 1, another one for each body |
| `position` | `vec3f` | Where the body stands |

A number that is none, such as 0/0, becomes black, or moves nothing.

- [ ] A surface knows the lights and what is behind it, for glass and for heat

<a id="noise"></a>
## Patterns

| Function | Gives |
|---|---|
| `noise(p: vec3f) -> f32` | Smooth hills and valleys from 0 to 1, about one to each unit of length |
| `rough_noise(p: vec3f) -> f32` | The same with finer hills on the larger ones. It takes four times as long as `noise` |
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

What [`plugin.body`](script-api.md#plugin-body), [`plugin.person`](script-api.md#plugin-person) and [`plugin.scene.add_model`](script-api.md#plugin-scene-add-model) give has both functions. A person has the values of his graph and of his surfaces in one place: `person:set("fear", 0.7)` can bend his back and turn his skin pale if both have a `fear`.

In a model file the material has the name that it got in the modeling program. In a model that is a table, a part says `material = "stone"`.

A number beyond its limits counts as the nearest that is allowed. Values that are set in `on_step` go in a straight line between two steps, like bones. In `on_frame`, they are for that picture as they are.

<a id="saving"></a>
## Changing a file while the game runs

Half a second after it was saved, the file is read and checked, and its shaders are made. Then every body that has it changes in the same picture. Bodies keep the values that they were given. With Direct3D 11 the shaders are made in the background, and the old look stays until they are ready. With Vulkan the game stops and waits for the graphics driver, for a second at most.

- [ ] With Vulkan the game goes on while the driver makes its part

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

<a id="limits"></a>
## Limits and cost

A file has at most 64 KB, 32 values and 64 numbers. A function with everything that it calls has at most 20,000 steps without loops, and every call counts in full. A statement has at most 2,000 words and signs, and blocks lie at most 100 deep within each other, where each `else if` counts as one more. A plugin uses at most 200 files, and a model has at most 64 surfaces.

If many bodies have a surface at a time, keep `displace` simple, or leave it out. Each corner is worked out for this picture and for the one before, and again for each shadow map. These are the milliseconds that a Radeon RX 6500 XT takes with Vulkan for a picture of 1920 × 1080 with shadows, and with the surface of the example. Direct3D 11 takes less than 0.4 ms more.

| | Without | With |
|---|---:|---:|
| One boulder that fills most of the picture | 1.25 | 2.29 |
| A hundred boulders of 18,432 triangles | 4.10 | 10.13 |
