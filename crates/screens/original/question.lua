-- A question with two answers, which a script asks with `question_box`, or the game itself before it does something on the
-- computer of the player that a script wants. The engine gives `question`, or the `address` of a page that a script wants
-- to open, and `yes` and `no`.
--
-- The numbers `{yes_no_…}` are those of `game_variables.txt`.
return {
	dark = true,

	{ "box", at = { 250, 200 },
		{ "picture", mesh = "debrief_window", size = { 498, 440 } },
		{ "text", when = { is_address = 0 }, text = "{question}", align = "center", scale = "({yes_no_text_question_text_size_x} or 0.02) * 50", colour = 0x000000,
			at = { "({yes_no_text_question_position_x} or 0.02) * 1000 + 20", "({yes_no_text_question_position_y} or 0.3) * 1000 + 40" },
			size = { "({yes_no_text_question_size_x} or 0.45) * 1000 - 40", 0 } },
		{ "text", when = { is_address = 1 }, align = "center", scale = "({yes_no_text_question_text_size_x} or 0.02) * 50", colour = 0x000000,
			text = { en = "This module wants to open a page in your browser:\n\n{address}\n\nOpen it?",
				zh = "这个模组想在浏览器里打开一个网页：\n\n{address}\n\n要打开吗？" },
			at = { "({yes_no_text_question_position_x} or 0.02) * 1000 + 20", "({yes_no_text_question_position_y} or 0.3) * 1000 + 40" },
			size = { "({yes_no_text_question_size_x} or 0.45) * 1000 - 40", 0 } },
		{ "button", style = "game", text = "{yes}", press = "say_yes",
			at = { "({yes_no_button1_position_x} or 0.088) * 1000 + 74", "({yes_no_button1_position_y} or 0.05) * 1000" } },
		{ "button", style = "game", text = "{no}", press = "say_no",
			at = { "({yes_no_button2_position_x} or 0.25) * 1000 + 74", "({yes_no_button2_position_y} or 0.05) * 1000" } } },
}
