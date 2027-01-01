//! The commands with which players, plugins and agents choose what lies over a module.

mod support;

use openwarband_layers::{Desk, Order, Places, Setup, Who};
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
            { "number": 1, "by": "plugin sly", "wants": "off dear" },
            { "number": 2, "by": "plugin sly", "wants": "after dear dearer" },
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

fn is_on(desk: &mut Desk, wanted: &str) -> bool {
    let list = ask(desk, "list");
    ids(&list).into_iter().find(|own| own.0 == wanted).unwrap().1
}

/// Whether the player has to agree with what an agent wants, and what would run then.
fn waits(desk: &mut Desk, line: &str) -> Option<Value> {
    let answer =
        desk.ask(line, &Who::Agent { exports: true }).unwrap_or_else(|p| panic!("{line}: {p}"));
    answer.contains_key("asked").then(|| answer.get("runs").cloned().unwrap_or_default())
}

#[test]
fn an_agent_needs_the_player_to_switch_on_code() {
    let small = swords("agent");
    small.write("plugins/runs/main.lua", "");
    small.write("plugins/both/main.lua", "");
    small.write("plugins/both/changes.lua", "return {}");
    let mut desk = desk(&small);
    ask(&mut desk, "new quiet");
    for id in ["runs", "both", "dear"] {
        // Off is always possible, and nothing new runs when it is on already.
        assert_eq!(waits(&mut desk, &format!("on {id}")), None, "{id}");
        assert_eq!(waits(&mut desk, &format!("off {id}")), None, "{id}");
        assert!(!is_on(&mut desk, id), "{id}");
        let wanted = (id != "dear").then(|| json!([id]));
        assert_eq!(waits(&mut desk, &format!("on {id}")), wanted, "{id}");
        assert_eq!(is_on(&mut desk, id), id == "dear", "{id}");
    }
    // The other setup still has them all.
    assert_eq!(waits(&mut desk, "use quiet"), Some(json!(["both", "runs"])));
    assert_eq!(ask(&mut desk, "setups")["setup"], "default");
    assert!(desk.ask("use nowhere", &Who::Agent { exports: true }).is_err());
    let asked = ask(&mut desk, "asked");
    let first = &asked["asked"][0];
    assert_eq!((&first["number"], &first["by"]), (&json!(1), &json!("agent")));
    assert_eq!((&first["wants"], &first["runs"]), (&json!("on runs"), &json!(["runs"])));
    assert_eq!(first["print"].as_str().unwrap().len(), 12);
    ask(&mut desk, "agree 1");
    assert!(is_on(&mut desk, "runs"));
    let changed = ask(&mut desk, "changed");
    assert_eq!(changed["changed"][0], "agent, with the player's consent: on runs");
}

#[test]
fn an_agent_needs_the_player_to_import_a_folder_and_what_comes_of_it_is_off() {
    let small = Small::new("agent-import");
    small.write("plugins/waiting/plugin.lua", "return { requires = { \"patch\" } }");
    small.write("plugins/waiting/main.lua", "");
    small.write("patch/languages/cns/item_kinds.csv", "itm_sword|长剑\n");
    let mut desk = desk(&small);
    ask(&mut desk, "new quiet");
    let agent = Who::Agent { exports: true };
    // Nobody looks at the folder before the player has agreed, so one that is not there is no mistake yet.
    let nowhere = small.game.join("nowhere");
    let answer = desk.ask(&format!("import {}", nowhere.display()), &agent).unwrap();
    assert!(answer.contains_key("asked"), "{answer:?}");
    let line = format!("import {}", small.game.join("patch").display());
    assert!(desk.ask(&line, &agent).unwrap().contains_key("asked"));
    assert!(!small.game.join("plugins/patch").exists());
    assert!(desk.ask(&line, &Who::Agent { exports: false }).is_err());
    assert!(desk.ask(&line, &Who::Plugin("waiting".into())).is_err());
    // What the player reads has to be what happens: the whole path, and no letters that he cannot see.
    let up = format!("{line}/../patch");
    let turned = format!("import {}/\u{202e}hctap", small.game.display());
    for line in ["import patch", &up, &turned] {
        assert!(desk.ask(line, &agent).is_err(), "{line}");
    }
    ask(&mut desk, "agree 2");
    assert!(small.game.join("plugins/patch/plugin.lua").is_file());
    assert!(!is_on(&mut desk, "patch"));
    // So it is in every other setup.
    let quiet = small.game.join("setups/Small/quiet/plugins.txt");
    let quiet = Order::parse(&std::fs::read_to_string(quiet).unwrap());
    assert!(!quiet.wants("patch") && quiet.wants("waiting"), "{quiet:?}");
    // Code has waited for it, and runs only when the player agrees with that too.
    assert_eq!(waits(&mut desk, "on patch"), Some(json!(["waiting"])));
}

#[test]
fn code_that_other_plugins_kept_from_running_needs_the_player_as_well() {
    let small = Small::new("kept");
    // What it needs is off, somebody else stands in its way, and its changes only fit behind those of another one.
    small.plugin("base", "return {}");
    small.write("plugins/needs/plugin.lua", "return { requires = { 'base' } }");
    small.write("plugins/needs/main.lua", "");
    small.plugin("wall", "return {}");
    small.write("plugins/clash/plugin.lua", "return { conflicts = { 'wall' } }");
    small.write("plugins/clash/main.lua", "");
    small.plugin("moon", "return { itm_moon = { like = \"itm_sword\" } }");
    small.plugin("bright", "return { itm_moon = { value = 7 } }");
    small.write("plugins/bright/main.lua", "");
    small.write("plugins/plugins.txt", "+ wall\n+ clash\n+ bright\n+ moon\n- base\n+ needs\n");
    let mut desk = desk(&small);
    let runs = |id: &str| Some(json!([id]));
    assert_eq!(waits(&mut desk, "on base"), runs("needs"));
    assert_eq!(waits(&mut desk, "off wall"), runs("clash"));
    assert_eq!(waits(&mut desk, "before clash wall"), runs("clash"));
    assert_eq!(waits(&mut desk, "before moon bright"), runs("bright"));
    assert_eq!(waits(&mut desk, "after bright moon"), runs("bright"));
    // What keeps or stops the same ones is no question.
    assert_eq!(waits(&mut desk, "after needs moon"), None);
    assert_eq!(waits(&mut desk, "off moon"), None);
}

#[test]
fn code_that_nobody_can_tell_about_counts_as_code() {
    let small = Small::new("unsure");
    small.plugin("base", "return {}");
    small.write("plugins/works/plugin.lua", "local v = 1 return { version = v .. '.0' }");
    small.write("plugins/hidden/main.lua", "");
    small.write("plugins/plugins.txt", "- hidden\n- base\n- ghost\n+ works\n+ spirit\n");
    let mut desk = desk(&small);
    // What `works` needs is only known to its code, so any change could be what it has waited for.
    assert_eq!(waits(&mut desk, "on base"), Some(json!(["works"])));
    assert_eq!(waits(&mut desk, "off works"), None);
    assert_eq!(waits(&mut desk, "on base"), None);
    // Names of plugins that are not there stay as they were written.
    let order =
        std::fs::read_to_string(small.game.join("setups/Small/default/plugins.txt")).unwrap();
    assert_eq!(order, "- hidden\n+ base\n- ghost\n- works\n+ spirit\n");
    // A setup could wait with one for the day when it is there.
    small.write("setups/Small/later/plugins.txt", "- hidden\n+ base\n+ ghost\n- works\n");
    assert_eq!(waits(&mut desk, "use later"), Some(json!(["ghost"])));
    // A game with a few of the plugins knows about the others all the same.
    let places = Places {
        game: small.game.clone(),
        module: "Small".into(),
        plugins: vec![small.game.join("plugins")],
        only: vec!["base".into()],
        setups: Some(small.game.join("setups")),
        setup: None,
    };
    let mut desk = Desk::open(places).unwrap();
    assert_eq!(ids(&ask(&mut desk, "list")), [("base", true)]);
    assert_eq!(waits(&mut desk, "on hidden"), Some(json!(["hidden"])));
}

#[test]
fn whatever_is_switched_on_is_a_question_even_if_it_cannot_be_loaded_yet() {
    let small = Small::new("later");
    small.write("plugins/needs/plugin.lua", "return { requires = { 'nobody' } }");
    small.write("plugins/needs/main.lua", "");
    small.write("plugins/broken/plugin.lua", "return { version = {} }");
    small.write("plugins/broken/main.lua", "");
    small.plugin("wall", "return {}");
    small.write("plugins/clash/plugin.lua", "return { conflicts = { 'wall' } }");
    small.write("plugins/clash/main.lua", "");
    small.write("plugins/plugins.txt", "+ wall\n- clash\n- needs\n- broken\n");
    let mut desk = desk(&small);
    for id in ["needs", "broken", "clash"] {
        assert_eq!(waits(&mut desk, &format!("on {id}")), Some(json!([id])));
    }
    // So nothing is on by the time it could be loaded.
    assert_eq!(waits(&mut desk, "off wall"), None);
}

#[test]
fn consent_is_for_the_files_that_were_there() {
    let small = Small::new("code");
    small.write("plugins/runs/main.lua", "require 'core.more'");
    small.write("plugins/runs/core/more.lua", "print(1)");
    small.write("plugins/runs/look.txt", "a");
    let mut desk = desk(&small);
    let player = Who::Player;
    ask(&mut desk, "off runs");
    let mut number = 1;
    for (file, text) in [
        ("plugins/runs/core/more.lua", "print(2)"),
        ("plugins/runs/look.txt", "b"),
        ("plugins/runs/new.bin", ""),
    ] {
        // The same request keeps its number.
        assert!(waits(&mut desk, "on runs").is_some());
        assert!(waits(&mut desk, "on runs").is_some());
        let asked = ask(&mut desk, "asked")["asked"].as_array().unwrap().clone();
        assert_eq!(asked.len(), 1);
        assert_eq!(asked[0]["number"], number);
        // Somebody changes a file, and the agent asks again. That is another request.
        small.write(file, text);
        assert!(waits(&mut desk, "on runs").is_some());
        let again = ask(&mut desk, "asked")["asked"].as_array().unwrap().clone();
        assert_eq!((again.len(), &again[0]["number"]), (1, &json!(number + 1)));
        assert_ne!(again[0]["print"], asked[0]["print"]);
        assert!(desk.ask(&format!("agree {number}"), &player).is_err());
        assert!(!is_on(&mut desk, "runs"));
        number += 1;
    }
    // Without another request, the change is noticed when the player agrees.
    small.write("plugins/runs/look.txt", "c");
    let refused = desk.ask(&format!("agree {number}"), &player).unwrap_err().to_string();
    assert!(refused.contains("runs") && refused.contains("agree 5"), "{refused}");
    assert!(!is_on(&mut desk, "runs"));
    ask(&mut desk, "agree 5");
    assert!(is_on(&mut desk, "runs"));
    // That was for once, whatever becomes of the files.
    assert_eq!(waits(&mut desk, "off runs"), None);
    assert_eq!(waits(&mut desk, "on runs"), Some(json!(["runs"])));
}

#[test]
fn nobody_agrees_with_files_that_cannot_be_read() {
    let small = Small::new("many");
    small.write("plugins/runs/main.lua", "");
    small.write("plugins/plugins.txt", "- runs\n- ghost\n");
    for number in 0..20_001 {
        small.write(&format!("plugins/runs/data/{number}"), "");
    }
    let mut desk = desk(&small);
    assert!(waits(&mut desk, "on runs").is_some());
    assert_eq!(ask(&mut desk, "asked")["asked"][0]["print"], "?");
    let refused = desk.ask("agree 1", &Who::Player).unwrap_err().to_string();
    assert!(refused.contains("openwarband layers on runs"), "{refused}");
    assert!(!is_on(&mut desk, "runs"));
    ask(&mut desk, "on runs");
    assert!(is_on(&mut desk, "runs"));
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

/// What is different since the game last got going, and whether the last start got as far.
fn since(desk: &mut Desk) -> (bool, Vec<String>) {
    let answer = ask(desk, "since");
    let lines = answer["since"].as_array().unwrap().iter();
    let lines = lines.map(|line| line.as_str().unwrap().to_owned()).collect();
    (answer["last_start_got_going"].as_bool().unwrap(), lines)
}

#[test]
fn a_start_that_fails_tells_what_is_new_and_the_player_can_go_back() {
    let small = swords("went");
    let mut first = desk(&small);
    assert!(first.ask("since", &Who::Player).is_err() && first.ask("back", &Who::Player).is_err());
    assert_eq!(first.starts().unwrap(), []);
    first.got_going().unwrap();
    assert_eq!(since(&mut first), (true, vec![]));
    let worked = ask(&mut first, "list");

    small.plugin("new", "return { itm_sword = { value = 1 } }");
    ask(&mut first, "off dear");
    ask(&mut first, "before new dearer");
    // The window is gone before the game is there.
    desk(&small).starts().unwrap();
    let mut next = desk(&small);
    let told: Vec<_> = next.starts().unwrap().iter().map(ToString::to_string).collect();
    let wanted = [
        "the last start did not get as far as the game",
        "`new` is on, and was not",
        "`dear` is off, and was on",
        "back to what worked: openwarband layers --module \"Small\" back",
    ];
    assert_eq!(told, wanted);
    assert!(!since(&mut next).0);

    let back = ask(&mut next, "back");
    let on = |answer: &Map<String, Value>| -> Vec<String> {
        ids(answer).iter().filter(|(_, on)| *on).map(|(id, _)| (*id).to_owned()).collect()
    };
    assert_eq!(on(&back), on(&worked));
    assert_eq!(since(&mut next), (false, vec![]));
}

#[test]
fn files_that_changed_since_the_last_game_are_named() {
    let small = swords("went-files");
    let mut first = desk(&small);
    first.starts().unwrap();
    first.got_going().unwrap();
    let ini = std::fs::read_to_string(small.module().join("module.ini")).unwrap();
    small.write("Modules/Small/module.ini", &format!("{ini}\n# of another version"));
    let changes = small.game.join("plugins/dear/changes.lua");
    let before = std::fs::metadata(&changes).unwrap().modified().unwrap();
    small.plugin("dear", "return { itm_sword = { value = 901 } }");
    // The clock of some file systems stands still for a few milliseconds, and the size is the same.
    let file = std::fs::File::options().write(true).open(&changes).unwrap();
    file.set_modified(before + std::time::Duration::from_secs(1)).unwrap();
    // The game runs, so only what came from outside is news.
    let told: Vec<_> = desk(&small).starts().unwrap().iter().map(ToString::to_string).collect();
    assert_eq!(told, ["the module is not the same: module.ini"]);
    let wanted = ["the files of `dear` are not the same", "the module is not the same: module.ini"];
    assert_eq!(since(&mut first).1, wanted);
}
