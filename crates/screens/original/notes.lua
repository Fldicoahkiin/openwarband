-- What the player can read about people, places and so on. `page` of the state is one of `log`, `messages`, `quests`,
-- `concepts`, `people`, `places` and `factions`, and `chosen` is what he reads about there. The engine gives `keys`
-- with `text` and `key`, and for the chosen one `title`, `text`, and `tableau` with `value` for its picture. On the
-- first two pages it gives `lines` with `text` and `colour`.
--
-- The numbers `{note_…}` are those of `game_variables.txt`.
return {
	dark = true, start = { page = "quests", chosen = "" },

	{ "box", when = { is_log = 1 },
		{ "picture", mesh = "game_log_window" },
		{ "box", name = "lines", flow = "down", step = 18, scroll = true, at = { 35, 85 }, size = { 910, 620 },
			each = { "text", text = "{text}", align = "left", colour = "{colour}" } } },

	{ "box", when = { is_log = 0 },
		{ "picture", mesh = "note_window" },
		{ "text", name = "heading", align = "center", scale = "({note_t_keys_title_text_size_x} or 0.025) * 50",
			at = { "(({note_t_keys_title_position_x} or 0.74) + ({note_t_keys_title_size_x} or 0.18) / 2) * 1000",
				"({note_t_keys_title_position_y} or 0.71) * 1000 - 1" },
			colour = "{note_t_keys_title_text_color} or 0x000000" },
		{ "box", name = "keys", flow = "down", step = 18, scroll = true,
			at = { "({note_sc_keys_position_x} or 0.7) * 1000 - 5", "({note_sc_keys_position_y} or 0.07) * 1000" },
			size = { "({note_sc_keys_size_x} or 0.255) * 1000 - 10", "({note_sc_keys_size_y} or 0.62) * 1000" },
			each = { "button", text = "{text}", turn = { chosen = "{key}" }, on = { chosen = "{key}" }, align = "left", single = true,
				colour = "{colour}", over = "{colour}" } },

		{ "text", name = "title", align = "center", scale = "({note_t_title_text_size_x} or 0.025) * 50",
			at = { "(({note_t_title_position_x} or 0.03) + ({note_t_title_size_x} or 0.615) / 2) * 1000",
				"({note_t_title_position_y} or 0.67) * 1000 - 1" },
			colour = "{note_t_title_text_color} or 0x000000" },
		{ "view", tableau = "{tableau}", value = "{value}", at = { "337 - {wide} / 2", "655 - {high}" }, scale = 1 },
		{ "box", at = { "({note_sc_data_position_x} or 0.03) * 1000", "({note_sc_data_position_y} or 0.08) * 1000" },
			size = { "({note_sc_data_size_x} or 0.655) * 1000 - 20", "({note_sc_data_size_y} or 0.57) * 1000" },
			{ "text", name = "text", align = "top left", size = { "({note_t_data_size_x} or 0.615) * 1000", 0 },
				at = { -5, "({note_sc_data_size_y} or 0.57) * 1000 - {high} - 5" }, colour = 0x000000 } },

		{ "button", style = "short", text = { name = "ui_back", en = "Back" }, press = "note_before{no_back}",
			scale = "({note_button_sm_h} or 0.024) / 0.038",
			at = { "({note_b_back_position_x} or 0.06) * 1000", "({note_b_back_position_y} or 0.7) * 1000" } },
		{ "button", style = "short", text = { name = "ui_forward", en = "Forward" }, press = "note_after{no_forward}",
			scale = "({note_button_sm_h} or 0.024) / 0.038",
			at = { "({note_b_forward_position_x} or 0.15) * 1000", "({note_b_forward_position_y} or 0.7) * 1000" } } },

	{ "box", flow = "grid", columns = 8, at = { "({note_button_x} or 0.012) * 1000", "({note_button_y} or 0.01) * 1000 - 50" },
		size = { 0, 100 }, step = { "({note_button_x_a} or 0.123) * 1000", 50 },
		each = { "button", style = "page_tab", text = "{text}", turn = { page = "{page}", chosen = "" }, on = { page = "{page}" },
			press = "{press}", scale = "({note_button_h} or 0.038) / 0.038" },
		lines = {
			{ page = "log", press = "turn_page", text = { name = "ui_game_log", en = "Game Log" } },
			{ page = "messages", press = "turn_page", text = { name = "ui_recent_messages", en = "Recent Messages" } },
			{ page = "quests", press = "turn_page", text = { name = "ui_quests", en = "Notes" } },
			{ page = "concepts", press = "turn_page", text = { name = "ui_info_pages", en = "Game Concepts" } },
			{ page = "people", press = "turn_page", text = { name = "ui_troops2", en = "Characters" } },
			{ page = "places", press = "turn_page", text = { name = "ui_locations", en = "Locations" } },
			{ page = "factions", press = "turn_page", text = { name = "ui_factions", en = "Factions" } },
			{ page = "", press = "done", text = { name = "ui_return", en = "Return" } },
		} },
}
