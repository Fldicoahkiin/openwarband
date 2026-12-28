return {
	id = "blockman", version = "1.0",
	name = { zh = "方块人", en = "Block man" },
	description = { zh = "用 W A S D 走，空格跳，鼠标转视角。", en = "Walk with W A S D, jump with space, look with the mouse." },
	settings = {
		speed = { order = 1, name = { zh = "速度", en = "Speed" }, default = 3.4, min = 1, max = 15, step = 0.1 },
		coat = { order = 2, name = { zh = "上衣", en = "Coat" }, default = "blue", choices = { "blue", "red", "green" } },
	},
}
