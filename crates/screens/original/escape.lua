-- What Escape opens over the game. The numbers `{escape_…}` are those of `game_variables.txt`.
return {
	shape = 16 / 9, dark = true,

	{ "picture", mesh = "escape_menu", size = { 1000, 750 } },
	{ "picture", mesh = "warrider_logo",
		at = { "({escape_game_logo_position_x} or 0.15) * 1000", "({escape_game_logo_position_y} or 0.55) * 1000" },
		size = { "({escape_game_logo_size_x} or 0.32) * 1000", "({escape_game_logo_size_y} or 0.105) * 1000" } },

	-- `y` is what Native has for the height of the line. `off` is the colour of lines that cannot be used now.
	{ "box", each = { "button", text = "{text}", press = "{press}", align = "center",
			at = { "(({escape_{key}_button_position_x} or 0.18) + ({escape_{key}_button_size_x} or 0.25) / 2) * 1000",
				"({escape_{key}_button_position_y} or {y}) * 1000 - 13.6" },
			scale = { "({escape_{key}_button_text_size_x} or 0.032) * 50", "({escape_{key}_button_text_size_y} or 0.045) * 50" },
			colour = "{escape_{key}_button_text_color} or 0x110000",
			over = "{escape_{key}_button_highlight_text_color} or 0x40A000", off = 0x8A8262 },
		lines = {
			{ key = "return", y = 0.48, press = "done", text = { name = "ui_return_to_game", en = "Return to Game" } },
			{ key = "options", y = 0.42, press = "options", text = { name = "ui_options", en = "Options" } },
			{ key = "save_exit", y = 0.36, press = "save_and_leave{off}", text = { name = "ui_save_and_exit", en = "Save & Exit" } },
			{ key = "save", y = 0.3, press = "save{off}", text = { name = "ui_save", en = "Save" } },
			{ key = "save_as", y = 0.24, press = "save_as{off}", text = { name = "ui_save_as", en = "Save As" } },
			{ key = "exit", y = 0.18, press = "leave", text = { name = "ui_quit_without_saving", en = "Quit without Saving" } },
		} },
}
