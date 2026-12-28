return {
	id = "landing", version = "1.0",
	name = { zh = "高处落地", en = "Landing" },
	description = { zh = "按 E，石块从高处落下，地面显出它有多高。", en = "Press E: a block falls, and the ground shows from how high." },
	settings = {
		drop = { order = 1, name = { zh = "高度", en = "Height" }, default = 40, min = 0.5, max = 250, step = 0.5 },
		ground = { order = 2, name = { zh = "落在哪里", en = "Where it falls" }, default = "flat", choices = { "flat", "stairs", "slope", "edge" },
			labels = { { zh = "平地", en = "Flat ground" }, { zh = "台阶", en = "Stairs" }, { zh = "斜坡", en = "A slope" }, { zh = "平台边缘", en = "The edge of a platform" } } },
		seed = { order = 3, name = { zh = "随机种子", en = "Seed" }, default = 7, min = 0, max = 1000, step = 1 },
	},
}
