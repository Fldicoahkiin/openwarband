return {
	id = "brawl", version = "1.0",
	name = { zh = "混战", en = "Brawl" },
	description = {
		zh = "几个拿棍的人朝你走来。W A S D 走，鼠标左键打，鼠标转视角。几秒钟不动，他就自己打。",
		en = "Men with staffs come at you. Walk with W A S D, strike with the left button, look with the mouse. If you do nothing for some seconds, he fights by himself.",
	},
	settings = {
		men = { order = 1, name = { zh = "几个人", en = "Men" }, default = 5, min = 1, max = 20, step = 1 },
		places = { order = 3, name = { zh = "各站各的位置", en = "Each has a place" }, default = false },
		around = { order = 4, name = { zh = "互相绕开", en = "Go around each other" }, default = false },
		knocks = { order = 5, name = { zh = "被打飞的人撞倒别人", en = "Those who fly knock over others" }, default = false },
		push = { order = 2, name = { zh = "推多远（米）", en = "Push in metres" }, default = 7, min = 1, max = 20, step = 1 },
	},
}
