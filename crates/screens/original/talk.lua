-- A talk. The engine gives `speaker`, `said` and the lines of `answers`, an empty `hint` where there are some, and
-- `face`: the number of the troop that speaks.
return {
	press = "go_on",

	{ "picture", mesh = "conversation_window", scale = { 1, 750 / 700 } },
	-- He stands at the origin and looks along +Y.
	{ "view", name = "face", at = { 7.8, 290 }, size = { 290, 450 }, from = { 0.86, 1.55, 1.52 },
		toward = { -0.48, -0.87, -0.05 }, fov = 29, action = "stand_man", without = "weapons" },
	{ "text", name = "speaker", at = { 350, 695.8 }, size = { 600, 0 }, align = "top left", scale = 1.3,
		colour = 0x0A1A47 },
	{ "text", name = "said", at = { 647.4, 640.1 }, size = { 605, 0 }, align = "top center", scale = 1.2,
		colour = 0x331100 },

	{ "box", name = "answers", at = { 5, 25 }, size = { 985, 255 }, flow = "down", step = 40.9, scroll = true,
		each = { "button", style = "answer", at = { 14.7, 0.8 }, text = "{text}", press = "answer" } },
	{ "text", name = "hint", at = { 939.8, 20.6 }, align = "right", scale = 1.3, colour = 0xF7E6A6,
		text = { name = "ui_press_left_mouse_button_to_continue", en = "Press left mouse button to continue..." } },
}
