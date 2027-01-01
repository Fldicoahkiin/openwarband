-- The party. `kind` says what people go over for: 0 to send them away, 1 and 6 to change with another party, 2 to sell
-- prisoners, 3 to hire, 4 to take along who was found behind a battle, 5 the same as 0 in a scene, and 7 only to give.
-- The engine gives the lines of `members` and `prisoners`, and of `theirs` and `their_prisoners` on the other side, with
-- `text`, `colour` and `key`. `has_other` is 1 if those are shown, with `their_name` and `their_prisoners_name` above
-- them. While people are sent away it is 0, and `skills` are what the heroes of the party are best at, with `text`,
-- `value` and `is_hero`.
-- `size`, `room`, `prisoner_size`, `prisoner_room`, `party_morale`, `money` and `weekly_cost` are about the party.
--
-- The line whose `key` is `chosen` in the state of the page is shown in the middle: `person`, `person_name`, how many
-- are `ready` for the lines of `upgrades` with `text` and `cost`, `wage`, `morale` and `note`, and `go_text` for the
-- button that lets people go. `no_up`, `no_down`, `no_talk` and `no_go` are `_` behind the name of a press that cannot be
-- used now, and `can_rise`, `has_go`, `has_wage`, `has_morale`, `has_class` and `has_upgrades` say what there is to show.
-- `class` is the division of the troop. The press `divisions` opens the list of them, which is another page.
--
-- The numbers `{party_…}` are those of `game_variables.txt`.
return {
	dark = true, start = { chosen = "" },

	{ "picture", mesh = "party_window_b" },

	-- Those of the player are at the right.
	{ "text", text = { name = "ui_company", en = "Company: %d/%d", "{size}", "{room}" }, align = "center",
		at = { "(({party_t_max_companions_position_x} or 0.74) + ({party_t_max_companions_size_x} or 0.1825) / 2) * 1000",
			"({party_t_max_companions_position_y} or 0.719) * 1000 - 6" } },
	{ "box", name = "members", flow = "down", step = "({party_b_members_h} or 0.0262) * 1000", scroll = true,
		at = { "(({party_bo_party1_position_x} or 0.65) + ({party_b_members_x} or 0.03)) * 1000 + 4", "({party_bo_member1_y} or 0.296) * 1000" },
		size = { 263, "({party_bo_member1_h} or 0.391) * 1000" },
		each = { "button", style = "member", text = "{text}", colour = "{colour}", turn = { chosen = "{key}" }, on = { chosen = "{key}" } } },
	{ "text", text = { name = "ui_prisoners_equal_value", en = "Prisoners: %d/%d", "{prisoner_size}", "{prisoner_room}" }, align = "center",
		at = { "(({party_t_max_prisoners_position_x} or 0.738) + ({party_t_max_prisoners_size_x} or 0.1825) / 2) * 1000",
			"({party_t_max_prisoners_position_y} or 0.265) * 1000 - 6" } },
	{ "box", name = "prisoners", flow = "down", step = "({party_b_members_h} or 0.0262) * 1000", scroll = true,
		at = { "(({party_bo_party1_position_x} or 0.65) + ({party_b_members_x} or 0.03)) * 1000 + 4", "({party_bo_member2_y} or 0.106) * 1000" },
		size = { 263, "({party_bo_member2_h} or 0.135) * 1000" },
		each = { "button", style = "member", text = "{text}", colour = "{colour}", turn = { chosen = "{key}" }, on = { chosen = "{key}" } } },

	-- At the left there is what the party can do, or the other party.
	{ "box", when = { has_other = 0 },
		{ "text", text = { name = "ui_party_skills", en = "Party Skills" }, align = "center",
			at = { "(({party_t_party_skills_position_x} or 0.0785) + ({party_t_party_skills_size_x} or 0.1825) / 2) * 1000",
				"({party_t_party_skills_position_y} or 0.718) * 1000 - 6" } },
		{ "box", name = "skills", scroll = true, flow = "down", step = 25,
			at = { 25, "({party_sc_skills_position_y} or 0.297) * 1000" }, size = { 275, "({party_sc_skills_size_y} or 0.391) * 1000" },
			each = { "box",
				{ "text", when = { is_hero = 1 }, text = "{text}:", align = "left", scale = 1.1,
					at = { "({party_bo_skills_t_x} or 0.045) * 1000 - 25", -2 } },
				{ "text", when = { is_hero = 0 }, text = "{text} ({value})", align = "left", scale = 1.1,
					at = { "({party_bo_skills_t_x_deep} or 0.06) * 1000 - 25", 0 } } } } },
	{ "box", when = { has_other = 1 },
		{ "text", text = "{their_name}", align = "center",
			at = { "(({party_t_choose_companions_position_x} or 0.0785) + ({party_t_choose_companions_size_x} or 0.1825) / 2) * 1000",
				"({party_t_choose_companions_position_y} or 0.718) * 1000 - 6" } },
		{ "box", name = "theirs", flow = "down", step = "({party_b_members_h} or 0.0262) * 1000", scroll = true,
			at = { "(({party_bo_party2_position_x} or -0.005) + ({party_b_members_x} or 0.03)) * 1000 + 4", "({party_bo_member1_y} or 0.296) * 1000" },
			size = { 263, "({party_bo_member1_h} or 0.391) * 1000" },
			each = { "button", style = "member", text = "{text}", colour = "{colour}", turn = { chosen = "{key}" }, on = { chosen = "{key}" } } } },
	{ "text", text = "{their_prisoners_name}", align = "center",
		at = { "(({party_t_choose_prisoners_position_x} or 0.0785) + ({party_t_choose_prisoners_size_x} or 0.1825) / 2) * 1000",
			"({party_t_choose_prisoners_position_y} or 0.265) * 1000 - 6" } },
	{ "box", name = "their_prisoners", flow = "down", step = "({party_b_members_h} or 0.0262) * 1000", scroll = true,
		at = { "(({party_bo_party2_position_x} or -0.005) + ({party_b_members_x} or 0.03)) * 1000 + 4", "({party_bo_member2_y} or 0.106) * 1000" },
		size = { 263, "({party_bo_member2_h} or 0.135) * 1000" },
		each = { "button", style = "member", text = "{text}", colour = "{colour}", turn = { chosen = "{key}" }, on = { chosen = "{key}" } } },

	-- Whoever is chosen.
	{ "view", name = "person", action = "stand_man",
		at = { "({party_i_character_position_x} or 0.3) * 1000", "({party_i_character_position_y} or 0.38) * 1000" },
		size = { "({party_i_character_size_x} or 0.3) * 1000", "({party_i_character_size_y} or 0.3) * 1000" },
		from = { 0.0, 4.4, 1.05 }, toward = { 0, -1, 0 }, fov = 30 },
	{ "box", at = { "({party_bo_info_position_x} or 0.35) * 1000", "({party_bo_info_position_y} or 0.11) * 1000" },
		{ "text", name = "person_name", align = "center",
			at = { "(({party_t_selected_troop_name_position_x} or 0) + ({party_t_selected_troop_name_size_x} or 0.3) / 2) * 1000",
				"({party_t_selected_troop_name_position_y} or 0.56) * 1000 - 6" } },
		{ "button", style = "short", text = { name = "ui_move_up", en = "Move Up" }, press = "move_up{no_up}",
			scale = "({party_b_move_up_h} or 0.03) / 0.038",
			at = { "({party_b_move_up_position_x} or 0.2) * 1000", "({party_b_move_up_position_y} or 0.5) * 1000" } },
		{ "button", style = "short", text = { name = "ui_move_down", en = "Move Down" }, press = "move_down{no_down}",
			scale = "({party_b_move_down_h} or 0.03) / 0.038",
			at = { "({party_b_move_down_position_x} or 0.2) * 1000", "({party_b_move_down_position_y} or 0.46) * 1000" } },
		{ "button", when = { has_upgrades = 1 }, style = "medium", text = { name = "ui_troop_upgrades", en = "Troop Tree", zh = "兵种树" },
			press = "show_upgrades", scale = "({party_b_troop_upgrades_h} or 0.033) / 0.038",
			at = { "({party_b_troop_upgrades_position_x} or 0.09) * 1000", "({party_b_troop_upgrades_position_y} or 0.25) * 1000" } },
		{ "text", when = { can_rise = 1 }, text = { name = "ui_number_ready_to_upgrade", en = "%d ready to be upgraded.", "{ready}" },
			align = "center", scale = "({party_t_upgrade_text_size_x} or 0.023) * 50", colour = "{party_t_upgrade_text_color} or 0x991100",
			at = { "(({party_t_upgrade_position_x} or 0.008) + ({party_t_upgrade_size_x} or 0.285) / 2) * 1000",
				"({party_t_upgrade_position_y} or 0.22) * 1000 - 7" } },
		{ "box", name = "upgrades", flow = "down", at = { "({party_b_upgrade1_position_x} or 0.008) * 1000", 0 },
			size = { 290, "(({party_b_upgrade1_position_y} or 0.18) + ({party_b_upgrade1_h} or 0.029)) * 1000" },
			step = "(({party_b_upgrade1_position_y} or 0.18) - ({party_b_upgrade2_position_y} or 0.14)) * 1000",
			each = { "button", style = "long", press = "promote", scale = "({party_b_upgrade1_h} or 0.029) / 0.038",
				text = { name = "ui_upgrade_to_value", en = "Upgrade to %s (%dd)", "{text}", "{cost}" } } },
		{ "text", when = { has_wage = 1 }, text = "{wage}", align = "center",
			at = { "(({party_t_troop_cost_position_x} or 0.014) + ({party_t_troop_cost_size_x} or 0.27) / 2) * 1000",
				"({party_t_troop_cost_position_y} or 0.095) * 1000 + 18" }, colour = "{party_t_troop_cost_text_color} or 0x111000" },
		{ "text", when = { has_wage = 1, has_morale = 1 }, text = { name = "ui_morale", en = "Morale: %s", "{morale}" }, align = "center",
			at = { "(({party_t_troop_cost_position_x} or 0.014) + ({party_t_troop_cost_size_x} or 0.27) / 2) * 1000",
				"({party_t_troop_cost_position_y} or 0.095) * 1000 - 6" }, colour = "{party_t_troop_cost_text_color} or 0x111000" },
		{ "text", text = "{note}", align = "center", colour = "{party_t_upgrade_text_color} or 0x991100",
			at = { "(({party_t_troop_cost_position_x} or 0.014) + ({party_t_troop_cost_size_x} or 0.27) / 2) * 1000",
				"({party_t_troop_cost_position_y} or 0.095) * 1000 + 42" } },
		{ "button", style = "short", text = { name = "ui_talk", en = "Talk" }, press = "talk_to{no_talk}", scale = "({party_b_talk_h} or 0.04) / 0.038",
			at = { "({party_b_talk_position_x} or 0.091) * 1000", "({party_b_talk_position_y} or 0.045) * 1000" } },
		{ "button", when = { has_go = 1 }, style = "medium", text = "{go_text}", press = "go_over{no_go}", scale = "({party_b_release_h} or 0.035) / 0.038",
			at = { "({party_b_release_position_x} or 0.088) * 1000", "({party_b_release_position_y} or 0.005) * 1000" } } },
	{ "box", when = { has_class = 1 },
		{ "text", text = { name = "ui_group_header", en = "Class of troop" }, align = "left", colour = "{party_b_group_header_text_color} or 0x111000",
			at = { "({party_b_group_header_position_x} or 0.516) * 1000", "({party_b_group_header_position_y} or 0.458) * 1000" } },
		{ "button", style = "medium", text = "{class}", press = "divisions", scale = "({party_b_group_h} or 0.03) / 0.038",
			at = { "({party_b_group_position_x} or 0.525) * 1000", "({party_b_group_position_y} or 0.415) * 1000" } } },

	{ "text", text = { name = "ui_morale", en = "Morale: %s", "{party_morale}" }, align = "left", colour = "{party_t_morale_text_color} or 0xFFEEAA",
		at = { "({party_t_morale_position_x} or 0.68) * 1000", "({party_t_morale_position_y} or 0.062) * 1000 - 4" } },
	{ "text", text = { name = "ui_money_value", en = "Money: %s", "{money}" }, align = "left", colour = "{party_t_gold_text_color} or 0xFFEEAA",
		at = { "({party_t_gold_position_x} or 0.68) * 1000", "({party_t_gold_position_y} or 0.041) * 1000 - 4" } },
	{ "text", text = { name = "ui_weekly_cost_value", en = "Weekly cost: %s", "{weekly_cost}" }, align = "left",
		colour = "{party_t_weekly_cost_text_color} or 0xFFEEAA",
		at = { "({party_t_weekly_cost_position_x} or 0.68) * 1000", "({party_t_weekly_cost_position_y} or 0.02) * 1000 - 4" } },
	{ "button", style = "short", text = { name = "ui_reset", en = "Reset" }, press = "reset", scale = "({party_b_reset_h} or 0.04) / 0.038",
		at = { "({party_b_reset_position_x} or 0.360625) * 1000", "({party_b_reset_position_y} or 0.026) * 1000" } },
	{ "button", style = "short", text = { name = "ui_done", en = "Done" }, press = "done", scale = "({party_b_done_h} or 0.04) / 0.038",
		at = { "({party_b_done_position_x} or 0.52) * 1000", "({party_b_done_position_y} or 0.026) * 1000" } },
}
