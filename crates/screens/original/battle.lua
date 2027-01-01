-- What lies over a scene. The engine gives `health` and `horse_health` from 0 to 1, `rides`, `shoots`, which is 1 with a
-- bow, a crossbow, a gun or something to throw in the hand, `ammo` and `is_loaded`, `has_shield` and `shield`, which is
-- one of 20, 40, 60, 80 and 100, `crosshair`, which is 1 unless a script or the server has taken it away, `name`: who
-- or what is before the player, if he can talk to it or use it, and `hint`: what he can do with it.
--
-- The numbers `{game_ui_…}` are those of `game_variables.txt`.
return {
	{ "box", at = { "({game_ui_container_position_x} or 0.81) * 1000", "({game_ui_container_position_y} or 0.008) * 1000" },
		{ "box", when = { rides = 1 },
			{ "picture", mesh = "status_background_horse",
				at = { "({game_ui_horse_position_x} or 0.014369) * 1000", "({game_ui_horse_position_y} or 0) * 1000" },
				size = { "({game_ui_horse_size_x} or 0.171068) * 1000", "({game_ui_horse_size_y} or 0.05) * 1000" } },
			{ "picture", mesh = "status_health_bar",
				at = { "({game_ui_horse_health_position_x} or 0.053) * 1000", "({game_ui_horse_health_position_y} or 0.0125) * 1000" },
				size = { "({game_ui_horse_health_size_x} or 0.12) * 1000 * {horse_health}", "({game_ui_horse_health_size_y} or 0.006) * 1000" } } },
		{ "picture", mesh = "status_background_player",
			at = { "({game_ui_player_position_x} or 0.014369) * 1000", "({game_ui_player_position_y} or 0.047) * 1000" },
			size = { "({game_ui_player_size_x} or 0.171068) * 1000", "({game_ui_player_size_y} or 0.05) * 1000" } },
		{ "picture", mesh = "status_health_bar",
			at = { "({game_ui_player_health_position_x} or 0.051) * 1000", "({game_ui_player_health_position_y} or 0.0595) * 1000" },
			size = { "({game_ui_player_health_size_x} or 0.12) * 1000 * {health}", "({game_ui_player_health_size_y} or 0.006) * 1000" } },

		{ "box", when = { has_shield = 1 },
			{ "picture", mesh = "status_shield_{shield}",
				at = { "({game_ui_shield_status_position_x} or 0.08) * 1000", "({game_ui_shield_status_position_y} or 0.105) * 1000" } } },
		{ "box", when = { shoots = 1 },
			{ "picture", mesh = "status_arrow",
				at = { "({game_ui_ammo_status_position_x} or 0.135) * 1000", "({game_ui_ammo_status_position_y} or 0.11) * 1000" } },
			{ "text", text = "{ammo}", align = "left", colour = 0xFFFFFF, scale = "({game_ui_ammo_text_size_x} or 0.024) * 50",
				at = { "({game_ui_ammo_position_x} or 0.135) * 1000", "({game_ui_ammo_position_y} or 0.1) * 1000 - 3" } },
			{ "picture", when = { is_loaded = 1 }, mesh = "status_ammo_ready", scale = 0.5, alpha = 0.5,
				at = { "({game_ui_ammo_status_position_x} or 0.135) * 1000 + 17", "({game_ui_ammo_status_position_y} or 0.11) * 1000 - 22" } } } },

	-- The three pieces make a ring.
	{ "box", when = { shoots = 1, crosshair = 1 }, at = { 500, 375 },
		{ "picture", mesh = "crosshair_left", scale = 0.7 },
		{ "picture", mesh = "crosshair_right", scale = 0.7 },
		{ "picture", mesh = "crosshair_up", scale = 0.7 } },

	{ "text", name = "name", at = { 500, 227 }, align = "center", scale = 1.5, colour = 0xFFFFFF, frame = true },
	{ "text", name = "hint", at = { 500, 204 }, align = "center", scale = 1.2, colour = 0xFFFFFF, frame = true },
}
