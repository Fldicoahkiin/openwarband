-- The bar below the map of a campaign. The engine gives `date` and `time`, `doing`, what the player's party does while it
-- goes nowhere, and `heading` and `tilt`, how many degrees the view is turned to the left of north and looks down.
return {
	{ "picture", mesh = "map_bar", at = { 0, -13.3 } },

	{ "button", style = "map", press = "camp", at = { 156.4, 19.8 },
		text = { name = "ui_camp", en = "Camp", zh = "营地" } },
	{ "button", style = "map", press = "reports", at = { 272.4, 19.8 },
		text = { name = "ui_reports", en = "Reports", zh = "报告" } },
	{ "button", style = "map", press = "notes", at = { 388.4, 19.8 },
		text = { name = "ui_quests", en = "Notes", zh = "笔记" } },
	{ "button", style = "map", press = "inventory", at = { 504.4, 19.8 },
		text = { name = "ui_inventory", en = "Inventory", zh = "物品" } },
	{ "button", style = "map", press = "character", at = { 620.4, 19.8 },
		text = { name = "ui_character", en = "Character", zh = "人物" } },
	{ "button", style = "map", press = "party", at = { 736.4, 19.8 },
		text = { name = "ui_party", en = "Party", zh = "部队" } },

	-- It lies on the ground, and points to the north.
	{ "picture", mesh = "compass", at = { 47, 93 }, scale = 0.62, lies = { "{heading}", "{tilt}" } },

	{ "text", name = "date", at = { 898.4, 23 }, align = "center", scale = 0.95 },
	{ "text", name = "time", at = { 898.4, 1 }, align = "center", scale = 0.95 },
	{ "text", name = "doing", at = { 494.7, 69 }, align = "center", scale = 1.5, colour = 0xFFFFFF },
}
