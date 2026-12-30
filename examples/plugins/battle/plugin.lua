return {
	id = "battle", version = "1.0",
	name = { zh = "自定义战斗", en = "Custom battle" },
	description = {
		zh = "用 Native 自己的脚本开一场自定义战斗。W A S D 走或骑马，鼠标转视角，左键打，右键挡。要和 --campaign 一起用。",
		en = "Begins a custom battle with the scripts of Native. Walk or ride with W A S D, look with the mouse, strike with the left button and block with the right one. Use it with --campaign.",
	},
	settings = {
		own = { order = 1, name = { zh = "我方人数", en = "Own men" }, default = 25, min = 1, max = 100, step = 1 },
		enemies = { order = 2, name = { zh = "敌方人数", en = "Enemies" }, default = 25, min = 1, max = 100, step = 1 },
		archers = { order = 3, name = { zh = "弓箭手占百分之几", en = "Archers in hundredths" }, default = 30, min = 0, max = 100, step = 5 },
		cavalry = { order = 4, name = { zh = "骑兵占百分之几", en = "Cavalry in hundredths" }, default = 20, min = 0, max = 100, step = 5 },
	},
}
