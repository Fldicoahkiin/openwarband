-- Runs the action mod inside the engine. Its folders `core`, `show`, `tests` and `tools` lie beside
-- this file, unchanged.

local rig = require("core.rig")
local control = require("core.control")
local ffi = require("ffi")

local names = { w = "forward", s = "back", a = "left", d = "right", space = "jump", mouse_left = "light", mouse_right = "heavy" }

-- A body with a stick for every bone, in the axes that the mod gives its bones.
local model = { bones = {}, parts = {} }
for i, bone in ipairs(rig.bones) do
	model.bones[i] = { name = bone.name, at = bone.head }
	local a, b = bone.head, bone.tail
	model.parts[i] = { bone = i, two_sided = true, corners = {
		a[1] - 0.02, a[2], a[3], 0, -1, 0, 0.5, 0.5, 0.5, a[1] + 0.02, a[2], a[3], 0, -1, 0, 0.5, 0.5, 0.5, b[1], b[2], b[3], 0, -1, 0, 0.9, 0.5, 0.2,
	} }
end

local values = ffi.new("double[?]", #rig.bones * 10)

local function show(body, bones, cut, x)
	for i = 1, #rig.bones do
		local b, o = bones[i], (i - 1) * 10
		local size = b[8] or 1
		values[o], values[o + 1], values[o + 2] = b[5] + (x or 0), b[6], b[7]
		values[o + 3], values[o + 4], values[o + 5], values[o + 6] = b[1], b[2], b[3], b[4]
		values[o + 7], values[o + 8], values[o + 9] = size, size, size
	end
	body:pose(values, cut)
end

local function told(events)
	local list = {}
	for _, event in ipairs(events) do
		if names[event.key] then list[#list + 1] = { key = names[event.key], down = event.down, at = event.at } end
	end
	return list
end

-- The ground and the walls of the engine, as the mod asks for them.
local function world()
	local scene = plugin.scene
	return {
		targets = {},
		floor = function(_, x, y, z)
			local ground = scene.ground(x, y, z + 0.6, 1000)
			return ground and ground.z or z - 1000
		end,
		clip = function(_, x, y, z, dx, dy)
			local hit = scene.sweep(x, y, z + 0.5, 0.35, 1.3, dx, dy, 0)
			if not hit then return dx, dy end
			local fx, fy = dx * hit.share, dy * hit.share
			local rx, ry = dx - fx, dy - fy
			local n = math.sqrt(hit.nx * hit.nx + hit.ny * hit.ny)
			if n < 1e-6 then return fx, fy end
			local nx, ny = hit.nx / n, hit.ny / n
			local into = math.min(0, rx * nx + ry * ny)
			rx, ry = rx - nx * into, ry - ny * into
			local again = scene.sweep(x + fx, y + fy, z + 0.5, 0.35, 1.3, rx, ry, 0)
			local share = again and again.share or 1
			return fx + rx * share, fy + ry * share
		end,
	}
end

local mode = plugin.settings.mode
if mode == "tests" then
	-- Every play of the mod's own tests, one after the other. The tests run once here, only to be asked
	-- what they press.
	local harness = require("tests.harness")
	local control_play = harness.play
	local plays = {}
	function harness.play(options)
		local script = {}
		for i, e in ipairs(options.script) do script[i] = { at = e.at, key = e.key, down = e.down } end
		table.sort(script, function(a, b) return a.at < b.at end)
		-- The tests go through some of their tables with `pairs`, so they come in another order every time.
		local place = options.world or harness.worlds.flat()
		local about = { options.seconds, options.x or 0, options.y or 0, options.yaw or 0, #place.targets }
		for y = -4, 4 do about[#about + 1] = place:floor(0, y, 0) about[#about + 1] = place:floor(0, y, 1000) about[#about + 1] = select(2, place:clip(0, y, 0, 0, 9)) end
		for _, t in ipairs(place.targets) do about[#about + 1] = t.x about[#about + 1] = t.y end
		for _, e in ipairs(script) do about[#about + 1] = e.at about[#about + 1] = e.key .. tostring(e.down) end
		for i = 0, 9 do about[#about + 1] = type(options.camera) == "function" and options.camera(i * 0.2) or 0 end
		for i, v in ipairs(about) do about[i] = type(v) == "number" and ("%.17g"):format(v) or v end
		plays[#plays + 1] = { script = script, seconds = options.seconds, world = place, x = options.x, y = options.y, yaw = options.yaw, camera = options.camera, about = table.concat(about, " ") }
		return control_play(options)
	end
	local T = {}
	function T.test(_, body) local ok, why = pcall(body) if not ok then plugin.log("tests: %s", type(why) == "table" and why.message or why) end end
	function T.ok(value) assert(value) end
	function T.equal(a, b) assert(a == b) end
	function T.near(a, b, off) assert(math.abs(a - b) <= off) end
	function T.clean(watch) assert(not watch.faults[1]) end
	function T.note() end
	require("tests.combos")(T)
	require("tests.rules")(T)

	table.sort(plays, function(a, b) return a.about < b.about end)
	require("core.solve").hands = true
	local keys = {}
	for key, name in pairs(names) do keys[name] = key end
	local first = 0
	for _, play in ipairs(plays) do
		play.first = first
		first = first + math.ceil(play.seconds * 60) + 1
		for _, e in ipairs(play.script) do
			if e.at < play.seconds then plugin.log("event\t%d\t%.17g\t%s\t%s", play.first, e.at, keys[e.key], tostring(e.down)) end
		end
	end
	plugin.log("steps\t%d\t%d", first, #plays)

	local body = plugin.body(model)
	local index, hero, play = 0, nil, nil
	plugin.on_step(function(step)
		local cut = false
		while plays[index + 1] and step.number > plays[index + 1].first do
			index, cut = index + 1, true
			play = plays[index]
			local place = play.world
			for _, target in ipairs(place.targets) do target.alive = true end
			hero = control.new(place, play.x or 0, play.y or 0, play.yaw or 0)
		end
		if not hero then return end
		local at = (step.number - play.first - 1) * control.dt
		local camera = type(play.camera) == "function" and play.camera(at) or play.camera or 0
		show(body, hero:step(told(step.events), camera), cut)
	end)
elseif mode == "square" then
	-- A session on the mod's square, with everything that it draws.
	local cloth, matter, lens = require("show.cloth"), require("show.matter"), require("show.lens")
	local plaza = require("show.plaza").new()
	local session = require("tools.sessions")[plugin.settings.session]
	local corners, mesh = {}, plaza.mesh
	for i = 0, #mesh / 9 - 1 do
		local n = #corners
		corners[n + 1], corners[n + 2], corners[n + 3] = mesh[i * 9 + 1], mesh[i * 9 + 2], mesh[i * 9 + 3]
	end
	plugin.scene.add_shape(corners, "stone")
	plugin.log("triangles\t%d", #corners / 9)
	local ground = plugin.body({ bones = { { name = "square" } }, parts = { { corners = mesh, roughness = 0.92 } } })
	local keys = {}
	for key, name in pairs(names) do keys[name] = key end
	session.play(function(key, at, time)
		plugin.log("event\t0\t%.17g\t%s\ttrue", at, keys[key])
		plugin.log("event\t0\t%.17g\t%s\tfalse", at + (time or 0.06), keys[key])
	end)
	plugin.log("steps\t%d\t1", session.seconds * 60)

	local place = world()
	for i, t in ipairs(session.targets or {}) do place.targets[i] = { x = t[1], y = t[2], z = 0, alive = true } end
	local start = session.start
	local hero = control.new(place, start[1], start[2], start[3])
	local coat, black = cloth.new(), matter.new()
	local body, shapes = plugin.body(model), plugin.shapes()
	local clock = 0
	plugin.on_step(function(step)
		if step.number == 1 then ground:pose({ 0, 0, 0, 0, 0, 0, 1, 1, 1, 1 }) end
		hero:step(told(step.events), 0)
		coat:step(step.length, hero.bones, place:floor(hero.x, hero.y, hero.z), hero.fx.body and 1 or 0)
		black:step(step.length, hero, hero.bones)
		show(body, hero.bones)
		clock = step.time
	end)
	plugin.on_frame(function()
		local shot = session.shot(clock, hero)
		local a = math.rad(shot.angle)
		local look = { hero.x, hero.y, hero.z + shot.high }
		local eye = { look[1] + math.sin(a) * shot.far, look[2] + math.cos(a) * shot.far, math.max(0.22, look[3] + shot.rise) }
		local view = lens.view(eye, look)
		local f = view.forward
		plugin.set_view({ x = eye[1], y = eye[2], z = eye[3], yaw = math.atan2(-f[1], f[2]), pitch = math.asin(f[3]), fov = math.rad(shot.fov or 34) })
		local marks, glow, dark = {}, {}, {}
		for _, batch in ipairs(black:batches()) do
			if batch.points then
				lens.ribbon(batch.points, eye, batch.additive and glow or dark)
			else
				local to = batch.mark and marks or dark
				for _, v in ipairs(batch.vertices) do to[#to + 1] = v end
			end
		end
		shapes:triangles(marks, { blend = "mark" })
		shapes:triangles(lens.puffs(black:puffs(), view, { 0.62, 0.55, 0.46 }, {}))
		shapes:triangles(glow, { blend = "add" })
		shapes:triangles(dark)
	end)
elseif mode == "questions" then
	-- Two hundred questions in every step, among all the triangles of the mod's square: as a figure
	-- asks for them, close to the ground and to walls.
	local corners, mesh = {}, require("show.plaza").new().mesh
	for i = 0, #mesh / 9 - 1 do
		local n = #corners
		corners[n + 1], corners[n + 2], corners[n + 3] = mesh[i * 9 + 1], mesh[i * 9 + 2], mesh[i * 9 + 3]
	end
	local scene = plugin.scene
	scene.add_shape(corners, "stone")
	plugin.log("triangles\t%d", #corners / 9)
	local met = 0
	plugin.on_step(function(step)
		for _ = 1, 40 do
			local x, y = math.random() * 44 - 22, math.random() * 44 - 22
			local a = math.random() * 2 * math.pi
			local dx, dy = math.cos(a), math.sin(a)
			local ground = scene.ground(x, y, 1, 3)
			scene.ground(x + dx * 0.3, y + dy * 0.3, 1, 3)
			local z = ground and ground.z or 0
			if scene.sweep(x, y, z + 0.5, 0.35, 1.3, dx * 0.83, dy * 0.83, 0) then met = met + 1 end
			scene.sweep(x, y, z + 1.4, 0.2, 0.4, -dx * 5, -dy * 5, 1.2)
			scene.ray(x, y, z + 1.6, dx, dy, 0.1, 60)
		end
		if step.number == 600 then plugin.log("met\t%d", met) end
	end)
else
	-- Many heroes, to see how long they take.
	local cloth = require("show.cloth")
	local flat = { targets = {}, floor = function() return 0 end, clip = function(_, _, _, _, dx, dy) return dx, dy end }
	local heroes = {}
	for i = 1, plugin.settings.bodies do heroes[i] = { hero = control.new(flat, 0, 0, 0), coat = cloth.new(), body = plugin.body(model) } end
	local first = heroes[1]
	plugin.on_step(function(step)
		local n = step.number
		-- Always the same presses: run, jump, hit, turn.
		local events = {}
		if n % 240 == 10 then events[1] = { key = "forward", down = true, at = 0 } end
		if n % 240 == 60 then events[1] = { key = "jump", down = true, at = 0 } end
		if n % 240 == 64 then events[1] = { key = "jump", down = false, at = 0 } end
		if n % 240 == 130 then events[1] = { key = "forward", down = false, at = 0 } end
		if n % 240 == 150 or n % 240 == 180 then events[1] = { key = "light", down = true, at = 0 } end
		if n % 240 == 154 or n % 240 == 184 then events[1] = { key = "light", down = false, at = 0 } end
		first.hero:step(events, 0)
		first.coat:step(step.length, first.hero.bones, 0, 0)
		for i = 1, #heroes do show(heroes[i].body, first.hero.bones, false, i) end
	end)
end
