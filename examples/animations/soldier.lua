-- How a soldier moves. The names in `play` are movements of the model.
return {
	model = "soldiers/spearman_a.glb",

	-- What the game sets.
	takes = {
		speed = { from = 0, to = 6, start = 0, unit = "m/s", about = "How fast he should go" },
		toward = { from = -3.15, to = 3.15, start = 0, unit = "rad", about = "Where small steps go: 0 ahead, 1.57 to the left" },
		given = { from = -3.15, to = 3.15, start = 0, unit = "rad", about = "Where the last blow pushed him" },
		fear = { from = 0, to = 1, start = 0, change = 2, about = "0 for none, 1 cowers" },
	},

	start = "stand",
	states = {
		stand = { play = { by = "fear", { 0, "guard" }, { 1, "cower" } } },
		walk = { play = { by = "speed", { 1.4, "walk" }, { 3.2, "jog" }, { 6, "run" } }, in_step = true, feet = "ground" },
		step = { play = { round = "toward", { 0, "step_ahead" }, { 1.57, "step_left" }, { 3.14, "step_back" }, { -1.57, "step_right" } }, in_step = true, feet = "ground" },
		strike = { play = "strike", at = "file", next_from = 0.70, layer = "upper" },
		stagger = { play = { round = "given", { 0, "stagger_ahead" }, { 1.57, "stagger_left" }, { 3.14, "stagger_back" }, { -1.57, "stagger_right" } }, push = true },
		thrown = { bones = "physics", keeps_speed = true, towards = "thrown" },
		get_up = { play = { front = "get_up_front", back = "get_up_back" } },
	},

	-- The first rule that applies is followed.
	go = {
		{ from = "any", to = "thrown", on = "struck", when = "push >= 5" },
		{ from = "thrown", to = "thrown", on = "struck" },
		{ from = "any", to = "stagger", on = "struck", over = 0.06 },
		{ from = "stand", to = "walk", when = "speed > 0.2" },
		{ from = "walk", to = "stand", when = "speed < 0.1" },
		{ from = { "stand", "walk", "step" }, to = "strike", on = "attack", keep = 0.25 },
		{ from = "stagger", to = "stand", when = "done" },
		{ from = "thrown", to = "get_up", when = "at_rest > 0.8 and alive" },
		{ from = "get_up", to = "stand", when = "done" },
	},

	layers = { upper = { from = "spine1", over = 0.12 } },
}
