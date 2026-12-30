-- The main menu. Its picture keeps its proportions, with black beside it. The engine gives its `version`.
return {
	shape = 16 / 9, dark = true,

	{ "picture", mesh = "main_menu_nord", scale = { 1, 0.75 } },
	{ "picture", mesh = "warrider_logo", at = { 47, 540 }, scale = { 0.493, 0.68 } },
	{ "text", name = "version", at = { 239, 524 }, align = "right", scale = { 0.8, 1.07 }, colour = 0x1F0F0A },

	-- `off` is the colour of lines whose event nobody takes.
	{ "box", name = "lines", at = { 142.4, 190.9 }, size = { 0, 320 }, flow = "down", step = 40,
		each = { "button", text = "{text}", press = "{press}", align = "center", scale = { 1.1, 1.5 },
			colour = 0x1F0F0A, over = 0xFFDB00, off = 0x736654 },
		lines = {
			{ press = "tutorial", text = { name = "ui_start_tutorial", en = "Play Tutorial" } },
			{ press = "new_game", text = { name = "ui_start_a_new_game", en = "Start a New Game" } },
			{ press = "load_game", text = { name = "ui_restore_a_saved_game", en = "Load Game" } },
			{ press = "multiplayer", text = { name = "ui_multiplayer", en = "Multiplayer" } },
			{ press = "custom_battle", text = { name = "ui_custom_battle", en = "Custom Battle" } },
			{ press = "options", text = { name = "ui_options", en = "Options" } },
			{ press = "credits", text = { name = "ui_credits", en = "Credits" } },
			{ press = "quit", text = { name = "ui_exit_to_windows", en = "Exit" } },
		} },
}
