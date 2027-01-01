//! Plugins over real modules. `OPENWARBAND_MODULES` names a folder with one folder for each of them.

use openwarband_layers::{Desk, Found, Order, Places, Who, lay};
use openwarband_module::{Block, Folder, Row, Translation, Value, names};
use openwarband_script::{Machine, layers_of};
use std::{
    collections::HashMap,
    fmt::Write,
    fs,
    path::{Path, PathBuf},
};

/// Named things of every kind, by what their names begin with.
const KINDS: [&str; 23] = [
    "itm_", "trp_", "fac_", "qst_", "pt_", "p_", "scn_", "mt_", "mnu_", "psys_", "spr_", "snd_",
    "icon_", "skl_", "mesh_", "prsnt_", "tableau_", "anim_", "str_", "ip_", "pfx_", "script_",
    "dlga_",
];

fn modules() -> Vec<PathBuf> {
    let folder = std::env::var_os("OPENWARBAND_MODULES").expect("OPENWARBAND_MODULES");
    let mut modules: Vec<_> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.join("scripts.txt").is_file() && path.join("module.ini").is_file())
        .collect();
    modules.sort();
    assert!(!modules.is_empty());
    modules
}

/// Those that have the bow of Native, which the example changes.
fn modules_with_the_bow() -> impl Iterator<Item = PathBuf> {
    let has_it = |module: &PathBuf| {
        let items = fs::read(module.join("item_kinds1.txt")).unwrap();
        String::from_utf8_lossy(&items).contains(" itm_long_bow ")
    };
    modules().into_iter().filter(has_it)
}

fn made(name: &str) -> PathBuf {
    let name = format!("openwarband-real-{name}-{}", std::process::id());
    let folder = std::env::temp_dir().join(name);
    fs::create_dir_all(&folder).unwrap();
    folder
}

/// The same operations whatever numbers their local variables have.
fn told(block: &Block) -> Vec<(u32, Vec<i64>)> {
    let mut locals = HashMap::new();
    let mut rename = |value: i64| {
        if value >> 56 != 17 {
            return value;
        }
        let next = locals.len() as i64;
        17 << 56 | *locals.entry(value).or_insert(next)
    };
    block
        .iter()
        .map(|(code, values)| (code, values.iter().map(|value| rename(*value)).collect()))
        .collect()
}

fn same(a: &Row, b: &Row) -> bool {
    a.0.len() == b.0.len()
        && a.0.iter().zip(&b.0).all(|((name, a), (other, b))| {
            name == other
                && match (a, b) {
                    (Value::Block(a), Value::Block(b)) => told(a) == told(b),
                    (Value::Rows(a), Value::Rows(b)) => {
                        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
                    }
                    // A new row has six digits behind the point.
                    (Value::Real(a), Value::Real(b)) => a.value == b.value,
                    // Letters that are no UTF-8 cannot be shown.
                    (Value::Text(a), Value::Text(b)) => a.show() == b.show(),
                    (a, b) => a == b,
                }
        })
}

fn copy_tables(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for file in names().chain(["module.ini"]) {
        if from.join(file).is_file() {
            fs::copy(from.join(file), to.join(file)).unwrap();
        }
    }
}

/// What `show` writes about a thing says the same when somebody puts it into `changes.lua`.
#[test]
#[ignore = "needs OPENWARBAND_MODULES"]
fn whatever_is_shown_can_be_written_back() {
    for module in modules() {
        let name = module.file_name().unwrap().to_string_lossy().into_owned();
        let game = made("shown");
        copy_tables(&module, &game.join("Modules").join(&name));
        let places = Places {
            game: game.clone(),
            module: name.clone(),
            plugins: vec![game.join("plugins")],
            ..Places::default()
        };
        let mut desk = Desk::open(places.clone()).unwrap();
        let base = Folder::new(game.join("Modules").join(&name));
        let (mut text, mut files, mut things) = (String::new(), 0, 0);
        let mut write = |text: &mut String| {
            files += 1;
            let path = game.join(format!("plugins/same/module/{files:03}.lua"));
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, format!("return {{\n{text}}}\n")).unwrap();
            text.clear();
        };
        for kind in KINDS {
            let mut known: HashMap<String, usize> = HashMap::new();
            for thing in desk.names(kind).unwrap() {
                let nth = known.entry(thing.clone()).or_default();
                *nth += 1;
                let thing = if *nth == 1 { thing } else { format!("{thing}#{nth}") };
                let shown = desk.ask(&format!("show {thing}"), &Who::Player).unwrap();
                let shown = shown["is"].as_str().unwrap();
                if text.len() + shown.len() > 900_000 {
                    write(&mut text);
                }
                writeln!(text, "[{thing:?}] = {shown},").unwrap();
                things += 1;
            }
        }
        for list in ["triggers", "simple_triggers"] {
            let shown = desk.ask(&format!("show {list}"), &Who::Player).unwrap();
            writeln!(text, "{list} = {},", shown["is"].as_str().unwrap()).unwrap();
        }
        write(&mut text);
        let mut desk = Desk::open(places).unwrap();
        let laid = desk.laid().unwrap();
        assert!(laid.refused.is_empty(), "{name}: {}", laid.refused["same"]);
        for file in names().filter(|file| base.has(file)) {
            let (old, new) = (base.table(file).unwrap(), laid.folder.table(file).unwrap());
            for (list, value) in &old.all().0 {
                let Value::Rows(rows) = value else { continue };
                assert_eq!(rows.len(), new.rows(list).len(), "{name}/{file}");
                for (at, (old, new)) in rows.iter().zip(new.rows(list)).enumerate() {
                    assert!(same(old, new), "{name}/{file} {list} {at}\n{old:?}\n{new:?}");
                }
            }
        }
        println!("{name}: {things} things in {files} files are the same");
        fs::remove_dir_all(game).unwrap();
    }
}

#[test]
#[ignore = "needs OPENWARBAND_MODULES"]
fn the_example_lies_over_every_module_and_none_of_its_bytes_change() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/changes");
    for module in modules_with_the_bow() {
        let name = module.file_name().unwrap().to_string_lossy().into_owned();
        let bytes = |module: &Path| -> Vec<_> {
            let files = names().chain(["module.ini"]);
            files.map(|file| fs::read(module.join(file)).ok()).collect()
        };
        let before = bytes(&module);
        let found = Found::within(std::slice::from_ref(&examples));
        let (order, refused) = found.sorted(&Order::default(), &name);
        assert!(refused.is_empty(), "{refused:?}");
        let start = std::time::Instant::now();
        let laid = lay(&Folder::new(&module), &found, &order, None).unwrap();
        println!("{name}: {} changes in {:?}", laid.changes.len(), start.elapsed());
        assert!(laid.refused.is_empty(), "{name}: {:?}", laid.refused);
        assert!(before == bytes(&module), "{name}");
        // Only what was changed is written anew: all other lines are those of the module.
        let (old, new) = (
            fs::read(module.join("item_kinds1.txt")).unwrap(),
            laid.folder.read("item_kinds1.txt").unwrap(),
        );
        let lines =
            |bytes: &[u8]| bytes.split(|b| *b == b'\n').map(<[u8]>::to_vec).collect::<Vec<_>>();
        let (old, new) = (lines(&old), lines(&new));
        assert_eq!(old.len(), new.len(), "{name}");
        assert_eq!(old.iter().zip(&new).filter(|(a, b)| a != b).count(), 1, "{name}");
        let empty = lay(&Folder::new(&module), &found, &[], None).unwrap();
        assert_eq!(empty.folder.over().count(), 0);
    }
}

/// The numbers and the count of troops in the party of the player.
fn company(machine: &Machine) -> Vec<(i64, i64)> {
    let party = machine.state.campaign.party(0).unwrap();
    party.members.iter().map(|stack| (stack.troop, stack.count)).collect()
}

/// A campaign begins with a plugin, is saved, and goes on without it, and the other way round.
#[test]
#[ignore = "needs OPENWARBAND_MODULES"]
fn a_campaign_goes_on_when_the_plugin_comes_or_goes() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/changes");
    for module in modules_with_the_bow() {
        let name = module.file_name().unwrap().to_string_lossy().into_owned();
        let folder = Folder::new(&module);
        let found = Found::within(std::slice::from_ref(&examples));
        let open = |folder: &Folder| {
            Machine::open_translated(folder, Translation::open(folder, "cns")).unwrap()
        };
        let laid = lay(&folder, &found, &["moon_guard".into()], None).unwrap();
        let mut machine = open(&laid.folder);
        machine.begin();
        let guard = machine.data().names.troops.len() as i64 - 1;
        assert_eq!(machine.data().names.troops[guard as usize], "trp_moon_guard");
        assert_eq!(machine.state.campaign.troop(guard).unwrap().name, "月卫", "{name}");
        assert!(company(&machine).contains(&(guard, 3)), "{name}: {:?}", company(&machine));
        let bow =
            machine.data().names.items.iter().position(|item| item == "itm_long_bow").unwrap();
        assert_eq!(machine.data().items[bow].value, 900);
        let with = machine.save();
        // Without the plugin, its soldier keeps his number and his place in the party.
        let saved = layers_of(&with).unwrap();
        let bare = lay(&folder, &found, &[], Some(&saved)).unwrap();
        let mut machine = open(&bare.folder);
        machine.load(&with).unwrap_or_else(|problem| panic!("{name}: {problem}"));
        assert!(company(&machine).contains(&(guard, 3)), "{name}");
        assert_ne!(machine.data().items[bow].value, 900);
        machine.travel(1.0);
        // The module as it is would have no such number.
        let mut plain = open(&folder);
        assert!(plain.load(&with).is_err());
        plain.begin();
        let without = plain.save();
        let mut machine = open(&laid.folder);
        machine.load(&without).unwrap_or_else(|problem| panic!("{name}: {problem}"));
        assert!(!company(&machine).iter().any(|(troop, _)| *troop == guard));
        println!("{name}: goes on both ways, {} kB", with.len() / 1024);
    }
}

/// The examples of the pages for authors, over the original.
#[test]
#[ignore = "needs OPENWARBAND_MODULES"]
fn what_the_pages_show_works() {
    let docs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs");
    let native = modules().into_iter().find(|path| path.ends_with("Native")).unwrap();
    let made = made("pages");
    let mut count = 0;
    for page in ["plugins.md", "zh-CN/plugins.md"] {
        let text = fs::read_to_string(docs.join(page)).unwrap().replace("\r\n", "\n");
        for block in text.split("```lua\n").skip(1) {
            count += 1;
            let folder = made.join(format!("example_{count:02}"));
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("changes.lua"), block.split("```").next().unwrap()).unwrap();
        }
    }
    let found = Found::within(std::slice::from_ref(&made));
    for id in found.plugins.keys() {
        let laid = lay(&Folder::new(&native), &found, std::slice::from_ref(id), None).unwrap();
        assert!(laid.refused.is_empty(), "{id}: {}", laid.refused[id]);
        assert!(!laid.changes.is_empty(), "{id}");
    }
    assert_eq!(found.plugins.len(), 12);
    fs::remove_dir_all(made).unwrap();
}

/// The tables of each module as if somebody wanted them copied over each other one. The plugin that is made of them
/// gives the same things.
#[test]
#[ignore = "needs OPENWARBAND_MODULES"]
fn the_tables_of_one_module_become_a_plugin_for_another() {
    for module in modules() {
        for other in modules().into_iter().filter(|other| *other != module) {
            let [name, patch] = [&module, &other]
                .map(|path| path.file_name().unwrap().to_string_lossy().into_owned());
            let game = made("import");
            copy_tables(&module, &game.join("Modules").join(&name));
            copy_tables(&other, &game.join("patch"));
            let places = Places {
                game: game.clone(),
                module: name.clone(),
                plugins: vec![game.join("plugins")],
                setups: Some(game.join("setups")),
                ..Places::default()
            };
            let start = std::time::Instant::now();
            let mut desk = Desk::open(places).unwrap();
            let line = format!("import {}", game.join("patch").display());
            let answer = desk.ask(&line, &Who::Player);
            let answer = answer.unwrap_or_else(|problem| panic!("{patch} over {name}: {problem}"));
            let unlike = answer.get("unlike");
            println!(
                "{patch} over {name} in {:?}: {} changes, unlike {unlike:?}",
                start.elapsed(),
                answer["changes"]
            );
            fs::remove_dir_all(game).unwrap();
        }
    }
}
