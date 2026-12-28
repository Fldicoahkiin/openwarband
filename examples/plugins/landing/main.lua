-- A block falls from a height. What the landing looks and sounds like is in effects/landing.lua.

local scene, settings = plugin.scene, plugin.settings
local spots = { flat = { 0.5, -2 }, stairs = { 8.75, 8.9 }, slope = { 5.5, 7 }, edge = { 9.75, 12 } }

-- Reads the file now, so that the first landing is not late.
plugin.effect("effects/landing")

-- Six sides of two triangles, with a place, a normal and a colour for each corner.
local corners = {}
for axis = 0, 2 do
	for side = -1, 1, 2 do
		for _, uv in ipairs({ { -1, -1 }, { 1, -1 }, { 1, 1 }, { -1, -1 }, { 1, 1 }, { -1, 1 } }) do
			local at, normal = {}, { 0, 0, 0 }
			normal[axis + 1] = side
			at[axis + 1], at[(axis + 1) % 3 + 1], at[(axis + 2) % 3 + 1] = side * 0.2, uv[1] * side * 0.2, uv[2] * 0.2
			for _, list in ipairs({ at, normal, { 0.42, 0.40, 0.38 } }) do
				for k = 1, 3 do corners[#corners + 1] = list[k] end
			end
		end
	end
end
local block = plugin.body({ bones = { { name = "block", at = { 0, 0, 0 } } }, parts = { { bone = "block", corners = corners } } })

local x, y, z, speed, falls = 0, 0, 0, 0, false

local function lift()
	-- In a place of the game it falls where people start.
	local entry = scene.entry(0)
	x, y = unpack(entry and { entry.x, entry.y } or spots[settings.ground])
	z, speed, falls = scene.ground(x, y, entry and entry.z + 1 or 100, 200).z + settings.drop, 0, true
	-- From the south, and a little above.
	local ground = z - settings.drop
	plugin.set_view({ x = x - 1.0, y = y - 4.0, z = ground + 2.4, yaw = -0.24, pitch = -0.52, fov = math.rad(50) })
end

plugin.on_step(function(step)
	local new = step.number == 30
	for _, event in ipairs(step.events) do new = new or event.key == "e" and event.down end
	if new then lift() end
	if falls then
		speed = speed + 9.8 * step.length
		local ground = scene.ground(x, y, z, speed * step.length + 0.01)
		z = z - speed * step.length
		if ground and z <= ground.z then
			z, falls = ground.z, false
			plugin.effect("effects/landing", { at = { x, y, z }, up = { ground.nx, ground.ny, ground.nz }, drop = settings.drop, seed = settings.seed })
		end
	end
	block:pose({ x, y, z + 0.2, 0, 0, 0, 1, 1, 1, 1 }, new or step.number == 1)
end)
