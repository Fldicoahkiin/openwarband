-- A game menu. The engine gives `background`, `said`, `colour`, the lines of `choices`, and `tableau` with `value`,
-- `x`, `y` and `size` where a script has put one there.
return {
	dark = true,

	-- The module's picture is multiplied onto the parchment.
	{ "picture", mesh = "load_window" },
	{ "picture", name = "background", mesh = "{background}" },
	{ "view", name = "drawing", tableau = "{tableau}", value = "{value}", at = { "{x}", "{y}" }, scale = "{size}" },
	{ "text", name = "said", at = { 334.4, 688.6 }, size = { 650, 0 }, align = "top center", scale = 1.2,
		colour = "{colour}" },

	-- Room for six choices. More than that begin higher, and the last one stays where it is.
	{ "box", name = "choices", at = { 332.3, 35 }, size = { 0, 240 }, flow = "down", step = 40,
		each = { "button", text = "{text}", press = "choose", align = "center", scale = 1.2,
			colour = "{colour}", over = 0x59FF52 } },
}
