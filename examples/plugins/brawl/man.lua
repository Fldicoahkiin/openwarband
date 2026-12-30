-- How the man of blocks moves. The names in `play` are movements of the model.
return {
	model = "man.glb",

	-- What the game sets.
	takes = {
		speed = { from = 0, to = 4.2, start = 0, unit = "m/s", about = "How fast he should go" },
		given = { from = -3.15, to = 3.15, start = 0, unit = "rad", about = "Where the last blow pushed him: 0 ahead, 1.57 to the left" },
	},

	start = "stand",
	states = {
		stand = { play = "stand" },
		walk = { play = { by = "speed", { 1.4, "walk" }, { 4.2, "run" } }, in_step = true },
		-- Only the upper body strikes, so he can do it on the way. From 0.7 s on the next thing may follow.
		strike = { play = "strike", at = "file", next_from = 0.7, layer = "upper" },
		-- With `push`, a blow says how many metres he goes, and which way. He takes steps, or slides on both feet.
		stagger = {
			play = { round = "given", { 0, "stagger_ahead" }, { 1.57, "stagger_left" }, { 3.14, "stagger_back" }, { -1.57, "stagger_right" } },
			push = true,
		},
		pushed = {
			play = { round = "given", { 0, "pushed_ahead" }, { 1.57, "pushed_left" }, { 3.14, "pushed_back" }, { -1.57, "pushed_right" } },
			push = true, feet = "free",
		},
		thrown = { bones = "physics", keeps_speed = true, towards = "thrown" },
		get_up = { play = { front = "get_up_front", back = "get_up_back" } },
	},

	-- On top of whatever he does: a light blow shakes him, and he goes on.
	adds = {
		jolt = { bend = { spine1 = 0.10, chest = 0.12, head = 0.25 }, over = 0.35 },
	},

	-- The first rule that applies is followed. One that only adds something leaves the event to the others.
	go = {
		{ from = "any", add = "jolt", on = "struck" },
		{ from = "any", add = "jolt", on = "bumped" },
		{ from = "any", to = "thrown", on = "struck", when = "push > 5" },
		{ from = "thrown", to = "thrown", on = "struck" },
		{ from = "any", to = "pushed", on = "struck", when = "push > 1", over = 0.06 },
		{ from = "any", to = "stagger", on = "struck", when = "push > 0.5", over = 0.06 },
		-- Somebody who flies has hit him.
		{ from = "any", to = "thrown", on = "bumped", when = "push > 0.8" },
		{ from = "any", to = "stagger", on = "bumped", when = "push > 0.4", over = 0.06 },
		{ from = "stand", to = "walk", when = "speed > 0.2" },
		{ from = "walk", to = "stand", when = "speed < 0.1" },
		{ from = { "stand", "walk" }, to = "strike", on = "attack", keep = 0.25 },
		{ from = { "stagger", "pushed" }, to = "stand", when = "done" },
		{ from = "thrown", to = "get_up", when = "at_rest > 0.8 and alive" },
		{ from = "get_up", to = "stand", when = "done" },
	},

	layers = { upper = { from = "spine1", over = 0.12 } },
}
