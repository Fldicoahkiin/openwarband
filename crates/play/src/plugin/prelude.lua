-- What stands between a plugin and the engine: the globals of each plugin, its files, the checks of
-- what it passes on, and what happens to its errors.
--
-- `raw` holds the functions of functions.rs, `wrappers` the text that registry.rs makes for each
-- function of the list. No plugin ever sees either.
local raw, wrappers, language = ...

-- A text for people, in English or in Chinese. What follows goes into it like into `string.format`.
local function say(en, zh, ...)
	local text = language == "zh" and zh or en
	if select("#", ...) == 0 then return text end
	return text:format(...)
end

local ffi = require("ffi")
local type, tostring, tonumber, pairs, ipairs, next, select = type, tostring, tonumber, pairs, ipairs, next, select
local error, pcall, xpcall, load, setmetatable, getfenv = error, pcall, xpcall, load, setmetatable, getfenv
local rawget, rawset, unpack = rawget, rawset, unpack
local coroutine = { create = coroutine.create, resume = coroutine.resume, yield = coroutine.yield, all = coroutine }
local floor, getinfo, traceback = math.floor, debug.getinfo, debug.traceback
local format, gsub, find, match, sub, byte, rep = string.format, string.gsub, string.find, string.match, string.sub, string.byte, string.rep
local concat, sort = table.concat, table.sort

local host = {}
-- By the id of a plugin: what is loaded, and what goes into saved games.
local running, saved = {}, {}
-- From the globals of a plugin to its life: a table with its `owner` and whether it is `stopped`. That
-- leads nowhere else. If it led back to the globals, no plugin would ever be cleared away.
local life_of = setmetatable({}, { __mode = "k" })

-- What the compiler does ----------------------------------------------------------------------------------

-- LuaJIT keeps 1,000 pieces of compiled code in 2 MB. When either is full it throws all of them away
-- and starts again, in the middle of the play. All plugins share the room.
require("jit.opt").start("maxtrace=20000", "maxmcode=65536")

local jit_util = require("jit.util")
local compiled, given_up, thrown_away, gave_up_at = 0, 0, 0, nil

jit.attach(function(what, _, at, pc)
	if what == "stop" then
		compiled = compiled + 1
	elseif what == "abort" then
		given_up = given_up + 1
		local ok, info = pcall(jit_util.funcinfo, at, pc)
		gave_up_at = ok and info.loc or gave_up_at
	elseif what == "flush" then
		thrown_away = thrown_away + 1
	end
end, "trace")

-- Since the last call: pieces of code that were compiled, attempts that were given up, times that all
-- compiled code was thrown away, and where the last attempt was given up.
function host.compiler()
	local a, b, c, d = compiled, given_up, thrown_away, gave_up_at
	compiled, given_up, thrown_away, gave_up_at = 0, 0, 0, nil
	return a, b, c, d
end

-- How many pieces of compiled code there are, and their bytes.
function host.code()
	local count, bytes = 0, 0
	for i = 1, 20000 do
		local code = jit_util.tracemc(i)
		if code then count, bytes = count + 1, bytes + #code end
	end
	return count, bytes
end

-- Numbers ------------------------------------------------------------------------------------------------

-- A value in the words of an error.
local function shown(value)
	if type(value) == "string" then return say("the text %q", "文字 %q", #value > 40 and sub(value, 1, 40) .. "…" or value) end
	if type(value) == "table" then return say("a table", "一张表") end
	if type(value) == "function" then return say("a function", "一个函数") end
	-- Of what has no other name, no address either.
	if type(value) == "userdata" or type(value) == "thread" then return type(value) end
	return tostring(value)
end

-- Arrays of `ffi` as plugins get them. LuaJIT's own would let a wrong index write anywhere, and it finds
-- the fields of a structure before it asks whoever guards it. So what a plugin holds is a structure with
-- nothing in it. All about the array is here: its numbers `at`, their `count` and `bytes`, and the `name`
-- of their type. Nothing of this gets to a plugin, and nothing that a plugin says is taken for it.
local kept = setmetatable({}, { __mode = "k" })
local element = { float = "float", double = "double", int8_t = "int8_t", uint8_t = "uint8_t", int16_t = "int16_t", uint16_t = "uint16_t", int32_t = "int32_t", uint32_t = "uint32_t", int = "int32_t", ["unsigned char"] = "uint8_t" }

local function no_element(array, i)
	error(say("there is no element %s; the array has %d, counted from 0", "没有第 %s 个；这个数组有 %d 个，从 0 数起", shown(i), array.count), 3)
end

local handle = ffi.metatype("struct { }", {
	__index = function(self, i)
		local array = kept[self]
		if type(i) == "number" and i >= 0 and i < array.count then return array.at[i] end
		no_element(array, i)
	end,
	__newindex = function(self, i, value)
		local array = kept[self]
		if type(i) == "number" and i >= 0 and i < array.count then array.at[i] = value return end
		no_element(array, i)
	end,
	__tostring = function(self) return format("%s[%d]", kept[self].name, kept[self].count) end,
	__metatable = false,
})

-- What `ffi.typeof` has given away, with the name and the count that it stands for. Plugins can write into
-- the tables that they have, so it is not kept there: a name goes into a declaration in C.
local declared = setmetatable({}, { __mode = "k" })

local most_elements = 2 ^ 26

local function parse_type(text)
	local known = type(text) == "table" and declared[text]
	if known then return known.name, known.count end
	local name, count = match(tostring(text), "^%s*([%w_ ]-)%s*%[%s*(%??%d*)%s*%]%s*$")
	name = name and element[name]
	if not name or count == "" then
		error(say('only arrays of numbers are there, such as "float[?]", not %s', '只有数字的数组，例如 "float[?]"，没有%s', shown(text)), 3)
	end
	count = count ~= "?" and tonumber(count) or nil
	if count and count > most_elements then error(say("an array has at most %d elements", "数组最多有 %d 个", most_elements), 3) end
	return name, count
end

local function new_array(name, count, first, ...)
	if type(count) == "table" then return new_array(name, #count, count) end
	if type(count) ~= "number" or count ~= count or count < 0 or count > most_elements then
		error(say("an array needs a length from 0 to %d, not %s", "数组的长度是 0 到 %d，不能是%s", most_elements, shown(count)), 3)
	end
	count = floor(count)
	local at = ffi.new(name .. "[?]", count)
	local array = handle()
	kept[array] = { at = at, count = count, bytes = count * ffi.sizeof(name), name = name }
	if type(first) == "table" then
		for i = 1, #first do array[i - 1] = first[i] end
	elseif first ~= nil then
		local rest = { first, ... }
		for i = 0, count - 1 do array[i] = #rest == 1 and first or rest[i + 1] or 0 end
	end
	return array
end

-- Each plugin gets a copy.
local safe_ffi = { os = ffi.os, arch = ffi.arch }

function safe_ffi.new(ctype, ...)
	local name, count = parse_type(ctype)
	if count then return new_array(name, count, ...) end
	return new_array(name, ...)
end

function safe_ffi.typeof(ctype)
	local name, count = parse_type(ctype)
	local made = setmetatable({}, { __metatable = false, __call = function(_, ...)
		if count then return new_array(name, count, ...) end
		return new_array(name, ...)
	end })
	declared[made] = { name = name, count = count }
	return made
end

function safe_ffi.istype(ctype, value)
	local name, count = parse_type(ctype)
	local array = value ~= nil and kept[value]
	return array and array.name == name and (not count or array.count == count) or false
end

function safe_ffi.sizeof(what)
	local array = what ~= nil and kept[what]
	if array then return array.bytes end
	local name, count = parse_type(what)
	return (count or 1) * ffi.sizeof(name)
end

local function array_of(value)
	local array = value ~= nil and kept[value]
	if not array then error(say("this is no array of ffi.new", "这不是 ffi.new 做出的数组"), 3) end
	return array
end

-- How many bytes somebody means who may leave it out.
local function within(array, bytes)
	if bytes == nil then return array.bytes end
	if type(bytes) ~= "number" or not (bytes >= 0 and bytes <= array.bytes) then error(say("the array has %d bytes", "这个数组有 %d 字节", array.bytes), 3) end
	return bytes
end

function safe_ffi.fill(array, bytes, value)
	array = array_of(array)
	bytes = within(array, bytes or "none")
	if value ~= nil and type(value) ~= "number" then error(say("fills with a number, not with %s", "只能用数字填，不能是%s", shown(value)), 2) end
	ffi.fill(array.at, bytes, value or 0)
end

function safe_ffi.copy(array, from, bytes)
	array = array_of(array)
	local other = from ~= nil and kept[from]
	if not other and type(from) ~= "string" then error(say("copies from a text or from an array of ffi.new", "只能从文字或 ffi.new 做出的数组复制"), 2) end
	local held = other and other.bytes or #from
	if bytes == nil then bytes = held end
	if type(bytes) ~= "number" or not (bytes >= 0 and bytes <= held and bytes <= array.bytes) then
		error(say("cannot copy %s of %d bytes into %d", "要复制 %s 字节，来源有 %d 字节，目标有 %d 字节", shown(bytes), held, array.bytes), 2)
	end
	ffi.copy(array.at, other and other.at or from, bytes)
end

function safe_ffi.string(array, bytes)
	array = array_of(array)
	return ffi.string(array.at, within(array, bytes))
end

-- Lists of numbers go to the engine through these. One for each list in a call.
--
-- An address of one may be on its way while code of a plugin runs, which can ask for a larger one: a list
-- can be a table that works out its numbers. So none is ever cleared away; together they take less than
-- twice what the largest takes.
local buffers = {}

local function buffer(slot, count)
	local b = buffers[slot]
	if not b or b.size < count then
		local size = 1024
		while size < count do size = size * 2 end
		b = { size = size, at = ffi.new("double[?]", size), before = b }
		b.address = tonumber(ffi.cast("uintptr_t", b.at))
		buffers[slot] = b
	end
	return b
end

local function no_number(path, name, i, value, level)
	error(say("%s: number %d of %s is %s", "%s：第 %d 个数（%s）是 %s", path, i, name, shown(value)), level > 0 and level + 1 or 0)
end

-- The address and the length of a list of numbers. Whether they are finite is checked in the engine,
-- which knows what each of them is for. `level` is that of `error`, seen from the caller.
local function numbers(slot, path, name, list, of, level)
	level = level == 0 and 0 or (level or 2) + 1
	local array, count, b = list ~= nil and kept[list], nil, nil
	if type(list) == "table" then
		count = #list
		b = buffer(slot, count)
		local at = b.at
		for i = 1, count do
			local v = list[i]
			if type(v) ~= "number" then no_number(path, name, i, v, level) end
			at[i - 1] = v
		end
	elseif array then
		count = array.count
		b = buffer(slot, count)
		local at, from = b.at, array.at
		for i = 0, count - 1 do at[i] = from[i] end
	else
		error(say("%s: %s has to be a list of numbers, not %s", "%s：%s 要是一串数字，不能是%s", path, name, shown(list)), level)
	end
	if count % of ~= 0 then
		error(say("%s: %s has %d numbers, which is not a multiple of %d", "%s：%s 有 %d 个数，不是 %d 的倍数", path, name, count, of), level)
	end
	return b.address, count
end

-- Objects ------------------------------------------------------------------------------------------------

local handles = setmetatable({}, { __mode = "k" })
-- What stands in an object besides its functions, such as its bones. `known` is the same for the engine,
-- where no plugin gets to.
local told, known = setmetatable({}, { __mode = "k" }), setmetatable({}, { __mode = "k" })

-- The functions of a kind of object, and what guards them. Several plugins can have the same object, and
-- none of them puts its own functions in place of these. Everything else can be written into it.
local function guarded()
	local functions = {}
	return functions, {
		__index = function(self, name)
			local f = functions[name]
			if f ~= nil then return f end
			local own = told[self]
			return own and own[name]
		end,
		__newindex = function(self, name, value)
			local own = told[self]
			if functions[name] ~= nil or own and own[name] ~= nil then
				error(say("%s comes from the engine and stays what it is; take another name", "%s 是引擎给的，不能改；请换一个名称", tostring(name)), 2)
			end
			rawset(self, name, value)
		end,
		__metatable = false,
	}
end

local materials = setmetatable({}, { __index = function(list, id)
	list[id] = raw.material(id)
	return list[id]
end })

local function wrong(path, name, wanted, got)
	local text = got ~= got and say("no number (0/0 or similar)", "算不出的数（0/0 之类）") or shown(got)
	error(say("%s: %s has to be %s, not %s", "%s：%s 要是%s，不能是%s", path, name, wanted, text), 3)
end

local function no_object(path, got)
	local kind, name = match(path, "^(%w+):(.+)$")
	local why = type(got) == "table" and say("has been removed, or is none", "已经移除，或者不是这种东西") or say("is %s", "是%s", shown(got))
	error(say("%s: what stands before the colon %s; write %s:%s(...)", "%s：冒号前面的东西%s；要写成 %s:%s(...)", path, why, kind, name), 3)
end

-- For each function of the list, what makes one for a plugin.
local make = {}
for path, text in pairs(wrappers) do
	local scope = { type = type, error = error, handles = handles, materials = materials, numbers = numbers, wrong = wrong, no_object = no_object }
	-- The kind of object that comes back is known to the instance, see `connect`.
	make[path] = { text = text, scope = scope }
end

-- Errors -------------------------------------------------------------------------------------------------

-- What went wrong, with the first place in the plugin's own files. `thread` is where it happened, if it
-- is over; otherwise this is called at the place itself.
local function describe_error(problem, thread)
	local text = problem
	if type(problem) == "table" then text = rawget(problem, "message") or rawget(problem, "text") or problem end
	text = gsub(tostring(text), "^engine:%d+: ", "")
	local file, line, rest = match(text, "^([%w_%-]+/[^:\n]-):(%d+): (.*)$")
	local around
	if file then
		text = rest
	else
		for level = thread and 0 or 3, 60 do
			local info
			if thread then info = getinfo(thread, level, "Sl") else info = getinfo(level, "Sl") end
			if not info then break end
			if info.currentline > 0 and find(info.source, "^@[%w_%-]+/") then
				file, line = sub(info.source, 2), info.currentline
				break
			elseif not around and info.linedefined > 0 and find(info.source, "^@[%w_%-]+/") then
				-- Once memory has run out, nobody knows any more how far the last function had come.
				around = info
			end
		end
		if around then
			file, line = sub(around.source, 2), around.linedefined
			text = say("%s, somewhere in the function that begins here", "%s，出在从这里开始的函数里", text)
		end
	end
	return { text = text, file = file, line = tonumber(line), trace = thread and traceback(thread) or traceback("", 3) }
end

local function report(problem) return describe_error(problem) end

-- Plugins are called in a thread of Lua that serves all of them. When something goes wrong, its stack
-- stays as it was, and there is room to look at it even if it was the stack that ran out.
local done, spare = {}, nil

-- Some memory that nobody uses. When all of it is taken, this is what is left to say so.
local reserve

local function serve(f, ...)
	f(...)
	while true do
		local g, a, b, c = coroutine.yield(done)
		g(a, b, c)
	end
end

local function call(f, a, b, c)
	reserve = reserve or ffi.new("char[?]", 1048576)
	local thread = spare or coroutine.create(serve)
	spare = nil
	local fine, answer = coroutine.resume(thread, f, a, b, c)
	if fine and answer == done then
		spare = thread
		return true
	end
	if fine then answer = say("coroutine.yield is outside of any coroutine of the plugin", "coroutine.yield 不在插件自己的协程里") end
	if answer == "not enough memory" or type(answer) == "userdata" then
		reserve = nil
		collectgarbage()
	end
	return false, describe_error(answer, thread)
end

-- Files --------------------------------------------------------------------------------------------------

local function path_of(folder, path)
	-- `plugin.folder .. "/name"` and `name` are the same file.
	if sub(path, 1, #folder + 1) == folder .. "/" then return sub(path, #folder + 2) end
	return path
end

-- A file that has been read, with the functions that Lua gives files.
local function opened(text)
	local at, closed = 1, false
	local file = {}
	local function one(what)
		if what == nil then what = "*l" end
		if type(what) == "number" then
			if at > #text and what > 0 then return nil end
			local part = sub(text, at, at + what - 1)
			at = at + #part
			return part
		end
		local kind = match(what, "^%*?(%a)")
		if kind == "a" then
			local part = sub(text, at)
			at = #text + 1
			return part
		elseif kind == "l" or kind == "L" then
			if at > #text then return nil end
			local stop = find(text, "\n", at, true) or #text + 1
			local part = sub(text, at, kind == "L" and stop or stop - 1)
			at = stop + 1
			return part
		elseif kind == "n" then
			local _, stop = find(text, "^%s*[%w%.%+%-]+", at)
			local value = stop and tonumber(sub(text, at, stop))
			at = value and stop + 1 or at
			return value
		end
		error(say("cannot read %s", "不能读 %s", tostring(what)), 3)
	end
	function file:read(...)
		if closed then error(say("the file is closed", "这个文件已经关上"), 2) end
		if select("#", ...) == 0 then return one() end
		local list = { ... }
		for i = 1, #list do list[i] = one(list[i]) end
		return unpack(list, 1, select("#", ...))
	end
	function file:lines()
		return function() return one() end
	end
	function file:seek(from, by)
		local base = from == "end" and #text or from == "set" and 0 or at - 1
		at = math.max(0, math.min(#text, base + (by or 0))) + 1
		return at - 1
	end
	function file:close() closed = true return true end
	function file:write() return nil, "files are only read" end
	function file:setvbuf() return true end
	function file:flush() return true end
	return file
end

-- Globals ------------------------------------------------------------------------------------------------

local function copy(from, without)
	local to = {}
	for key, value in pairs(from) do if key ~= without then to[key] = value end end
	return to
end

getmetatable("").__index = copy(string, "dump")
getmetatable("").__metatable = false

local basic = {}
for _, name in ipairs({ "assert", "error", "ipairs", "next", "pairs", "pcall", "xpcall", "select", "tonumber", "tostring", "type",
	"unpack", "rawequal", "rawget", "rawset", "setmetatable", "getmetatable", "_VERSION" }) do
	basic[name] = _G[name]
end

-- LuaJIT clears nothing away when memory runs out. Whoever catches that goes on with all of it still
-- there, although it is garbage by now, and the next thing that is made may not fit. No other error is
-- worth it: clearing takes milliseconds, and some scripts catch thousands of errors in a step.
local function caught(ok, ...)
	if not ok then
		local problem = ...
		if type(problem) == "string" and find(problem, "not enough memory", 1, true) then collectgarbage() end
	end
	return ok, ...
end

basic.rawset = function(list, name, value)
	if handles[list] ~= nil then error(say("rawset does not work on what comes from the engine; write %s = value", "rawset 不能用在引擎给的东西上，请直接写 %s = 值", "object.name"), 2) end
	return rawset(list, name, value)
end

basic.pcall = function(f, ...) return caught(pcall(f, ...)) end
basic.xpcall = function(f, handler, ...) return caught(xpcall(f, handler, ...)) end

-- Numbers that look like chance and come out the same every time (xorshift by Marsaglia, 2003). Steps
-- and frames have their own, because the number of frames is not the same every time.
local in_frame = false

local function dice()
	local bit = bit
	local bxor, lshift, rshift = bit.bxor, bit.lshift, bit.rshift
	local state = { [false] = 0x1f123bb5, [true] = 0x5e2d58d9 }
	local function draw()
		local x = state[in_frame]
		x = bxor(x, lshift(x, 13))
		x = bxor(x, rshift(x, 17))
		x = bxor(x, lshift(x, 5))
		state[in_frame] = x
		return x % 2 ^ 32
	end
	local function random(low, high)
		-- 53 bits, as many as a number holds.
		local share = (rshift(draw(), 5) * 2 ^ 26 + rshift(draw(), 6)) / 2 ^ 53
		if not low then return share end
		if not high then low, high = 1, low end
		if low > high then error(say("there is no number from %s to %s", "%s 到 %s 之间没有数", tostring(low), tostring(high)), 2) end
		return floor(low + share * (floor(high) - low + 1))
	end
	local function seed(value)
		value = bit.tobit((tonumber(value) or 0) * 2654435761 % 2 ^ 32)
		state[in_frame] = value ~= 0 and value or 0x1f123bb5
		for _ = 1, 8 do draw() end
	end
	return random, seed
end

-- Windows ends the whole program at a letter after `%` that it does not know. These are known everywhere.
local letters = "aAbBcdHIjmMpSUwWxXyYzZ%"

local function date(text, time)
	if text ~= nil and type(text) ~= "string" then error(say("os.date takes a text such as \"%%H:%%M\", not %s", "os.date 要一段文字，例如 \"%%H:%%M\"，不能是%s", shown(text)), 2) end
	for letter in string.gmatch(text or "", "%%(.?)") do
		if letter == "" or not find(letters, letter, 1, true) then
			error(say("os.date does not know %%%s; the letters are %s", "os.date 不认识 %%%s，能用的字母是 %s", letter, letters), 2)
		end
	end
	return os.date(text, time)
end

-- The module that is played. `game.name(...)` carries out an operation as a script does, with a value in
-- the place of each result, and `game.op.name(...)` leaves the first of those out.
local function game_table(instance)
	local op = { is_default = false }
	-- `level` says who has made the mistake: 2 for functions that end with this call, and 3 for others.
	local function given(level, ok, ...)
		if ok == nil then error((...), level) end
		return ...
	end
	local function caller(name, omits)
		if type(name) ~= "string" then error(say("game has names, not %s", "game 里只有名称，没有%s", shown(name)), 3) end
		return function(...) return given(2, raw["game.operate"](name, omits, ...)) end
	end
	local function list(what)
		return setmetatable({}, {
			__index = function(_, which) return given(2, raw["game.get"](what, which)) end,
			__newindex = function(_, which, value) given(3, raw["game.set"](what, which, value)) end,
			__metatable = false,
		})
	end
	function op.make_default() op.is_default = true end
	setmetatable(op, { __index = function(_, name) return caller(name, true) end, __metatable = false })
	local game = { op = op, reg = list("reg"), sreg = list("s"), gvar = list("gvar") }
	game.script = setmetatable({}, {
		__index = function(_, name) return given(2, raw["game.get"]("script", name)) end,
		__newindex = function() error(say("scripts of a module cannot be replaced here", "模组的脚本不能在这里换掉"), 2) end,
		__metatable = false,
	})
	game.getScriptNo = function(name) return given(2, raw["game.get"]("script", name)) end
	game.execOperation = function(name, ...) return given(2, raw["game.operate"](name, false, ...)) end
	-- What the player decides. Each gives a number, or nothing and why it cannot be.
	game.manage = setmetatable({}, {
		__index = function(_, name)
			return function(...)
				local ok, answer = raw["game.manage"](name, ...)
				if ok then return answer end
				return nil, answer
			end
		end,
		__newindex = function() error(say("only the engine does these", "这些只由引擎来做"), 2) end,
		__metatable = false,
	})
	-- Whoever puts a function here decides that rule from then on. With nothing, it is as usual again.
	local rules = {}
	game.rules = setmetatable({}, {
		__index = function(_, name) return rules[name] end,
		__newindex = function(_, name, f)
			if type(name) ~= "string" then error(say("rules have names, not %s", "规则只有名称，没有%s", shown(name)), 2) end
			if f ~= nil and type(f) ~= "function" then error(say("a rule is a function, not %s", "规则要写成函数，不能是%s", shown(f)), 2) end
			local owner = instance.owner
			local function finish(ok, ...)
				if ok then return ... end
				rules[name] = nil
				raw["game.decide"](owner, name, nil)
				raw.problem(owner, ...)
			end
			given(3, raw["game.decide"](owner, name, f and function(late, ...)
				if instance.life.stopped or rules[name] ~= f then return end
				if late then
					return finish(false, { text = say("the rules of this plugin took longer in one step than a step may take; the engine decides `%s` from here on", "这个插件的规则在一步里用的时间超过了上限，以后由引擎决定 `%s`", name), trace = "" })
				end
				return finish(xpcall(f, report, ...))
			end))
			rules[name] = f
		end,
		__metatable = false,
	})
	local function register(name)
		local kind, number = string.match(name, "^(%a+)(%d+)$")
		if kind == "reg" or kind == "s" then return kind, tonumber(number) end
	end
	return setmetatable(game, {
		__index = function(_, name)
			local kind, number = register(tostring(name))
			if kind then return given(2, raw["game.get"](kind, number)) end
			return caller(name, op.is_default)
		end,
		__newindex = function(self, name, value)
			local kind, number = register(tostring(name))
			if kind then given(3, raw["game.set"](kind, number, value)) else rawset(self, name, value) end
		end,
		__metatable = false,
	})
end

local function globals(instance)
	local env = copy(basic)
	env.game = game_table(instance)
	local id, folder, owner = instance.id, instance.folder, instance.owner
	local loaded, loading = {}, {}
	env._G = env
	env.string, env.table, env.math = copy(string, "dump"), copy(table), copy(math)
	env.bit, env.coroutine = copy(bit), copy(coroutine.all)
	env.coroutine.resume = function(...) return caught(coroutine.resume(...)) end
	env.math.random, env.math.randomseed = dice()
	env.os = { time = os.time, date = date, clock = os.clock, difftime = os.difftime, getenv = function() return nil end }
	env.debug = { traceback = traceback }
	env.jit = { version = jit.version, version_num = jit.version_num, os = jit.os, arch = jit.arch }
	env.collectgarbage = function(what)
		if what == "count" then return collectgarbage("count") end
		return 0
	end
	env.print = function(...)
		local list = { ... }
		for i = 1, select("#", ...) do list[i] = tostring(list[i]) end
		raw.log(owner, concat(list, "\t"))
	end

	local function compile(text, name, scope)
		if sub(name, 1, 7) == "=engine" then name = "=(load)" end
		return load(text, name, "t", scope or env)
	end
	env.load = function(text, name, _, scope)
		if type(text) == "function" then
			local parts = {}
			for part in text do
				if part == "" then break end
				parts[#parts + 1] = part
			end
			text = concat(parts)
		end
		return compile(tostring(text), tostring(name or "=(load)"), scope)
	end
	env.loadstring = function(text, name) return compile(tostring(text), tostring(name or text)) end

	local function read(path)
		if type(path) ~= "string" then error(say("a path has to be a text, not %s", "路径要是一段文字，不能是%s", shown(path)), 3) end
		return raw.read(owner, path_of(folder, path))
	end
	local function load_file(path)
		local text, problem = read(path)
		if not text then return nil, problem end
		return compile(text, "@" .. id .. "/" .. gsub(path_of(folder, path), "^%./", ""))
	end
	env.loadfile = load_file
	env.dofile = function(path)
		local chunk, problem = load_file(path)
		-- A mistake in the file has its own place.
		if not chunk then error(problem, find(problem, "^[%w_%-]+/[^:]*:%d+: ") and 0 or 2) end
		return chunk()
	end
	env.io = {
		open = function(path, mode)
			if mode and find(mode, "[wa+]") then return nil, say("%s: plugins only read files; keep what has to last in plugin.data()", "%s：插件只能读文件，要留住的内容放进 plugin.data()", tostring(path)) end
			local text, problem = read(path)
			if not text then return nil, problem end
			return opened(text)
		end,
		lines = function(path)
			local text, problem = read(path)
			if not text then error(problem, 2) end
			return opened(text):lines()
		end,
		write = function(...) env.print(...) end,
	}
	for name, library in pairs({ string = env.string, table = env.table, math = env.math, bit = env.bit, coroutine = env.coroutine, jit = env.jit, os = env.os, io = env.io, debug = env.debug, _G = env, ffi = copy(safe_ffi) }) do
		loaded[name] = library
	end
	env.package = { loaded = loaded, preload = {}, path = "./?.lua;./?/init.lua", cpath = "" }
	env.require = function(name)
		local found = loaded[name]
		if found ~= nil then return found end
		if type(name) ~= "string" then error(say("require takes the name of a file, not %s", "require 要一个文件的名称，不能是%s", shown(name)), 2) end
		if loading[name] then error(say("require: %s needs itself, by way of the files that it needs", "require：%s 绕了一圈又需要它自己", name), 2) end
		local chunk, problem = env.package.preload[name]
		local base = gsub(name, "%.", "/")
		if not chunk then
			for _, path in ipairs({ base .. ".lua", base .. "/init.lua" }) do
				local text, why = raw.read(owner, path)
				if text then
					chunk, problem = compile(text, "@" .. id .. "/" .. path)
					if not chunk then error(problem, 0) end
					break
				end
				problem = problem or why
			end
		end
		if not chunk then error("require: " .. problem, 2) end
		loading[name] = true
		local ok, value = pcall(chunk, name)
		loading[name] = nil
		if not ok then error(value, 0) end
		if value ~= nil then loaded[name] = value elseif loaded[name] == nil then loaded[name] = true end
		return loaded[name]
	end
	return env
end

-- Functions of the list that are Lua ----------------------------------------------------------------------

local work = {}

local function listen(name)
	return function(instance, f)
		local list = instance[name]
		list[#list + 1] = { call = f, errors = 0 }
	end
end
work["plugin.on_step"] = listen("step")
work["plugin.on_frame"] = listen("frame")
work["plugin.on_mission_start"] = listen("start")
work["plugin.on_mission_frame"] = listen("mission_frame")
work["plugin.on_hit"] = listen("hits")
work["plugin.on_bump"] = listen("bumps")

work["plugin.data"] = function(instance)
	saved[instance.id] = saved[instance.id] or {}
	return saved[instance.id]
end

work["plugin.provide"] = function(instance, interface) instance.provided = interface end

work["plugin.use"] = function(_, id)
	local other = running[id]
	return other and other.provided
end

work["plugin.callback"] = function(instance, f)
	local giver = life_of[getfenv(f)] or instance.life
	local function finish(ok, ...)
		if ok then return ... end
		raw.problem(giver.owner, ...)
	end
	return function(...)
		if giver.stopped then
			-- Whoever has this function must not keep all that the plugin had.
			f = nil
			return
		end
		return finish(xpcall(f, report, ...))
	end
end

local function filled(text, ...)
	local list, count = { ... }, select("#", ...)
	if count == 0 then return tostring(text) end
	for i = 1, count do
		local kind = type(list[i])
		if kind ~= "number" and kind ~= "string" then list[i] = tostring(list[i]) end
	end
	local ok, line = pcall(format, tostring(text), unpack(list, 1, count))
	return ok and line or tostring(text) .. "\t" .. concat(list, "\t")
end

work["plugin.log"] = function(instance, text, ...) raw.log(instance.owner, filled(text, ...)) end

work["plugin.say"] = function(_, zh, en, ...) return filled(language == "zh" and zh or en or zh, ...) end

work["plugin.spaced"] = function(_, text)
	local character = "[\227-\233][\128-\191][\128-\191]"
	local before
	repeat
		before = text
		text = gsub(text, "(" .. character .. ")(" .. character .. ")", "%1 %2")
	until text == before
	return text
end

-- A model that is a table -------------------------------------------------------------------------------

local figures = setmetatable({}, { __mode = "k" }) -- so that bodies made from one table share it

local function three(value, what, other)
	if value == nil then return other end
	if type(value) ~= "table" or type(value[1]) ~= "number" or type(value[2]) ~= "number" or type(value[3]) ~= "number" then
		error(say("%s has to be three numbers, not %s", "%s 要是三个数字，不能是%s", what, shown(value)), 0)
	end
	return value
end

local function number(value, what, other)
	if value == nil then return other end
	if type(value) ~= "number" then error(say("%s has to be a number, not %s", "%s 要是数字，不能是%s", what, shown(value)), 0) end
	return value
end

local function describe(owner, model)
	if type(model.bones) ~= "table" or #model.bones == 0 then
		error(say('model.bones has to list the bones, such as { { name = "hips", at = { 0, 0, 1 } } }', 'model.bones 要列出骨头，例如 { { name = "hips", at = { 0, 0, 1 } } }'), 0)
	end
	local names, index, rest, places = {}, {}, {}, {}
	for i, bone in ipairs(model.bones) do
		local what = "model.bones[" .. i .. "]"
		if type(bone) ~= "table" then error(say("%s has to be a table, not %s", "%s 要是一张表，不能是%s", what, shown(bone)), 0) end
		names[i] = tostring(bone.name or i)
		index[names[i]] = i
		local at = three(bone.at, what .. ".at", { 0, 0, 0 })
		for k = 1, 3 do places[#places + 1] = at[k] end
		rest[i] = { at[1], at[2], at[3] }
	end
	local figure, problem = raw.figure(owner, names, numbers(1, "plugin.body", "model.bones", places, 3, 0))
	if not figure then error(problem, 0) end
	for i, part in ipairs(model.parts or {}) do
		local what = "model.parts[" .. i .. "]"
		if type(part) ~= "table" then error(say("%s has to be a table, not %s", "%s 要是一张表，不能是%s", what, shown(part)), 0) end
		local bone = part.bone == nil and 1 or type(part.bone) == "number" and part.bone or index[part.bone]
		if not bone or not names[bone] then error(say("%s.bone: there is no bone %s", "%s.bone：没有这根骨头：%s", what, shown(part.bone)), 0) end
		local color = three(part.color, what .. ".color", { 1, 1, 1 })
		local corners, count = numbers(1, "plugin.body", what .. ".corners", part.corners, 27, 0)
		local weights, weighed = 0, 0
		if part.weights then weights, weighed = numbers(2, "plugin.body", what .. ".weights", part.weights, 8, 0) end
		local fine, why = raw.figure_part(figure, what, corners, count, bone, weights, weighed, color[1], color[2], color[3],
			number(part.roughness, what .. ".roughness", 0.8), number(part.reflectance, what .. ".reflectance", 0.04), part.glows == true, part.two_sided == true, tostring(part.material or ""))
		if not fine then error(why, 0) end
	end
	return { id = figure, bones = index, names = names, rest = rest }
end

work["plugin.body"] = function(instance, model)
	local figure = figures[model]
	if type(model) == "string" then
		local id, names, rest = raw.model(instance.owner, path_of(instance.folder, model))
		if not id then return false, names end
		figure = { id = id, bones = {}, names = names, rest = rest }
		for i, name in ipairs(names) do figure.bones[name] = figure.bones[name] or i end
	elseif not figure or figure.owner ~= instance.owner then
		local ok, found = pcall(describe, instance.owner, model)
		if not ok then return false, found end
		figure = found
		figure.owner = instance.owner
		figures[model] = figure
	end
	return raw.body(instance.owner, figure.id), { bones = copy(figure.bones), names = copy(figure.names), rest = figure.rest }
end

work["shapes:triangles"] = function(instance, handle, at, count, options)
	options = options or {}
	local blend = options.blend == nil and "mix" or options.blend
	return raw.triangles(instance.owner, handle, at, count, tostring(blend), options.soft, options.reach)
end

-- Sounds -------------------------------------------------------------------------------------------------

-- Everybody who follows a graph, and every target, by number: one object each, whoever asks for it and
-- wherever it comes from. Nothing here keeps an object that no plugin has any more.
local everybody = { [true] = setmetatable({}, { __mode = "v" }), [false] = setmetatable({}, { __mode = "v" }) }

local kinds = {
	number = function(v) return type(v) == "number" and v - v == 0, say("a number", "数字") end,
	size = function(v) return type(v) == "number" and v - v == 0 and v > 0, say("a number above 0", "大于 0 的数字") end,
	flag = function(v) return type(v) == "boolean", say("true or false", "true 或 false") end,
	place = function(v)
		local fine = type(v) == "table" and #v == 3
		for i = 1, 3 do fine = fine and type(v[i]) == "number" and v[i] - v[i] == 0 end
		return fine, say("three numbers, x y z", "三个数字 x y z")
	end,
	range = function(v)
		local wanted = say("a number above 0 or two of them, the smaller one first", "一个大于 0 的数字，或者两个，小的在前")
		if type(v) == "table" then
			return #v == 2 and type(v[1]) == "number" and type(v[2]) == "number" and v[1] > 0 and v[2] >= v[1] and v[2] - v[2] == 0, wanted
		end
		return type(v) == "number" and v - v == 0 and v > 0, wanted
	end,
	object = function(v) return known[v] ~= nil, say("a body of plugin.body or a person, that has not been removed", "plugin.body 做出的身体或一个人，还没有移除") end,
	text = function(v) return type(v) == "string", say("a text", "一段文字") end,
	list = function(v) return type(v) == "table" and handles[v] == nil, say("a list", "一个列表") end,
	who = function(v)
		local id = handles[v]
		return id ~= nil and (everybody[true][id] == v or everybody[false][id] == v), say("a person or a target", "一个人或一个 target")
	end,
	whom = function(v)
		local fine = type(v) == "table"
		if fine and handles[v] == nil then
			for i = 1, #v do fine = fine and handles[v[i]] ~= nil end
		end
		return fine, say("a person, a target or a list of them", "一个人、一个 target，或者它们的列表")
	end,
	bone = function(v) return type(v) == "string" or type(v) == "number", say("the name or the number of a bone", "骨头的名称或编号") end,
}

-- What is wrong with a table of options, or nil. A name that nobody knows is a mistake. `what` is how
-- people call the table.
local function bad_option(options, known, what)
	what = what or "options"
	for name, value in pairs(options) do
		local kind = known[name]
		if not kind then
			local names = {}
			for each in pairs(known) do names[#names + 1] = each end
			sort(names)
			return say("%s.%s means nothing here; there are %s", "这里没有 %s.%s，有的是 %s", what, tostring(name), concat(names, ", "))
		end
		local fine, wanted = kinds[kind](value)
		if not fine then return say("%s.%s has to be %s, not %s", "%s.%s 要是%s，不能是%s", what, name, wanted, shown(value)) end
	end
end

-- People -------------------------------------------------------------------------------------------------


-- Whose functions they have. They work for everybody, and go on when the plugin that made somebody ends.
local outsider

local function everyone(person, id, names, rest)
	local made = everybody[person][id]
	if made then return made end
	made = {}
	if person then
		if not names then
			local graph
			graph, names, rest = raw.known_person(id)
			if not graph then return nil end
		end
		local bones = {}
		for i, name in ipairs(names) do bones[name] = bones[name] or i end
		told[made], known[made] = { bones = copy(bones), names = copy(names), rest = rest }, { bones = bones, names = names }
	end
	setmetatable(made, outsider().guards[person and "person" or "target"])
	handles[made], everybody[person][id] = id, made
	return made
end

local for_a_person = { model = "text" }

work["plugin.person"] = function(instance, graph, x, y, z, yaw, options)
	local problem = options and bad_option(options, for_a_person)
	if problem then return false, problem end
	local model = options and options.model and path_of(instance.folder, options.model)
	local id, names, rest = raw.person(instance.owner, path_of(instance.folder, graph), x, y, z, yaw, model)
	if not id then return false, names end
	return id, { names, rest }
end

work["person:set"] = function(_, handle, name, value) return raw.set(handle, name, value) end

-- Surfaces that a plugin has written, on bodies, people and models.
for _, kind in ipairs({ "body", "person", "model" }) do
	work[kind .. ":set_surface"] = function(instance, handle, path, material)
		return raw.set_surface(instance.owner, kind == "model", handle, path_of(instance.folder, path), material)
	end
	if kind ~= "person" then
		work[kind .. ":set"] = function(_, handle, name, value) return raw.set_value(kind == "model", handle, name, value) end
	end
end

local of_a_blow = { x = "number", y = "number", z = "number", dx = "number", dy = "number", push = "number", lift = "number", hold = "number", blow = "number", by = "who" }
local nothing = {}

work["person:send"] = function(_, handle, event, blow)
	local problem = blow and bad_option(blow, of_a_blow, "blow")
	if problem then return false, problem end
	blow = blow or nothing
	return raw.send(handle, event, blow.z, blow.dx or 0, blow.dy or 0, blow.push or 0, blow.lift or 0, blow.hold or 0, blow.blow, blow.by and blow.by.names ~= nil, blow.by and handles[blow.by])
end

work["person:state"] = function(_, handle, into, layer)
	local name, time, done, strikes, flies = raw.state(handle, layer)
	if name == false then return false, time end
	if name == nil then return nil end
	into = into or {}
	into.name, into.time, into.done, into.strikes, into.flies = name, time, done, strikes, flies
	return into
end

work["person:bone"] = function(_, handle, bone, into)
	local who = known[everyone(true, handle)]
	local index = who and (type(bone) == "number" and who.names[bone] and bone or who.bones[bone])
	if who and not index then return false, say("he has no bone %s; he has %s", "他没有这根骨头：%s；有的是 %s", shown(bone), concat(who.names, ", ")) end
	local b = buffer(1, 10)
	local fine, problem = raw.person_bones(handle, b.address, (index or 1) - 1, 1)
	if not fine then return false, problem end
	into = into or {}
	local at = b.at
	into.x, into.y, into.z, into.qx, into.qy, into.qz, into.qw = at[0], at[1], at[2], at[3], at[4], at[5], at[6]
	return into
end

work["person:get_pose"] = function(_, handle, values)
	local who = known[everyone(true, handle)]
	local bones = who and #who.names or 0
	local count = bones * 10
	local b = buffer(1, count)
	local fine, problem = raw.person_bones(handle, b.address, 0, bones)
	if not fine then return false, problem end
	local at = b.at
	if type(values) == "table" then
		for i = 1, count do values[i] = at[i - 1] end
		return values
	end
	values = values or new_array("double", count)
	local array = kept[values]
	if not array then return false, say("values is no array of ffi.new", "values 不是 ffi.new 做出的数组") end
	if array.count < count then return false, say("values has room for %d numbers; %d bones take %d", "values 放得下 %d 个数，%d 根骨头要 %d 个", array.count, bones, count) end
	local to = array.at
	for i = 0, count - 1 do to[i] = at[i] end
	return values
end

work["person:move"] = function(_, handle, x, y, z, yaw) return raw.move(handle, x, y, z, yaw) end

local to_find_people = { except = "whom", into = "list" }

work["plugin.scene.people"] = function(_, x, y, z, radius, dx, dy, dz, options)
	local problem = options and bad_option(options, to_find_people)
	if problem then return false, problem end
	local found = raw.touched(x, y, z, radius, dx, dy, dz)
	local list, except = options and options.into or {}, options and options.except
	local count = 0
	for i = 1, #found do
		local one = found[i]
		local who = everyone(one[1], one[2])
		local spared = who == nil or who == except
		if except and not handles[except] then
			for k = 1, #except do spared = spared or except[k] == who end
		end
		if not spared then
			count = count + 1
			local entry = list[count]
			if type(entry) ~= "table" then
				entry = {}
				list[count] = entry
			end
			entry.who, entry.bone, entry.x, entry.y, entry.z, entry.share = who, one[3], one[4], one[5], one[6], one[7]
		end
	end
	for i = #list, count + 1, -1 do list[i] = nil end
	return list
end

work["plugin.sound"] = function(instance, files)
	local paths = {}
	for i, path in ipairs(type(files) == "table" and files or { files }) do
		if type(path) ~= "string" then return false, say("files[%d] has to be a path, not %s", "files[%d] 要是路径，不能是%s", i, shown(path)) end
		paths[i] = path_of(instance.folder, path)
	end
	return raw.sound(instance.owner, paths)
end

local how_to_play = { at = "place", body = "object", bone = "bone", volume = "number", pitch = "range", loop = "flag", near = "size", far = "size", seed = "number" }

work["sound:play"] = function(instance, handle, options)
	options = options or {}
	local problem = bad_option(options, how_to_play)
	if problem then return false, problem end
	local body, bone = options.body, options.bone
	if (body == nil) ~= (bone == nil) then return false, say("options.body and options.bone go together", "options.body 和 options.bone 要一起写") end
	if body and options.at then return false, say("options has a place and a bone; a sound comes from one of them", "options 里既有位置又有骨头，声音只能从其中一处来") end
	if body then
		local own = known[body]
		local index = type(bone) == "number" and own.names[bone] and bone or own.bones[bone]
		if not index then return false, say("options.bone: the body has no bone %s", "options.bone：这个身体没有这根骨头：%s", shown(bone)) end
		bone = index
	end
	local pitch, volume = options.pitch or 1, options.volume or 1
	local low, high = pitch, pitch
	if type(pitch) == "table" then low, high = pitch[1], pitch[2] end
	if volume < 0 or volume > 10 then return false, say("options.volume is %s; it goes from 0 to 10", "options.volume 是 %s，只能是 0 到 10", volume) end
	local at = options.at or {}
	return raw.play(instance.owner, handle, at[1], at[2], at[3], body and handles[body], bone, volume, low, high, options.loop == true, options.near or 2, options.far or 80, options.seed)
end

local while_it_plays = { volume = "number", pitch = "size" }

work["voice:set"] = function(_, handle, options)
	local problem = bad_option(options, while_it_plays)
	if problem then return false, problem end
	if options.volume and (options.volume < 0 or options.volume > 10) then return false, say("options.volume is %s; it goes from 0 to 10", "options.volume 是 %s，只能是 0 到 10", options.volume) end
	return raw.change(handle, options.volume, options.pitch)
end

-- Effects -------------------------------------------------------------------------------------------------

local of_an_effect = { at = "place", up = "place", way = "place", seed = "number" }

work["plugin.effect"] = function(instance, path, options)
	path = path_of(instance.folder, path)
	local fine, problem = raw.read_effect(instance.owner, path)
	if not fine then return false, problem end
	if options == nil then return nil end
	local values = {}
	for name, value in pairs(options) do
		local kind = of_an_effect[name] or "number"
		if type(name) ~= "string" then return false, say("options has a value without a name: %s", "options 里有一个没有名称的值：%s", shown(value)) end
		local right, wanted = kinds[kind](value)
		if not right then return false, say("options.%s has to be %s, not %s", "options.%s 要是%s，不能是%s", name, wanted, shown(value)) end
		if not of_an_effect[name] then values[name] = value end
	end
	if not options.at then return false, say("options.at is missing: an effect needs a place, such as at = { 0, 0, 0 }", "少了 options.at：特效要有位置，例如 at = { 0, 0, 0 }") end
	return raw.start_effect(instance.owner, path, options.at, options.up, options.way, options.seed, values)
end

work["effect:set"] = function(_, handle, name, value) return raw.set_effect(handle, name, value) end

-- The camera ---------------------------------------------------------------------------------------------

work["plugin.set_view"] = function(instance, view)
	if view == nil then return raw.release_view(instance.owner) end
	-- What is left out stays as it is.
	local x, y, z, yaw, pitch, fov = raw["plugin.view"](instance.owner)
	local list = { x = x, y = y, z = z, yaw = yaw, pitch = pitch, fov = fov }
	for name in pairs(list) do
		local value = view[name]
		if value ~= nil then
			if type(value) ~= "number" or value - value ~= 0 then return false, say("view.%s has to be a number, not %s", "view.%s 要是数字，不能是%s", name, shown(value)) end
			list[name] = value
		end
	end
	if list.fov <= 0 or list.fov >= 3.1 then return false, say("view.fov is %s; it is an angle in radians, such as math.rad(50)", "view.fov 是 %s；它是弧度，例如 math.rad(50)", list.fov) end
	return raw.set_view(instance.owner, list.x, list.y, list.z, list.yaw, list.pitch, list.fov)
end

-- Instances ----------------------------------------------------------------------------------------------

-- The functions of the list for one plugin.
local function connect(instance)
	local functions, guards = {}, {}
	local function object(kind, id, more)
		if kind == "person" or kind == "target" then return everyone(kind == "person", id, more and more[1], more and more[2]) end
		local made = setmetatable({}, guards[kind])
		handles[made] = id
		if more and more.names then told[made], known[made] = more, { bones = copy(more.bones), names = copy(more.names) } end
		return made
	end
	instance.functions, instance.guards = functions, guards
	local plugin = instance.plugin
	for path, maker in pairs(make) do
		local scope = copy(maker.scope)
		scope.object = object
		local own = work[path]
		assert(own or raw[path], path)
		local f = load(maker.text, "=engine/" .. path, "t", scope)()(own or raw[path], own and instance or instance.owner)
		local kind, name = match(path, "^(%w+):(.+)$")
		if kind then
			if not functions[kind] then functions[kind], guards[kind] = guarded() end
			functions[kind][name] = f
		else
			local place = plugin
			for step in string.gmatch(path, "([%w_]+)%.") do
				if step ~= "plugin" then
					place[step] = place[step] or {}
					place = place[step]
				end
			end
			place[match(path, "([%w_]+)$")] = f
		end
	end
end

-- Runs `plugin.lua`, which has nothing but Lua.
function host.manifest(id, folder, owner)
	local instance = { id = id, folder = folder, owner = owner }
	local env = globals(instance)
	local result
	local ok, problem = call(function() result = env.dofile("plugin.lua") end)
	if not ok then return nil, problem end
	if type(result) ~= "table" then return nil, { text = say('plugin.lua has to return a table, such as return { id = "%s", version = "1.0" }', 'plugin.lua 要返回一张表，例如 return { id = "%s", version = "1.0" }', id), file = id .. "/plugin.lua" } end
	return result
end

function host.create(id, folder, owner, settings)
	local instance = { id = id, folder = folder, owner = owner, step = {}, frame = {}, start = {}, mission_frame = {}, hits = {}, bumps = {}, settings = settings }
	instance.life = { owner = owner, stopped = false }
	instance.plugin = { id = id, folder = folder, settings = settings }
	instance.env = globals(instance)
	instance.env.plugin = instance.plugin
	life_of[instance.env] = instance.life
	connect(instance)
	return instance
end

function host.main(instance, file)
	local ok, problem = call(function() instance.env.dofile(file) end)
	if not ok then return problem end
end

-- Puts an instance in place of the one before it, or takes one away.
function host.place(id, instance)
	local before = running[id]
	running[id] = instance
	return before
end

-- Calls everything that listens. Errors are added to a list; the others are called all the same. True if
-- there is no time for more.
local function tell(list, problems, a, b, c)
	for i = 1, #list do
		local entry = list[i]
		-- Nobody gets a table that somebody else has changed.
		local ok, problem = call(entry.call, a, b, c and copy(c))
		if ok then
			entry.errors = 0
		else
			entry.errors = entry.errors + 1
			problem.errors = entry.errors
			problems[#problems + 1] = problem
			if raw.late() then return true end
		end
	end
end

function host.run(instance, name, frame, argument)
	in_frame = frame
	local problems = {}
	if name == "hits" then
		for i = 1, #argument do
			local hit = argument[i]
			local who, other = everyone(true, hit.who), everyone(hit.person, hit.other)
			-- Somebody may have been taken away a moment ago.
			if who and other and tell(instance.hits, problems, who, other, hit.hit) then break end
		end
	elseif name == "bumps" then
		for i = 1, #argument do
			local told = argument[i]
			local who, other = everyone(true, told.who), told.other and everyone(told.person, told.other)
			if who and (other or not told.other) then
				told.bump.by = told.by and everyone(told.by_person, told.by) or nil
				if tell(instance.bumps, problems, who, other, told.bump) then break end
			end
		end
	else
		tell(instance[name], problems, argument)
	end
	if #problems > 0 then return problems end
end

-- `plugin.on_load` and `plugin.on_setting`.
function host.notify(instance, name, ...)
	local f = rawget(instance.plugin, name)
	if type(f) ~= "function" then return end
	in_frame = false
	local ok, problem = call(f, ...)
	if not ok then return problem end
end

-- Somebody who is no plugin has the functions of the list too, and owns nothing.
local outside
outsider = function()
	if not outside then
		outside = { id = "", folder = "", owner = 0, step = {}, frame = {}, start = {}, mission_frame = {}, hits = {}, bumps = {}, settings = {}, plugin = {} }
		connect(outside)
	end
	return outside
end

-- An answer without objects: people and targets are told by number.
local function plain(value)
	if type(value) ~= "table" then return value end
	local id = handles[value]
	if id then return { id = id, graph = known[value] and raw.known_person(id) or nil } end
	local out = {}
	for key, item in pairs(value) do out[key] = plain(item) end
	return out
end

-- Calls a function with a list of values, the last of which may be left out. The first one is the number
-- of the person for a function of a person. `names` are those of the values of a function that gives
-- several.
function host.ask(path, values, names)
	local f = outsider()
	local method = match(path, "^person:(.+)$")
	if method then
		local who = everyone(true, values[1])
		if not who then return nil, say("there is nobody with the number %s; he may have been removed", "没有编号是 %s 的人，他可能已经移除", tostring(values[1])) end
		f, values[1] = f.functions.person[method], who
	else
		for step in string.gmatch(path, "[%w_]+") do f = f[step] end
	end
	in_frame = false
	local answer
	local ok, problem = call(function()
		if not names then
			answer = f(unpack(values, 1, values.count))
			return
		end
		local several = { f(unpack(values, 1, values.count)) }
		answer = {}
		for i, name in ipairs(names) do answer[name] = several[i] end
	end)
	if not ok then return nil, tostring(problem.text) end
	return plain(answer)
end

-- Saved games -------------------------------------------------------------------------------------------

local function write(value, seen, where)
	local kind = type(value)
	if kind == "number" then
		if value ~= value or value - value ~= 0 then error(say("%s is not a finite number", "%s 不是有限的数字", where), 0) end
		return format("%.17g", value)
	elseif kind == "string" then
		return (gsub(format("%q", value), "\n", "n"))
	elseif kind == "boolean" then
		return tostring(value)
	elseif kind ~= "table" then
		error(say("%s is a %s, which cannot be saved", "%s 是 %s，存不下来", where, kind), 0)
	elseif seen[value] then
		error(say("%s is a table that contains itself", "%s 这张表里有它自己", where), 0)
	end
	seen[value] = true
	local parts = {}
	for key, item in pairs(value) do
		if type(key) ~= "string" and type(key) ~= "number" then error(say("%s has a key that is a %s", "%s 有一个键是 %s", where, type(key)), 0) end
		parts[#parts + 1] = "[" .. write(key, seen, where) .. "]=" .. write(item, seen, where .. "." .. tostring(key))
	end
	seen[value] = nil
	sort(parts)
	return "{" .. concat(parts, ",") .. "}"
end

function host.save()
	local parts, problems = {}, {}
	for id, data in pairs(saved) do
		local ok, text = pcall(write, data, {}, "plugin.data()")
		if ok then parts[#parts + 1] = format("[%q]=", id) .. text else problems[id] = text end
	end
	sort(parts)
	return "return {" .. concat(parts, ",\n") .. "}\n", problems
end

function host.restore(text)
	local chunk, problem = load(text, "=save", "t", {})
	if not chunk then return problem end
	local ok, data = pcall(chunk)
	if not ok or type(data) ~= "table" then return "this is no saved game" end
	saved = {}
	for id, value in pairs(data) do if type(value) == "table" then saved[id] = value end end
end

return host
