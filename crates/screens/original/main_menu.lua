-- The main menu. Its picture keeps its proportions, with black beside it. The engine gives its `version`, and in
-- `plugins` which of them run, in `notice` what the player should know before he plays, and in `background` the picture
-- that `meshes.txt` of the module has as `main_menu_background`.
--
-- `game_variables.txt` of the module says where everything is: `{name}` is the number that it has there. Behind `or`
-- stands what Native has. There the width of the screen is 1, and here it is 1000.
return {
	shape = 16 / 9, dark = true,

	{ "picture", mesh = "{background}", size = { 1000, 750 } },
	{ "picture", mesh = "warrider_logo",
		at = { "({initial_game_logo_position_x} or 0.045) * 1000", "({initial_game_logo_position_y} or 0.54) * 1000" },
		size = { "({initial_game_logo_size_x} or 0.2) * 1000", "({initial_game_logo_size_y} or 0.07) * 1000" } },
	{ "text", name = "version", align = "left", colour = "{initial_version_info_text_color} or 0x110000",
		at = { "({initial_version_info_position_x} or 0.18) * 1000", "({initial_version_info_position_y} or 0.525) * 1000 - 5" },
		scale = { "({initial_version_info_text_size_x} or 0.016) * 50",
			"({initial_version_info_text_size_y} or 0.016) * 50 * 4 / 3" } },

	{ "text", name = "plugins", at = { 500, 10 }, size = { 960, 0 }, align = "center", scale = 1.3, rim = true,
		colour = 0xE8D9B0 },
	{ "text", name = "notice", at = { 500, 40 }, size = { 960, 0 }, align = "center", scale = 1.3, rim = true,
		colour = 0xFFDD00 },

	-- `off` is the colour of lines whose event nobody takes. `y` is what Native has for the height of the line.
	{ "box", name = "lines", each = { "button", text = "{text}", press = "{press}", align = "center",
			at = { "(({initial_{key}_button_position_x} or 0.05) + ({initial_{key}_button_size_x} or 0.185) / 2) * 1000",
				"({initial_{key}_button_position_y} or {y}) * 1000 - 9.1" },
			scale = { "({initial_{key}_button_text_size_x} or 0.022) * 50",
				"({initial_{key}_button_text_size_y} or 0.03) * 50" },
			colour = "{initial_{key}_button_text_color} or 0x110000",
			over = "{initial_{key}_button_highlight_text_color} or 0xFFDD00", off = 0x736654 },
		lines = {
			{ key = "tutorial", y = 0.48, press = "tutorial",
				text = { name = "ui_start_tutorial", en = "Play Tutorial" } },
			{ key = "start_new_game", y = 0.44, press = "new_game",
				text = { name = "ui_start_a_new_game", en = "Start a New Game" } },
			{ key = "resume_game", y = 0.4, press = "load_game",
				text = { name = "ui_restore_a_saved_game", en = "Load Game" } },
			{ key = "multiplayer", y = 0.36, press = "multiplayer",
				text = { name = "ui_multiplayer", en = "Multiplayer" } },
			{ key = "custom_battle", y = 0.32, press = "custom_battle",
				text = { name = "ui_custom_battle", en = "Custom Battle" } },
			{ key = "options", y = 0.28, press = "options", text = { name = "ui_options", en = "Options" } },
			{ key = "credits", y = 0.24, press = "credits", text = { name = "ui_credits", en = "Credits" } },
			{ key = "quit", y = 0.2, press = "quit", text = { name = "ui_exit_to_windows", en = "Exit" } },
		} },
}
