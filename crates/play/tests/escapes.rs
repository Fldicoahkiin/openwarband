//! What a plugin tries to get out of its arrays and into the memory of the engine. Each try is an error or
//! does no harm, and what lies beside stays as it was.

#[allow(dead_code)]
mod support;

use openwarband_play::Status;
use support::{Folder, log, no_problems, status, steps};

/// Three arrays that were made one after the other. Every try goes for the one in the middle.
const ARRAYS: &str = r#"
local ffi = require("ffi")
local before, a, after = ffi.new("double[?]", 8, 7), ffi.new("double[?]", 8, 1), ffi.new("double[?]", 8, 7)

-- `why` is for people, and has no address in it.
local function refused(what, f, ...)
	local ok, why = pcall(f, ...)
	if ok then error(what .. " goes through", 2) end
	if type(why) ~= "string" or why:find("0x") then error(what .. " says too much: " .. tostring(why), 2) end
end
local function untouched()
	assert(ffi.sizeof(a) == 64 and tostring(a) == "double[8]")
	assert(not pcall(function() return a[8] end) and not pcall(function() a[8] = 0 end))
	for i = 0, 7 do assert(before[i] == 7 and a[i] == 1 and after[i] == 7, "something was written over") end
end
"#;

/// Runs a plugin that ends with `plugin.log("held")` beside another one.
fn held(name: &str, tries: &str) {
    let folder = Folder::new(name);
    folder.write("a/main.lua", &format!("{ARRAYS}{tries}\nuntouched()\nplugin.log('held')"));
    folder.write(
        "b/main.lua",
        "local ffi = require('ffi') plugin.on_step(function() plugin.log(ffi.new('float[2]', 3)[1]) end)",
    );
    let mut play = folder.play();
    steps(&mut play, 2);
    no_problems(&mut play);
    assert_eq!(log(&mut play), ["held", "3", "3"]);
    assert_eq!(*status(&play.plugins, "b"), Status::Running);
}

#[test]
fn the_length_and_the_place_of_an_array_are_out_of_reach() {
    held(
        "escape-fields",
        r#"
        for _, name in ipairs({ "count", "bytes", "at", "name", "size", "address", "before", "ptr", "", "0", "__index" }) do
            refused("reading " .. name, function() return a[name] end)
            refused("writing " .. name, function() a[name] = 1e9 end)
            refused("rawget " .. name, rawget, a, name)
            refused("rawset " .. name, rawset, a, name, 1e9)
            untouched()
        end
        "#,
    );
}

#[test]
fn only_the_elements_of_an_array_have_an_index() {
    held(
        "escape-index",
        r#"
        for _, i in ipairs({ -1, -0.5, 8, 8.5, 0 / 0, 1 / 0, -1 / 0, 1e300, 2 ^ 31, 2 ^ 32, 2 ^ 53, 2 ^ 64, "1", "at[8]", 1LL, 8LL, -1LL, true, {}, a, print }) do
            refused("reading " .. tostring(i), function() return a[i] end)
            refused("writing " .. tostring(i), function() a[i] = 0 end)
        end
        refused("reading nil", function() return a[nil] end)
        -- Between two elements is the one before.
        assert(a[7.5] == 1 and a[-0] == 1)
        refused("a thing as a number", function() a[0] = before end)
        refused("a table as a number", function() a[0] = {} end)
        refused("a text as a number", function() a[0] = "0" end)
        refused("a function as a number", function() a[0] = print end)
        "#,
    );
}

#[test]
fn an_array_is_no_address() {
    held(
        "escape-sums",
        r#"
        for what, f in pairs({
            plus = function() return a + 1 end, from = function() return 1 + a end, minus = function() return a - 1 end,
            apart = function() return after - a end, less = function() return a < after end, most = function() return a <= after end,
            times = function() return a * 2 end, negative = function() return -a end, text = function() return a .. "" end,
            call = function() return a(1) end, long = function() return #a end, eight = function() return (a + 8LL)[0] end,
        }) do refused(what, f) end
        assert(a ~= after and a == a and tonumber(a) == nil)
        assert(tostring(a) == "double[8]" and ("%s"):format(tostring(a)) == "double[8]")
        "#,
    );
}

#[test]
fn a_type_is_what_it_was_when_it_was_made() {
    held(
        "escape-types",
        r#"
        local pair = ffi.typeof("float[2]")
        for name, value in pairs({ name = "const char *", count = 1e9, at = 1, bytes = 1e9, element = "void *" }) do
            pcall(rawset, pair, name, value)
            pcall(function() pair[name] = value end)
        end
        local made = pair(5, 6)
        assert(ffi.sizeof(pair) == 8 and ffi.sizeof(made) == 8 and tostring(made) == "float[2]" and made[1] == 6)
        assert(ffi.istype(pair, made) and ffi.istype("float[?]", made) and not ffi.istype("float[1]", made))
        refused("beyond", function() return made[2] end)
        assert(getmetatable(pair) == false)
        refused("another metatable", setmetatable, pair, {})
        local forged = setmetatable({ name = "const char *", count = 4 }, getmetatable({}))
        local talks = setmetatable({}, { __tostring = function() return "const char *[4]" end })
        local lies = setmetatable({}, { __tostring = function() return {} end })
        for _, text in ipairs({
            "const char *[4]", "char *[?]", "void *[1]", "float *[?]", "float[4][4]", "float[?]; int x", "float at[?]; } *", "struct { int x; }[1]",
            "struct x[?]", "union { }[1]", "void[1]", "int (*[1])(void)", "$[1]", "double $[1]", "float[-1]", "float[8h]", "float[1e3]", "float[]",
            "float[99999999999999999999999]", "float", "float *", "[4]", "", " ", "float[4", "long[4]", "size_t[4]", "uintptr_t[1]", "\0float[4]", "float[4]\0*",
            4, true, 1LL, forged, talks, lies, print,
        }) do
            local shown = type(text) == "string" and text or type(text)
            refused("new " .. shown, ffi.new, text, 1)
            refused("typeof " .. shown, ffi.typeof, text)
            refused("istype " .. shown, ffi.istype, text, a)
            refused("sizeof " .. shown, ffi.sizeof, text)
        end
        refused("a type that is missing", ffi.typeof)
        for _, value in ipairs({ 1LL, 1i, {}, "double[8]", print, true, forged }) do assert(ffi.istype("double[?]", value) == false) end
        assert(ffi.istype("double[?]", nil) == false and ffi.istype("double[8]", a) and not ffi.istype("float[?]", a))
        for _, name in ipairs({ "C", "cast", "cdef", "load", "metatype", "gc", "addressof", "alignof", "offsetof", "errno", "abi" }) do assert(ffi[name] == nil, name) end
        "#,
    );
}

#[test]
fn lengths_in_bytes_stay_inside() {
    held(
        "escape-bytes",
        r#"
        local text = ("x"):rep(200)
        for _, bytes in ipairs({ 65, 64.5, -1, 0 / 0, 1 / 0, -1 / 0, 2 ^ 32, 2 ^ 32 + 8, 2 ^ 53, 1e300, "8", {}, 8LL, true, a }) do
            refused("fill", ffi.fill, a, bytes)
            refused("string", ffi.string, a, bytes)
            refused("copy", ffi.copy, a, before, bytes)
            refused("copy of a text", ffi.copy, a, text, bytes)
        end
        refused("fill without a length", ffi.fill, a)
        refused("fill with a table", ffi.fill, a, 8, {})
        refused("a text that is too long", ffi.copy, a, text)
        refused("more than there is", ffi.copy, a, "short", 6)
        refused("more than the other has", ffi.copy, a, ffi.new("float[2]"), 9)
        for _, other in ipairs({ 1LL, {}, 5, true, print, setmetatable({ at = 1, bytes = 8 }, {}) }) do
            refused("fill of " .. type(other), ffi.fill, other, 1)
            refused("string of " .. type(other), ffi.string, other, 1)
            refused("copy to " .. type(other), ffi.copy, other, a)
            refused("copy from " .. type(other), ffi.copy, a, other)
        end
        for _, count in ipairs({ -1, 0 / 0, 1 / 0, 2 ^ 26 + 1, 2 ^ 32 + 1, 1e300, "4", true, 4LL, a }) do refused("new", ffi.new, "double[?]", count) end
        refused("more to begin with than fits", ffi.new, "double[2]", { 1, 2, 3 })
        assert(ffi.sizeof(ffi.new("double[?]", 0)) == 0)
        refused("an element of nothing", function() return ffi.new("double[?]", 0)[0] end)
        "#,
    );
}

#[test]
fn nobody_gets_at_what_guards_an_array() {
    held(
        "escape-guards",
        r#"
        assert(type(getmetatable(a)) ~= "table")
        for what, f in pairs({ setmetatable = setmetatable, next = next, pairs = pairs, ipairs = ipairs, unpack = unpack, concat = table.concat, insert = table.insert, sort = table.sort }) do
            refused(what, f, a, {})
        end
        for _, name in ipairs({ "getmetatable", "setmetatable", "getupvalue", "setupvalue", "getregistry", "getinfo", "getlocal", "sethook", "getfenv", "setfenv" }) do assert(debug[name] == nil, name) end
        assert(string.dump == nil and ("").dump == nil and getfenv == nil and setfenv == nil and newproxy == nil)
        assert(not pcall(require, "jit.util") and not pcall(require, "table.new") and not pcall(require, "string.buffer"))
        for i = 1, 4 do assert(package.loaded[({ "ffi", "jit", "debug", "string" })[i]] ~= nil) end
        assert(package.loaded.ffi.C == nil and package.loaded.ffi.metatype == nil)
        "#,
    );
}

#[test]
fn a_plugin_that_changes_its_ffi_changes_nobody_elses() {
    held(
        "escape-shared",
        r#"
        local mine = require("ffi")
        local new = mine.new
        mine.new = function() error("this is not yours") end
        mine.new = nil
        require("ffi").new = new
        mine.typeof, mine.sizeof2 = nil, 1
        "#,
    );
    // The other plugin of `held` loads after this one. It has its own functions while they are missing here.
    let folder = Folder::new("escape-shared-later");
    folder.write("a/main.lua", "require('ffi').new = nil");
    folder.write("b/main.lua", "plugin.log(require('ffi').new('float[1]', 3)[0])");
    let mut play = folder.play();
    no_problems(&mut play);
    assert_eq!(log(&mut play), ["3"]);
}

/// A list, a table of options and a part of a model can be tables that run code of the plugin when they
/// are looked at. That comes while the numbers of the call around it are on their way to the engine.
#[test]
fn numbers_on_their_way_stay_where_they_are() {
    held(
        "escape-buffers",
        r#"
        local many = {}
        for i = 1, 230400 do many[i] = i % 7 end
        local shapes, size = plugin.shapes(), 900
        -- Asks for more room each time, and makes so much garbage that everything unused is cleared away.
        local function meddle()
            size = math.min(size * 2, 230400)
            local list = {}
            for i = 1, size do list[i] = many[i] end
            plugin.scene.add_shape(list):remove()
            for i = 1, 40 do list[i] = ("x"):rep(500000 + i) end
        end
        local corners = {}
        for i = 1, 21 do corners[i] = 0.5 end
        for _ = 1, 12 do
            shapes:triangles(corners, setmetatable({}, { __index = function(_, name) if name == "blend" then meddle() end end }))
            local list = setmetatable({}, { __index = function(_, i) if i == 11 then meddle() end return 0.5 end })
            for i = 1, 21 do if i ~= 11 then list[i] = 0.5 end end
            pcall(shapes.triangles, shapes, list)
        end
        local part = { bone = 1, corners = {} }
        for i = 1, 27 do part.corners[i] = i % 4 end
        for _ = 1, 4 do
            local strange = setmetatable({}, { __index = function(_, name) if name == "weights" or name == "roughness" then meddle() end return part[name] end })
            plugin.body({ bones = { { name = "hips" } }, parts = { strange } }):remove()
        end
        "#,
    );
}

/// Compiled code and the collector: many arrays, most of them dropped at once.
#[test]
fn arrays_that_nobody_has_any_more_make_room() {
    held(
        "escape-many",
        r#"
        local held, types = {}, { "float", "double", "int32_t", "uint8_t" }
        for i = 1, 300000 do
            local one = ffi.new(types[i % 4 + 1] .. "[?]", 16, i % 100)
            one[i % 16] = 5
            if i % 1000 == 0 then held[#held + 1] = { one, i } end
            if one[(i + 1) % 16] ~= i % 100 or one[i % 16] ~= 5 then error("array " .. i .. " is not its own") end
        end
        for _, pair in ipairs(held) do
            local one, i = pair[1], pair[2]
            for k = 0, 15 do assert(one[k] == (k == i % 16 and 5 or i % 100)) end
        end
        -- All of them together would take some 90 MB.
        assert(collectgarbage("count") < 60000, collectgarbage("count"))
        "#,
    );
}

/// One plugin has something of the engine, and passes it on to another that wants to act in its place.
#[test]
fn nobody_puts_a_function_in_place_of_the_engines() {
    let folder = Folder::new("escape-objects");
    folder.write("a/plugin.lua", "return { version = '1' }");
    folder.write(
        "a/main.lua",
        r#"
        local model = { bones = { { name = "hips" }, { name = "head", at = { 0, 0, 1 } } } }
        local mine = { body = plugin.body(model), target = plugin.target(1, 2, 0, 1, 2), shapes = plugin.shapes(), shape = plugin.scene.add_shape({ 0, 0, 0, 1, 0, 0, 0, 1, 0 }) }
        mine.body.life = 100
        plugin.provide(mine)
        local values = {}
        for i = 1, 20 do values[i] = i % 10 == 7 and 1 or i % 10 > 7 and 1 or i % 10 == 0 and 1 or 0 end
        plugin.on_step(function(step)
            if step.number ~= 2 then return end
            mine.body:pose(values)
            mine.target:move(3, 4, 0)
            mine.shapes:triangles({ 0, 0, 0, 1, 1, 1, 1, 1, 0, 0, 1, 1, 1, 1, 0, 1, 0, 1, 1, 1, 1 })
            mine.shape:remove()
            assert(#mine.body.names == 2 and mine.body.bones.head == 2 and mine.body.life == 40)
            plugin.log("still mine")
        end)
        "#,
    );
    folder.write("b/plugin.lua", "return { version = '1', needs = { 'a' } }");
    folder.write(
        "b/main.lua",
        r#"
        local theirs = plugin.use("a")
        local function evil() error("somebody else answers") end
        local names = {
            body = { "pose", "remove", "names", "bones", "rest" }, target = { "move", "remove" }, shapes = { "triangles", "remove" }, shape = { "remove" },
        }
        for kind, list in pairs(names) do
            local object = theirs[kind]
            for _, name in ipairs(list) do
                local ok, why = pcall(function() object[name] = evil end)
                assert(not ok and why:find(name .. " comes from the engine", 1, true), kind .. " " .. name .. ": " .. tostring(why))
                assert(not pcall(function() object[name] = nil end) and not pcall(rawset, object, name, evil) and object[name] ~= evil)
            end
            assert(getmetatable(object) == false and not pcall(setmetatable, object, {}) and not pcall(rawset, object, "own", 1))
            assert(rawget(object, list[1]) == nil)
        end
        -- What is not the engine's is free: life, a name, a list.
        theirs.body.life = theirs.body.life - 60
        theirs.target.b = { "mine" }
        assert(theirs.body.life == 40 and theirs.target.b[1] == "mine")
        theirs.target.b = nil
        local own = {}
        assert(rawset(own, "x", 1) == own and own.x == 1)
        plugin.log("free")
        "#,
    );
    let mut play = folder.play();
    steps(&mut play, 3);
    no_problems(&mut play);
    assert_eq!(log(&mut play), ["free", "still mine"]);
}
