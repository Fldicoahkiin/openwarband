//! The commands with which players, plugins and agents choose what lies over a module.

mod support;

use openwarband_layers::{Desk, Places, Setup, Who};
use openwarband_module::Folder;
use openwarband_script::layers_of;
use serde_json::{Map, Value, json};
use support::Small;

fn desk(small: &Small) -> Desk {
    Desk::open(Places {
        game: small.game.clone(),
        module: "Small".into(),
        plugins: vec![small.game.join("plugins")],
        only: vec![],
        setups: Some(small.game.join("setups")),
        setup: None,
    })
    .unwrap()
}

fn ask(desk: &mut Desk, line: &str) -> Map<String, Value> {
    desk.ask(line, &Who::Player).unwrap_or_else(|problem| panic!("{line}: {problem}"))
}

fn ids(answer: &Map<String, Value>) -> Vec<(&str, bool)> {
    let plugins = answer["plugins"].as_array().unwrap().iter();
    plugins.map(|own| (own["id"].as_str().unwrap(), own["on"].as_bool().unwrap())).collect()
}

/// Two plugins that change the price of the same sword.
fn swords(name: &str) -> Small {
    let small = Small::new(name);
    small.plugin("dear", "return { itm_sword = { value = 900 } }");
    small.plugin("dearer", "return { itm_sword = { value = 1200, weight = 2 } }");
    small
}

#[test]
fn a_value_is_followed_from_the_original_to_the_last_plugin() {
    let small = swords("who");
    // The original has the same sword for another price.
    let items = std::fs::read_to_string(small.module().join("item_kinds1.txt")).unwrap();
    small.write("Modules/Native/item_kinds1.txt", &items.replace(" 243 ", " 100 "));
    small.write("Modules/Native/module.ini", "");
    let mut desk = desk(&small);
    let answer = ask(&mut desk, "who itm_sword.value");
    let wanted = json!({
        "path": "itm_sword.value",
        "steps": [
            { "module": "Native", "value": "100" },
            { "module": "Small", "value": "243" },
            { "plugin": "dear", "value": "900", "file": "dear/changes.lua", "line": 1 },
            { "plugin": "dearer", "value": "1200", "file": "dearer/changes.lua", "line": 1 },
        ],
        "now": "1200",
    });
    assert_eq!(Value::Object(answer), wanted);
    let answer = ask(&mut desk, "conflicts");
    let conflict = &answer["conflicts"][0];
    assert_eq!(
        (&conflict["path"], &conflict["counts"]),
        (&json!("itm_sword.value"), &json!("dearer"))
    );
    assert_eq!(conflict["changes"][0]["value"], "900");
    assert_eq!(ask(&mut desk, "show itm_sword.weight")["is"], "2");
    let whole = ask(&mut desk, "show trp_recruit");
    let whole = whole["is"].as_str().unwrap();
    assert!(
        whole.contains("upgrade = \"trp_knight\"") && whole.contains("name = \"Recruit\""),
        "{whole}"
    );
    assert_eq!(
        ask(&mut desk, "find long")["found"][0],
        json!({ "name": "itm_sword", "text": "Long Sword" })
    );
    let problem = desk.ask("who itm_sword.prize", &Who::Player).unwrap_err();
    assert!(problem.to_string().contains("there is no `itm_sword.prize`"), "{problem}");
}

#[test]
fn plugins_are_switched_and_put_in_order_in_the_setup_and_nowhere_else() {
    let small = swords("order");
    let mut desk = desk(&small);
    assert_eq!(ids(&ask(&mut desk, "list")), [("dear", true), ("dearer", true)]);
    assert_eq!(ids(&ask(&mut desk, "after dear dearer")), [("dearer", true), ("dear", true)]);
    assert_eq!(ask(&mut desk, "show itm_sword.value")["is"], "900");
    assert_eq!(ids(&ask(&mut desk, "off dear")), [("dearer", true), ("dear", false)]);
    assert_eq!(ask(&mut desk, "show itm_sword.value")["is"], "1200");
    assert!(!small.game.join("plugins/plugins.txt").exists());
    // Another setup begins with the same, and goes its own way.
    ask(&mut desk, "new hard mode");
    ask(&mut desk, "use hard mode");
    let mut other = self::desk(&small);
    assert_eq!(ids(&ask(&mut other, "on dear")), [("dearer", true), ("dear", true)]);
    assert_eq!(
        ask(&mut other, "setups"),
        json!({ "setup": "hard mode", "setups": ["default", "hard mode"] })
            .as_object()
            .unwrap()
            .clone()
    );
    assert_eq!(ids(&ask(&mut desk, "list")), [("dearer", true), ("dear", false)]);
    let wrong = other.ask("off gone", &Who::Player).unwrap_err().to_string();
    assert!(wrong.contains("there is no plugin `gone`"), "{wrong}");
}

#[test]
fn a_plugin_only_looks_until_the_player_agrees_and_it_is_written_down_who_it_was() {
    let small = swords("consent");
    let mut desk = desk(&small);
    let plugin = Who::Plugin("sly".into());
    let look =
        |desk: &mut Desk| ids(&ask(desk, "list")).into_iter().map(|own| own.1).collect::<Vec<_>>();
    assert!(desk.ask("who itm_sword.value", &plugin).is_ok());
    for line in ["off dear", "after dear dearer", "off dear"] {
        let answer = desk.ask(line, &plugin).unwrap();
        assert_eq!(answer["asked"], line);
    }
    // Nothing has happened, and nobody can agree with himself.
    assert_eq!(look(&mut desk), [true, true]);
    for (line, who) in [
        ("agree 1", &plugin),
        ("export Stolen", &plugin),
        ("agree 1", &Who::Agent { exports: true }),
        ("export Mine", &Who::Agent { exports: false }),
        ("off dear\nplayer: on dear", &plugin),
    ] {
        assert!(desk.ask(line, who).is_err(), "{line}");
    }
    assert!(!small.game.join("Modules/Stolen").exists());
    let asked = ask(&mut desk, "asked");
    assert_eq!(
        asked["asked"],
        json!([
            { "number": 1, "plugin": "sly", "wants": "off dear" },
            { "number": 2, "plugin": "sly", "wants": "after dear dearer" },
        ])
    );
    ask(&mut desk, "refuse 2");
    ask(&mut desk, "agree 1");
    assert_eq!(look(&mut desk), [false, true]);
    assert_eq!(ask(&mut desk, "asked")["asked"], json!([]));
    desk.ask("on dear", &Who::Agent { exports: false }).unwrap();
    ask(&mut desk, "off dearer");
    let changed = ask(&mut desk, "changed");
    let wanted =
        ["player: off dearer", "agent: on dear", "plugin sly, with the player's consent: off dear"];
    assert_eq!(changed["changed"], json!(wanted));
}

#[test]
fn a_command_names_files_within_the_module_only() {
    let small = Small::new("paths");
    small.write("plugins/a/changes.lua", "return {}");
    small.write("plugins/a/Resource/moon.brf", "");
    small.write("secret/key.txt", "");
    let mut desk = desk(&small);
    assert_eq!(ask(&mut desk, "who Resource/moon.brf")["steps"][0]["plugin"], "a");
    let full = small.game.join("secret/key.txt").display().to_string();
    for path in [
        "../../secret/key.txt",
        "Resource/../../../secret/key.txt",
        &full,
        "//server/share/key.txt",
        r"\\server/share/key.txt",
        "C:/key.txt",
        "Resource/nul",
        "Resource/com1.brf",
    ] {
        for command in ["who", "show"] {
            let told =
                desk.ask(&format!("{command} {path}"), &Who::Player).unwrap_err().to_string();
            assert!(told.starts_with("nothing is called"), "{path}: {told}");
        }
    }
}

#[test]
fn a_saved_game_belongs_to_its_setup_and_says_what_it_needs() {
    let small = Small::new("saves");
    small.plugin("moon", "return { itm_moon = { like = \"itm_sword\" } }");
    let mut desk = desk(&small);
    let layers = desk.laid().unwrap().folder.layers.clone();
    let file = serde_json::to_vec(&json!({ "version": 1, "layers": *layers })).unwrap();
    let line = b"{ \"title\": \"Somebody\", \"hours\": 12.5 }\n";
    desk.setup().unwrap().write_save("first", &[line.as_slice(), &file].concat()).unwrap();
    assert_eq!(layers_of(&file).unwrap(), *layers);
    assert_eq!(
        ask(&mut desk, "saves")["saves"],
        json!([
            { "name": "first", "plugins": [{ "id": "moon", "version": "" }], "different": [] },
        ])
    );
    std::fs::remove_dir_all(small.game.join("plugins/moon")).unwrap();
    let mut desk = self::desk(&small);
    let saves = ask(&mut desk, "saves");
    let different = saves["saves"][0]["different"][0].as_str().unwrap();
    assert!(different.contains("is empty: itm_moon"), "{different}");
    let (read, told) = desk.go_on("first").unwrap();
    assert_eq!((read, told.len()), (file, 1));
    // The empty thing stands in for it as long as this game goes on.
    assert!(ask(&mut desk, "show itm_moon")["is"].as_str().unwrap().contains("value = 0"));
    assert!(self::desk(&small).ask("show itm_moon", &Who::Player).is_err());
    let root = small.game.join("setups");
    assert!(Setup::of(&root, "Small", Some("other")).is_err());
    assert!(desk.go_on("../first").is_err());
}

#[test]
fn an_export_is_a_module_with_everything_in_it() {
    let small = Small::new("export");
    small.write(
        "Modules/Small/languages/de/item_kinds.csv",
        "itm_sword|Langschwert\r\nitm_bread|Brot\r\n",
    );
    small.write("Modules/Small/Resource/mine.brf", "old");
    small.plugin(
        "a",
        r#"return {
        itm_sword = { name = { en = "Moon Blade", zh = "月刃" }, value = 5 },
        trp_guard = { like = "trp_knight" },
    }"#,
    );
    small.write("plugins/a/Resource/Moon.brf", "new");
    small.write("plugins/a/main.lua", "");
    let before = small.bytes();
    let mut desk = desk(&small);
    let answer = ask(&mut desk, "export My Small");
    assert!(answer["without"].as_str().unwrap().contains("a"), "{answer:?}");
    let to = small.game.join("Modules/My Small");
    let read = |file: &str| std::fs::read_to_string(to.join(file)).unwrap();
    assert_eq!(
        (read("Resource/mine.brf"), read("Resource/Moon.brf")),
        ("old".into(), "new".into())
    );
    assert!(read("module.ini").contains("load_mod_resource = Moon\n"));
    assert_eq!(read("languages/de/item_kinds.csv"), "itm_sword|Moon Blade\r\nitm_bread|Brot\r\n");
    assert!(read("languages/cns/item_kinds.csv").contains("itm_sword|月刃\r\n"));
    // It reads as the module with the plugins over it does.
    let (made, laid) = (Folder::new(&to), desk.laid().unwrap());
    for file in openwarband_module::names().filter(|file| laid.folder.has(file)) {
        assert_eq!(made.read(file).unwrap(), laid.folder.read(file).unwrap(), "{file}");
    }
    assert_eq!(small.bytes(), before);
    let again = desk.ask("export My Small", &Who::Player).unwrap_err().to_string();
    assert!(again.contains("is there already"), "{again}");
    assert!(desk.ask("export ../Out", &Who::Player).is_err());
}

#[test]
fn every_command_is_explained_on_the_page() {
    let docs = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs");
    for page in ["plugins.md", "zh-CN/plugins.md"] {
        let text = std::fs::read_to_string(docs.join(page)).unwrap();
        let table: Vec<_> = text.lines().filter(|line| line.starts_with("| `")).collect();
        for command in openwarband_layers::COMMANDS {
            let there = |line: &&&str| {
                let first = line.split(" | ").next().unwrap();
                first.split('`').any(|part| part.split(' ').next() == Some(command.name))
            };
            assert!(table.iter().any(|line| there(&line)), "{page}: {}", command.name);
        }
    }
}

#[test]
fn only_the_player_saves_over_a_game() {
    let small = Small::new("over");
    let desk = desk(&small);
    let setup = desk.setup().unwrap();
    setup.write_new_save("first", b"one").unwrap();
    let refused = setup.write_new_save("first", b"two").unwrap_err().to_string();
    assert!(refused.contains("there is a saved game `first` already"), "{refused}");
    assert_eq!(setup.read_save("first").unwrap(), b"one");
    setup.write_save("first", b"three").unwrap();
    assert_eq!(setup.read_save("first").unwrap(), b"three");
    // Nothing that was only on the way is left.
    let files = std::fs::read_dir(setup.folder().join("saves")).unwrap().count();
    assert_eq!((files, setup.saves()), (1, vec!["first".to_owned()]));
}

#[test]
fn things_are_found_by_what_the_player_calls_them() {
    let small = Small::new("found");
    small.write(
        "Modules/Small/languages/en/troops.csv",
        "trp_knight|Man at Arms\r\ntrp_recruit|\u{65b0} \u{5175}\r\n",
    );
    let mut desk = desk(&small);
    let found = |desk: &mut Desk, text: &str| ask(desk, &format!("find {text}"))["found"].clone();
    assert_eq!(
        found(&mut desk, "at arms"),
        json!([{ "name": "trp_knight", "text": "Man at Arms" }])
    );
    assert_eq!(
        found(&mut desk, "knight"),
        json!([{ "name": "trp_knight", "text": "Man at Arms" }])
    );
    assert_eq!(found(&mut desk, "\u{65b0}\u{5175}")[0]["name"], "trp_recruit");
}
