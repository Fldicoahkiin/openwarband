//! What a plugin can count on.

#[allow(dead_code)]
mod support;

use glam::DVec3;
use openwarband_play::{
    Change, Choice, Event, FUNCTIONS, Hand, Host, Language, Options, Play, Recording, Settings,
    Status, Ticks,
};
use serde_json::{Value, json};
use support::{Folder, key, log, no_problems, status, steps, tap, texts};

#[test]
fn steps_and_frames_tell_what_they_are_for() {
    let folder = Folder::new("steps");
    folder.write(
        "a/main.lua",
        r#"
        plugin.on_mission_start(function() plugin.log("start") end)
        plugin.on_step(function(step)
            local list = {}
            for _, e in ipairs(step.events) do
                list[#list + 1] = ("%s %s %s %.4f"):format(e.key, tostring(e.down), tostring(e.lost), e.at)
            end
            plugin.log("step %d %.4f %.4f %s", step.number, step.time, step.length, table.concat(list, ", "))
        end)
        plugin.on_frame(function(frame)
            plugin.log("frame %.4f %.4f %.2f %d %d", frame.time, frame.length, frame.part, frame.mouse.x, frame.mouse.y)
        end)
        "#,
    );
    let mut play = folder.play();
    tap(&mut play.input, "space", 0.005, 0.004);
    play.input.press(key("w"), Ticks::from_seconds(0.020));
    play.input.moved(key("mouse"), [3.0, -4.0], Ticks::from_seconds(0.030));
    play.input.moved(key("mouse"), [5.0, 0.0], Ticks::from_seconds(0.0416));
    play.input.let_go(Ticks::from_seconds(0.045));
    play.frame(Ticks(Ticks::STEP.0 * 5 / 2));
    play.frame(Ticks::STEP);
    no_problems(&mut play);
    let lines = [
        "start",
        "step 1 0.0167 0.0167 space true nil 0.0050, space false nil 0.0090",
        "step 2 0.0333 0.0167 w true nil 0.0033, mouse nil nil 0.0133",
        "frame 0.0250 0.0417 0.50 8 -4",
        "step 3 0.0500 0.0167 mouse nil nil 0.0083, w false true 0.0117",
        "frame 0.0417 0.0167 0.50 0 0",
    ];
    assert_eq!(log(&mut play), lines);
}

#[test]
fn every_plugin_has_globals_and_libraries_of_its_own() {
    let folder = Folder::new("globals");
    folder.write(
        "a/main.lua",
        r#"
        shared = "a"
        string.upper = function() return "broken" end
        math.floor = nil
        function _G.print2() end
        "#,
    );
    folder.write(
        "b/main.lua",
        r#"
        plugin.log("%s %s %s %s", tostring(shared), ("x"):upper(), tostring(math.floor(1.5)), tostring(print2))
        "#,
    );
    let mut play = folder.play();
    no_problems(&mut play);
    assert_eq!(log(&mut play), ["nil X 1 nil"]);
}

#[test]
fn files_come_from_the_plugins_own_folder() {
    let folder = Folder::new("own-files");
    folder.write("secret.lua", "return 1");
    folder.write("other/plugin.lua", "return {}").write("other/main.lua", "");
    folder.write(
        "a/core/part.lua",
        "local name = ... return { name = name, count = (count or 0) + 1 }",
    );
    folder.write("a/core/init.lua", "return 'whole'");
    folder.write("a/data.txt", "12 one\ntwo\n\nlast");
    folder.write(
        "a/main.lua",
        r#"
        local part = require("core.part")
        plugin.log("%s %s %s", part.name, tostring(part == require("core.part")), require("core"))
        plugin.log(dofile("core/part.lua").count .. dofile(plugin.folder .. "/core/part.lua").count)
        for _, path in ipairs({ "../secret.lua", "../other/plugin.lua", "/etc/passwd", "C:/Windows/win.ini" }) do
            local file, why = io.open(path)
            local fine, problem = pcall(dofile, path)
            plugin.log("%s %s %s", tostring(file), tostring(fine), tostring(why:find("outside") and problem:find("outside") and true))
        end
        local file = io.open(plugin.folder .. "/data.txt")
        plugin.log("%s|%s|%s|%s|%s", file:read("*n"), file:read(), file:read("*l"), file:read("*l"), file:read("*a"))
        plugin.log("%s %s", tostring(file:read()), tostring(io.open("new.txt", "w")))
        local count = 0
        for line in io.lines("data.txt") do count = count + 1 end
        plugin.log(count)
        for _, name in ipairs({ "getfenv", "setfenv", "newproxy", "module" }) do assert(_G[name] == nil, name) end
        assert(debug.getregistry == nil and debug.sethook == nil and os.execute == nil and os.remove == nil and io.popen == nil)
        assert(not pcall(require, "jit.util") and package.loadlib == nil and string.dump == nil and jit.off == nil)
        assert(not load("\27LJ\2"), "machine code of Lua can break the engine")
        assert(getmetatable("") == false)
        "#,
    );
    let mut play = folder.play();
    no_problems(&mut play);
    let outside = "nil false true";
    let lines = ["core.part true whole", "11", outside, outside, outside, outside];
    let more = ["12| one|two||last", "nil nil", "4"];
    assert_eq!(log(&mut play), [&lines[..], &more[..]].concat());
}

#[test]
fn arrays_of_ffi_are_there_and_keep_to_their_length() {
    let folder = Folder::new("arrays");
    folder.write(
        "a/main.lua",
        r#"
        local ffi = require("ffi")
        local a = ffi.new("float[?]", 4)
        a[0], a[3] = 1.5, 2
        local b = ffi.new("double[3]", { 1, 2, 3 })
        ffi.copy(a, b, 0)
        plugin.log("%g %g %g %d %d %s", a[0], a[1], b[2], ffi.sizeof(a), ffi.sizeof(b), tostring(ffi.istype("float[?]", a)))
        local bytes = ffi.new("float[?]", 2)
        ffi.copy(bytes, "\0\0\128\63\0\0\0\64")
        plugin.log("%g %g", bytes[0], bytes[1])
        for _, bad in ipairs({
            function() a[4] = 1 end, function() a[-1] = 1 end, function() return a[1e9] end, function() a[0 / 0] = 1 end,
            function() ffi.copy(a, b) end, function() ffi.fill(a, 17) end, function() ffi.string(a, 17) end,
            function() ffi.new("int *") end, function() ffi.new("struct { int x; }") end, function() ffi.new("float[?]", 1e12) end,
            function() ffi.new("float[?]", -1) end, function() ffi.cast("int *", 1) end, function() ffi.cdef("int system(const char *);") end,
        }) do assert(not pcall(bad)) end
        assert(ffi.C == nil and ffi.load == nil and ffi.metatype == nil)
        local shape = plugin.scene.add_shape(ffi.new("double[9]", { -1, -1, 0, 1, -1, 0, 0, 2, 0 }), "wood")
        plugin.log(plugin.scene.ground(0, 0, 1, 5).material)
        "#,
    );
    let mut play = folder.play();
    no_problems(&mut play);
    assert_eq!(log(&mut play), ["1.5 0 3 16 24 true", "1 2", "wood"]);
}

#[test]
fn the_scene_answers_scripts() {
    let folder = Folder::new("scene");
    folder.write(
        "a/main.lua",
        r#"
        local scene = plugin.scene
        local floor = scene.add_shape({ -9, -9, 0, 9, -9, 0, 9, 9, 0, -9, -9, 0, 9, 9, 0, -9, 9, 0 }, "grass")
        local wall = scene.add_shape({ 3, -9, -1, 3, 9, -1, 3, 0, 9 })
        local g = scene.ground(1, 1, 2, 5)
        plugin.log("%g %g %g %g %s", g.z, g.nx, g.ny, g.nz, g.material)
        plugin.log(tostring(scene.ground(1, 1, 2, 1)))
        local s = scene.sweep(0, 0, 0, 0.5, 1.8, 10, 0, 0)
        plugin.log("%.4f %g %g %s %s", s.share, s.x, s.nx, s.material, tostring(s.inside))
        local r = scene.ray(0, 0, 1, 2, 0, 0, 100)
        plugin.log("%g %g %g", r.distance, r.x, r.nx)
        local i = scene.sweep(2.75, 0, 0, 0.5, 1.8, -10, 0, 0)
        plugin.log("%g %g %g %g %.4f", i.share, i.inside.nx, i.inside.ny, i.inside.nz, i.inside.depth)
        wall:remove()
        plugin.log(tostring(scene.sweep(0, 0, 0, 0.5, 1.8, 10, 0, 0)))
        wall:remove()
        "#,
    );
    let mut play = folder.play();
    no_problems(&mut play);
    let lines =
        ["0 0 0 1 grass", "nil", "0.2500 3 -1 stone nil", "3 3 -1", "0 -1 0 0 0.2500", "nil"];
    assert_eq!(log(&mut play), lines);
}

const BODY: &str = r#"
    local triangle = { 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 0, 0, 0, 0, 1, 1, 1, 1, 0, 1, 0, 0, 0, 1, 1, 1, 1 }
    model = { bones = { { name = "hips", at = { 0, 0, 1 } }, { name = "head", at = { 0, 0, 2 } } }, parts = { { bone = "head", corners = triangle } } }
"#;

#[test]
fn scripts_can_walk() {
    let folder = Folder::new("walk");
    folder.write(
        "a/main.lua",
        "local s = plugin.scene
        s.add_shape({ -9, -9, 0, 9, -9, 0, 9, 9, 0,  -9, -9, 0, 9, 9, 0, -9, 9, 0 }, 'grass')
        s.add_shape({ 2, -9, 0, 2, 9, 0, 2, 9, 3,  2, -9, 0, 2, 9, 3, 2, -9, 3 }, 'stone')
        local on = s.walk(0, 0, 0, 0.3, 1.8, 1, 0, 0)
        plugin.log('%g %g %s %s', on.x, on.z, tostring(on.ground), tostring(on.wall))
        local at = s.walk(1.5, 0, 0, 0.3, 1.8, 1, 0, 0)
        plugin.log('%.2f %s %s %g', at.x, at.ground, at.wall, at.nx)
        local air = s.walk(0, 0, 1, 0.3, 1.8, 0, 0, -0.25)
        plugin.log('%g %s', air.z, tostring(air.ground))",
    );
    let mut play = folder.play();
    assert_eq!(log(&mut play), ["1 0 grass nil", "1.70 grass stone -1", "0.75 nil"]);
}

#[test]
fn scripts_know_where_people_start() {
    let folder = Folder::new("entries");
    folder.write(
        "a/main.lua",
        "local e = plugin.scene.entry(3)
        plugin.log('%g %g %g %g', e.x, e.y, e.z, e.yaw)
        plugin.log(tostring(plugin.scene.entry(4)) .. tostring(plugin.scene.entry(3.5)))",
    );
    let host = Host::with_world(folder.options(), |world| {
        world.entries.insert(3, (DVec3::new(1.0, 2.0, 0.5), 1.5));
    });
    let mut play = Play::new(host.unwrap());
    assert_eq!(log(&mut play), ["1 2 0.5 1.5", "nilnil"]);
}

#[test]
fn scripts_can_measure_and_the_engine_does_too() {
    let folder = Folder::new("stopwatch");
    folder.write(
        "a/main.lua",
        "plugin.on_step(function()
            local start = plugin.stopwatch()
            while plugin.stopwatch() - start < 0.002 do end
        end)
        plugin.on_frame(function() end)",
    );
    let mut play = folder.play();
    steps(&mut play, 3);
    let spent = play.plugins.spent();
    let in_steps: Vec<_> = spent.iter().filter(|s| s.step.is_some()).collect();
    assert_eq!(in_steps.iter().filter_map(|s| s.step).collect::<Vec<_>>(), [1, 2, 3]);
    assert!(in_steps.iter().all(|s| s.time.as_micros() >= 2000 && &*s.plugin == "a"));
    assert_eq!(spent.len(), 6);
    assert!(play.plugins.spent().is_empty());
    no_problems(&mut play);
}

#[test]
fn bodies_move_between_the_steps() {
    let folder = Folder::new("bodies");
    let main = r#"
        local body, other = plugin.body(model), plugin.body(model)
        plugin.log("%d %d %s %g", body.bones.hips, body.bones.head, body.names[2], body.rest[2][3])
        plugin.on_step(function(step)
            local x = step.number
            body:pose({ x, 0, 1, 0, 0, 0, 1, 1, 1, 1, x, 0, 2, 0, 0, 0, 1, 1, 1, 1 }, step.number == 3)
            if step.number == 2 then other:remove() other:remove() end
        end)
    "#;
    folder.write("a/main.lua", &(BODY.to_owned() + main));
    let mut play = folder.play();
    assert_eq!(log(&mut play), ["1 2 head 2"]);
    let mut seen = vec![];
    for frame in 0..8 {
        play.frame(Ticks(Ticks::STEP.0 / 2));
        let world = play.plugins.world();
        seen.push((frame, world.bodies().filter(|(_, b)| b.posed()).count()));
        let step = play.clock().steps();
        if step > 0 {
            let part =
                f64::from(1 - (frame + 1) % 2) * 0.0 + if frame % 2 == 0 { 0.5 } else { 0.0 };
            let (_, body) = world.bodies().next().unwrap();
            let joints: Vec<_> = body.joints(step, part).collect();
            // From the pose it was made in, the model has only moved along x.
            let x = match (step, part > 0.0) {
                (1, _) => 1.0,
                (2, false) => 1.0,
                (2, true) => 1.5,
                (3, _) => 3.0,
                (_, false) => step as f32 - 1.0,
                (_, true) => step as f32 - 0.5,
            };
            for joint in joints {
                assert!(joint.translation.distance(glam::Vec3A::X * x) < 1e-5, "{step} {part}");
            }
        }
    }
    no_problems(&mut play);
    assert_eq!(play.plugins.world().bodies().count(), 1);
    assert_eq!(seen[0], (0, 0));
}

#[test]
fn triangles_are_for_one_picture() {
    let folder = Folder::new("triangles");
    folder.write(
        "a/main.lua",
        r#"
        local shapes = plugin.shapes()
        local corner = { 0, 0, 0, 1, 0.5, 0, 1 }
        local list = {}
        for i = 1, 3 do for _, v in ipairs(corner) do list[#list + 1] = v end end
        plugin.on_frame(function(frame)
            if frame.time < 0.05 then
                shapes:triangles(list)
                shapes:triangles(list, { blend = "add", soft = 0 })
                shapes:triangles(list, { blend = "add", soft = 0.5 })
            end
        end)
        "#,
    );
    let mut play = folder.play();
    let mut batches = || {
        play.frame(Ticks::STEP);
        play.plugins.world().drawings().map(|(_, d)| d.batches().len()).sum::<usize>()
    };
    assert_eq!(
        [batches(), batches(), batches(), batches(), batches(), batches()],
        [3, 3, 3, 0, 0, 0]
    );
    no_problems(&mut play);
}

#[test]
fn the_camera_belongs_to_whoever_sets_it() {
    let folder = Folder::new("camera");
    folder.write(
        "a/main.lua",
        r#"
        local yaw = 0
        plugin.on_step(function(step)
            local view = plugin.view()
            for _, e in ipairs(step.events) do if e.key == "mouse" then yaw = yaw - e.x * 0.01 end end
            plugin.log("%.2f", view.yaw)
            if step.number <= 3 then plugin.set_view({ x = 1, y = 2, z = 3, yaw = yaw, pitch = 0, fov = 1 }) end
            if step.number == 4 then plugin.set_view(nil) end
        end)
        "#,
    );
    let mut play = folder.play();
    let mouse = |play: &mut openwarband_play::Play, at: f64| {
        play.input.moved(key("mouse"), [100.0, 0.0], Ticks::from_seconds(at));
    };
    mouse(&mut play, 0.020);
    play.frame(Ticks(Ticks::STEP.0 * 5 / 2));
    // Half way from the first step to the second.
    let view = play.plugins.world().view();
    assert!((view.yaw + 0.5).abs() < 1e-9, "{view:?}");
    steps(&mut play, 3);
    no_problems(&mut play);
    // The engine's own camera has followed the mouse meanwhile.
    assert_eq!(log(&mut play), ["0.00", "0.00", "-1.00", "-1.00", "-0.22"]);
    assert_eq!(play.plugins.world().view().fov, 50f64.to_radians());
}

#[test]
fn plugins_use_each_other() {
    let folder = Folder::new("use");
    folder.write(
        "counter/main.lua",
        r#"
        local listeners = {}
        plugin.provide({
            version = 1,
            listen = function(f) listeners[#listeners + 1] = plugin.callback(f) end,
        })
        plugin.on_step(function(step) for _, f in ipairs(listeners) do f(step.number) end end)
        "#,
    );
    folder.write(
        "reader/plugin.lua",
        "return { id = 'reader', version = '2.0', requires = { 'counter' } }",
    );
    folder.write(
        "reader/main.lua",
        r#"
        local counter = plugin.use("counter")
        counter.listen(function(n)
            if n == 2 then error("reader does not like 2") end
            plugin.log("heard %d", n)
        end)
        plugin.log(tostring(plugin.use("nobody")))
        "#,
    );
    let mut play = folder.play();
    let order: Vec<_> = play.plugins.plugins().map(|p| p.id.to_owned()).collect();
    assert_eq!(order, ["counter", "reader"]);
    steps(&mut play, 3);
    assert_eq!(log(&mut play), ["nil", "heard 1", "heard 3"]);
    let problems = play.plugins.problems();
    assert_eq!(problems.len(), 1);
    let at = (problems[0].plugin.as_str(), problems[0].file.as_deref(), problems[0].line);
    assert_eq!(at, ("reader", Some("reader/main.lua"), Some(4)));
    // Without the one it needs.
    folder.write("plugins.txt", "- counter\n");
    let host = folder.host();
    let Status::Refused(problem) = status(&host, "reader") else { panic!() };
    assert!(problem.what.contains("counter, which is switched off"), "{problem}");
    assert_eq!(*status(&host, "counter"), Status::Off);
}

#[test]
fn settings_reach_the_plugin_and_stay() {
    let folder = Folder::new("settings");
    folder.write(
        "a/plugin.lua",
        r#"return { id = "a", version = "1.0", settings = {
            speed = { order = 1, name = { zh = "速度", en = "Speed" }, default = 1.5, min = 0.5, max = 3, step = 0.25 },
            mode = { order = 2, default = "slow", choices = { "slow", "fast" }, labels = { "Slow", "Fast" } },
            loud = { order = 3, default = false },
        } }"#,
    );
    folder.write(
        "a/main.lua",
        r#"
        plugin.log("%s %s %s", plugin.settings.speed, plugin.settings.mode, tostring(plugin.settings.loud))
        plugin.on_setting = function(key, value) plugin.log("%s = %s, %s", key, tostring(value), tostring(plugin.settings[key])) end
        "#,
    );
    let options = || Options { settings: Some(folder.0.join("settings.json")), ..folder.options() };
    let mut host = Host::new(options()).unwrap();
    assert_eq!(host.set("a", "speed", Choice::Number(2.1)).unwrap(), Choice::Number(2.0));
    host.set("a", "mode", Choice::Text("fast".into())).unwrap();
    assert!(host.set("a", "mode", Choice::Text("wild".into())).is_err());
    assert!(host.set("a", "colour", Choice::Flag(true)).is_err());
    let log = |host: &mut Host| host.log().into_iter().map(|l| l.text).collect::<Vec<_>>();
    assert_eq!(log(&mut host), ["1.5 slow false", "speed = 2, 2", "mode = fast, fast"]);
    let mut again = Host::new(options()).unwrap();
    assert_eq!(log(&mut again), ["2 fast false"]);
    let names: Vec<_> = again
        .plugins()
        .flat_map(|p| p.manifest.unwrap().settings.iter().map(|s| s.name.zh.clone()))
        .collect();
    assert_eq!(names, ["速度", "mode", "loud"]);
}

#[test]
fn the_player_changes_parameters_of_the_engine_in_the_same_file() {
    let folder = Folder::new("parameters");
    folder.write("engine/main.lua", "plugin.log('here')").write("a/main.lua", "");
    let file = folder.0.join("settings.json");
    std::fs::write(&file, r#"{ "engine": { "walk.turns": 6, "walk.turs": 7 } }"#).unwrap();
    let options = || Options { settings: Some(file.clone()), ..folder.options() };
    let mut host = Host::new(options()).unwrap();
    let turns = |host: &Host| host.world().parameters.value("walk.turns");
    assert_eq!(turns(&host), 6.0);
    let problems: Vec<_> = host.problems().into_iter().map(|p| (p.plugin, p.what)).collect();
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(problems.iter().all(|(plugin, _)| plugin == "engine"), "{problems:?}");
    assert!(problems[0].1.contains("Did you mean `walk.turns`?"), "{problems:?}");
    assert!(problems[1].1.contains("the settings of the engine have this name"), "{problems:?}");
    // Nearest to what is asked for, and still there the next time.
    assert_eq!(
        host.set("engine", "walk.turns", Choice::Number(9999.0)).unwrap(),
        Choice::Number(1000.0)
    );
    assert_eq!(turns(&Host::new(options()).unwrap()), 1000.0);
}

#[test]
fn a_changed_plugin_is_loaded_again_with_those_that_use_it() {
    let folder = Folder::new("reload");
    let base = |n: u32| {
        format!(
            "plugin.provide({{ n = {n} }}) plugin.data().loads = (plugin.data().loads or 0) + 1
            plugin.body(require('model')) plugin.on_step(function() plugin.log('base {n}') end)"
        )
    };
    folder.write("base/main.lua", &base(1));
    folder.write("base/model.lua", &format!("{BODY} return model"));
    folder.write("user/plugin.lua", "return { requires = { 'base' } }");
    folder.write(
        "user/main.lua",
        "local n = plugin.use('base').n plugin.on_step(function() plugin.log('user ' .. n) end)",
    );
    folder.write("apart/main.lua", "plugin.log('apart is loaded')");
    let mut play = folder.play();
    steps(&mut play, 1);
    assert_eq!(log(&mut play), ["apart is loaded", "base 1", "user 1"]);

    // Files have times with a coarse grain on some disks.
    std::thread::sleep(std::time::Duration::from_millis(30));
    folder.write("base/main.lua", &base(2));
    play.plugins.refresh();
    steps(&mut play, 1);
    no_problems(&mut play);
    assert_eq!(log(&mut play), ["base 2", "user 2"]);
    assert_eq!(play.plugins.world().bodies().count(), 1);

    // A mistake leaves the version before it running, whichever file it is in.
    for file in ["base/main.lua", "base/model.lua"] {
        std::thread::sleep(std::time::Duration::from_millis(30));
        let good = std::fs::read_to_string(folder.0.join(file)).unwrap();
        folder.write(file, "x = = 1");
        play.plugins.refresh();
        steps(&mut play, 1);
        let problems = play.plugins.problems();
        let text = texts(&problems);
        assert!(text.starts_with(&format!("{file}:1: ")), "{text}");
        assert!(text.contains("goes on running"), "{text}");
        assert_eq!(log(&mut play), ["base 2", "user 2"]);
        std::thread::sleep(std::time::Duration::from_millis(30));
        folder.write(file, &good);
        play.plugins.refresh();
        no_problems(&mut play);
    }

    // New and removed ones.
    folder.write("fresh/main.lua", "plugin.log('fresh is loaded')");
    std::fs::remove_dir_all(folder.0.join("base")).unwrap();
    play.plugins.refresh();
    steps(&mut play, 1);
    assert_eq!(log(&mut play), ["fresh is loaded"]);
    let Status::Refused(problem) = status(&play.plugins, "user") else { panic!() };
    assert!(problem.what.contains("not installed"), "{problem}");
    assert_eq!(play.plugins.world().bodies().count(), 0);
}

#[test]
fn data_goes_into_saved_games_and_comes_back() {
    let folder = Folder::new("save");
    folder.write(
        "a/main.lua",
        r#"
        plugin.on_step(function()
            local data = plugin.data()
            data.steps = (data.steps or 0) + 1
            data.names = data.names or { "one \"two\"\nthree", [10] = true, x = { y = 0.1 } }
        end)
        plugin.on_load = function()
            local data = plugin.data()
            plugin.log("%d %s %s %.17g", data.steps, data.names[1], tostring(data.names[10]), data.names.x.y)
        end
        "#,
    );
    let mut play = folder.play();
    steps(&mut play, 3);
    let saved = play.plugins.save().unwrap();
    steps(&mut play, 2);
    play.plugins.restore(&saved).unwrap();
    no_problems(&mut play);
    assert_eq!(log(&mut play), ["3 one \"two\"\nthree true 0.10000000000000001"]);
    assert_eq!(play.plugins.save().unwrap(), saved);
    assert!(play.plugins.restore("os.exit()").is_err());
}

#[test]
fn texts_come_in_the_language_of_the_game() {
    let folder = Folder::new("say");
    folder.write(
        "a/main.lua",
        r#"plugin.log(plugin.spaced(plugin.say("还剩 %d 个敌人", "%d enemies left", 3)))"#,
    );
    for (language, line) in
        [(Language::Chinese, "还 剩 3 个 敌 人"), (Language::English, "3 enemies left")]
    {
        let mut host = Host::new(Options { language, ..folder.options() }).unwrap();
        assert_eq!(host.log()[0].text, line);
    }
}

#[test]
fn chance_is_the_same_every_time_and_pictures_do_not_disturb_it() {
    let folder = Folder::new("chance");
    folder.write(
        "a/main.lua",
        r#"
        plugin.on_step(function() plugin.log("%.17g %d", math.random(), math.random(1, 6)) end)
        plugin.on_frame(function() math.random() end)
        "#,
    );
    let run = |frame: Ticks| {
        let mut play = folder.play();
        while play.clock().steps() < 60 {
            play.frame(frame);
        }
        no_problems(&mut play);
        let mut lines = log(&mut play);
        lines.truncate(60);
        lines
    };
    let lines = run(Ticks::STEP);
    assert_eq!(run(Ticks(Ticks::STEP.0 / 3)), lines);
    assert_eq!(run(Ticks(Ticks::STEP.0 * 4)), lines);
    let faces: std::collections::BTreeSet<_> =
        lines.iter().map(|l| l.rsplit(' ').next().unwrap()).collect();
    assert_eq!(faces.len(), 6, "{faces:?}");
}

const RUNNER: &str = r#"
local body = plugin.body({ bones = { { name = "all" } } })
local x, held = 0, false
plugin.on_step(function(step)
	for _, event in ipairs(step.events) do if event.key == "w" then held = event.down end end
	if held then x = x + plugin.settings.speed * step.length end
	body:pose({ x, 0, 0, 0, 0, 0, 1, 1, 1, 1 })
end)
"#;

const RUNNER_SETTINGS: &str = r#"return { id = "runner", version = "1", settings = {
	speed = { name = "Speed", default = 5, min = 0, max = 20 },
} }"#;

fn runner(name: &str) -> Folder {
    let folder = Folder::new(name);
    folder.write("runner/main.lua", RUNNER).write("runner/plugin.lua", RUNNER_SETTINGS);
    folder
}

fn start(folder: &Folder, values: Option<Settings>) -> Play {
    let mut play = Play::new(Host::new(Options { values, ..folder.options() }).unwrap());
    play.record();
    play
}

/// Runs to this step, some steps in each frame.
fn run(play: &mut Play, to: u64, steps: u64) {
    while play.clock().steps() < to {
        let left = to - play.clock().steps();
        play.frame(Ticks(Ticks::STEP.0 * steps.min(left)));
    }
}

#[test]
fn a_run_with_changed_settings_plays_again_bit_for_bit() {
    let folder = runner("again");
    let values = [("speed".to_owned(), Choice::Number(3.7))].into();
    let mut first = start(&folder, Some([("runner".to_owned(), values)].into()));
    first.input.press(key("w"), Ticks::default());
    run(&mut first, 40, 1);
    assert_eq!(first.set("runner", "speed", Choice::Number(99.0)).unwrap(), Choice::Number(20.0));
    run(&mut first, 90, 3);
    first.set("runner", "speed", Choice::Number(0.1)).unwrap();
    run(&mut first, 120, 1);
    // Nothing runs after this any more, and it still belongs to the recording.
    first.set("runner", "speed", Choice::Number(9.0)).unwrap();
    first.input.release(key("w"), first.clock().now());

    let path = folder.0.join("run.json");
    first.recording().unwrap().write(&path).unwrap();
    let kept = Recording::read(&path).unwrap();
    assert_eq!((kept.results.len(), kept.changed.len(), kept.events.len()), (120, 3, 2));

    // Other frames, so the changes come between two steps of one frame.
    let mut second = start(&folder, Some(kept.settings.clone()));
    second.replay(&kept);
    run(&mut second, 120, 5);
    second.end_replay();
    assert_eq!(second.recording().unwrap().results, kept.results);
    assert_eq!(second.recording().unwrap().changed, kept.changed);

    // Both go on in the same way.
    run(&mut first, 130, 1);
    run(&mut second, 130, 1);
    assert_eq!(second.recording().unwrap().results, first.recording().unwrap().results);

    // What the player has done himself is the same input when it is played again.
    let mut played = start(&folder, None);
    for (name, from) in [("w", 0), ("a", 6), ("space", 12)] {
        let now = played.clock().now();
        played.input.of_player().press(key(name), now);
        run(&mut played, from + 3, 1);
        let now = played.clock().now();
        played.input.of_player().release(key(name), now);
        run(&mut played, from + 6, 1);
    }
    let first = Recording::parse(&played.recording().unwrap().text()).unwrap();
    let mut again = start(&folder, Some(first.settings.clone()));
    again.replay(&first);
    run(&mut again, 18, 1);
    assert_eq!(again.recording().unwrap().events, first.events);

    // One key a step later: the runs part exactly there.
    let mut third = start(&folder, Some(kept.settings.clone()));
    let mut other = kept.clone();
    let (key, time) = (key("w"), Ticks::of_step(60));
    other.events.push(Event { time, key, change: Change::Up, hand: Hand::Tool });
    third.replay(&other);
    run(&mut third, 120, 1);
    let results = third.recording().unwrap().results;
    let parting = results.iter().zip(&kept.results).position(|(a, b)| a != b);
    assert_eq!(parting, Some(59));
}

#[test]
fn a_recorded_setting_that_is_gone_is_reported() {
    let folder = runner("gone");
    let mut play = folder.play();
    let text = r#"{"version": 1, "events": [], "changed": [{"step": 2, "plugin": "runner", "setting": "size", "value": 1}]}"#;
    play.replay(&Recording::parse(text).unwrap());
    run(&mut play, 3, 1);
    let problems = play.plugins.problems();
    assert_eq!(problems.len(), 1);
    assert!(problems[0].what.contains("size"), "{}", problems[0]);
}

#[test]
fn somebody_outside_gets_the_same_answers_as_a_plugin() {
    let mut host = Host::with_world(Options::default(), |world| {
        let corners = [[-9.0, -9.0, 1.5], [9.0, -9.0, 1.5], [0.0, 9.0, 1.5]].map(Into::into);
        world.scene.add_shape(&corners, "grass");
    })
    .unwrap();
    let mut ask = |path: &str, arguments: Value| {
        let function = FUNCTIONS.iter().find(|function| function.path == path).unwrap();
        host.ask(function, arguments.as_object().unwrap()).map_err(|why| why.en)
    };
    let ground = ask("plugin.scene.ground", json!({ "x": 0, "y": 0, "z": 3, "reach": 5 })).unwrap();
    assert_eq!((&ground["z"], &ground["material"]), (&json!(1.5), &json!("grass")));
    let far = json!({ "x": 50, "y": 0, "z": 3, "reach": 5 });
    assert_eq!(ask("plugin.scene.ground", far), Ok(Value::Null));
    assert!(ask("plugin.scene.ground", json!({ "x": 0 })).unwrap_err().contains("needs y"));
    assert!(ask("plugin.on_step", json!({})).unwrap_err().contains("only for plugins"));
}

/// The way that `docs/script.md` shows.
#[test]
fn somebody_who_leaves_the_scene_is_brought_back() {
    let folder = Folder::new("brought-back");
    folder.write(
        "walker/main.lua",
        "local scene = plugin.scene
local corners = { -5, -5, 0, 5, -5, 0, 5, 5, 0, -5, -5, 0, 5, 5, 0, -5, 5, 0 }
scene.add_shape(corners, 'stone')
local x, y, z, last, returns, lowest = 0, 0, 0, nil, 0, 0
plugin.on_step(function()
    local on_the_ground = scene.ground(x, y, z + 0.1, 0.2) ~= nil
    if scene.ground(x, y, z, 10000) then
        if on_the_ground then last = { x, y, z } end
    elseif last then
        x, y, z = last[1], last[2], last[3]
        returns = returns + 1
    end
    lowest = math.min(lowest, z)
    x = x + 0.5
    if not scene.ground(x, y, z + 0.1, 0.2) then z = z - 1 end
    plugin.log(returns .. ' ' .. lowest)
end)",
    );
    let mut play = folder.play();
    steps(&mut play, 100);
    no_problems(&mut play);
    let lines = log(&mut play);
    let (returns, lowest) = lines.last().unwrap().split_once(' ').unwrap();
    assert!(returns.parse::<u32>().unwrap() > 10, "{returns}");
    assert_eq!(lowest, "0");
}
