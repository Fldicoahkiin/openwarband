//! Scripts that name what they should not reach, and pass more than anybody needs.

#[allow(dead_code)]
mod support;

use openwarband_play::{Host, Options, Play, Status};
use std::time::{Duration, Instant};
use support::{Folder, log, no_problems, status};

/// Paths that lead out of the folder of a plugin, in the notation of Lua.
const OUTSIDE: &str = r#"{
    "\\\\server\\share\\a.ogg", "//server/share/a.ogg", "\\\\?\\UNC\\server\\share\\a.ogg",
    "C:a.ogg", "C:\\a.ogg", "..\\a.ogg", "../a.ogg", "x/../../a.ogg", "/a.ogg", "\\a.ogg",
    "a.ogg:stream", "NUL", "com1.ogg", "a.ogg.", ("a/"):rep(1000000),
}"#;

#[test]
fn nobody_looks_at_a_path_that_leads_out() {
    let folder = Folder::new("paths-outside");
    let script = r#"
        local ways = {
            read = function(path) local f, why = io.open(path) assert(f, why) end,
            lines = function(path) io.lines(path) end,
            dofile = dofile,
            loadfile = function(path) assert(loadfile(path)) end,
            require = require,
            body = plugin.body,
            model = function(path) plugin.scene.add_model(path, 0, 0, 0, 0) end,
            sound = plugin.sound,
            sounds = function(path) plugin.sound({ path }) end,
        }
        local count = 0
        for name, way in pairs(ways) do
            for i, path in ipairs(OUTSIDE) do
                local fine, why = pcall(way, path)
                assert(not fine, name .. " takes path " .. i)
                assert(#why < 500, name .. " talks too much about path " .. i)
                count = count + 1
            end
        end
        plugin.log(count)
    "#;
    folder.write("a/main.lua", &script.replace("OUTSIDE", OUTSIDE));
    let mut play = folder.play();
    no_problems(&mut play);
    assert_eq!(log(&mut play), ["135"]);
    // `require` puts `.lua` behind a name, which may then be one of a file in the folder.
    let watched: Vec<_> = play.plugins.watched_files().collect();
    assert!(watched.iter().all(|path| path.starts_with(&folder.0)), "{watched:?}");
    assert!(watched.len() < 10, "{watched:?}");
}

#[test]
fn a_missing_file_is_watched_and_loads_the_plugin_when_it_comes() {
    let folder = Folder::new("paths-missing");
    folder.write("a/main.lua", r#"plugin.sound({ "sounds\\later.ogg" }) plugin.log("here")"#);
    let options = Options { sounds: Some(Box::new(|_| Ok(1.0))), ..folder.options() };
    let mut play = Play::new(Host::new(options).unwrap());
    let problems = play.plugins.problems();
    assert!(support::texts(&problems).contains("not in the folder"));
    let place = folder.0.join("a").join("sounds").join("later.ogg");
    assert!(play.plugins.watched_files().any(|path| path == place));
    folder.write("a/sounds/later.ogg", "");
    play.plugins.refresh();
    no_problems(&mut play);
    assert_eq!(log(&mut play), ["here"]);
}

#[test]
fn long_lists_and_names_are_refused_before_they_are_copied() {
    let folder = Folder::new("long-lists");
    folder.write("a/b.ogg", "").write(
        "a/main.lua",
        r#"
        -- One text of 50 MB, named a hundred thousand times.
        local long = ("x"):rep(50000000)
        local many, bones = {}, {}
        for i = 1, 100000 do many[i] = long bones[i] = { name = long } end
        local function try(f, ...) plugin.log((select(2, pcall(f, ...)))) end
        try(plugin.sound, many)
        try(plugin.sound, { "b.ogg", long })
        try(plugin.sound, long)
        try(plugin.body, { bones = bones })
        bones = { { name = "hips" }, { name = long } }
        try(plugin.body, { bones = bones })
        try(plugin.scene.add_shape, { 0, 0, 0, 1, 0, 0, 0, 1, 0 }, long)
        try(function() plugin.shapes():triangles({}, { blend = long }) end)
        plugin.log(long)
        "#,
    );
    let start = Instant::now();
    let mut play = folder.play();
    no_problems(&mut play);
    let lines = log(&mut play);
    let wanted = [
        "files has 100000 paths; there have to be 1 to 64",
        "the path has 50000000 bytes; 1000 are the most",
        "the path has 50000000 bytes; 1000 are the most",
        "model.bones has 100000 entries; 65535 are the most",
        "model.bones[2] has 50000000 bytes; 200 are the most",
        "material has 50000000 bytes; 200 are the most",
        "blend is",
        "xxxx",
    ];
    assert_eq!(lines.len(), wanted.len());
    for (line, wanted) in lines.iter().zip(wanted) {
        assert!(line.contains(wanted), "{line}\n{wanted}");
        assert!(line.len() < 11_000, "{}", line.len());
    }
    // Copying all of it would take five terabytes.
    assert!(start.elapsed() < Duration::from_secs(120), "{:?}", start.elapsed());
}

#[test]
fn manifests_with_long_lists_are_refused() {
    // A list of so many entries, which `i` counts.
    let many = |count: u32, entry: &str| {
        format!("(function() local l = {{}} for i = 1, {count} do {entry} end return l end)()")
    };
    let named = many(1001, "l[i] = 'a' .. i");
    let cases = [
        ("modules", format!("modules = {named}"), "1000"),
        ("requires", format!("requires = {named}"), "1000"),
        ("settings", format!("settings = {}", many(1001, "l['a' .. i] = { default = 1 }")), "1000"),
        (
            "choices",
            format!("settings = {{ one = {{ choices = {} }} }}", many(101, "l[i] = i")),
            "settings.one.choices has 101 entries; 100 are the most",
        ),
        (
            "choice",
            "settings = { one = { choices = { ('x'):rep(1000) } } }".to_owned(),
            "settings.one.choices has 1000 bytes; 200 are the most",
        ),
        (
            "together",
            format!("settings = {}", many(900, "l['a' .. i] = { choices = { 1, 2, 3, 4, 5 } }")),
            "all lists together may have 5000 entries",
        ),
        (
            "texts",
            format!("settings = {}", many(100, "l['a' .. i] = { default = ('x'):rep(9000) }")),
            "all texts 500000 bytes",
        ),
        (
            "name",
            "after = { ('x'):rep(1000) }".to_owned(),
            "after has 1000 bytes; 200 are the most",
        ),
        ("main", r"main = '\\\\server\\share\\main.lua'".to_owned(), "outside the folder"),
    ];
    let folder = Folder::new("long-manifests");
    for (id, fields, _) in &cases {
        folder.write(&format!("{id}/plugin.lua"), &format!("return {{ {fields} }}"));
        folder.write(&format!("{id}/main.lua"), "");
    }
    let play = folder.play();
    for (id, _, wanted) in cases {
        let Status::Refused(problem) = status(&play.plugins, id) else { panic!("{id} is loaded") };
        let text = problem.to_string();
        assert!(text.contains(wanted), "{id}: {text}");
    }
}
