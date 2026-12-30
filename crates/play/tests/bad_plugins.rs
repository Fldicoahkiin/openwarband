//! Mistakes in plugins: none stops the engine or the other plugins, and each is told so that it can
//! be mended.

#[allow(dead_code)]
mod support;

use openwarband_play::{Host, Options, Play, Problem, Status};
use std::time::Duration;
use support::{Folder, deep, log, no_problems, status, steps};

const MODEL: &str = "local model = { bones = { { name = 'hips' }, { name = 'head' } } }\n";

/// Bytes that are filled in a moment.
const SMALL: usize = 64 << 20;

/// Loads one broken plugin beside one that works, runs ten steps and gives the first problem. There is
/// time enough for everything that comes to an end, however slow the machine is.
fn broken(name: &str, main: &str) -> (Problem, bool) {
    broken_within(name, main, Duration::from_secs(60))
}

/// The same with a limit that something without an end reaches soon.
fn endless(name: &str, main: &str) -> (Problem, bool) {
    broken_within(name, main, Duration::from_millis(200))
}

fn broken_within(name: &str, main: &str, step_limit: Duration) -> (Problem, bool) {
    let folder = Folder::new(name);
    folder.write("broken/main.lua", main);
    folder.write("fine/main.lua", "plugin.on_step(function(s) plugin.log(s.number) end)");
    let load_limit = step_limit * 2;
    let options = Options { step_limit, load_limit, memory: SMALL, ..folder.options() };
    let mut play = Play::new(Host::new(options).unwrap());
    steps(&mut play, 10);
    let numbers: Vec<String> = (1..=10).map(|n| n.to_string()).collect();
    assert_eq!(log(&mut play), numbers, "the other plugin did not go on beside {name}");
    let problems = play.plugins.problems();
    let first = problems.first().unwrap_or_else(|| panic!("nobody noticed {name}")).clone();
    println!("{name}\n  {}", first.to_string().replace('\n', "\n  "));
    (first, *status(&play.plugins, "broken") == Status::Running)
}

#[track_caller]
fn told(problem: &Problem, line: u32, words: &[&str]) {
    let text = problem.to_string();
    assert_eq!(
        (problem.file.as_deref(), problem.line),
        (Some("broken/main.lua"), Some(line)),
        "{text}"
    );
    for word in words {
        assert!(text.contains(word), "{word:?} is not in: {text}");
    }
    assert!(problem.fix.is_some(), "no advice: {text}");
}

#[test]
fn a_line_that_is_not_lua() {
    let (problem, running) = broken("syntax", "local x = 1\nif x then\n  x = 2\n");
    told(&problem, 4, &["'end' expected", "missing end"]);
    assert!(!running);
    let (problem, _) = broken("symbol", "local x = 1\nx == 2\n");
    told(&problem, 2, &[]);
}

#[test]
fn loops_without_an_end() {
    deep(|| {
        // LuaJIT compiles the first ones into machine code, where the engine has to be let in.
        for (name, body, line) in [
            ("loop-empty", "while true do end", 2),
            ("loop-counting", "local x = 0\nwhile true do x = x + 1 end", 3),
            ("loop-calls", "local function f(n) return f(n + 1) end f(1)", 2),
            ("loop-pcall", "while true do pcall(function() while true do end end) end", 2),
            ("loop-lists", "local t = {}\nwhile true do t[1] = { t[1] and 1 } end", 3),
            ("loop-engine", "while true do plugin.scene.ground(0, 0, 0, 1) end", 2),
            ("loop-thread", "coroutine.wrap(function() while true do end end)()", 2),
        ] {
            for (when, main) in [
                ("load", format!("--\n{body}")),
                ("step", format!("plugin.on_step(function()\n{body}\nend)")),
                ("frame", format!("plugin.on_frame(function()\n{body}\nend)")),
            ] {
                let (problem, running) = endless(&format!("{name}-{when}"), &main);
                told(&problem, line, &["took too long", "loop"]);
                assert!(!running, "{name} goes on");
            }
        }
    });
}

#[test]
fn functions_that_call_themselves_without_an_end() {
    deep(|| {
        for (name, body) in [
            ("deep-plain", "local function f(x) return 1 + f(x) end f(1)"),
            ("deep-two", "local g local function f() g() g() end g = function() f() f() end f()"),
            ("deep-gsub", "local function f() return (('x'):gsub('.', f)) end f()"),
            (
                "deep-sort",
                "local function f(a, b) table.sort({ 3, 2, 1 }, f) return a < b end f(1, 2)",
            ),
            (
                "deep-index",
                "local t = setmetatable({}, {}) getmetatable(t).__index = function(t, k) return t[k .. 'x'] end local x = t.a",
            ),
            (
                "deep-tostring",
                "local t = setmetatable({}, {}) getmetatable(t).__tostring = function(t) return tostring(t) .. '' end tostring(t)",
            ),
            ("deep-pcall", "local function f() pcall(f) error('again') end f()"),
        ] {
            let main = format!("plugin.on_step(function()\n{body}\nend)");
            // Whoever catches every error and goes on is broken off by the time.
            if name == "deep-pcall" {
                let (problem, _) = endless(name, &main);
                assert_eq!(problem.line, Some(2), "{problem}");
            } else {
                let (problem, _) = broken(name, &main);
                told(&problem, 2, &["stack overflow", "calls itself"]);
            }
        }
    });
}

#[test]
fn more_memory_than_there_is() {
    deep(|| {
        let (problem, running) = broken(
            "memory",
            "local s = 'x'\nplugin.on_step(function()\nwhile true do s = s .. s end\nend)",
        );
        assert!(problem.what.contains("memory") || problem.what.contains("too long"), "{problem}");
        assert!(running || problem.note.is_some());
    });
}

/// With enough time it is always the memory that ends, and all other plugins need some of it.
#[test]
fn a_plugin_that_has_taken_all_memory_is_stopped_at_once() {
    deep(|| {
        for (name, start, more) in [
            ("memory-text", "local s = 'x'", "while true do s = s .. s end"),
            (
                "memory-list",
                "local all = {}",
                "while true do all[#all + 1] = ('x'):rep(1000000) .. #all end",
            ),
            ("memory-small", "local all = {}", "for i = 1, 1e9 do all[i] = { i } end"),
        ] {
            let main = format!("{start}\nplugin.on_step(function()\n{more}\nend)");
            let (problem, running) = broken(name, &main);
            assert!(problem.what.contains("not enough memory"), "{problem}");
            told(
                &problem,
                2,
                &["function that begins here", "grows without an end", "is stopped", "have memory"],
            );
            assert!(!running, "{problem}");
        }
    });
}

/// The same holds outside of steps, and what was taken is there again for the others.
#[test]
fn a_setting_can_take_all_memory_too() {
    deep(|| {
        let folder = Folder::new("memory-setting");
        let manifest =
            "return { id = 'broken', version = '1', settings = { size = { default = 1 } } }";
        folder.write("broken/plugin.lua", manifest);
        folder.write(
            "broken/main.lua",
            "local all = {}\nfunction plugin.on_setting()\nfor i = 1, 1e9 do all[i] = { i } end\nend",
        );
        folder.write(
            "fine/main.lua",
            "plugin.on_step(function(s) plugin.log(#('x'):rep(20000000)) end)",
        );
        let step_limit = Duration::from_secs(60);
        let options = Options { step_limit, memory: SMALL, ..folder.options() };
        let mut play = Play::new(Host::new(options).unwrap());
        play.plugins.set("broken", "size", openwarband_play::Choice::Number(2.0)).unwrap();
        steps(&mut play, 2);
        let problems = play.plugins.problems();
        assert_eq!(problems.len(), 1, "{problems:?}");
        told(&problems[0], 2, &["grows without an end", "have memory"]);
        assert!(matches!(status(&play.plugins, "broken"), Status::Stopped(_)));
        assert_eq!(log(&mut play), ["20000000", "20000000"]);
    });
}

/// An author saves a file many times. What the plugin had before each time has to go, also when
/// another plugin still has one of its functions.
#[test]
fn a_plugin_that_is_loaded_again_and_again_leaves_nothing_behind() {
    deep(|| {
        let folder = Folder::new("memory-again");
        folder.write(
            "large/main.lua",
            "local all = ('x'):rep(6000000)\nplugin.provide({ listen = function(f) kept = plugin.callback(f) end, size = function() return #all end })",
        );
        folder.write("large/plugin.lua", "return { id = 'large', version = '1' }");
        folder.write(
            "small/plugin.lua",
            "return { id = 'small', version = '1', requires = { large = '>=1' } }",
        );
        folder.write(
            "small/main.lua",
            "local mine = ('y'):rep(3000000)\nplugin.use('large').listen(function() return #mine end)\nplugin.on_step(function() plugin.log(plugin.use('large').size()) end)",
        );
        let options = Options { memory: SMALL, ..folder.options() };
        let mut play = Play::new(Host::new(options).unwrap());
        // Four times as much as there is altogether.
        for _ in 0..40 {
            play.plugins.reload("large");
            steps(&mut play, 1);
            let problems = play.plugins.problems();
            assert!(problems.is_empty(), "{}", problems[0]);
        }
        assert_eq!(log(&mut play), vec!["6000000"; 40]);
    });
}

#[test]
fn poses_that_are_none() {
    let pose = |change: &str| {
        format!(
            "{MODEL}local body = plugin.body(model)
local values = {{}}
plugin.on_step(function(step)
    for i = 0, 1 do for k, v in ipairs({{ 0, 0, 0, 0, 0, 0, 1, 1, 1, 1 }}) do values[i * 10 + k] = v end end
    {change}
    body:pose(values)
end)"
        )
    };
    let (problem, running) = broken("nan", &pose("values[17] = 0 / 0"));
    told(
        &problem,
        7,
        &["number 17 of values is NaN", "bone 2 \"head\"", "turn w", "division by zero"],
    );
    // Five times in a row are enough.
    assert!(!running);
    told(&broken("inf", &pose("values[2] = 1 / 0")).0, 7, &["bone 1 \"hips\", place y"]);
    told(&broken("zero-turn", &pose("values[7] = 0")).0, 7, &["0 0 0 1 is no turn"]);
    told(
        &broken("few", &pose("for i = 11, 20 do values[i] = nil end")).0,
        7,
        &["10 numbers", "2 bones take 20", "bone 2 \"head\""],
    );
    told(
        &broken("many", &pose("for i = 21, 30 do values[i] = 1 end")).0,
        7,
        &["30 numbers", "2 bones take 20"],
    );
    let (problem, _) = broken("hole", &pose("values[5] = 'x'"));
    assert!(problem.what.contains("number 5 of values is the text \"x\""), "{problem}");
    assert_eq!(problem.line, Some(7));
}

#[test]
fn wrong_arguments_are_named() {
    for (name, call, words) in [
        ("arg-nil", "plugin.scene.ground(1, 2)", "z has to be a number, not nil"),
        ("arg-nan", "plugin.scene.ground(1, 0 / 0, 2, 3)", "y has to be a number, not no number"),
        (
            "arg-reach",
            "plugin.scene.ray(0, 0, 0, 1, 0, 0, -3)",
            "reach has to be a number above 0, not -3",
        ),
        (
            "arg-list",
            "plugin.scene.add_shape({ 1, 2, 3 })",
            "3 numbers, which is not a multiple of 9",
        ),
        ("arg-function", "plugin.on_step(12)", "f has to be a function, not 12"),
        (
            "arg-model",
            "plugin.body({ bones = { {} }, parts = { { bone = 'tail', corners = {} } } })",
            "there is no bone the text \"tail\"",
        ),
        ("arg-colon", "local s = plugin.shapes() s.triangles({})", "write shapes:triangles(...)"),
        (
            "arg-blend",
            "plugin.shapes():triangles({}, { blend = 'glow' })",
            "\"mix\", \"add\", \"mark\"",
        ),
        (
            "arg-soft",
            "plugin.shapes():triangles({}, { blend = 'mark', soft = 1 })",
            "soft means nothing here: this blend has reach",
        ),
        (
            "arg-far",
            "plugin.shapes():triangles({}, { blend = 'mark', reach = -1 })",
            "reach has to be a number from 0 to 100",
        ),
        ("arg-view", "plugin.set_view({ fov = 50 })", "math.rad(50)"),
        ("arg-path", "plugin.body('../other/hero.glb')", "outside the folder"),
        ("arg-require", "require('core.missing')", "core/missing.lua is not in the folder"),
    ] {
        let (problem, running) = broken(name, &format!("local a = 1\n{call}\n"));
        assert_eq!(
            (problem.file.as_deref(), problem.line),
            (Some("broken/main.lua"), Some(2)),
            "{problem}"
        );
        assert!(problem.what.contains(words), "{words:?} is not in: {problem}");
        assert!(!running);
    }
}

#[test]
fn an_error_now_and_then_does_not_stop_a_plugin() {
    let folder = Folder::new("now-and-then");
    folder.write(
        "a/main.lua",
        "plugin.on_step(function(step)
    if step.number % 5 ~= 0 then local x = nil; x.y = 1 end
end)",
    );
    folder.write("b/plugin.lua", "return { vital = true }");
    folder.write("b/main.lua", "plugin.on_step(function() error('always') end)");
    let mut play = folder.play();
    steps(&mut play, 20);
    assert_eq!(*status(&play.plugins, "a"), Status::Running);
    assert_eq!(*status(&play.plugins, "b"), Status::Running, "it says that it is vital");
    let problems = play.plugins.problems();
    assert_eq!(problems.len(), 16 + 20);
    let first = problems.iter().find(|p| p.plugin == "a").unwrap();
    assert_eq!(first.line, Some(2));
    assert!(first.to_string().contains("check its spelling"), "{first}");
}

#[test]
fn manifests_with_mistakes() {
    let refused = |name: &str, text: &str| {
        let folder = Folder::new(name);
        folder.write("broken/plugin.lua", text);
        folder.write("broken/main.lua", "");
        let host = folder.host();
        let Status::Refused(problem) = status(&host, "broken").clone() else { panic!("{name}") };
        println!("{problem}");
        problem.to_string()
    };
    assert!(refused("man-syntax", "return { id = ").starts_with("broken/plugin.lua:1: "));
    assert!(refused("man-none", "local x = 1").contains("has to return a table"));
    assert!(
        refused("man-id", "return { id = 'other' }").contains("the folder is named \"broken\"")
    );
    assert!(refused("man-version", "return { version = 'new' }").contains("numbers with dots"));
    assert!(
        refused("man-setting", "return { settings = { speed = {} } }").contains("needs a default")
    );
    assert!(
        refused("man-engine", "return { openwarband = '>=9' }").contains("needs OpenWarband >=9")
    );
    assert!(refused("man-native", "return { native = true }").contains("library of its own"));
}

/// The library of C ends the program on Windows at a letter that it does not know.
#[test]
fn dates_that_nobody_can_write() {
    let folder = Folder::new("dates");
    folder.write(
        "a/main.lua",
        r#"
        for _, text in ipairs({ "%", "%Q", "%Ez", "%5", "%!", "!%", "%Y%", "%#", "%\0", "%%%", "%Od", "%\n", 5, {}, true }) do
            local ok, why = pcall(os.date, text)
            if ok then error(tostring(text) .. " goes through") end
        end
        assert(os.date("%Y-%m-%d", 0):find("^19[67]%d%-") and os.date("!%H:%M %%", 3600) == "01:00 %")
        assert(os.date("!*t", 0).year == 1970 and #os.date() > 0 and #os.date(nil, 0) > 0)
        os.date(("%c"):rep(3000))
        for _, time in ipairs({ -1, -1e10, 1e12, 1e18, 1e300, 0 / 0, 1 / 0, -1 / 0 }) do pcall(os.date, "%c", time) pcall(os.date, "*t", time) end
        for _, year in ipairs({ -1e9, -1, 0, 1e4, 1e9, 1e300, 0 / 0 }) do
            pcall(os.time, { year = year, month = 1, day = 1 })
            pcall(os.time, { year = 2024, month = year, day = year, hour = year, min = year, sec = year })
        end
        plugin.log("through")
        "#,
    );
    let mut play = folder.play();
    no_problems(&mut play);
    assert_eq!(log(&mut play), ["through"]);
}
