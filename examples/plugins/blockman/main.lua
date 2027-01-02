-- A man of six blocks who walks and jumps: W A S D, space and the mouse. He is as wide and as fast as
-- the people of the original, and jumps as high, see docs/measurements.md.

local wide, tall, jump, gravity = 0.3, 1.75, 4.5, 9.8 -- how near he gets to a wall, and how low a beam can be
-- He begins at 1 / 1.2 of his speed, gets faster from the third second on, and could stop 2.1 times in a second.
local brisk, faster, quick = 0.833, 0.167, 2.1

local coats = { blue = { 0.20, 0.45, 0.70 }, red = { 0.70, 0.16, 0.12 }, green = { 0.18, 0.50, 0.22 } }
local sin, cos, sqrt, max, min = math.sin, math.cos, math.sqrt, math.max, math.min

-- name, where the bone starts, the two corners of the block, colour
local blocks = {
	{ "body", { 0, 0, 1.15 }, { -0.25, -0.13, 0.80 }, { 0.25, 0.13, 1.45 }, coats[plugin.settings.coat] },
	{ "head", { 0, 0, 1.45 }, { -0.16, -0.16, 1.48 }, { 0.16, 0.16, 1.80 }, { 0.90, 0.72, 0.58 } },
	{ "right arm", { 0.33, 0, 1.40 }, { 0.26, -0.08, 0.80 }, { 0.41, 0.08, 1.45 }, { 0.90, 0.72, 0.58 } },
	{ "left arm", { -0.33, 0, 1.40 }, { -0.41, -0.08, 0.80 }, { -0.26, 0.08, 1.45 }, { 0.90, 0.72, 0.58 } },
	{ "right leg", { 0.13, 0, 0.80 }, { 0.02, -0.1, 0 }, { 0.24, 0.1, 0.80 }, { 0.25, 0.25, 0.32 } },
	{ "left leg", { -0.13, 0, 0.80 }, { -0.24, -0.1, 0 }, { -0.02, 0.1, 0.80 }, { 0.25, 0.25, 0.32 } },
}

-- Three corners for a triangle, nine numbers for a corner: place, normal, colour.
local function block(low, high, colour)
	local list = {}
	local function side(axis, towards)
		local u, v = axis % 3 + 1, (axis + 1) % 3 + 1
		local ring = { { low, low }, { high, low }, { high, high }, { low, low }, { high, high }, { low, high } }
		for i = 1, 6 do
			local corner, pair = {}, ring[towards > 0 and i or 7 - i]
			corner[axis], corner[u], corner[v] = (towards > 0 and high or low)[axis], pair[1][u], pair[2][v]
			local normal = { 0, 0, 0 }
			normal[axis] = towards
			for _, part in ipairs({ corner, normal, colour }) do
				for k = 1, 3 do list[#list + 1] = part[k] end
			end
		end
	end
	for axis = 1, 3 do side(axis, 1) side(axis, -1) end
	return list
end

local function man()
	local model = { bones = {}, parts = {} }
	for i, b in ipairs(blocks) do
		model.bones[i] = { name = b[1], at = b[2] }
		model.parts[i] = { bone = b[1], corners = block(b[3], b[4], b[5]) }
	end
	return plugin.body(model)
end
local body, scene = man(), plugin.scene

local start = scene.entry(0) or { x = 0, y = 0, z = 0, yaw = 0 }
local x, y, z, yaw = start.x, start.y, start.z, start.yaw
local vx, vy, vz, stands, walks, stride, held, values = 0, 0, 0, true, 0, 0, {}, {}

plugin.on_step(function(step)
	local dt = step.length
	for _, event in ipairs(step.events) do
		held[event.key] = event.down
		if event.key == "space" and event.down and stands then vz, stands = jump, false end
	end
	-- Ahead is where the camera looks.
	local right, ahead = (held.d and 1 or 0) - (held.a and 1 or 0), (held.w and 1 or 0) - (held.s and 1 or 0)
	local look, long = plugin.view().yaw, max(1, sqrt(right * right + ahead * ahead))
	walks = (right ~= 0 or ahead ~= 0) and walks + dt or 0
	local share = min(1, brisk + faster * max(0, walks - 2))
	local speed = plugin.settings.speed * share / long
	local wx, wy = (cos(look) * right - sin(look) * ahead) * speed, (sin(look) * right + cos(look) * ahead) * speed
	local change = sqrt((wx - vx) ^ 2 + (wy - vy) ^ 2)
	local part = change > 0 and min(1, plugin.settings.speed * quick * dt / change) or 0
	vx, vy = vx + (wx - vx) * part, vy + (wy - vy) * part
	local rise = stands and 0 or (vz - gravity * dt / 2) * dt
	vz = stands and vz or vz - gravity * dt
	local at = scene.walk(x, y, z, wide, tall, vx * dt, vy * dt, rise)
	x, y, z, stands = at.x, at.y, at.z, at.ground ~= nil
	if stands then vz = 0 end

	local pace = sqrt(vx * vx + vy * vy)
	if pace > 0.5 then
		local turn = (math.atan2(-vx, vy) - yaw + math.pi) % (2 * math.pi) - math.pi
		yaw = yaw + turn * min(1, dt * 10)
	end
	stride = stride + pace * dt * 2.6
	local swing = stands and sin(stride) * min(1, pace / 4) * 0.8 or 0.5
	for i, b in ipairs(blocks) do
		local at, s = b[2], (i == 3 or i == 6) and swing or (i == 4 or i == 5) and -swing or 0
		local place = { x + cos(yaw) * at[1], y + sin(yaw) * at[1], z + at[3] }
		-- First the swing around X, then the turn around Z.
		local a, h, c, d = sin(s / 2), sin(yaw / 2), cos(yaw / 2), cos(s / 2)
		for k, v in ipairs({ place[1], place[2], place[3], c * a, h * a, h * d, c * d, 1, 1, 1 }) do values[(i - 1) * 10 + k] = v end
	end
	body:pose(values, step.number == 1)
end)

-- Another coat is another model, and so another table.
function plugin.on_setting(key, value)
	if key ~= "coat" then return end
	blocks[1][5] = coats[value]
	body:remove()
	body = man()
	if values[1] then body:pose(values, true) end
end
