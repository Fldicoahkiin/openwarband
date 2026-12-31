-- What is said to the player. The engine gives the lines of `messages` with `text`, `colour`, and `age` in seconds.
return {
	{ "box", name = "messages", flow = "up", step = 16.7, at = { 15, 84 }, size = { 0, 0 },
		each = { "text", text = "{text}", colour = "{colour}", align = "left", scale = 0.9, single = true,
			alpha = "(12 - {age}) / 2" } },
}
