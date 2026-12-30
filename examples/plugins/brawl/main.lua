-- Men who follow graphs of movements press in on one of them, strike, and are thrown.
--
-- The graph in man.lua says how they move. This file only says who goes where, who strikes when, and
-- what a blow does.

local scene, settings = plugin.scene, plugin.settings
local sin, cos, min, max, abs, atan2, pi = math.sin, math.cos, math.min, math.max, math.abs, math.atan2, math.pi

-- How people behave towards each other is up to the engine. These are off, unless somebody wants them.
for _, name in ipairs({ "around", "knocks" }) do plugin.set_parameter("crowd." .. name, settings[name]) end
plugin.on_setting = function(name, value)
	if name == "around" or name == "knocks" then plugin.set_parameter("crowd." .. name, value) end
end

local start = scene.entry(0) or { x = 0, y = 0, z = 0, yaw = 0 }
local hero = plugin.person("man.lua", start.x, start.y, start.z, start.yaw)

-- What is kept for each of them: how many blows he still takes, when he may strike next, and since when he
-- lies on the ground.
local life, ready, down, men = { [hero] = 1e9 }, { [hero] = 0 }, {}, {}

local function around(n)
	local angle = start.yaw + n * 2.4
	local x, y = start.x - sin(angle) * 7, start.y + cos(angle) * 7
	local ground = scene.ground(x, y, start.z + 3, 8)
	return x, y, ground and ground.z or start.z, angle + pi
end

local function come(n)
	local man = plugin.person("man.lua", around(n))
	men[n], life[man], ready[man] = man, 3, 0
end
for n = 1, settings.men do come(n) end

local function wrap(angle) return (angle + pi) % (2 * pi) - pi end

-- He looks at a place, and strikes if he already does.
local function strike(who, x, y, now, pause)
	local wx, wy, _, yaw = who:place()
	local toward = atan2(wx - x, y - wy)
	who:face(toward)
	if now >= ready[who] and abs(wrap(toward - yaw)) < 0.3 and who:can("attack") then
		who:send("attack")
		ready[who] = now + pause
	end
end

-- Somebody hits somebody. The engine says who and where, and this says what comes of it: a man takes a
-- step, slides or flies, and the hero never does more than take a step.
local pushes, blows = { 0.8, 1, 0.4, 1.3 }, 0

plugin.on_hit(function(who, other, hit)
	if who ~= hero and other ~= hero then return end
	-- What lands on a staff only shakes him, and the hero fights on whatever hits him.
	local caught = hit.bone == "staff"
	local push = 0.4
	if who == hero and not caught then
		blows = blows + 1
		push = pushes[blows % #pushes + 1] * settings.push
		life[other] = life[other] - 1
		if life[other] <= 0 then other:set("alive", false) end
	end
	local flies = push > 5
	local x, y = who:place()
	local ox, oy = other:place()
	other:send("struck", {
		x = hit.x, y = hit.y, z = hit.z, dx = ox - x, dy = oy - y,
		push = push, lift = flies and push * 0.2 or 0, blow = hit.blow,
	})
	-- Both stop for a moment, longer for a heavy blow.
	local stop = flies and 0.10 or 0.05
	who:hold(stop)
	other:hold(stop)
end)

-- Everybody who is on his feet, the nearest to the hero first. Whoever does not get up any more comes back
-- after a while.
local function on_their_feet(now, x, y)
	local up = {}
	for n, man in ipairs(men) do
		local mx, my = man:place()
		if not man:state().flies then
			down[man] = nil
			up[#up + 1] = { man = man, x = mx, y = my, far = math.sqrt((mx - x) ^ 2 + (my - y) ^ 2), angle = atan2(x - mx, my - y) }
		elseif life[man] <= 0 then
			down[man] = down[man] or now
			if now - down[man] > 4 then
				man:move(around(n + now))
				man:set("alive", true)
				life[man] = 3
			end
		end
	end
	table.sort(up, function(a, b) return a.far < b.far end)
	return up
end

-- All of them run straight at the hero, and whoever is close enough strikes. The rest push from behind.
local function press(up, now, x, y)
	for _, one in ipairs(up) do
		one.man:set("speed", max(0, min(3.4, (one.far - 0.7) * 3)))
		strike(one.man, x, y, one.far < 1.7 and not hero:state().flies and now or -1, 1 + 2 * math.random())
	end
end

-- Or each one has a place of his own around the hero: the two who are nearest strike, and the others wait.
local function surround(up, now, x, y)
	for rank, one in ipairs(up) do
		local man, ring, apart = one.man, rank <= 2 and 1.65 or 3.3, rank <= 2 and 1.2 or 0.7
		-- Nobody stands where somebody else does who is nearer.
		for k = 1, rank - 1 do
			local off = wrap(one.angle - up[k].angle)
			if abs(off) < apart then one.angle = up[k].angle + (off < 0 and -apart or apart) end
		end
		local gx, gy = x - sin(one.angle) * ring - one.x, y + cos(one.angle) * ring - one.y
		local away = math.sqrt(gx * gx + gy * gy)
		man:set("speed", away > 0.25 and max(0.7, min(1.8, away)) or 0)
		if away > 0.8 then
			man:face(atan2(-gx, gy))
		else
			local near = rank <= 2 and one.far < 1.95 and not hero:state().flies
			strike(man, x, y, near and now or -1, 2.4 + 2 * math.random())
		end
	end
end

local function command(now)
	if #men < settings.men then come(#men + 1) end
	local x, y = hero:place()
	local up = on_their_feet(now, x, y);
	(settings.places and surround or press)(up, now, x, y)
	return up[1]
end

local held, look, pitch, idle = {}, start.yaw + 0.5, -0.30, 3

-- The hero as the player wants him. False if nobody has touched anything for a while.
local function play(step)
	for _, event in ipairs(step.events) do
		if event.key == "mouse" then
			look, pitch = look - event.x * 0.0022, max(-1.2, min(0.2, pitch - event.y * 0.0022))
		else
			held[event.key], idle = event.down, 0
		end
	end
	idle = idle + step.length
	local right, ahead = (held.d and 1 or 0) - (held.a and 1 or 0), (held.w and 1 or 0) - (held.s and 1 or 0)
	local goes = right ~= 0 or ahead ~= 0
	if goes then hero:face(look + atan2(-right, ahead)) end
	hero:set("speed", goes and (held.left_shift and 1.4 or 3.6) or 0)
	if held.mouse_left and not goes then hero:face(look) end
	if held.mouse_left and step.time >= ready[hero] and hero:can("attack") then
		hero:send("attack")
		ready[hero] = step.time + 0.9
	end
	return idle < 3
end

plugin.on_step(function(step)
	local playing = play(step)
	local nearest = command(step.time)
	if not playing then
		-- He fights by himself: up to whoever is nearest, and strikes.
		look = look + 0.15 * step.length
		hero:set("speed", nearest and nearest.far > 1.8 and nearest.far < 4 and 1.4 or 0)
		if nearest then strike(hero, nearest.x, nearest.y, nearest.far < 2 and step.time or -1, 1.1) end
	end
	local x, y, z = hero:place()
	-- Farther away and higher up if there are many.
	local far, down = 3.6 + 0.08 * settings.men, pitch - 0.006 * settings.men
	local back, above = far * cos(down), 1.3 - far * sin(down)
	plugin.set_view({ x = x + sin(look) * back, y = y - cos(look) * back, z = z + above, yaw = look, pitch = down, fov = math.rad(55) })
end)

-- A ring on the ground shows which of them is the hero.
local marks, corners = plugin.shapes(), {}
plugin.on_frame(function()
	local x, y, z = hero:place()
	local count = 0
	for i = 0, 31 do
		local a, b = i * pi / 16, (i + 1) * pi / 16
		for _, c in ipairs({ { a, 0.55 }, { b, 0.55 }, { b, 0.63 }, { a, 0.55 }, { b, 0.63 }, { a, 0.63 } }) do
			for _, value in ipairs({ x + cos(c[1]) * c[2], y + sin(c[1]) * c[2], z + 0.02, 0.95, 0.75, 0.25, 0.8 }) do
				count = count + 1
				corners[count] = value
			end
		end
	end
	marks:triangles(corners, { blend = "mark", reach = 0.4 })
end)
