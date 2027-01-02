-- How fast the game runs and what it is busy with. It lies over everything else, and is laid anew twice a second. The
-- engine gives texts for all numbers, `all`, which is 1 unless only the pictures a second are wanted, `has_mission`, which
-- is 1 in a scene with people, and a line in `bars` for each of the latest pictures: `x`, from 0 to 1, `high`, which is 1
-- for 50 ms, and `colour`.
return {
	{ "box", when = { all = 0 }, at = { 6, 726 },
		{ "picture", mesh = "white_plane", size = { 92, 20 }, colour = 0x000000, alpha = 0.55 },
		{ "text", text = "{rate} FPS", at = { 2, 3 }, align = "left", scale = 0.8, colour = "{colour}", single = true } },

	{ "box", when = { all = 1 }, at = { 6, 546 },
		{ "picture", mesh = "white_plane", size = { 386, 200 }, colour = 0x000000, alpha = 0.55 },
		{ "text", text = "{rate} FPS", at = { 2, 178 }, align = "left", scale = 1.1, colour = "{colour}", single = true },
		{ "text", text = { en = "slowest 1%: {low} · {ms} ms a picture", zh = "最慢的 1%：{low} · 每帧 {ms} 毫秒" },
			at = { 88, 179 }, align = "left", scale = 0.7, colour = 0xFFFFFF, single = true },

		-- The line is where pictures come at 60 a second.
		{ "box", at = { 7, 142 },
			{ "picture", mesh = "white_plane", at = { 0, 11 }, size = { 372, 0.6 }, colour = 0xFFFFFF, alpha = 0.35 },
			{ "box", name = "bars", each = { "picture", mesh = "white_plane", at = { "{x} * 372", 0 },
				size = { 2.4, "{high} * 33" }, colour = "{colour}" } } },

		{ "box", flow = "down", step = 15, at = { 2, 4 }, size = { 384, 135 },
			{ "text", text = { en = "Game at {speed}% · {steps} steps a second", zh = "游戏速度 {speed}% · 每秒 {steps} 步" }, align = "left", scale = 0.7, colour = 0xFFFFFF, single = true },
			{ "text", text = { en = "CPU: step {game} · picture {drawing} · waiting {waiting} ms", zh = "处理器：每步 {game} · 每张画 {drawing} · 等待 {waiting} 毫秒" }, align = "left", scale = 0.7, colour = 0xFFFFFF, single = true },
			{ "text", text = { en = "Cores busy: {cores} of {all_cores} · GPU {card} ms", zh = "用了 {cores} 个核心，共 {all_cores} 个 · 显卡 {card} 毫秒" }, align = "left", scale = 0.7, colour = 0xFFFFFF, single = true },
			{ "text", text = { en = "Drawn: {draws} of {all_draws} · {triangles} triangles", zh = "画了 {draws} 个，共 {all_draws} 个 · {triangles} 个三角形" }, align = "left", scale = 0.7, colour = 0xFFFFFF, single = true },
			{ "text", when = { has_mission = 1 }, text = { en = "People {people} of {all_people} · horses {horses} · missiles {missiles}", zh = "活着 {people} 人，共 {all_people} 人 · 马 {horses} · 投射物 {missiles}" }, align = "left", scale = 0.7, colour = 0xFFFFFF, single = true },
			{ "text", text = { en = "Memory {memory} MB · Lua {lua} MB · plugins {plugins}", zh = "内存 {memory} MB · Lua {lua} MB · 插件 {plugins} 个" }, align = "left", scale = 0.7, colour = 0xFFFFFF, single = true },
			{ "text", text = "{where} · {x}, {y}, {z}", align = "left", scale = 0.7, colour = 0xFFFFFF, single = true },
			{ "text", text = "{card_name} · {api} · {width}×{height}", align = "left", scale = 0.7, colour = 0xFFFFFF, single = true },
			{ "text", text = "OpenWarband {version} · {module}", align = "left", scale = 0.7, colour = 0xFFFFFF, single = true } } },
}
