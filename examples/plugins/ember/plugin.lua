return {
	id = "ember", version = "1.0",
	name = { zh = "余烬", en = "Ember" },
	description = {
		zh = "按住 E，黑色的石头鼓起来，裂缝里透出火光；松开就平静下来。",
		en = "Hold E: a black boulder swells, and fire shows in its cracks. Let go, and it calms down.",
	},
	settings = {
		swell = { order = 1, name = { zh = "鼓起多少（米）", en = "Swells by (metres)" }, default = 0.05, min = 0, max = 0.15, step = 0.01 },
		stones = { order = 2, name = { zh = "几块石头", en = "Boulders" }, default = 2, min = 1, max = 40, step = 1 },
	},
}
