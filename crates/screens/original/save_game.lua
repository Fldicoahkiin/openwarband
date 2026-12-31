-- Where the game is saved. The engine gives the lines of `saves`: `slot`, which is the name of the file, and `title`,
-- `day` and `time` where there is a game already. `name` is what the player has called it, `can_save` is 1 when a
-- place is chosen, and `can_delete` when there is a game in it. `trouble` says what has gone wrong.
--
-- The numbers `{save_…}` and `{yes_no_…}` are those of `game_variables.txt`.
return {
	dark = true, start = { chosen = "", asks = "" },

	{ "picture", mesh = "load_window" },
	{ "box", name = "saves", flow = "grid", columns = 3, scroll = true,
		at = { "({save_b_save_x} or 0.015) * 1000", 90 }, size = { 955, "({save_b_save_y} or 0.51) * 1000 + 120" },
		step = { "({save_b_save_x_a} or 0.32) * 1000", "({save_b_save_y_a} or 0.21) * 1000" }, each = { "box",
			{ "button", style = "saved_game", scale = "({save_b_save_size_y} or 0.2) / 0.3866",
				turn = { chosen = "{slot}" }, on = { chosen = "{slot}" } },
			{ "text", when = { used = 1 }, text = "{title}", align = "left", scale = "({save_b_save_t_s} or 0.03) * 50",
				at = { "({save_t_name_x} or 0.05) * 1000", "({save_t_name_y} or 0.12) * 1000" },
				colour = "{save_b_save_t_c} or 0xAAAAAA" },
			{ "text", when = { used = 0 }, text = { name = "ui_empty_slot", en = "Empty Slot" }, align = "left",
				scale = "({save_b_save_t_s} or 0.03) * 50",
				at = { "({save_t_name_x} or 0.05) * 1000", "({save_t_name_y} or 0.12) * 1000" },
				colour = "{save_b_save_t_c} or 0xAAAAAA" },
			{ "text", when = { used = 1 }, text = { en = "Day {day} ({time})", zh = "第 {day} 天（{time}）" }, align = "left",
				scale = "({save_b_save_t_s} or 0.03) * 50",
				at = { "({save_t_info_x} or 0.05) * 1000", "({save_t_info_y} or 0.07) * 1000" },
				colour = "{save_b_save_t_c} or 0xAAAAAA" } } },
	{ "text", name = "trouble", at = { 500, 85 }, size = { 900, 0 }, align = "center", colour = 0x8A1A10 },

	{ "button", style = "game", text = { name = "ui_save", en = "Save" }, press = "name_save{off}",
		at = { "({save_b_done_position_x} or 0.7) * 1000 + 76", "({save_b_done_position_y} or 0.03) * 1000" } },
	{ "button", style = "game", text = { name = "ui_cancel", en = "Cancel" }, press = "done",
		at = { "({save_b_cancel_position_x} or 0.5) * 1000 + 76", "({save_b_cancel_position_y} or 0.03) * 1000" } },
	{ "button", style = "game", text = { name = "ui_delete", en = "Delete" }, press = "drop_save{undeletable}",
		scale = "({save_b_delete_h} or 0.04) / ({save_b_done_h} or 0.05)",
		at = { "({save_b_delete_position_x} or 0.05) * 1000 + 61", "({save_b_delete_position_y} or 0.03) * 1000" } },

	{ "box", when = { asks = "name" }, at = { 250, 200 },
		{ "picture", mesh = "debrief_window", size = { 498, 440 } },
		{ "text", text = { name = "ui_enter_savegame_name", en = "Enter a name for this savegame:", zh = "为这个存档起个名字：" },
			align = "center", scale = "({yes_no_text_question_with_text_box_text_size_x} or 0.02) * 50", colour = 0x000000,
			at = { "(({yes_no_text_question_with_text_box_position_x} or 0.02) + ({yes_no_text_question_with_text_box_size_x} or 0.45) / 2) * 1000",
				"({yes_no_text_question_with_text_box_position_y} or 0.325) * 1000" } },
		{ "input", write = "name {chosen}", most = 28, style = "plate",
			at = { "({yes_no_generic_text_box_position_x} or 0.1) * 1000 + 143", "({yes_no_generic_text_box_position_y} or 0.27) * 1000" } },
		{ "button", style = "game", text = { name = "ui_ok", en = "OK" }, press = "keep_save",
			at = { "({yes_no_button1_position_x} or 0.088) * 1000 + 74", "({yes_no_button1_position_y} or 0.05) * 1000" } },
		{ "button", style = "game", text = { name = "ui_cancel", en = "Cancel" }, turn = { asks = "" },
			at = { "({yes_no_button2_position_x} or 0.25) * 1000 + 74", "({yes_no_button2_position_y} or 0.05) * 1000" } } },
}
