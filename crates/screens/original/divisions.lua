-- The divisions, over the window of the party. The one that is pressed becomes that of the chosen troop. The engine gives
-- the lines of `divisions` with `text`, and `division`, the one that the troop is in now. `name` in the state of the page
-- is what the player calls it from now on.
return {
	start = { renames = "", name = "" },

	{ "box", at = { 250, 155 },
		{ "picture", mesh = "debrief_window", size = { 498, 440 } },
		{ "text", text = { name = "ui_group_header", en = "Class of troop" }, align = "center", colour = 0x000000, at = { 249, 386 } },
		{ "box", name = "divisions", flow = "down", step = 32, at = { 118, 84 }, size = { 290, 296 },
			each = { "button", style = "member", text = "{text}", press = "classify", on = { division = "{text}" } } },
		{ "box", when = { renames = "" },
			{ "button", style = "medium", text = { name = "ui_group_rename", en = "Rename group" }, turn = { renames = "yes" }, at = { 90, 30 } },
			{ "button", style = "medium", text = { name = "ui_group_close", en = "Close" }, press = "close", at = { 270, 30 } } },
		{ "box", when = { renames = "yes" },
			{ "input", write = "name", most = 28, style = "plate", at = { 200, 35 } },
			{ "button", style = "short", text = { name = "ui_ok", en = "OK" }, press = "rename_class", at = { 360, 30 } } } },
}
