//! Starts the program itself, as a player does, and reads what it prints. It needs neither the game nor a graphics
//! card: the folder of the game has small modules under the names in the pages.

#[path = "../../script/tests/scripts/support.rs"]
#[allow(dead_code)]
mod small;

use openwarband_layers::{Desk, Places, Who};
use openwarband_words::arguments;
use small::Module as Small;
use std::{
    path::{Path, PathBuf},
    process::Command,
};

/// A plugin with something for the campaign: three soldiers of a new kind, and a message that counts them.
const GUARD: &str = r#"return {
	trp_guard = { like = "trp_recruit" },
	script_game_start = { run = { after = {
		{ "party_add_members", "p_main", "trp_guard", 3 },
		{ "party_count_members_of_type", "reg0", "p_main", "trp_guard" },
		{ "display_message", "@guards here: {reg0}" },
	} } },
}"#;
const COUNTED: &str = "guards here: 3";

/// A folder with everything that a player has, and nothing of the one who runs the tests.
struct Home(PathBuf);

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Home {
    fn new(name: &str) -> Self {
        let folder = format!("openwarband-outside-{name}-{}", std::process::id());
        let home = Self(std::env::temp_dir().join(folder));
        for module in ["Native", "Prophesy of Pendor", "MyModule"] {
            let folder = home.0.join("game/Modules").join(module);
            Small::default().script("game_start", "assign $begun 1").write(&folder);
            home.write(&format!("game/Modules/{module}/module.ini"), "");
        }
        home
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// The folder in which the engine keeps what belongs to this player.
    fn own(&self) -> PathBuf {
        let folder = match std::env::consts::OS {
            "macos" => "Library/Application Support",
            _ => "own",
        };
        self.0.join(folder).join("openwarband")
    }

    fn has_plugin(&self, folder: &Path) {
        std::fs::create_dir_all(folder.join("guard")).unwrap();
        std::fs::write(folder.join("guard/changes.lua"), GUARD).unwrap();
    }

    /// What the program prints in a moment without a window.
    fn run<'a>(&self, arguments: impl IntoIterator<Item = &'a str>) -> String {
        let arguments: Vec<&str> = arguments.into_iter().collect();
        let output = Command::new(env!("CARGO_BIN_EXE_openwarband-window"))
            .args(&arguments)
            .args(["--headless", "0.2", "--blind", "--language", "en"])
            .current_dir(&self.0)
            .env("HOME", &self.0)
            .env("LOCALAPPDATA", self.0.join("own"))
            .env("XDG_STATE_HOME", self.0.join("own"))
            .env_remove("OPENWARBAND_GAME")
            .output()
            .unwrap();
        let told = [output.stdout, output.stderr].map(|text| String::from_utf8(text).unwrap());
        let told = told.concat();
        assert!(output.status.success(), "{arguments:?}:\n{told}");
        told
    }
}

/// Whether the program has loaded the plugin and says so, and whether its soldiers are in the campaign.
#[track_caller]
fn has_the_guard(told: &str, in_campaign: bool) {
    assert!(told.contains("plugins: guard\n") && told.contains("guard runs\n"), "{told}");
    assert_eq!(told.contains(COUNTED), in_campaign, "{told}");
}

#[test]
fn a_plugin_in_the_usual_folder_is_there_without_a_word_about_it() {
    let home = Home::new("usual");
    let plain = ["--game", "game", "--module", "Native"];
    let told = home.run(plain);
    let folder = home.own().join("plugins");
    assert!(told.contains("the main menu of Native"), "{told}");
    // Whoever has put it somewhere else reads where it should be.
    assert!(told.contains(&format!("no plugins in {}", folder.display())), "{told}");
    home.has_plugin(&folder);
    has_the_guard(&home.run(plain), false);
    has_the_guard(&home.run(plain.into_iter().chain(["--campaign"])), true);
}

#[test]
fn a_plugin_is_there_however_its_folder_is_named() {
    let home = Home::new("named");
    home.has_plugin(&home.0.join("mine"));
    let game = ["--game", "game"];
    for which in [&["mine"][..], &["mine/guard"], &["--plugins", "mine"]] {
        let told = home.run(which.iter().copied().chain(game));
        assert!(told.contains("the main menu of Native"), "{which:?}\n{told}");
        has_the_guard(&told, false);
        let begins = which.iter().copied().chain(game).chain(["--campaign"]);
        has_the_guard(&home.run(begins), true);
    }
    // All of it from a file, as a mod manager does it.
    home.write(
        "start.txt",
        "--game\ngame\n--module\nProphesy of Pendor\n--plugins\nmine\n--setups\nset ups\n",
    );
    let told = home.run(["--arguments", "start.txt"]);
    assert!(told.contains("the main menu of Prophesy of Pendor"), "{told}");
    has_the_guard(&told, false);
}

#[test]
fn what_is_switched_on_the_command_line_counts_in_the_game() {
    let home = Home::new("switched");
    home.has_plugin(&home.own().join("plugins"));
    let begins = ["--game", "game", "--module", "MyModule", "--campaign"];
    has_the_guard(&home.run(begins), true);
    // The same places as for `openwarband layers`.
    let places = || Places::of(&home.own(), &home.0.join("game"), "MyModule");
    Desk::open(places()).unwrap().ask("off guard", &Who::Player).unwrap();
    let told = home.run(begins);
    assert!(told.contains("switched off: guard") && !told.contains(COUNTED), "{told}");
    // Another setup has its own switches.
    let mut desk = Desk::open(places()).unwrap();
    desk.ask("new full", &Who::Player).unwrap();
    desk.ask("use full", &Who::Player).unwrap();
    Desk::open(places()).unwrap().ask("on guard", &Who::Player).unwrap();
    has_the_guard(&home.run(begins), true);
    let told = home.run(begins.into_iter().chain(["--setup", "default"]));
    assert!(!told.contains(COUNTED), "{told}");
}

#[test]
fn one_that_does_not_fit_says_why() {
    let home = Home::new("wrong");
    home.has_plugin(&home.own().join("plugins"));
    let file = home.own().join("plugins/wrong/changes.lua");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, "return {\n\ttrp_gaurd = { level = 2 },\n}").unwrap();
    let told = home.run(["--game", "game", "--campaign"]);
    assert!(told.contains("plugins: guard · not loaded: wrong"), "{told}");
    assert!(told.contains("wrong/changes.lua:2") && told.contains(COUNTED), "{told}");
}

/// Every command of the pages that opens a menu, a campaign or the yard, just as it stands there.
#[test]
fn every_command_in_the_pages_has_the_plugins_that_it_names() {
    let home = Home::new("pages");
    let usual = home.own().join("plugins");
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/plugins");
    // The names in the pages stand for plugins of a reader. Those of the examples are there.
    for own in ["plugins", "plugins/pillar", "plugins/walker"] {
        std::fs::create_dir_all(home.0.join(own)).unwrap();
    }
    for id in ["pillar", "walker"] {
        home.write(&format!("plugins/{id}/changes.lua"), GUARD);
    }
    home.has_plugin(&home.0.join("plugins"));
    home.has_plugin(&usual);
    for module in ["Native", "MyModule"] {
        let places = Places::of(&home.own(), &home.0.join("game"), module);
        Desk::open(places).unwrap().ask("new hard", &Who::Player).unwrap();
    }
    let mut count = 0;
    for command in arguments::in_pages(env!("CARGO_MANIFEST_DIR"), "openwarband-window") {
        let shown = command.join(" ");
        // Scenes need the files of the game, and saved games and servers are those of the reader.
        if command.iter().any(|own| ["--scene", "--load", "--connect"].contains(&&**own)) {
            continue;
        }
        let games = ["C:\\Warband", "C:/Games/MountBlade Warband", "GAME"];
        let own: Vec<String> = (command[1..].iter())
            .map(|own| if games.contains(&&**own) { "game".to_owned() } else { own.clone() })
            .map(|own| match own.strip_prefix("examples/plugins") {
                Some(rest) => format!("{}{rest}", examples.display()),
                None => own,
            })
            .collect();
        let own: Vec<&str> = own.iter().map(String::as_str).collect();
        let told = home.run(own.iter().copied());
        count += 1;
        let named = own.iter().find(|own| own.contains("plugins"));
        if !own.contains(&"--game") {
            assert!(told.contains("an empty yard"), "{shown}:\n{told}");
            let id = named.unwrap().rsplit('/').next().unwrap();
            // Changes to a module do nothing where there is no module, and a folder has several plugins.
            let runs = if id == "plugins" { "guard" } else { id };
            assert!(told.contains(&format!("{runs} runs\n")), "{shown}:\n{told}");
            continue;
        }
        assert!(told.contains("guard runs\n"), "{shown}:\n{told}");
        let begins = own.contains(&"--campaign");
        assert_eq!(told.contains(COUNTED), begins, "{shown}:\n{told}");
        if !begins {
            assert!(told.contains("the main menu of"), "{shown}:\n{told}");
            let told = home.run(own.iter().copied().chain(["--campaign"]));
            assert!(told.contains(COUNTED), "{shown}, and then a new campaign:\n{told}");
        }
    }
    assert!(count > 10, "{count}");
}

/// The example of the pages, in the modules of the game itself.
#[test]
#[ignore = "needs OPENWARBAND_GAME"]
fn the_moon_guard_is_there_at_the_beginning_of_a_campaign() {
    let home = Home::new("moon");
    let game = std::env::var("OPENWARBAND_GAME").expect("OPENWARBAND_GAME");
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/changes/moon_guard");
    let own = home.own().join("plugins/moon_guard");
    std::fs::create_dir_all(&own).unwrap();
    for name in ["plugin.lua", "changes.lua"] {
        std::fs::copy(example.join(name), own.join(name)).unwrap();
    }
    for module in ["Native", "Viking Conquest"] {
        if !Path::new(&game).join("Modules").join(module).is_dir() {
            continue;
        }
        let told = home.run(["--game", &game, "--module", module, "--campaign"]);
        assert!(told.contains("moon_guard runs\n"), "{module}:\n{told}");
        assert!(told.contains("The moon guard is with you."), "{module}:\n{told}");
    }
}
