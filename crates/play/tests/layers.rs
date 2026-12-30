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
    assert_eq!(asked["asked"][0]["plugin"], "sly");
    let answer = desk.ask("agree 1", &Who::Player).unwrap();
    assert_eq!(answer["plugins"][0]["on"], false);
}
