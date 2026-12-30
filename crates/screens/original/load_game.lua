-- Saved games. The engine gives the lines of `saves`: `title`, `day`, `time`, and `slot`, which is the name of the
-- file. `trouble` says why one could not be loaded. `missing` is 1 if plugins are missing that it was saved with, and
-- then the player decides.
--
-- The numbers `{save_…}` are those of `game_variables.txt`. The first game lies at the upper left, three are in a row,
-- and the rows are `save_b_save_y_a` apart.
return {
	dark = true, start = { chosen = "", asks = "" },

	{ "picture", mesh = "load_window" },
	{ "box", name = "saves", flow = "grid", columns = 3, scroll = true,
		at = { "({save_b_save_x} or 0.015) * 1000", 90 }, size = { 955, "({save_b_save_y} or 0.51) * 1000 + 120" },
		step = { "({save_b_save_x_a} or 0.32) * 1000", "({save_b_save_y_a} or 0.21) * 1000" }, each = { "box",
			{ "button", style = "saved_game", scale = "({save_b_save_size_y} or 0.2) / 0.3866",
				turn = { chosen = "{slot}", asks = "" }, on = { chosen = "{slot}" }, press = "choose_save" },
			{ "text", text = "{title}", align = "left", scale = "({save_b_save_t_s} or 0.03) * 50",
				at = { "({save_t_name_x} or 0.05) * 1000", "({save_t_name_y} or 0.12) * 1000" },
				colour = "{save_b_save_t_c} or 0xAAAAAA" },
			{ "text", text = { en = "Day {day} ({time})", zh = "第 {day} 天（{time}）" }, align = "left", scale = 1,
				at = { "({save_t_info_x} or 0.05) * 1000", "({save_t_info_y} or 0.07) * 1000" },
				colour = "{save_b_save_t_c} or 0xAAAAAA" } } },

	{ "box", when = { asks = "", missing = 1 },
		{ "text", name = "trouble", at = { 500, 90 }, size = { 900, 0 }, align = "center", colour = 0x8A1A10 },
		{ "button", style = "game", text = { en = "Load all the same", zh = "仍然载入" }, at = { 380, 30 },
			press = "restore_all_the_same" },
		{ "button", style = "game", text = { name = "ui_cancel", en = "Cancel" }, at = { 620, 30 }, press = "choose_save" } },
	{ "box", when = { asks = "", missing = 0 },
		{ "text", name = "trouble", at = { 500, 90 }, size = { 900, 0 }, align = "center", colour = 0x8A1A10 },
		{ "button", style = "game", text = { name = "ui_restore", en = "Restore" }, press = "restore",
			at = { "({save_b_done_position_x} or 0.7) * 1000 + 76", "({save_b_done_position_y} or 0.03) * 1000" } },
		{ "button", style = "game", text = { name = "ui_cancel", en = "Cancel" }, press = "back",
			at = { "({save_b_cancel_position_x} or 0.5) * 1000 + 76", "({save_b_cancel_position_y} or 0.03) * 1000" } },
		{ "button", text = { name = "ui_delete", en = "Delete" }, turn = { asks = "delete" }, align = "left", scale = 1.6,
			at = { "({save_b_delete_position_x} or 0.05) * 1000", "({save_b_delete_position_y} or 0.03) * 1000" },
			colour = "{save_b_delete_text_color} or 0x990000",
			over = "{save_b_delete_highlight_text_color} or 0xFF2222" } },
	{ "box", when = { asks = "delete" },
		{ "text", text = { name = "ui_confirm_delete_game", en = "Are you sure you want to delete this game?" },
			at = { 500, 90 }, align = "center", colour = 0x1F0F0A },
		{ "button", style = "game", text = { name = "ui_yes", en = "Yes" }, at = { 400, 30 },
			turn = { asks = "", chosen = "" }, press = "delete_save" },
		{ "button", style = "game", text = { name = "ui_no", en = "No" }, at = { 600, 30 }, turn = { asks = "" } } },
}
