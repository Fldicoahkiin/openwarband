//! What plugins change in a module, and what they leave alone.

mod support;

use openwarband_layers::{Desk, Effect, Places, Who};
use openwarband_module::Translation;
use support::{Small, ids, operations, row, table};

const LOCAL: i64 = 17 << 56;
const GLOBAL: i64 = 2 << 56;
const TROOP: i64 = 5 << 56;
const ITEM: i64 = 4 << 56;
const QUICK_STRING: i64 = 22 << 56;

#[test]
fn changes_to_a_screen_are_no_changes_to_the_module() {
    let small = Small::new("screens");
    small.plugin("moon", "return { itm_sword = { value = 7 } }");
    small.write("plugins/moon/module/troops.lua", "return { trp_recruit = { level = 3 } }");
    small.write("plugins/moon/changes/talk.lua", "return { answers = { at = { 1, 2 } } }");
    let laid = small.lay();
    let paths: Vec<_> = laid.changes.iter().map(|change| &*change.path).collect();
    assert_eq!(paths, ["itm_sword.value", "trp_recruit.level"]);
}

#[test]
fn a_price_a_troop_and_a_few_operations_are_there_and_the_module_stays_as_it_is() {
    let small = Small::new("three");
    let before = small.bytes();
    small.plugin(
        "mine",
        r#"return {
            itm_sword = { value = 900 },
            trp_moon_guard = { like = "trp_knight", name = "Moon Guard", level = 31, items = { add = { "itm_bread" } } },
            script_game_start = { run = { before = {
                { "try_for_range", ":i", 0, 3 },
                    { "troop_add_item", "trp_moon_guard", "itm_sword" },
                    { "val_add", "$g_moons", ":i" },
                "try_end",
                { "display_message", "@The moon rises, once." },
            } } },
        }"#,
    );
    let laid = small.lay();
    assert!(laid.refused.is_empty(), "{:?}", laid.refused);
    assert_eq!(row(&laid, "item_kinds1.txt", "items", "itm_sword").whole("value"), Some(900));
    assert_eq!(ids(&laid, "troops.txt", "troops")[3], "trp_moon_guard");
    let guard = row(&laid, "troops.txt", "troops", "trp_moon_guard");
    let texts = ["name", "plural"].map(|field| guard.text(field).unwrap().show().into_owned());
    assert_eq!(texts, ["Moon_Guard", "Moon_Guard"]);
    assert_eq!((guard.whole("level"), guard.whole("strength")), (Some(31), Some(12)));
    let items: Vec<_> = guard.rows("items").iter().map(|row| row.whole("item").unwrap()).collect();
    assert_eq!((&items[..3], items.len()), (&[1, 2, -1][..], 64));
    let start = operations(&row(&laid, "scripts.txt", "scripts", "game_start"), "do");
    // The script has one local variable of its own.
    let own = LOCAL | 1;
    let wanted = [
        (4, vec![]),
        (6, vec![own, 0, 3]),
        (1530, vec![TROOP | 3, ITEM | 1]),
        (2105, vec![GLOBAL | 2, own]),
        (3, vec![]),
        (1106, vec![QUICK_STRING | 1]),
        (3, vec![]),
        (1505, vec![TROOP, 100]),
        (2133, vec![LOCAL, 1]),
    ];
    assert_eq!(start, wanted);
    let strings = table(&laid, "quick_strings.txt");
    let text = |field| strings.rows("strings")[1].text(field).unwrap().show().into_owned();
    assert_eq!(text("id"), "qstr_The_moon_rises_once.");
    assert_eq!(text("text"), "The_moon_rises,_once.");
    assert_eq!(table(&laid, "variables.txt").rows("variables").len(), 3);
    assert_eq!(table(&laid, "variable_uses.txt").rows("variables").len(), 3);
    assert_eq!(small.bytes(), before);
}

#[test]
fn a_module_without_plugins_is_the_module() {
    let small = Small::new("none");
    let laid = small.lay();
    assert_eq!(laid.folder.over().count(), 0);
    assert_eq!(*laid.folder.layers, Default::default());
}

#[test]
fn operations_of_several_plugins_run_in_their_order_around_those_of_the_module() {
    let small = Small::new("around");
    let changes = |number| {
        format!(
            "return {{ script_gold = {{ run = {{ before = {{ {{ \"assign\", \"reg0\", {number} }} }}, after = {{ {{ \"assign\", \"reg0\", -{number} }} }} }} }} }}"
        )
    };
    small.plugin("a", &changes(1)).plugin("b", &changes(2));
    let laid = small.lay();
    let gold = operations(&row(&laid, "scripts.txt", "scripts", "gold"), "do");
    let assigned: Vec<_> = gold.iter().filter(|(code, _)| *code == 2133).map(|o| o.1[1]).collect();
    assert_eq!(assigned, [1, 2, -1, -2]);
    let own = gold.iter().position(|(code, _)| *code == 23).unwrap();
    // Three operations for each of the two, with what keeps a failing condition to itself.
    assert_eq!((own, gold.len()), (6, 3 + 4 * 3));
    assert!(openwarband_layers::conflicts(&laid.changes).is_empty());
}

#[test]
fn different_fields_go_together_and_the_same_one_is_a_conflict() {
    let small = Small::new("conflict");
    small.plugin("a", "return { itm_sword = { value = 900, weight = 2.5 } }");
    small.plugin("b", "return { itm_sword = {\n value = 1200, speed = 101 } }");
    let laid = small.lay();
    let sword = row(&laid, "item_kinds1.txt", "items", "itm_sword");
    let found = (sword.whole("value"), sword.real("weight"), sword.whole("speed"));
    assert_eq!(found, (Some(1200), Some(2.5), Some(101)));
    let conflicts = openwarband_layers::conflicts(&laid.changes);
    assert_eq!(conflicts.len(), 1);
    let conflict = &conflicts[0];
    assert_eq!((&*conflict.path, &*conflict.counts), ("itm_sword.value", "b"));
    let told: Vec<_> =
        conflict.changes.iter().map(|c| (&*c.plugin, &*c.file, c.line, &c.effect)).collect();
    let (first, second) = (Effect::Set("900".into()), Effect::Set("1200".into()));
    assert_eq!(told, [("a", "a/changes.lua", 1, &first), ("b", "b/changes.lua", 2, &second)]);
}

#[test]
fn numbers_with_all_of_their_bits_names_for_flags_and_faces_arrive() {
    let small = Small::new("bits");
    small.plugin(
        "a",
        r#"return {
            itm_sword = { capabilities = "itc_longsword|itcf_carry_sword_left_hip", flags = "itp_type_one_handed_wpn|itp_primary", swing = "30|blunt" },
            itm_bread = { flags = 9223372036854775809 },
            trp_recruit = {
                skills = { skl_riding = 5, skl_leadership = 2 },
                proficiencies = { wpt_archery = 200 },
                faces = { face_1 = "0x8000000000000001000000000000000200000000000000030000000000000004" },
            },
        }"#,
    );
    let laid = small.lay();
    assert!(laid.refused.is_empty(), "{:?}", laid.refused);
    let written = |file: &str| String::from_utf8(laid.folder.read(file).unwrap()).unwrap();
    let items = written("item_kinds1.txt");
    // The name of the module system stands for 0x80000f000180000f, and the hip for 0x10000000.
    let capabilities = 0x8000_0f00_0180_000f_u64 | 0x1000_0000;
    assert!(items.contains(&format!(" {} {capabilities} ", 0x400002)), "{items}");
    assert!(items.contains(" 9223372036854775809 0 160 "), "{items}");
    let sword = row(&laid, "item_kinds1.txt", "items", "itm_sword");
    assert_eq!(sword.whole("swing"), Some(512 + 30));
    let recruit = row(&laid, "troops.txt", "troops", "trp_recruit");
    let numbers = |list: &str, field: &str| -> Vec<_> {
        recruit.rows(list).iter().map(|row| row.whole(field).unwrap()).collect()
    };
    // Eight skills in a number, four bits for each.
    assert_eq!(numbers("skills", "points"), [131072 | 2 << 4, 0, 5, 0, 0, 1]);
    assert_eq!(numbers("proficiencies", "points"), [60, 60, 60, 200, 60, 60, 60]);
    let faces = numbers("faces", "key");
    assert_eq!(faces, [i64::MIN + 1, 2, 3, 4, 5, 6, 7, i64::MIN + 2]);
}

#[test]
fn rows_without_names_are_pointed_at_and_go_and_come() {
    let small = Small::new("rows");
    small.plugin(
        "a",
        r#"return {
            simple_triggers = {
                change = { { where = { interval = 24, uses = "script_gold" }, interval = 12 } },
                remove = { 2 },
                add = { { "ti_on_party_encounter", { { "assign", "$g_day", 1 } } } },
            },
        }"#,
    );
    // Numbers mean the same for whoever comes later.
    small.plugin("b", "return { simple_triggers = { change = { { at = 1, interval = 48 } } } }");
    let laid = small.lay();
    assert!(laid.refused.is_empty(), "{:?}", laid.refused);
    let triggers = table(&laid, "simple_triggers.txt");
    let intervals: Vec<_> =
        triggers.rows("triggers").iter().map(|row| row.real("interval").unwrap()).collect();
    assert_eq!(intervals, [12.0, 48.0, -6.0]);
    assert_eq!(operations(&triggers.rows("triggers")[2], "do"), [(2133, vec![GLOBAL | 1, 1])]);
}

#[test]
fn a_line_of_a_talk_comes_before_others_and_gets_its_name() {
    let small = Small::new("talk");
    small.plugin(
        "a",
        r#"return {
            dialogs = { add = { {
                before = "dlga_member_chat:close_window",
                speaker = "anyone|plyr", state = "member_chat", when = { { "eq", "$g_day", 3 } },
                text = "Tell me about the moon.", next_state = "moon", run = {},
            }, {
                "trp_recruit", "moon", {}, "It is round.", "close_window", { { "assign", "$g_day", 0 } },
            } } },
            remove = { "dlga_start:member_chat" },
        }"#,
    );
    let laid = small.lay();
    assert!(laid.refused.is_empty(), "{:?}", laid.refused);
    let wanted =
        ["dlga_member_chat:moon", "dlga_member_chat:close_window", "dlga_moon:close_window"];
    assert_eq!(ids(&laid, "conversation.txt", "lines"), wanted);
    let line = row(&laid, "conversation.txt", "lines", "dlga_member_chat:moon");
    assert_eq!((line.whole("speaker"), line.whole("next_state")), (Some(0x10fff), Some(4)));
    assert_eq!(line.text("text").unwrap().show(), "Tell_me_about_the_moon.");
    let answer = row(&laid, "conversation.txt", "lines", "dlga_moon:close_window");
    assert_eq!(answer.whole("speaker"), Some(1));
    assert_eq!(answer.text("voice").unwrap().show(), "NO_VOICEOVER");
}

#[test]
fn choices_of_a_menu_change_by_their_names_and_keep_their_places() {
    let small = Small::new("menu");
    small.plugin(
        "a",
        r#"return { mnu_camp = { options = {
            mno_go = { text = "March." },
            mno_moon = { new = true, text = "Look at the moon.", run = { { "jump_to_menu", "mnu_camp" } }, before = "mno_leave" },
            remove = { "mno_leave" },
        } } }"#,
    );
    let laid = small.lay();
    assert!(laid.refused.is_empty(), "{:?}", laid.refused);
    let menu = row(&laid, "menus.txt", "menus", "menu_camp");
    let options = menu.rows("options");
    let names: Vec<_> = options.iter().map(|row| row.text("id").unwrap().show()).collect();
    assert_eq!(names, ["mno_go", "mno_moon", "mno_leave"]);
    assert_eq!(options[0].text("text").unwrap().show(), "March.");
    // It never shows, but passages of scenes count the choices.
    assert_eq!(operations(&options[2], "if"), [(31, vec![0, 1])]);
}

#[test]
fn a_thing_that_is_taken_away_keeps_its_number() {
    let small = Small::new("remove");
    small.plugin("a", "return { remove = { \"itm_sword\", \"script_gold\" } }");
    small.plugin("b", "return { itm_sword = { value = 5 }, itm_bread = { value = 7 } }");
    let laid = small.lay();
    assert_eq!(ids(&laid, "item_kinds1.txt", "items"), ["itm_no_item", "itm_sword", "itm_bread"]);
    let sword = row(&laid, "item_kinds1.txt", "items", "itm_sword");
    assert_eq!((sword.whole("flags"), sword.whole("value")), (Some(0), Some(0)));
    assert_eq!(sword.text("name").unwrap().show(), "Long_Sword");
    assert!(sword.rows("meshes").is_empty() && sword.rows("triggers").is_empty());
    assert!(operations(&row(&laid, "scripts.txt", "scripts", "gold"), "do").is_empty());
    assert_eq!(row(&laid, "item_kinds1.txt", "items", "itm_bread").whole("value"), Some(7));
    let conflicts = openwarband_layers::conflicts(&laid.changes);
    assert_eq!(conflicts.len(), 1);
    assert_eq!((&*conflicts[0].path, &*conflicts[0].counts), ("itm_sword", "a"));
}

#[test]
fn new_factions_parties_sounds_and_tracks_fit_in() {
    let small = Small::new("fit");
    small.plugin(
        "a",
        r#"return {
            fac_moon = { like = "fac_commoners", name = "Moon", relations = { fac_commoners = -0.5 } },
            p_moon_tower = { new = true, name = "Moon Tower", flags = "pf_is_static|pf_label_large", faction = "fac_moon", x = 12.5, y = -3,
                members = { { "trp_knight", 3 } } },
            pt_moon_riders = { new = true, name = "Riders", faction = "fac_moon", members = { { "trp_knight", 2, 5 }, { troop = "trp_recruit", least = 1, most = 9 } } },
            snd_moon = { new = true, choices = { "moon.ogg", "clang.ogg" } },
            str_moon = { new = true, text = "Moon" },
            str_yes = "Yes, of course.",
        }"#,
    );
    let laid = small.lay();
    assert!(laid.refused.is_empty(), "{:?}", laid.refused);
    let factions = table(&laid, "factions.txt");
    let relations = |at: usize| -> Vec<_> {
        factions.rows("factions")[at]
            .rows("relations")
            .iter()
            .map(|r| r.real("relation").unwrap())
            .collect()
    };
    assert_eq!(
        [relations(0), relations(1), relations(2)],
        [[0.0; 3], [0.0, 0.1, -0.5], [0.0, -0.5, 0.1]]
    );
    let parties = table(&laid, "parties.txt");
    assert_eq!(parties.all().whole("last_number"), Some(2));
    let tower = &parties.rows("parties")[1];
    assert_eq!((tower.whole("number"), tower.whole("same_number")), (Some(1), Some(1)));
    assert_eq!((tower.real("same_target_x"), tower.real("target_y")), (Some(12.5), Some(-3.0)));
    assert_eq!(tower.rows("members")[0].whole("count"), Some(3));
    let riders = row(&laid, "party_templates.txt", "templates", "pt_moon_riders");
    let troops: Vec<_> = riders.rows("members").iter().map(|r| r.whole("troop").unwrap()).collect();
    assert_eq!(troops, [2, 1, -1, -1, -1, -1]);
    let sounds = table(&laid, "sounds.txt");
    assert_eq!(sounds.rows("files").len(), 2);
    let choices = sounds.rows("sounds")[1].rows("choices");
    assert_eq!(choices.iter().map(|r| r.whole("file").unwrap()).collect::<Vec<_>>(), [1, 0]);
    let strings = String::from_utf8(laid.folder.read("strings.txt").unwrap()).unwrap();
    assert!(strings.ends_with("str_yes Yes,_of_course.\nstr_moon Moon\n"), "{strings}");
}

#[test]
fn a_new_name_counts_in_every_language_and_can_have_words_for_each() {
    let small = Small::new("languages");
    small.write(
        "Modules/Small/languages/cns/item_kinds.csv",
        "itm_sword|长剑\nitm_sword_pl|长剑\nitm_bread|面包\n",
    );
    small.write(
        "Modules/Small/languages/de/item_kinds.csv",
        "itm_sword|Langschwert\nitm_bread|Brot\n",
    );
    small.plugin("a", r#"return { itm_sword = { name = { en = "Moon Blade", zh = "月刃" } }, itm_bread = { value = 1 } }"#);
    small.write("plugins/a/languages/de/mine.csv", "itm_sword|Mondklinge\n");
    let laid = small.lay();
    let told = |language: &str, name: &str| {
        Translation::open(&laid.folder, language).text(name).map(str::to_owned)
    };
    assert_eq!(told("cns", "itm_sword").as_deref(), Some("月刃"));
    assert_eq!(told("de", "itm_sword").as_deref(), Some("Mondklinge"));
    assert_eq!(told("fr", "itm_sword").as_deref(), Some("Moon Blade"));
    assert_eq!(told("cns", "itm_bread").as_deref(), Some("面包"));
    let sword = row(&laid, "item_kinds1.txt", "items", "itm_sword");
    assert_eq!(sword.text("name").unwrap().show(), "Moon_Blade");
}

#[test]
fn files_of_plugins_come_with_the_module() {
    let small = Small::new("files");
    small.plugin("a", "return { [\"module.ini\"] = { has_forced_particles = 1, new_one = 2.5 } }");
    for file in [
        "Resource/moon.brf",
        "Resource/mine.brf",
        "Textures/moon.dds",
        "Textures/notes.txt",
        "SceneObj/scn_moon.sco",
    ] {
        small.write(&format!("plugins/a/{file}"), "");
    }
    small.write("plugins/b/changes.lua", "return {}");
    small.write("plugins/b/Resource/later.brf", "");
    let laid = small.lay();
    let names: Vec<_> = laid.folder.over().map(|(name, _)| name).collect();
    let wanted = [
        "module.ini",
        "resource/later.brf",
        "resource/mine.brf",
        "resource/moon.brf",
        "sceneobj/scn_moon.sco",
        "textures/moon.dds",
    ];
    assert_eq!(names, wanted);
    let ini = String::from_utf8(laid.folder.read("module.ini").unwrap()).unwrap();
    // The first archive that has a mesh counts, so the last plugin comes first.
    let wanted = "module_name = Small\nload_mod_resource = later\nload_mod_resource = moon\nload_resource = weapons\nload_mod_resource = mine\nhas_forced_particles = 1\nnew_one = 2.5\n";
    assert_eq!(ini, wanted);
}

#[test]
fn a_folder_with_nothing_but_translations_or_textures_is_a_plugin() {
    let small = Small::new("plain");
    small.write("plugins/chinese/languages/cns/item_kinds.csv", "itm_sword|长剑\n");
    small.write("plugins/wood/Textures/wood.dds", "");
    small.write("plugins/wood/module.ini", "load_mod_resource = wood\n");
    let laid = small.lay();
    assert!(laid.refused.is_empty(), "{:?}", laid.refused);
    assert_eq!(laid.order, ["chinese", "wood"]);
    assert_eq!(Translation::open(&laid.folder, "cns").text("itm_sword"), Some("长剑"));
    let names: Vec<_> = laid.folder.over().map(|(name, _)| name).collect();
    assert_eq!(names, ["textures/wood.dds"]);
    let [(who, what)] = &laid.notes[..] else { panic!("{:?}", laid.notes) };
    assert!(who == "wood" && what.contains("module.ini"), "{who}: {what}");
}

/// A copy of the tables of the module with a plugin in it, as somebody would share it.
fn shared(small: &Small, id: &str, changes: &str) {
    small.plugin(id, changes);
    let laid = small.lay();
    assert!(laid.refused.is_empty(), "{:?}", laid.refused);
    for (name, _) in laid.folder.over() {
        let text = String::from_utf8(laid.folder.read(name).unwrap()).unwrap();
        small.write(&format!("patch/Modules/Small/{name}"), &text);
    }
    std::fs::remove_dir_all(small.game.join("plugins").join(id)).unwrap();
}

fn imported(small: &Small) -> (serde_json::Map<String, serde_json::Value>, String) {
    let places = Places {
        game: small.game.clone(),
        module: "Small".into(),
        plugins: vec![small.game.join("plugins")],
        setups: Some(small.game.join("setups")),
        ..Places::default()
    };
    let line = format!("import {}", small.game.join("patch").display());
    let answer = Desk::open(places).unwrap().ask(&line, &Who::Player).unwrap();
    let file = small.game.join("plugins/patch/changes.lua");
    (answer, std::fs::read_to_string(file).unwrap_or_default())
}

#[test]
fn whole_tables_become_a_plugin_with_only_what_is_different() {
    let small = Small::new("import");
    shared(
        &small,
        "theirs",
        r#"return {
            itm_sword = { value = 900 },
            trp_moon_guard = { like = "trp_knight", name = "Moon Guard", level = 31 },
            trp_knight = { items = { add = { "itm_bread" } } },
            script_game_start = { run = { { "assign", "$g_moons", 3 } } },
        }"#,
    );
    let wanted = small.lay();
    let (answer, text) = imported(&small);
    assert_eq!(answer.get("unlike"), None, "{answer:?}");
    assert_eq!(answer["changes"], 3, "{answer:?}\n{text}");
    assert_eq!(answer["new"]["some"][0], "trp_moon_guard");
    assert!(text.contains("itm_sword = { value = 900 }"), "{text}");
    assert!(text.contains(r#"trp_knight = { items = { add = { "itm_bread" } } }"#), "{text}");
    assert!(wanted.order.is_empty());
    let laid = small.lay();
    assert!(laid.refused.is_empty(), "{:?}", laid.refused);
    assert_eq!(row(&laid, "item_kinds1.txt", "items", "itm_sword").whole("value"), Some(900));
    assert_eq!(row(&laid, "troops.txt", "troops", "trp_moon_guard").whole("level"), Some(31));
}

#[test]
fn things_are_compared_by_their_names_and_not_by_their_numbers() {
    let small = Small::new("import-numbers");
    let read = |file: &str| std::fs::read_to_string(small.module().join(file)).unwrap();
    // In these files the bread comes before the sword, and so each has the number of the other.
    let items = read("item_kinds1.txt");
    let mut parts: Vec<_> = items.split("\n\n").collect();
    parts.swap(1, 2);
    small.write("patch/item_kinds1.txt", &parts.join("\n\n"));
    let troops = read("troops.txt").replace("  1 0 2 0 -1", "  2 0 1 0 -1");
    let troops = troops.replace("  1 0 -1 0 -1", "  2 0 -1 0 -1").replace(" Knights ", " Riders ");
    small.write("patch/troops.txt", &troops);
    let (answer, text) = imported(&small);
    assert_eq!(text, "return {\n\ttrp_knight = { plural = \"Riders\" },\n}\n", "{answer:?}");
    assert_eq!(answer.get("unlike"), None);
}

#[test]
fn files_that_change_nothing_make_no_plugin() {
    let small = Small::new("import-nothing");
    let troops = std::fs::read_to_string(small.module().join("troops.txt")).unwrap();
    small.write("patch/troops.txt", &troops);
    let places = Places {
        game: small.game.clone(),
        module: "Small".into(),
        plugins: vec![small.game.join("plugins")],
        setups: Some(small.game.join("setups")),
        ..Places::default()
    };
    let line = format!("import {}", small.game.join("patch").display());
    assert!(Desk::open(places).unwrap().ask(&line, &Who::Player).is_err());
    assert!(!small.game.join("plugins/patch").exists());
}

#[test]
fn whole_tables_and_whole_modules_are_no_plugins_and_say_so() {
    let small = Small::new("whole");
    small.write("plugins/patch/troops.txt", "troopsfile version 2\n0\n");
    small.write("plugins/other/troops.txt", "troopsfile version 2\n0\n");
    small.write("plugins/other/module.ini", "module_name = Other\n");
    let laid = small.lay();
    assert!(laid.order.is_empty());
    assert!(laid.refused["patch"].to_string().contains("troops.txt"));
    assert!(laid.refused["other"].to_string().contains("Modules"));
}

#[test]
fn a_whole_map_of_one_plugin_is_what_the_next_one_changes() {
    let small = Small::new("map");
    let map = |z: f64| format!("2\n0.0 0.0 0.0\n1.0 1.0 {z:.1}\n0\n");
    small.write("Modules/Small/map.txt", &map(1.0));
    let change = |at: u8| {
        format!(
            "return {{ [\"map.txt\"] = {{ vertices = {{ change = {{ {{ at = {at}, x = 5 }} }} }} }} }}"
        )
    };
    small.plugin("a", &change(0));
    small.plugin("b", &change(1));
    small.write("plugins/b/map.txt", &map(2.0));
    let laid = small.lay();
    let map = table(&laid, "map.txt");
    let place = |at: usize| ["x", "z"].map(|field| map.rows("vertices")[at].real(field).unwrap());
    assert_eq!([place(0), place(1)], [[0.0, 0.0], [5.0, 2.0]]);
    let conflicts = openwarband_layers::conflicts(&laid.changes);
    let told: Vec<_> = conflicts.iter().map(|c| (&*c.path, &*c.counts)).collect();
    assert_eq!(told, [("map.txt.vertices.0.x", "b")]);
}

#[test]
fn a_mistake_is_told_with_its_place_and_changes_nothing() {
    let small = Small::new("mistakes");
    for (changes, wanted) in [
        ("return { itm_swrd = { value = 1 } }", "wrong/changes.lua:1: there is no `itm_swrd`"),
        ("return { itm_swrd = { value = 1 } }", "Did you mean `itm_sword`?"),
        ("return {\n itm_sword = { valu = 1 } }", "changes.lua:2: there is no `valu` here"),
        ("return { itm_sword = { value = \"much\" } }", "nothing is called `much`"),
        ("return { itm_sword = { value = 1.5 } }", "whole number, not 1.5"),
        ("return { itm_sword = { like = \"itm_bread\" } }", "`itm_sword` is there already"),
        ("return { itm_x = { like = \"trp_player\" } }", "there is no `trp_player`"),
        ("return { itm_x = { like = \"itm_x\" } }", "is like itself"),
        ("return { itm_x = { like = \"itm_y\" }, itm_y = { like = \"itm_x\" } }", "is like itself"),
        ("return { trp_player = { faction = \"trp_player\" } }", "`fac_`"),
        ("return { trp_player = { name = \"\" } }", "cannot be empty"),
        ("return { trp_player = { id = \"trp_x\" } }", "cannot be changed"),
        ("return { trp_player = { skills = { skl_flying = 1 } } }", "there is no `skl_flying`"),
        ("return { sword = { value = 1 } }", "nothing is called `sword`"),
        ("return { { value = 1 } }", "this has no name"),
        ("return { [\"troops.txt\"] = { troops = {} } }", "`troops` have names"),
        ("return { script_gold = { run = { before = { { \"addd\" } } } } }", "no operation `addd`"),
        (
            "return { script_gold = { run = { after = { { \"assign\", \"reg0\", \":x\" } } } } }",
            "`:x` never gets a value",
        ),
        ("return { script_gold = { run = { before = { \"try_begin\" } } } }", "this never ends"),
        ("return { script_gold = { run = { after = { \"try_end\" } } } }", "ends nothing"),
        (
            "return { script_gold = { run = { { \"call_script\", \"script_none\" } } } }",
            "there is no `script_none`",
        ),
        ("return { simple_triggers = { change = { { interval = 1 } } } }", "which row it changes"),
        (
            "return { simple_triggers = { change = { { where = { interval = 24 }, interval = 1 } } } }",
            "2 rows are like this: 0, 1",
        ),
        ("return { simple_triggers = { remove = { 9 } } }", "no the number 9 in this list"),
        (
            "return { mnu_camp = { options = { mno_gone = { text = \"a\" } } } }",
            "there is no `mno_gone` here",
        ),
        ("return { [\"module.ini\"] = { load_resource = \"x\" } }", "cannot be set here"),
        ("return {", "changes.lua:1"),
    ] {
        let told = small.wrong(changes);
        assert!(told.contains(wanted), "{changes}\n{told}\n{wanted}");
    }
}

#[test]
fn a_plugin_goes_with_the_one_that_it_needs() {
    let small = Small::new("needs");
    small.plugin("a", "return { itm_gone = { value = 1 } }");
    small.plugin("b", "return { itm_sword = { value = 1 } }");
    small.write("plugins/b/plugin.lua", "return { requires = { \"a\" } }");
    small.plugin("c", "return { itm_bread = { value = 1 } }");
    let laid = small.lay();
    assert_eq!(laid.order, ["c"]);
    assert_eq!(laid.refused.keys().collect::<Vec<_>>(), ["a", "b"]);
    assert_eq!(row(&laid, "item_kinds1.txt", "items", "itm_sword").whole("value"), Some(243));
}

#[test]
fn a_saved_game_keeps_its_numbers_when_plugins_come_and_go() {
    let small = Small::new("saved");
    small.plugin(
        "a",
        "return { trp_a = { like = \"trp_knight\" }, itm_a = { like = \"itm_sword\" } }",
    );
    small.plugin("b", "return { trp_b = { like = \"trp_recruit\" }, script_b = { new = true, run = { { \"assign\", \"$g_b\", 1 } } } }");
    let laid = small.lay();
    let troops = ids(&laid, "troops.txt", "troops");
    assert_eq!(troops[3..], ["trp_a", "trp_b"]);
    let saved = (*laid.folder.layers).clone();
    assert_eq!(saved.added["troops.txt"], ["trp_a", "trp_b"]);
    assert_eq!(saved.added["variables.txt"], ["g_b"]);
    // The first one goes, and another one comes in front of the second.
    std::fs::remove_dir_all(small.game.join("plugins/a")).unwrap();
    small.plugin("ab", "return { trp_c = { like = \"trp_player\" } }");
    let laid = small.lay_for(Some(&saved));
    assert_eq!(ids(&laid, "troops.txt", "troops")[3..], ["trp_a", "trp_b", "trp_c"]);
    let gone = row(&laid, "troops.txt", "troops", "trp_a");
    assert_eq!((gone.whole("level"), gone.rows("items")[0].whole("item")), (Some(1), Some(-1)));
    assert_eq!(row(&laid, "troops.txt", "troops", "trp_b").whole("level"), Some(4));
    let told = openwarband_layers::compare(&saved, &laid.folder.layers);
    let told: Vec<_> = told.iter().map(|words| &*words.en).collect();
    assert_eq!(told.len(), 2);
    assert!(
        told[0].starts_with("`a` was on") && told[0].ends_with("is empty: trp_a, itm_a"),
        "{told:?}"
    );
    assert!(told[1].starts_with("`ab` was not there"), "{told:?}");
    // A new game knows nothing of it.
    let laid = small.lay();
    assert_eq!(ids(&laid, "troops.txt", "troops")[3..], ["trp_c", "trp_b"]);
}

#[test]
fn a_party_on_the_map_needs_a_new_game() {
    let small = Small::new("party");
    let saved = (*small.lay().folder.layers).clone();
    small.plugin("a", "return { p_tower = { new = true, x = 1, y = 2 } }");
    assert!(small.lay().refused.is_empty());
    let laid = small.lay_for(Some(&saved));
    assert!(laid.refused["a"].to_string().contains("this game began without it"));
    assert_eq!(ids(&laid, "parties.txt", "parties"), ["p_main_party"]);
}

#[test]
fn the_script_of_a_plugin_lies_in_its_folder() {
    let small = Small::new("main");
    for (id, main) in [
        ("server", r"\\\\server\\share\\main.lua"),
        ("drive", "C:/main.lua"),
        ("root", "/main.lua"),
        ("above", "../fine/main.lua"),
        ("device", "nul"),
        ("fine", "core/start.lua"),
    ] {
        small.write(
            &format!("plugins/{id}/plugin.lua"),
            &format!("return {{\n main = \"{main}\" }}"),
        );
    }
    let found = openwarband_layers::Found::within(&[small.game.join("plugins")]);
    assert_eq!(found.plugins.keys().collect::<Vec<_>>(), ["fine"]);
    let told: Vec<_> = found.broken.values().map(ToString::to_string).collect();
    assert!(told.iter().all(|told| told.contains("/plugin.lua:2: ")), "{told:?}");
}

#[test]
fn copies_of_something_large_are_counted_before_they_are_made() {
    let small = Small::new("copies");
    let operations = 40_000;
    let long = "2133 2 1224979098644774912 1 ".repeat(operations);
    let scripts = format!("scriptsfile version 1\n1\nlong -1\n {operations} {long}\n");
    small.write("Modules/Small/scripts.txt", &scripts);
    let menus = format!(
        "menusfile version 1\n 1\nmenu_camp 0 Text none 0 1\n mno_go  0  Go  {operations} {long} . \n"
    );
    small.write("Modules/Small/menus.txt", &menus);
    let many =
        |line: &str| -> String { (0..200).map(|at| line.replace('#', &at.to_string())).collect() };
    let scripts = format!("return {{ {} }}", many("script_a# = { like = \"script_long\" }, "));
    let choices = many("mno_a# = { like = \"mno_go\" }, ");
    let choices = format!("return {{ mnu_camp = {{ options = {{ {choices} }} }} }}");
    for changes in [scripts, choices] {
        let told = small.wrong(&changes);
        assert!(told.contains("this plugin adds too much"), "{told}");
    }
}

#[test]
fn an_operation_with_too_few_values_is_worth_a_note() {
    let small = Small::new("note");
    small.plugin("a", "return { script_gold = { run = {\n{ \"assign\", \"reg0\" } } } }");
    let laid = small.lay();
    assert!(laid.refused.is_empty(), "{:?}", laid.refused);
    let (plugin, note) = &laid.notes[0];
    assert_eq!(plugin, "a");
    assert!(
        note.starts_with("line 2: ") && note.contains("{ \"assign\", destination, value }"),
        "{note}"
    );
}
