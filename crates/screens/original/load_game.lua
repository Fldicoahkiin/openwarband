-- Saved games. The engine gives the lines of `saves`: `title`, `day`, `time`, and `slot`, which is the name of the file.
-- `trouble` says why one could not be loaded. `missing` is 1 if plugins are missing that it was saved with, and then the
-- player decides.
return {
	dark = true, start = { chosen = "", asks = "" },

	{ "picture", mesh = "load_window" },
	{ "text", text = { name = "ui_restore_a_saved_game", en = "Restore a Saved Game" }, at = { 500, 680 }, scale = 1.6,
		colour = 0x1F0F0A },

	{ "box", name = "saves", at = { 80, 120 }, size = { 830, 540 }, flow = "grid", columns = 3, step = { 280, 180 },
		scroll = true, each = { "box",
			{ "button", style = "saved_game", turn = { chosen = "{slot}", asks = "" }, on = { chosen = "{slot}" },
				press = "choose_save" },
			{ "text", text = "{title}", at = { 135, 90 }, size = { 230, 0 }, align = "center", colour = 0xE8D9B0 },
			{ "text", text = { en = "Day {day} ({time})", zh = "第 {day} 天（{time}）" }, at = { 135, 50 }, align = "center",
				colour = 0xC8B890 } } },

	{ "box", when = { asks = "", missing = 1 },
		{ "text", name = "trouble", at = { 500, 90 }, size = { 760, 0 }, align = "center", colour = 0x8A1A10 },
		{ "button", style = "game", text = { en = "Load all the same", zh = "仍然载入" }, at = { 380, 50 },
			press = "restore_all_the_same" },
		{ "button", style = "game", text = { name = "ui_cancel", en = "Cancel" }, at = { 620, 50 }, press = "choose_save" } },
	{ "box", when = { asks = "", missing = 0 },
		{ "text", name = "trouble", at = { 500, 90 }, size = { 760, 0 }, align = "center", colour = 0x8A1A10 },
		{ "button", style = "game", text = { name = "ui_restore", en = "Restore" }, at = { 300, 50 }, press = "restore" },
		{ "button", style = "game", text = { name = "ui_delete", en = "Delete" }, at = { 500, 50 }, turn = { asks = "delete" } },
		{ "button", style = "game", text = { name = "ui_cancel", en = "Cancel" }, at = { 700, 50 }, press = "back" } },
	{ "box", when = { asks = "delete" },
		{ "text", text = { name = "ui_confirm_delete_game", en = "Are you sure you want to delete this game?" },
			at = { 500, 90 }, scale = 1.1, colour = 0x1F0F0A },
		{ "button", style = "game", text = { name = "ui_yes", en = "Yes" }, at = { 400, 40 }, turn = { asks = "", chosen = "" },
			press = "delete_save" },
		{ "button", style = "game", text = { name = "ui_no", en = "No" }, at = { 600, 40 }, turn = { asks = "" } } },
}
