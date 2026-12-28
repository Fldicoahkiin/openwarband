-- Somebody comes down from a height: `drop` is how far they fell.
return {
	takes = { drop = { from = 0, to = 250, start = 8, unit = "m" } },

	-- The ground breaks from the foot to the edge, and stays broken as long as somebody is near.
	{ mark = "crack", radius = { by = "drop", { 8, 0.74 }, { 15, 0.96 }, { 40, 1.43 }, { 250, 3.34 } },
		opens = 0.07, stays_within = 22, fades = 2.2, at_once = 4, when = { drop = { 8, 250 } } },

	-- A ragged ring of dust shoots out, and the air stops it.
	{ particles = "dust", count = { by = "drop", { 1, 26 }, { 40, 56 } }, throw = "ring", uneven = 0.25,
		speed = { by = "drop", { 1, 3 }, { 40, 7.5 } }, drag = 9, life = { 0.31, 0.50 }, size = { 0.13, 0.57 }, grows = 3.4,
		colour = { 0.62, 0.55, 0.46 }, alpha = { 0.20, 0.42 }, soft = 0.3, when = { drop = { 1.2, 250 } } },

	-- Bits of stone jump up and bounce.
	{ particles = "grit", count = { by = "drop", { 1, 10 }, { 40, 44 } }, throw = "up", speed = { 2, 5.5 }, gravity = 16,
		bounce = 0.3, life = 0.9, size = { 0.010, 0.030 }, when = { drop = { 1.2, 250 } } },

	{ shake = { by = "drop", { 1, 0.004 }, { 40, 0.16 } }, falls = 9, reach = 30 },
	{ sound = { "land_1.wav", "land_2.wav", "land_3.wav" }, volume = { by = "drop", { 1, 0.3 }, { 40, 1 } }, pitch = { 0.94, 1.06 } },
}
