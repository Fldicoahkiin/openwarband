-- The question whether a page may be opened in the browser of the player, because a script wants it. It is always this one:
-- neither a module nor a plugin can put another in its place, so it uses no meshes, variables or texts of theirs.
--
-- The engine gives `site`, which is the scheme and the whole name of the server, `path`, the beginning of what comes after
-- it, and `is_ready`, which is 1 once the player has had time to see it.
return {
	dark = true,

	{ "text", align = "center", at = { 500, 530 }, size = { 900, 0 }, colour = 0xFFFFFF,
		text = { en = "This module wants to open a page in your browser.\nThe page is on this server:",
			zh = "这个模组想在你的浏览器里打开一个网页。\n网页所在的服务器是：" } },
	{ "text", text = "{site}", align = "center", at = { 500, 450 }, scale = 1.2, colour = 0xFFE080 },
	{ "text", text = "{path}", align = "center", at = { 500, 370 }, size = { 960, 0 }, colour = 0xB0B0B0 },

	{ "text", when = { is_ready = 0 }, align = "center", at = { 350, 250 }, colour = 0x606060,
		text = { en = "Open the page", zh = "打开网页" } },
	{ "button", when = { is_ready = 1 }, press = "say_yes", align = "center", at = { 350, 250 }, colour = 0xFFFFFF, over = 0x80FF80,
		text = { en = "Open the page", zh = "打开网页" } },
	{ "button", press = "say_no", align = "center", at = { 650, 250 }, colour = 0xFFFFFF, over = 0xFFE080,
		text = { en = "Do not open it", zh = "不打开" } },
}
