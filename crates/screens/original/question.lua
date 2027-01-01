-- A question with two answers, which a script asks with `question_box`. The engine gives `question`, `yes` and `no`.
--
-- The numbers `{yes_no_…}` are those of `game_variables.txt`.
return {
	dark = true,

	{ "box", at = { 250, 200 },
		{ "picture", mesh = "debrief_window", size = { 498, 440 } },
		{ "text", text = "{question}", align = "center", scale = "({yes_no_text_question_text_size_x} or 0.02) * 50", colour = 0x000000,
			at = { "(({yes_no_text_question_position_x} or 0.02) + ({yes_no_text_question_size_x} or 0.45) / 2) * 1000", "({yes_no_text_question_position_y} or 0.3) * 1000 - 120" },
			size = { "({yes_no_text_question_size_x} or 0.45) * 1000 - 40", 0 } },
		{ "button", style = "game", text = "{yes}", press = "say_yes",
			at = { "({yes_no_button1_position_x} or 0.088) * 1000 + 74", "({yes_no_button1_position_y} or 0.05) * 1000" } },
		{ "button", style = "game", text = "{no}", press = "say_no",
			at = { "({yes_no_button2_position_x} or 0.25) * 1000 + 74", "({yes_no_button2_position_y} or 0.05) * 1000" } } },
}
