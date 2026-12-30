return {
	id = "brawl", version = "1.0",
	name = { zh = "混战", en = "Brawl" },
	description = {
		zh = "几个拿棍的人朝你走来。W A S D 走，鼠标左键打，鼠标转视角。几秒钟不动，他就自己打。",
		en = "Men with staffs come at you. Walk with W A S D, strike with the left button, look with the mouse. If you do nothing for some seconds, he fights by himself.",
	},
	settings = {
		men = { order = 1, name = { zh = "几个人", en = "Men" }, default = 5, min = 1, max = 20, step = 1 },
		push = { order = 2, name = { zh = "推多远（米）", en = "Push in metres" }, default = 7, min = 1, max = 20, step = 1 },
	},
}
