//! Plugins that change the module that is played, and what other plugins can know and ask about them.

#[path = "../../script/tests/scripts/support.rs"]
#[allow(dead_code)]
mod small;
#[allow(dead_code)]
mod support;

use openwarband_layers::Who;
use openwarband_play::{Desk, Host, Module, Places, Play, Status, Translation};
use small::Module as Small;
use support::{Folder, log, no_problems, status, steps};

/// A game with a small module and all plugins of the folder over it.
fn game(folder: &Folder) -> Play {
    Small::default()
        .script("game_start", "assign $begun 41")
        .write(&folder.0.join("Modules/Small"));
    folder.write("Modules/Small/module.ini", "");
    let places = Places {
        game: folder.0.clone(),
        module: "Small".into(),
        plugins: vec![folder.0.join("plugins")],
        setups: Some(folder.0.join("setups")),
        ..Places::default()
    };
    let mut desk = Desk::open(places).unwrap();
    let laid = desk.laid().unwrap();
    let module = Module::open_translated(&laid.folder, Translation::default()).unwrap();
    let mut options = folder.options();
    options.folders = vec![folder.0.join("plugins")];
    options.module = Some("Small".into());
    let fill = |world: &mut openwarband_play::World| {
        world.desk = Some(desk);
        world.enter(module);
    };
    Play::new(Host::with_world(options, fill).unwrap())
}

const CHANGES: &str =
    "return { script_game_start = { run = { after = { { \"assign\", \"$g_moon\", 7 } } } } }";

#[test]
fn a_plugin_without_code_changes_what_the_scripts_do() {
    let folder = Folder::new("layers-changes");
    folder.write("plugins/moon/changes.lua", CHANGES);
    folder.write(
        "plugins/reader/main.lua",
        "plugin.on_step(function(step)
            if step.number == 2 then
                print(game.gvar.begun, game.gvar.g_moon)
                print(plugin.layers('who script_game_start').steps[2].does)
            end
        end)",
    );
    let mut play = game(&folder);
    no_problems(&mut play);
    assert_eq!(*status(&play.plugins, "moon"), Status::Running);
    steps(&mut play, 2);
    let lines = log(&mut play);
    assert_eq!(lines[0], "41\t7");
    assert_eq!(lines[1], "puts 1 operations behind");
}

#[test]
fn a_plugin_whose_changes_do_not_fit_is_not_loaded_either() {
    let folder = Folder::new("layers-refused");
    folder.write("plugins/wrong/changes.lua", "return { script_gone = { run = {} } }");
    folder.write("plugins/wrong/main.lua", "print('runs')");
    folder.write("plugins/other/plugin.lua", "return { requires = { 'wrong' } }");
    folder.write("plugins/other/main.lua", "print('runs')");
    let mut play = game(&folder);
    assert_eq!(log(&mut play), [""; 0]);
    let Status::Refused(problem) = status(&play.plugins, "wrong") else { panic!("it is loaded") };
    assert!(problem.to_string().contains("there is no `script_gone`"), "{problem}");
    assert!(matches!(status(&play.plugins, "other"), Status::Refused(_)));
}

#[test]
fn the_code_of_a_plugin_cannot_switch_others_without_the_player() {
    let folder = Folder::new("layers-consent");
    folder.write("plugins/moon/changes.lua", CHANGES);
    folder.write(
        "plugins/sly/main.lua",
        "print(plugin.layers('off moon').asked)
        print(plugin.layers('list').plugins[1].on)
        print(pcall(plugin.layers, 'export Mine'))
        print(pcall(plugin.layers, 'agree 1'))",
    );
    let mut play = game(&folder);
    no_problems(&mut play);
    let lines = log(&mut play);
    // The player reads what is wanted, and how to agree.
    assert!(lines[0].starts_with("off moon: the player has to agree"), "{lines:?}");
    assert_eq!(lines[1..3], ["off moon", "true"]);
    assert!(lines[3..].iter().all(|line| line.contains("is not allowed from here")), "{lines:?}");
    let mut world = play.plugins.world_mut();
    let desk = world.desk.as_mut().unwrap();
    let asked = desk.ask("asked", &Who::Player).unwrap();
    assert_eq!(asked["asked"][0]["by"], "plugin sly");
    let answer = desk.ask("agree 1", &Who::Player).unwrap();
    assert_eq!(answer["plugins"][0]["on"], false);
}

#[test]
fn a_plugin_that_works_its_manifest_out_with_lua_runs_with_a_module_too() {
    let folder = Folder::new("layers-computed");
    let computed = "local major = 1 return { version = major .. '.5' }";
    folder.write("plugins/computed/plugin.lua", computed);
    folder.write("plugins/computed/main.lua", "print('runs')");
    folder.write("plugins/friend/plugin.lua", "return { requires = { computed = '>=1.2' } }");
    folder.write("plugins/friend/main.lua", "print('runs')");
    // Changes are laid before there is any Lua, so whoever has some, and whoever he needs, has to say plainly
    // what he is.
    folder.write("plugins/moon/plugin.lua", "return { requires = { computed = '>=1.2' } }");
    folder.write("plugins/moon/changes.lua", CHANGES);
    folder.write("plugins/both/plugin.lua", computed);
    folder.write("plugins/both/changes.lua", CHANGES);
    let play = game(&folder);
    assert_eq!(*status(&play.plugins, "computed"), Status::Running);
    assert_eq!(*status(&play.plugins, "friend"), Status::Running);
    let Status::Refused(problem) = status(&play.plugins, "moon") else { panic!("it is loaded") };
    assert!(problem.to_string().contains("computed/plugin.lua has to be plain data"), "{problem}");
    let Status::Refused(problem) = status(&play.plugins, "both") else { panic!("it is loaded") };
    assert!(problem.to_string().contains("both/plugin.lua:1"), "{problem}");
}

#[test]
fn a_manifest_that_is_put_right_while_the_game_runs_counts() {
    let folder = Folder::new("layers-right");
    folder.write("plugins/late/plugin.lua", "return { requires = { 'nobody' } }");
    folder.write("plugins/late/main.lua", "print('runs')");
    folder.write("plugins/wrong/changes.lua", "return { trp_nobody = { level = 1 } }");
    folder.write("plugins/friend/plugin.lua", "return { requires = { 'wrong' } }");
    folder.write("plugins/friend/main.lua", "print('runs')");
    let mut play = game(&folder);
    assert!(matches!(status(&play.plugins, "late"), Status::Refused(_)));
    // Whoever needs one whose changes do not fit is not loaded either.
    let Status::Refused(problem) = status(&play.plugins, "friend") else { panic!("it is loaded") };
    assert!(problem.to_string().contains("wrong"), "{problem}");
    folder.write("plugins/late/plugin.lua", "return { version = '1.0' }");
    play.plugins.refresh();
    assert_eq!(*status(&play.plugins, "late"), Status::Running);
}

#[test]
fn a_manifest_that_is_broken_for_the_changes_is_broken_for_the_code() {
    let folder = Folder::new("layers-broken");
    let good = "return { version = '1.0' }";
    folder.write("plugins/long/plugin.lua", &format!("{good}{}", " ".repeat(2 << 20)));
    folder.write("plugins/long/main.lua", "print('runs')");
    folder.write("plugins/engine/main.lua", "print('runs')");
    folder.write("plugins/options/main.lua", "print('runs')");
    folder.write("plugins/odd/main.lua", "print('runs')");
    let odd = folder.0.join("plugins/odd/plugin.lua");
    std::fs::write(odd, [good.as_bytes(), b" -- \xff"].concat()).unwrap();
    let play = game(&folder);
    for id in ["long", "engine", "options", "odd"] {
        assert!(matches!(status(&play.plugins, id), Status::Refused(_)), "{id}");
    }
}
