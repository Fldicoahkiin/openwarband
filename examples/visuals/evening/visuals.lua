return {
	name = { en = "Evening", zh = "傍晚" },
	about = { en = "Warm light and dark corners, as an example", zh = "暖色的光和变暗的四角，用来做例子" },
	images = {
		small = { format = "rgba16float", size = 1 / 4 },
	},
	effects = {
		{
			file = "steps/evening.wgsl",
			title = { en = "Evening light", zh = "傍晚的光" },
			steps = {
				{ run = "shrink", before = "picture", writes = { "small" } },
				{ run = "warm", before = "picture", writes = { "color" } },
			},
		},
	},
	presets = { "clear", "hazy" },
}
