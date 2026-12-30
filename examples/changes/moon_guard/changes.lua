return {
	-- A thing that is there already: only what is written here changes.
	itm_long_bow = { value = 900 },

	-- A new one, made after another.
	trp_moon_guard = {
		like = "trp_caravan_guard",
		name = { en = "Moon Guard", zh = "月卫" },
		plural = { en = "Moon Guards", zh = "月卫" },
		level = 24,
		skills = { skl_athletics = 5 },
		items = { add = { "itm_long_bow", "itm_bodkin_arrows" } },
	},

	-- Operations behind those of a script.
	script_game_start = {
		run = { after = {
			{ "party_add_members", "p_main_party", "trp_moon_guard", 3 },
			{ "display_message", { en = "@The moon guard is with you.", zh = "@月卫与你同行。" } },
		} },
	},
}
