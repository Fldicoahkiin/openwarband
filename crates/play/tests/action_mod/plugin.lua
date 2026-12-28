return {
	id = "action_mod",
	version = "1.0",
	settings = {
		mode = { default = "tests", choices = { "tests", "square", "hero", "questions" } },
		session = { default = "move", choices = { "move", "fight", "power" } },
		bodies = { default = 1, min = 1, max = 40 },
	},
}
