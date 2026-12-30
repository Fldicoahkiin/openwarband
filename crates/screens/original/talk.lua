-- A talk. The engine gives `speaker`, `said` and the lines of `answers`, an empty `hint` where there are some, and
-- `face`: the number of the troop that speaks.
--
-- The numbers `{conv_…}` and `{conversation_…}` are those of `game_variables.txt`, with those of Native behind `or`.
return {
	press = "go_on",

	{ "picture", mesh = "conversation_window", size = { 1000, 750 } },
	-- He stands at the origin and looks along +Y.
	{ "view", name = "face", action = "stand_man", without = "weapons",
		at = { "({conversation_conversation_mesh_position_x} or 0.008) * 1000",
			"({conversation_conversation_mesh_position_y} or 0.29) * 1000" },
		size = { "({conversation_conversation_mesh_size_x} or 0.292) * 1000",
			"({conversation_conversation_mesh_size_y} or 0.452) * 1000" },
		from = { 0.86, 1.55, 1.52 }, toward = { -0.48, -0.87, -0.05 }, fov = 29 },

	-- Both lie on a board, and hang from the upper edge of their room.
	{ "text", name = "speaker", align = "top left", colour = "{conv_t_utterer_name_text_color} or 0x001144",
		at = { "(({conv_bo_board_position_x} or 0.3) + ({conv_t_utterer_name_position_x} or 0.05)) * 1000",
			"(({conv_bo_board_position_y} or 0.32) + ({conv_t_utterer_name_position_y} or 0.36) + ({conv_t_utterer_name_size_y} or 0.04)) * 1000 - 24.2" },
		size = { 600, 0 }, scale = { "({conv_t_utterer_name_text_size_x} or 0.026) * 50",
			"({conv_t_utterer_name_text_size_y} or 0.026) * 50" } },
	{ "text", name = "said", align = "top center", scale = 1.2, colour = "{conv_t_partner_text_color} or 0x331100",
		at = { "(({conv_bo_board_position_x} or 0.3) + ({conv_t_partner_position_x} or 0.05) + ({conv_t_partner_size_x} or 0.6) / 2) * 1000 - 2.6",
			"(({conv_bo_board_position_y} or 0.32) + ({conv_t_partner_position_y} or 0.05) + ({conv_t_partner_size_y} or 0.3)) * 1000 - 29.9" },
		size = { "({conv_t_partner_size_x} or 0.6) * 1000 + 5", 0 } },

	{ "box", name = "answers", flow = "down", scroll = true, at = { 5, 25 }, size = { 985, 255 },
		step = "({conv_sentence_y_a} or 0.041) * 1000 - 0.1",
		each = { "button", style = "answer", at = { 14.7, 0.8 }, text = "{text}", press = "answer" } },
	{ "text", name = "hint", align = "right", colour = "{conv_t_press_mouse_text_color} or 0xFFEEAA",
		at = { "(({conv_t_press_mouse_position_x} or 0.62) + ({conv_t_press_mouse_size_x} or 0.32)) * 1000",
			"({conv_t_press_mouse_position_y} or 0.0287) * 1000 - 8.1" },
		scale = { "({conv_t_press_mouse_text_size_x} or 0.026) * 50", "({conv_t_press_mouse_text_size_y} or 0.026) * 50" },
		text = { name = "ui_press_left_mouse_button_to_continue", en = "Press left mouse button to continue..." } },
}
