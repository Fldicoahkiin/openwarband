-- Boulders on plinths. While E is held they are wound up; what that looks like is in surfaces/ember.wgsl.

local sin, cos, pi, max, min = math.sin, math.cos, math.pi, math.max, math.min
local scene, settings = plugin.scene, plugin.settings

-- A corner of a triangle: a place, a normal and a colour.
local function corner(list, x, y, z, nx, ny, nz, c)
	for _, v in ipairs({ x, y, z, nx, ny, nz, c, c, c }) do list[#list + 1] = v end
end

-- A ball, from fine triangles so that it can swell.
local ball, ACROSS, DOWN, SIZE = {}, 96, 48, 0.45
local function on_ball(i, k)
	local around, up = 2 * pi * i / ACROSS, pi * (k / DOWN - 0.5)
	local x, y, z = cos(around) * cos(up), sin(around) * cos(up), sin(up)
	corner(ball, x * SIZE, y * SIZE, z * SIZE, x, y, z, 1)
end
for i = 0, ACROSS - 1 do
	for k = 0, DOWN - 1 do
		on_ball(i, k) on_ball(i + 1, k) on_ball(i + 1, k + 1)
		on_ball(i, k) on_ball(i + 1, k + 1) on_ball(i, k + 1)
	end
end

-- A plinth of eight sides.
local plinth, HIGH, WIDE = {}, 0.7, 0.32
for i = 0, 7 do
	local a, b = pi / 4 * i, pi / 4 * (i + 1)
	local ax, ay, bx, by, nx, ny = cos(a) * WIDE, sin(a) * WIDE, cos(b) * WIDE, sin(b) * WIDE, cos((a + b) / 2), sin((a + b) / 2)
	for _, p in ipairs({ { ax, ay, 0 }, { bx, by, 0 }, { bx, by, HIGH }, { ax, ay, 0 }, { bx, by, HIGH }, { ax, ay, HIGH } }) do
		corner(plinth, p[1], p[2], p[3], nx, ny, 0, 1)
	end
	corner(plinth, 0, 0, HIGH, 0, 0, 1, 1) corner(plinth, ax, ay, HIGH, 0, 0, 1, 1) corner(plinth, bx, by, HIGH, 0, 0, 1, 1)
end

local model = {
	bones = { { name = "plinth" }, { name = "stone" } },
	parts = {
		{ bone = "plinth", material = "granite", corners = plinth, color = { 0.30, 0.28, 0.25 }, roughness = 0.9 },
		{ bone = "stone", material = "stone", corners = ball, color = { 0.035, 0.032, 0.03 }, roughness = 0.55 },
	},
}

local start = scene.entry(0) or { x = 0, y = 0, z = 1, yaw = 0 }
local stones = {}
for n = 1, settings.stones do
	-- Rows of eight, ahead of where people start.
	local right, ahead = ((n - 1) % 8 - (min(settings.stones, 8) - 1) / 2) * 1.5, 3.2 + math.floor((n - 1) / 8) * 1.5
	local x = start.x + cos(start.yaw) * right - sin(start.yaw) * ahead
	local y = start.y + sin(start.yaw) * right + cos(start.yaw) * ahead
	local ground = scene.ground(x, y, start.z + 5, 20)
	local body = plugin.body(model)
	body:set_surface("surfaces/ember", "stone")
	body:set("swell", settings.swell)
	stones[n] = { body = body, x = x, y = y, z = ground and ground.z or 0, charge = 0 }
end

local first = stones[1]
plugin.set_view({ x = start.x, y = start.y, z = first.z + 1.5, yaw = start.yaw, pitch = -0.13, fov = math.rad(50) })

local held = false
plugin.on_step(function(step)
	for _, event in ipairs(step.events) do
		if event.key == "e" then held = event.down end
	end
	for n, stone in ipairs(stones) do
		-- The first one waits for the key. The others breathe by themselves, each in its own time.
		local wanted = n == 1 and (held and 1 or 0) or max(0, sin(step.time * 1.3 + n * 2.4))
		local change = wanted - stone.charge
		-- Up in a second, and down in a tenth of one.
		stone.charge = stone.charge + max(-step.length / 0.1, min(step.length, change))
		stone.body:set("charge", stone.charge)
		local half = step.time * 0.25 + n
		stone.body:pose({
			stone.x, stone.y, stone.z, 0, 0, 0, 1, 1, 1, 1,
			stone.x, stone.y, stone.z + HIGH + SIZE - 0.04, 0, 0, sin(half), cos(half), 1, 1, 1,
		})
	end
end)
