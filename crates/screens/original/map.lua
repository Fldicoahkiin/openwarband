-- The bar below the map of a campaign. The engine gives `doing`, what the player's party does, and `date` and `time`.
-- Buttons and the date stand in the middle of the plates that Prophesy of Pendor has painted for them.
return {
	{ "picture", mesh = "map_bar" },

	{ "button", press = "camp", at = { 152, 20 }, align = "center", over = 0xFFDB00, off = 0x736654,
		text = { name = "ui_camp", en = "Camp", zh = "营地" } },
	{ "button", press = "reports", at = { 268, 20 }, align = "center", over = 0xFFDB00, off = 0x736654,
		text = { name = "ui_reports", en = "Reports", zh = "报告" } },
	{ "button", press = "notes", at = { 385, 20 }, align = "center", over = 0xFFDB00, off = 0x736654,
		text = { name = "ui_quests", en = "Notes", zh = "笔记" } },
	{ "button", press = "inventory", at = { 501, 20 }, align = "center", over = 0xFFDB00, off = 0x736654,
		text = { name = "ui_inventory", en = "Inventory", zh = "物品" } },
	{ "button", press = "character", at = { 618, 20 }, align = "center", over = 0xFFDB00, off = 0x736654,
		text = { name = "ui_character", en = "Character", zh = "人物" } },
	{ "button", press = "party", at = { 734, 20 }, align = "center", over = 0xFFDB00, off = 0x736654,
		text = { name = "ui_party", en = "Party", zh = "部队" } },

	{ "text", name = "date", at = { 900, 31 }, align = "center", scale = 0.9 },
	{ "text", name = "time", at = { 900, 9 }, align = "center", scale = 0.9 },
	{ "text", name = "doing", at = { 500, 66 }, align = "center", rim = true, colour = 0xFFFFFF },
}
