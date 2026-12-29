# Breaking ground and walls

[README](../README.md) · [Design](design.md) · [Plugins in Lua](script.md) · [Effects](effects.md) · [Surfaces](surfaces.md) · **Breaking** · [中文](zh-CN/breaking.md)

A plugin says where, how wide and how hard, and the ground or the wall there breaks into pieces. Their tops are still the surface that was there, the broken sides show what is inside, the middle sinks, the rim rises, and people can walk into the crater. What has a `[ ]` is not built yet.

- [Breaking something](#break)
- [Ways to break are files](#kinds)
- [What it looks like](#look)
- [Underfoot and at hand](#solid)
- [Walls](#walls)
- [How long it stays, and how it is kept](#keep)
- [Asking what is broken](#ask)
- [Where it ends](#limits)
- [How it works](#how)
- [Why it is built this way](#decisions)
- [How it is checked](#checks)

<a id="break"></a>
## Breaking something

```lua
local crater = plugin.scene.break_at(x, y, z, {
	radius = 2.05,          -- metres, 0.35 to 6
	force = 0.8,            -- 0 to 1: how deep it gets, and how high its rim
	way = { 0, 0, -1 },     -- the way of the blow. Straight into the surface if left out
	seed = 7,               -- the same seed gives the same one
	kind = "breaks/stone",  -- the way to break. Left out, it follows the ground or the material there
	solid = true,           -- the crater can be walked on. true if left out
	stays = 60,             -- seconds. Left out, it stays until there are too many
})
if crater then crater:remove() end
```

A radius beyond these limits counts as the nearest that is allowed. Larger areas are made of several breaks side by side.

Some things should not break. `break_at` then only starts the effect of the kind, and gives nil and a reason:

| Reason | When |
|---|---|
| `"thin"` | Less than 5 cm thick: fences, doors, cloth, flags |
| `"plant"` | Trees, bushes and grass |
| `"moving"` | People, horses, and what plugins make with `plugin.body` |
| `"nothing"` | There is no surface within the radius |

- [ ] One function for terrain, the floors of props, walls and roofs.
- [ ] The same place can be hit again, and breaks further where it is broken already.

<a id="kinds"></a>
## Ways to break are files

`breaks/stone.lua` is written like an [effect](effects.md), and the next time uses the file as it was saved last:

```lua
return {
	pieces = "plates",                 -- how it comes apart, see the table below
	size = { 0.25, 0.7 },              -- metres across, small in the middle and large outside
	thick = 0.18,                      -- metres
	deep = 0.35,                       -- share of the radius that the middle sinks at full force
	rim = 0.12,                        -- share of the radius that the rim rises
	hard = 1.0,                        -- the harder, the more blows it takes to get through a wall
	inside = "surfaces/stone_inside",  -- what the broken sides look like: a surface function
	effect = "effects/stone_dust",     -- starts with it: dust, splinters, sound, shaking
}
```

| `pieces` | How it comes apart | Those of the engine |
|---|---|---|
| [ ] `"plates"` | Slabs with hard edges, small in the middle and large outside | `stone`: slabs, rock, pebbles |
| [ ] `"clods"` | Blunt lumps | `earth`: grass, soil, village ground, paths |
| [ ] `"courses"` | Masonry and bricks, along their joints | `masonry`: walls of castles and stone houses |
| [ ] `"planks"` | Long strips along the long side of the texture | `boards`: wooden walls and floors |
| [ ] `"none"` | No pieces. It only sinks and heaps up at the rim | `snow` and `sand`, which differ in slope, colour and the dust that flies up |
| [ ] `"tiles"` | Tiles of a roof, which slide off one by one | Later |
| [ ] `"thatch"` | A thatched roof, which caves in and scatters straw | Later |

- [ ] Pieces of masonry have to fit the joints that are painted in the texture. So the kind says how many courses one texture has, and how many stones each of them: `courses = 8, stones = 4`. Without them, pieces are measured in metres and follow no joint.
- [ ] Without `kind`, it follows [what is underfoot](script.md#scene). For props, the name of the material decides, and plugins can say it for materials of their own.
- [ ] Plugins can add kinds of their own.

The broken sides are drawn by a [surface function](surfaces.md), so what is inside is entirely up to the author, and may change with time. It knows the mean colour of the surface that was there, so broken earth goes with the soil around it.

<a id="look"></a>
## What it looks like

- [ ] **The tops stay what they were.** They are cut out of the triangles that were there, and take texture, place in the texture, colour, normal map and kind of ground along.
- [ ] **Not one pixel changes where nothing is broken.**
- [ ] **Low in the middle, high at the rim.** Pieces in the middle sink and lean inwards, those outside rise and lean outwards. Each rests on the bottom of the crater, and none hangs in the air.
- [ ] **Nothing to see through.** Under the pieces lies a whole bottom that is joined to the edge.
- [ ] **Small stones** are real models. They bounce, roll and come to rest, in the light and with shadows.
- [ ] **It takes about 0.1 s to break**, and does not change from one picture to the next.
- [ ] Grass and small plants on it go too.
- [ ] **Where two kinds of ground or two props meet,** the top of each piece keeps the material that it had. The place that is hit decides how things come apart. What is inside is up to each piece, so the soil beside a paved road still shows earth. Surfaces at more than 60 degrees to the one that is hit do not break: a blow to the ground takes no wall along.

<a id="solid"></a>
## Underfoot and at hand

- [ ] The crater can be walked on. People go down along its bottom and get out over the rim, which never rises higher than they can step.
- [ ] Whoever stands on it comes down with the ground, and neither falls below it nor gets stuck.
- [ ] `scene.ground`, `scene.ray`, `scene.walk` and the splinters of effects that bounce find what is there after the break. `scene.surface` names the material of the broken sides.

<a id="walls"></a>
## Walls

- [ ] How many blows a wall takes depends on how thick and how hard it is. Each makes the crater deeper, until one can see and walk through.
- [ ] With the blow that gets through, pieces right above the hole that nothing holds up fall down. The rest of the wall and the house stay: the engine does not work out what a whole building bears.
- [ ] Whoever wants a whole wall to come down goes on from there:

```lua
plugin.on_break(function(crater, now)
	-- now.deep and now.thick: how far in it is, and how thick the wall. now.through: this blow got through
	if now.through and now.hole.radius > 1.5 then collapse(crater, now.hole) end
end)
local now = crater:state()      -- the same, at any time
```

`now.hole` has the middle of the hole, `x`, `y`, `z`, and its `radius`. Breaks of all plugins are told.

<a id="keep"></a>
## How long it stays, and how it is kept

- [ ] Three ways: for `stays` seconds, as long as somebody looks from within `stays_within` metres, or for good.
- [ ] Beyond the limits the oldest goes first, and it is no mistake. The limits are parameters that players and plugins can change:

| | At first | At most |
|---|---:|---:|
| Breaks | 64 | 256 |
| Area together | 600 m² | 2,400 m² |
| Memory of the graphics card, estimated | 30 MB | 120 MB |
| Each picture once they are at rest, estimated | 0.1 ms | 0.4 ms |

- [ ] Measured numbers take the place of the two estimates. They come from this: a break with a radius of 2 m has about 60 pieces and 6,000 corners of 68 bytes each, and takes two draw calls and those for shadows once it is at rest.
- [ ] `plugin.scene.broken()` gives a short text, and `plugin.scene.break_again(text)` brings everything back. It holds place, size, force, way, seed and kind of each blow. They are done again in the same order, and the result is the same to the last bit.

<a id="ask"></a>
## Asking what is broken

```lua
for _, crater in ipairs(plugin.scene.breaks(x, y, z, 10)) do
	print(crater.x, crater.y, crater.z, crater.radius, crater.kind, crater.deep, crater.through)
end
```

- [ ] Lists the breaks around a place, the nearest first.
- [ ] It changes nothing, so an AI can [call it as well](ai.md), just like `scene.surface`.

<a id="limits"></a>
## Where it ends

- Craters know nothing of water. Water is one plane. Where the bottom lies below it, water shows in the crater, however far from the shore it is.
- Only what stands still can break. Carts, doors and what plugins move themselves need other ways.
- Houses do not come down as a whole, see [Walls](#walls).

<a id="how"></a>
## How it works

**A break is a hole, and what fills it.** The model that was there is not touched.

1. **Finding the surface.** 13 rays around the place give the plane that fits best, as for the marks of effects. The edge is an uneven line on that plane. The seed shapes it, and it has one distance from the middle in every direction.
2. **Cutting the pieces.** Points are strewn on the plane, and each owns what lies nearest to it. The triangles within the radius are cut along these cells. New corners get their place in the texture, colour and normal from the three that were there. How dense the points are, and which way the cells are drawn out, is up to the kind.
3. **Filling the inside.** Each piece gets thickness, with sides and bottom of the inner material. A bottom of the crater goes from the edge to the lowest point. It closes the whole hole, so the gaps between pieces need no filling one by one.
4. **Making the hole.** The few draws that it touches change to a shader with holes: each pixel works out its direction and distance on the plane, and is left out within the edge. The edge is a distance for each of 64 directions, so a hole takes one look. Shadow maps get the same holes, or no sun would come in. No other draw is affected.
   A large piece of terrain can have many. So a draw that is touched has a table with a cell for each metre, which names the holes that reach into it. A pixel looks at its own cell only: at 8 holes at most, and at none in most cells. Two breaks that overlap by more than half become one hole, and a ninth in a cell joins the one that it overlaps most. So a pixel never looks at more than 8, however many there are.
5. **Moving.** Pieces go from where they were to where they end up by a formula of time, distance from the middle, force and seed, and not by simulating one step after another. A break is one model, and each piece is a bone of it. So shadows, motion and antialiasing need nothing new.
6. **What feet touch.** Triangles for collision are really cut at the edge, and the bottom and the raised rim take their place as one connected sheet. Feet touch this sheet and not the single pieces, so there is no gap to get caught in.

A wall has two sides. A ray through it tells first how thick it is. Each blow makes the crater deeper, and the one that reaches the other side makes a hole in both, whose edges are joined by the inner material. Pieces right above it that nothing holds up come loose and fall in fixed steps, and bump into things.

Everything is computed on the processor, with the same functions as effects. So it is the same at every rate of pictures, on every graphics card and every system.

<a id="decisions"></a>
## Why it is built this way

| Way | What comes of it |
|---|---|
| **Holes in the shader, and the pieces drawn beside** | This one. What is not broken keeps its triangles and every pixel. Props go on sharing their models, and taking a break away means taking a hole away |
| Moving the corners of the terrain | They are 2 to 5 m apart, and craters have a radius of 0.7 to 3.5 m, so there would be no shape. Useless for props and walls |
| Cutting the model that is there | With other triangles, pixels beside the break change a little. A model that stands in twenty places needs a copy for one of them, and has to be mended when the break goes. Collision does not mind any of that, so it does it this way |
| A picture with depth painted onto the surface | The least work. But flat from the side, with the old outline and shadow, and nobody can walk into it |
| Models that were cut beforehand | Somebody has to prepare every scene and every ground, which cannot be done for the original |
| Voxels | Any shape can be dug, but textures and corners of the original are lost, and it takes tens of times the memory |
| Boolean operations on solids | They need closed models. Terrain and houses of the original are mostly shells with one side |
| Holes by a stencil buffer | No new shader, but everything has to be drawn in an order that suits it, and shadow maps have none |
| Pieces that settle by physics | Looks more like chance, but pieces come to rest in the air or in the ground, every break would need checking, and it takes longer. Only what falls from walls does it |

<a id="checks"></a>
## How it is checked

- [ ] Slabs, the soil of a village, a slope of 30 degrees, stairs and a brick wall are hit with 0.74, 2.05, 2.94 and 3.34 m, with a picture before and one after:

| Check | Limit |
|---|---|
| Pixels outside of the edge, without bloom and antialiasing | The same |
| Mean colour of the tops, and of the same surface before | Less than 3 % apart |
| Lowest point of each piece above the bottom | Less than 1 cm, and none in the air |
| Ten thousand rays from above and from around | Each hits something |
| People walk in and out from 16 directions | Never below the bottom, and never stuck |
| At 15, 60 and 144 pictures a second, on both interfaces, and after keeping it and bringing it back | The same meshes to the last bit |
| A wall that is broken in three blows | Closed after the first two, and people walk through after the third |
| Twenty on one piece of terrain, compared with one | The same time where there is no hole, and at most 8 looks for a pixel where there are many |
| Hitting a fence, a tree, a person and the air | nil and a reason, and neither the picture nor collision changes |
| Four at a time, in a village with a thousand soldiers | The time of a picture and of the worst step is written down. The aim is 2 ms for the worst step, and 0.1 ms once it is at rest |
