-- What is seen while a place is loaded. The engine gives `share`: how much is there, from 0 to 1, `said`: what it does,
-- `hint` with its number `hint_number`, if the game has any, and `background`, the picture that `meshes.txt` of the
-- module has as `loading_background`.
return {
	dark = true,

	{ "picture", mesh = "{background}", size = { 1000, 750 } },
	{ "picture", mesh = "warrider_logo",
		at = { "({loading_game_logo_position_x} or 0.52) * 1000", "({loading_game_logo_position_y} or 0.6) * 1000" },
		size = { "({loading_game_logo_size_x} or 0.45) * 1000", "({loading_game_logo_size_y} or 0.12) * 1000" } },

	{ "box", when = { has_hint = 1 },
		{ "picture", mesh = "white_plane", at = { 611, 501 }, size = { 299, 62 }, alpha = 0.5 },
		{ "text", text = { name = "ui_hint_number", en = "Hint #{hint_number}: {hint}", zh = "提示 #{hint_number}：{hint}" },
			at = { 611, 556 }, size = { 299, 0 }, align = "top left", colour = 0x000000 } },

	{ "picture", mesh = "progressbar", at = { 111.8, 80.5 }, size = { 811, 24 } },
	{ "picture", mesh = "progressbar_handle", at = { "102.5 + 7.7 * {share}", 78.2 }, size = { "799 * {share}", 15.2 } },
	{ "picture", mesh = "white_plane", at = { 0, 30 }, size = { 1000, 44 }, colour = 0x000000, alpha = 0.6 },
	{ "text", name = "said", at = { 500, 38 }, align = "center", scale = 1.4, colour = 0xFFFFFF },
}
