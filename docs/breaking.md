# Breaking ground and walls

[README](../README.md) · [Design](design.md) · [Plugins in Lua](script.md) · [Effects](effects.md) · [Surfaces](surfaces.md) · **Breaking** · [中文](zh-CN/breaking.md)

- [ ] Nothing on this page is built yet. It is written as things will be when they are done.

A plugin breaks ground, walls and roofs with one function. The tops of the pieces are still the surface that was there, and the broken sides show what is inside. The middle sinks and the rim rises. People can walk into the crater, and a wall can be broken through.

- [One blow](#break)
- [Kinds of breaks](#kinds)
- [What it looks like](#look)
- [Walking in it](#solid)
- [Walls](#walls)
- [How long it stays, and how to keep it](#keep)
- [Asking what is broken](#ask)
- [Limits](#limits)

<a id="break"></a>
## One blow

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

A `radius` outside its range counts as the nearest one that is allowed. For a larger area, set several blows side by side. The same place can be hit again, and breaks further where it is already broken.

Some things do not break. `break_at` then only starts the effect of the kind, and returns nil and a reason:

| Reason | When |
|---|---|
| `"thin"` | Less than 5 cm thick: fences, doors, cloth, flags |
| `"plant"` | Trees, bushes and grass |
| `"moving"` | People, horses, and what plugins make with `plugin.body` |
| `"nothing"` | There is no surface within the radius |

<a id="kinds"></a>
## Kinds of breaks

A kind is a file such as `breaks/stone.lua`, written like an [effect](effects.md). Once it is saved, the next blow uses it:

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
| `"plates"` | Slabs with hard edges, small in the middle and large outside | `stone`: slabs, rock, pebbles |
| `"clods"` | Blunt lumps | `earth`: grass, soil, village ground, paths |
| `"courses"` | Masonry and bricks, along their joints | `masonry`: walls of castles and stone houses |
| `"planks"` | Long strips along the long side of the texture | `boards`: wooden walls and floors |
| `"none"` | No pieces. It only sinks and heaps up at the rim | `snow` and `sand`, which differ in slope, colour and the dust that flies up |
| `"tiles"` | Tiles of a roof, which slide off one by one | Later |
| `"thatch"` | A thatched roof, which caves in and scatters straw | Later |

With `"courses"`, say how many courses of stones one texture shows and how many stones are in each, such as `courses = 8, stones = 4`, so that the pieces fit the joints that are painted there. Without that, pieces are measured in metres and follow no joint.

Without `kind`, `break_at` goes by [what is underfoot](script.md#scene), and on props by the name of the material. Plugins can add kinds of their own, and choose one for a material of theirs.

A [surface function](surfaces.md) draws the broken sides, so what is inside is entirely up to the author and may change with time. The function knows the mean colour of the surface that was there, which lets broken earth match the soil around it.

<a id="look"></a>
## What it looks like

- The tops of the pieces are cut out of the surface that was there. They keep its texture, colour, normal map and kind of ground, and whatever is not broken does not change.
- It takes about 0.1 s. Pieces in the middle sink and lean inwards, those outside rise and lean outwards, and all of them rest on one closed bottom. Small stones bounce, roll, come to rest and have shadows.
- Grass and small plants on it disappear.
- Where two kinds of ground or two props meet, the place that is hit decides how things come apart. The top and the sides of each piece keep their own material, so the soil beside a paved road still shows earth.
- Surfaces at more than 60 degrees to the one that is hit do not break. A blow to the ground takes no wall along.
- Two breaks that overlap by more than half become one crater.

The same arguments give the same break, at any frame rate and on every graphics card and system.

<a id="solid"></a>
## Walking in it

People walk down along the bottom and get out over the rim. The rim never rises higher than they can step, and there is no gap to get stuck in. Whoever stands there during the blow comes down with the ground.

`scene.ground`, `scene.ray`, `scene.walk` and the splinters of effects that bounce meet what is there after the break. `scene.surface` names the material of the broken sides.

<a id="walls"></a>
## Walls

How many blows a wall takes depends on its thickness and on `hard` in the kind. Each blow goes deeper, until one can see and walk through. With the blow that gets through, pieces right above the hole fall down if nothing holds them up. The rest of the wall and the house stay.

To bring a whole wall down, a plugin goes on from there. It is told about the breaks of every plugin:

```lua
plugin.on_break(function(crater, now)
	-- now.deep and now.thick: how far in it is, and how thick the wall. now.through: this blow got through
	if now.through and now.hole.radius > 1.5 then collapse(crater, now.hole) end
end)
local now = crater:state()      -- the same, at any time
```

`now.hole` has the middle of the hole as `x`, `y` and `z`, and its `radius`.

<a id="keep"></a>
## How long it stays, and how to keep it

With `stays`, a break goes after that many seconds. With `stays_within`, it stays while somebody looks from within that many metres. With neither, it stays until there are too many. Then the oldest goes first, without an error. The limits are [parameters](parameters.md) that players and plugins can change:

| | At first | At most |
|---|---:|---:|
| Breaks | 64 | 256 |
| Area together | 600 m² | 2,400 m² |

`plugin.scene.broken()` gives a short text to keep, and `plugin.scene.break_again(text)` brings everything back exactly as it was. The text holds the place, size, force, way, seed and kind of each blow, and they are done again in the same order.

<a id="ask"></a>
## Asking what is broken

```lua
for _, crater in ipairs(plugin.scene.breaks(x, y, z, 10)) do
	print(crater.x, crater.y, crater.z, crater.radius, crater.kind, crater.deep, crater.through)
end
```

This lists the breaks within ten metres of a place, the nearest first. An AI can use it too, with [`call`](ai-tools.md#call).

<a id="limits"></a>
## Limits

- Craters know nothing of water. Water is one plane, so a crater whose bottom lies below it shows water, however far from the shore it is.
- Only what stands still can break. Carts, doors and whatever plugins move themselves cannot.
- The engine does not work out what a whole building bears, so houses do not come down as a whole, see [Walls](#walls).
