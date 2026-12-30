//! A campaign in a small module that is made up here. The rules are those of WSE2 1.1.5.9: they follow from
//! what `game_start` of Native does there.

use crate::support::Module;
use openwarband_script::{AT_HAND, About, Answers, Event, Machine};
use std::{fs, path::PathBuf};

/// The folder of a module. It goes away with this.
struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        // What stays behind does no harm.
        _ = fs::remove_dir_all(&self.0);
    }
}

const HERO: i64 = 0x10;
const DISABLED: i64 = 0x100;

/// Kinds of items.
const HEAD: i64 = 12;
const BODY: i64 = 13;

/// A module with the scripts of a test. On its map, the ground rises by one for ten from the middle to the
/// right. The parties are in the middle, far to the right, near, nearer, and disabled.
pub fn open(name: &str, module: Module) -> (Machine, impl Fn(&Machine, &str) -> i64 + use<>) {
    let folder = Folder(
        std::env::temp_dir().join(format!("openwarband-script-{}-{name}", std::process::id())),
    );
    fs::create_dir_all(&folder.0).unwrap();
    let write = |file: &str, text: String| fs::write(folder.0.join(file), text).unwrap();
    let troop = |name: &str, flags: i64, things: [i64; 4]| {
        let things = things.iter().chain([-1; 60].iter()).map(|item| format!("{item} 0 "));
        format!(
            "trp_{name} {name}_Man {name}_Men 0 {flags} 0 0 1 2 0\n  {}\n  7 6 5 4 3\n 10 20 30 40 50 60 70\n1 65536 0 0 0 0 \n  0 0 0 0 0 0 0 0 \n\n",
            things.collect::<String>()
        )
    };
    write(
        "troops.txt",
        format!(
            "troopsfile version 2\n4 \n{}{}{}{}",
            troop("player", HERO, [-1; 4]),
            troop("lady", HERO, [1, 2, 3, 4]),
            troop("recruit", 0, [-1; 4]),
            troop("veteran", 0, [-1; 4])
        ),
    );
    let item = |name: &str, kind: i64, value: i64| {
        format!(
            " itm_{name} {name} {name}s 1  {name} 0  {kind} 0 {value} 0 1.000000 100 0 0 0 0 0 0 0 0 0 0 0\n 0\n0\n\n"
        )
    };
    write(
        "item_kinds1.txt",
        format!(
            "itemsfile version 3\n8\n{}{}{}{}{}{}{}{}",
            item("none", 0, 0),
            item("plain_dress", BODY, 10),
            item("cap", HEAD, 5),
            item("dear_dress", BODY, 500),
            item("other_dress", BODY, 500),
            item("grain", 11, 30),
            item("club", 2, 3),
            item("sword", 3, 90)
        ),
    );
    let party = |number: usize, name: &str, flags: i64, x: f32, y: f32| {
        format!(
            " 1 {number} {number} p_{name} {name}_Party {flags} 0 0 1 0 0 0 0 0 {x:.6} {y:.6} {x:.6} {y:.6} {x:.6} {y:.6} 0.0 1 {number} 1 0 0 \n0.000000\n"
        )
    };
    write(
        "parties.txt",
        format!(
            "partiesfile version 1\n5 5\n{}{}{}{}{}",
            party(0, "main", 0, 0.0, 0.0),
            party(1, "far", 0, 50.0, 0.0),
            party(2, "near", 0, 0.0, 7.6),
            party(3, "nearer", 0, 0.0, -7.4),
            party(4, "disabled", DISABLED, 5.0, 5.0)
        ),
    );
    write("party_templates.txt", "partytemplatesfile version 1\n2\npt_none none 0 0 0 0 -1 -1 -1 -1 -1 -1 \npt_band Merry_Band 3 0 1 0 2 5 9 0 -1 -1 -1 -1 -1 \n".into());
    write("skills.txt", format!("42\n{}", "skl_some Some 2 10 About_it.\n".repeat(42)));
    write("factions.txt", "factionsfile version 1\n2\nfac_none None 0 255 \n 0.000000  0.250000 \n0 fac_town Town 0 16711680 \n 0.250000  1.000000 \n0 ".into());
    write("quests.txt", "questsfile version 1\n1\nqst_first First 0 Go_to_{s1}. \n".into());
    write("scenes.txt", "scenesfile version 1\n 0\n".into());
    write("strings.txt", "stringsfile version 1\n1\nstr_welcome Welcome_to_{s1}!\n".into());
    let quick = module.quick().iter().map(|text| format!("qstr_{0} {0}\n", text.replace(' ', "_")));
    write("quick_strings.txt", format!("{}\n{}", quick.len(), quick.collect::<String>()));
    write(
        "variables.txt",
        module.globals().iter().map(|name| format!("{}\n", &name[1..])).collect(),
    );
    write(
        "map.txt",
        "6\n-100.000000 -100.000000 0.000000\n0.000000 -100.000000 0.000000\n100.000000 -100.000000 10.000000\n-100.000000 100.000000 0.000000\n0.000000 100.000000 0.000000\n100.000000 100.000000 10.000000\n4\n3 0 3  0 1 3 \n3 0 3  1 4 3 \n1 0 3  1 2 4 \n1 0 3  2 5 4 \n".into(),
    );
    write("scripts.txt", module.table());
    for (file, text) in module.files() {
        write(file, text.clone());
    }
    let globals = module.globals().to_vec();
    let machine = Machine::open(&folder.0).unwrap_or_else(|problem| panic!("{problem}"));
    (machine, move |machine: &Machine, name: &str| {
        machine.state.globals[globals.iter().position(|known| known == name).expect(name)]
    })
}

/// Changes a state in many ways, among them numbers with digits behind the point, texts and random numbers.
const CHANGES: &str = "val_add $a 1\nassign reg7 -9000000000\nset_fixed_point_multiplier 1000\nstr_store_string s3 \"王 \\ and {reg7}\"\ninit_position pos4\nposition_rotate_z pos4 33\nposition_move_x pos4 7\nstore_random_in_range $r 0 1000000\nspawn_around_party p_1 pt_1\nassign :new reg0\nparty_set_slot :new 9 77\nparty_set_position :new pos4\nparty_add_members :new trp_2 5\nremove_party p_2\ntroop_set_slot trp_1 500 -1\ntroop_equip_items trp_1\ntroop_add_gold trp_0 100\nset_relation fac_0 fac_1 -40\nadd_troop_note_from_sreg trp_1 2 \"note\" 0\nadd_troop_note_tableau_mesh trp_1 7\nset_visitor 3 trp_2\nsucceed_quest 0";

#[test]
fn a_saved_game_goes_on_as_if_nothing_had_been() {
    let module = || Module::default().script("test", CHANGES);
    let (mut machine, _) = open("saved", module());
    run(&mut machine);
    let file = machine.save();
    let (mut other, _) = open("loaded", module());
    other.load(&file).unwrap();
    assert_eq!(other.state, machine.state);
    for machine in [&mut machine, &mut other] {
        run(machine);
        run(machine);
    }
    assert_eq!(other.state, machine.state);
    assert_eq!(other.save(), machine.save());
}

#[test]
fn a_saved_game_goes_on_when_the_module_has_got_more() {
    let (mut machine, global) = open("before", Module::default().script("test", CHANGES));
    run(&mut machine);
    let saved = String::from_utf8(machine.save()).unwrap();
    // As if the last troop had not been there yet.
    let mut older: serde_json::Value = serde_json::from_str(&saved).unwrap();
    for list in ["/names/troops", "/state/campaign/troops", "/state/slots/0"] {
        older.pointer_mut(list).unwrap().as_array_mut().unwrap().pop();
    }
    machine.load(older.to_string().as_bytes()).unwrap();
    let campaign = &machine.state.campaign;
    assert_eq!((campaign.troops.len(), &*campaign.troops[3].name), (4, "veteran Man"));
    run(&mut machine);
    assert_eq!(global(&machine, "$a"), 2);
}

#[test]
fn a_file_that_does_not_fit_is_refused_and_nothing_changes() {
    let (mut machine, _) = open("refused", Module::default().script("test", CHANGES));
    run(&mut machine);
    let saved = String::from_utf8(machine.save()).unwrap();
    let before = machine.state.clone();
    let mut refused = |file: &str, wanted: &str| {
        let problem = machine.load(file.as_bytes()).unwrap_err().to_string();
        assert!(problem.contains(wanted), "{problem}");
        assert!(machine.state == before);
    };
    refused(&saved.replace("trp_lady", "trp_other"), "number 1 of the troops was `trp_other`");
    refused(
        &saved.replace("\"p_disabled\"", "\"p_disabled\",\"p_more\""),
        "number 5 of the parties",
    );
    refused(&saved.replace("\"version\":1", "\"version\":2"), "a newer engine");
    refused(&saved[..saved.len() / 2], "damaged");
    refused("", "damaged");
}

#[test]
fn a_file_that_somebody_has_changed_does_no_harm() {
    let (mut machine, _) = open("changed", Module::default().script("test", CHANGES));
    run(&mut machine);
    let saved: serde_json::Value = serde_json::from_slice(&machine.save()).unwrap();
    let fields = saved["state"]
        .as_object()
        .unwrap()
        .keys()
        .chain(saved["state"]["campaign"].as_object().unwrap().keys());
    for field in fields {
        let mut less = saved.clone();
        less["state"].as_object_mut().unwrap().remove(field);
        if let Some(campaign) = less["state"].get_mut("campaign") {
            campaign.as_object_mut().unwrap().remove(field);
        }
        machine
            .load(less.to_string().as_bytes())
            .unwrap_or_else(|problem| panic!("{field}: {problem}"));
        run(&mut machine);
        assert_eq!(machine.state.registers.len(), 128, "{field}");
        assert!(
            machine.state.campaign.troops.len() == 4 && machine.state.campaign.parties.len() >= 5
        );
    }
}

/// Opens the module with one script and runs it. The globals that it uses have to have these values.
#[track_caller]
fn gives<const N: usize>(name: &str, script: &str, wanted: [(&str, i64); N]) -> Machine {
    let (mut machine, global) = open(name, Module::default().script("test", script));
    run(&mut machine);
    let found = wanted.map(|(name, _)| (name, global(&machine, name)));
    assert_eq!(found, wanted);
    machine
}

#[track_caller]
fn run(machine: &mut Machine) {
    let part = machine.program().named("test").unwrap();
    assert!(machine.run(part, &[]), "{:?}", machine.stopped());
    let missing: Vec<_> = machine.missing().map(|missing| missing.name()).collect();
    assert!(missing.is_empty(), "{missing:?}");
}

#[test]
fn a_module_is_opened_as_it_stands_in_its_files() {
    let machine = gives(
        "opened",
        "store_attribute_level $a trp_1 1\nstore_skill_level $b 12 trp_1\nstore_proficiency_level $c trp_1 6\nstore_character_level $d trp_1\nstore_relation $e fac_0 fac_1\nparty_stack_get_troop_id $f p_3 0\nstr_store_troop_name s1 trp_2\nstr_store_string s2 str_0\nstr_store_party_name s3 p_1\nstr_store_faction_name s4 fac_1",
        [("$a", 6), ("$b", 1), ("$c", 70), ("$d", 3), ("$e", 25), ("$f", 3)],
    );
    let strings = &machine.state.strings[1..5];
    assert_eq!(strings, ["recruit Man", "Welcome to recruit Man!", "far Party", "Town"]);
}

#[test]
fn distances_on_the_map_go_up_and_down_and_are_rounded() {
    // 50 to the right and 5 up make 50.25. At 95.5 it is the height that makes 96 of it.
    gives(
        "distances",
        "store_distance_to_party_from_party $a p_0 p_1\nstore_distance_to_party_from_party $b p_0 p_2\nstore_distance_to_party_from_party $c p_0 p_3\nset_fixed_point_multiplier 100\ninit_position pos1\nposition_set_x pos1 9520\nparty_set_position p_1 pos1\nstore_distance_to_party_from_party $d p_0 p_1\nparty_get_position pos2 p_1\nposition_get_z $e pos2\nparty_get_current_terrain $f p_1\nparty_get_current_terrain $g p_3",
        [("$a", 50), ("$b", 8), ("$c", 7), ("$d", 96), ("$e", 952), ("$f", 1), ("$g", 3)],
    );
}

#[test]
fn from_right_between_two_a_distance_goes_to_the_higher_one() {
    for (tenths, wanted) in [(5, 1), (15, 2), (24, 2), (25, 3), (26, 3), (35, 4), (45, 5)] {
        let script = format!(
            "set_fixed_point_multiplier 10\ninit_position pos1\nposition_set_y pos1 {tenths}\nparty_set_position p_2 pos1\nstore_distance_to_party_from_party $a p_0 p_2"
        );
        gives("between", &script, [("$a", wanted)]);
    }
}

#[test]
fn a_skill_stays_between_nothing_and_its_highest_level() {
    gives(
        "skill",
        "troop_raise_skill trp_1 3 12\nstore_skill_level $a 3 trp_1\ntroop_raise_skill trp_1 3 -4\nstore_skill_level $b 3 trp_1\ntroop_raise_skill trp_1 3 -40\nstore_skill_level $c 3 trp_1",
        [("$a", 10), ("$b", 6), ("$c", 0)],
    );
}

#[test]
fn new_parties_come_in_blocks_that_are_gone_through_backwards() {
    let (mut machine, _) = open(
        "order",
        Module::default().script(
            "test",
            "try_for_range :i 0 18\nspawn_around_party p_1 pt_1\nassign :new reg0\ntry_begin\neq :i 3\nremove_party :new\ntry_end\ntry_end\ntry_for_parties :p\nlua_push_int :p\ntry_end\nlua_call \"order\" 100",
        ),
    );
    run(&mut machine);
    let events = machine.take_events();
    let [Event::Lua { values, .. }] = &events[..] else { panic!("{events:?}") };
    let order: Vec<_> = values.iter().map(|value| format!("{value:?}")).collect();
    let wanted = (0..5).chain((5..21).rev().filter(|number| *number != 8)).chain([22, 21]);
    assert_eq!(order, wanted.map(|number| format!("Number({number})")).collect::<Vec<_>>());
}

#[test]
fn a_loop_over_parties_sees_what_happens_in_it() {
    gives(
        "loop",
        "assign $new 0\nassign $gone 0\nassign $kept 0\nassign $rounds 0\ntry_for_parties :p\nval_add $rounds 1\ntry_begin\neq :p 0\nspawn_around_party p_1 pt_1\nassign $spawned reg0\nremove_party p_2\ntry_end\ntry_begin\neq :p $spawned\nassign $new 1\nelse_try\neq :p 2\nassign $gone 1\nelse_try\neq :p 3\nassign $kept 1\ntry_end\ntry_end",
        [("$new", 1), ("$gone", 0), ("$kept", 1), ("$rounds", 5)],
    );
}

#[test]
fn a_new_party_stands_where_the_other_one_is_and_patrols() {
    let machine = gives(
        "new",
        "spawn_around_party p_1 pt_1\nassign $new reg0\nget_party_ai_behavior $a $new\nget_party_ai_object $b $new\nstore_distance_to_party_from_party $c $new p_1\nstore_faction_of_party $d $new\nstr_store_party_name s1 $new\nstore_num_parties_of_template $e pt_1\nspawn_around_party p_1 99\nassign $f reg0",
        [("$new", 5), ("$a", 2), ("$b", 0), ("$c", 0), ("$d", 1), ("$e", 1), ("$f", -1)],
    );
    assert_eq!(machine.state.strings[1], "Merry Band");
}

#[test]
fn parties_that_are_disabled_or_only_attached() {
    gives(
        "disabled",
        "assign $a 0\ntry_begin\nparty_is_active p_4\nassign $a 1\ntry_end\nparty_set_flags p_4 256 0\ntry_begin\nparty_is_active p_4\nassign $b 1\ntry_end\nparty_attach_to_party p_2 p_1\nassign $c 0\ntry_begin\nparty_is_in_any_town p_2\nassign $c 1\ntry_end\nparty_get_attached_to $d p_2\nparty_set_ai_behavior p_2 8\nparty_set_ai_object p_2 p_1\ntry_begin\nparty_is_in_town p_2 p_1\nassign $c 2\ntry_end\nstore_distance_to_party_from_party $e p_2 p_1\nparty_get_attached_to $f p_3",
        [("$a", 0), ("$b", 1), ("$c", 0), ("$d", 1), ("$e", 0), ("$f", -1)],
    );
}

#[test]
fn members_come_and_go_by_stacks() {
    gives(
        "members",
        "party_add_members p_0 trp_2 5\nparty_add_members p_0 trp_3 2\nparty_add_members p_0 trp_2 1\nassign $a reg0\nparty_get_num_companion_stacks $b p_0\nparty_get_num_companions $c p_0\nparty_remove_members p_0 trp_2 9\nassign $d reg0\nparty_stack_get_troop_id $e p_0 1\nparty_stack_get_troop_id $f p_0 2\nparty_count_companions_of_type $g p_0 trp_3\nparty_add_leader p_0 trp_1\nparty_stack_get_troop_id $h p_0 0",
        [("$a", 1), ("$b", 3), ("$c", 9), ("$d", 6), ("$e", 3), ("$f", -1), ("$g", 2), ("$h", 1)],
    );
}

#[test]
fn what_is_worth_as_much_takes_the_place_of_what_is_worn() {
    // The lady of the module has two dresses that are worth the same, and one that is cheap.
    let machine = gives(
        "equip",
        "troop_equip_items trp_1\ntroop_get_inventory_slot $a trp_1 5\ntroop_get_inventory_slot $b trp_1 4\ntry_begin\ntroop_has_item_equipped trp_1 itm_4\nassign $c 1\ntry_end\nstore_item_kind_count $d itm_3 trp_1",
        [("$a", 4), ("$b", 2), ("$c", 1), ("$d", 1)],
    );
    let things = &machine.state.campaign.troops[1].things;
    let baggage: Vec<_> = things[AT_HAND..].iter().flatten().map(|thing| thing.item).collect();
    // Things that are taken off go behind the others, since places are free only when all is done.
    assert_eq!(baggage, [1, 3]);
}

#[test]
fn baggage_is_full_at_some_time_and_can_be_emptied() {
    // 30 places, and 6 more for each level of inventory management.
    gives(
        "baggage",
        "troop_clear_inventory trp_1\ntroop_add_items trp_1 itm_5 1000\nstore_item_kind_count $a itm_5 trp_1\ntroop_get_inventory_capacity $b trp_1\ntroop_ensure_inventory_space trp_1 10\nstore_item_kind_count $c itm_5 trp_1\ntroop_ensure_inventory_space trp_1 5\nstore_item_kind_count $d itm_5 trp_1\ntroop_remove_items trp_1 itm_5 4\nassign $e reg0\nstore_item_kind_count $f itm_5 trp_1",
        [("$a", 36), ("$b", 46), ("$c", 26), ("$d", 26), ("$e", 120), ("$f", 22)],
    );
}

#[test]
fn prisoners_and_wounded_are_counted_by_stacks() {
    gives(
        "prisoners",
        "party_add_prisoners p_0 trp_2 4\nassign $a reg0\nparty_add_prisoners p_0 trp_2 3\nparty_get_num_prisoners $b p_0\nparty_count_prisoners_of_type $c p_0 trp_2\nparty_count_prisoners_of_type $d p_0 trp_3\nparty_add_members p_0 trp_3 5\nparty_wound_members p_0 trp_3 2\nparty_stack_get_num_wounded $e p_0 1\nparty_wound_members p_0 trp_3 20\nparty_stack_get_num_wounded $f p_0 1\nparty_clear p_0\nparty_get_num_companions $g p_0\nparty_get_num_prisoners $h p_0",
        [("$a", 4), ("$b", 7), ("$c", 7), ("$d", 0), ("$e", 2), ("$f", 5), ("$g", 0), ("$h", 0)],
    );
}

#[test]
fn the_module_says_how_many_a_party_may_have() {
    let test = "party_get_free_companions_capacity $a p_0\nparty_get_free_prisoners_capacity $b p_0\nassign $c 1";
    let module = Module::default()
        .script("game_get_party_companion_limit", "assign reg0 7\nset_trigger_result 30")
        // One that asks for itself has no end, but here it gets one.
        .script(
            "game_get_party_prisoner_limit",
            "party_get_free_prisoners_capacity :x p_0\nstore_add reg0 :x 5",
        )
        .script("test", test);
    let (mut machine, global) = open("limits", module);
    run(&mut machine);
    // The main party has one member.
    assert_eq!(["$a", "$c"].map(|name| global(&machine, name)), [29, 1]);
}

#[test]
fn places_of_the_baggage_can_be_set_one_by_one() {
    gives(
        "places",
        "troop_set_inventory_slot trp_1 20 itm_5\ntroop_set_inventory_slot_modifier trp_1 20 3\ntroop_get_inventory_slot $a trp_1 20\ntroop_get_inventory_slot_modifier $b trp_1 20\ntroop_set_inventory_slot trp_1 20 -1\ntroop_get_inventory_slot $c trp_1 20\ntroop_set_inventory_slot trp_1 100000 itm_5\ntroop_get_inventory_slot $d trp_1 100000\ntroop_set_inventory_slot_modifier trp_1 21 3\ntroop_get_inventory_slot_modifier $e trp_1 21",
        [("$a", 5), ("$b", 3), ("$c", -1), ("$d", -1), ("$e", 0)],
    );
}

#[test]
fn health_and_classes_of_troops() {
    // 35, 7 for strength, and 2 for each level of ironflesh.
    gives(
        "health",
        "store_troop_health $a trp_1\ntroop_set_health trp_1 50\nstore_troop_health $b trp_1\ntroop_raise_skill trp_1 36 4\nstore_troop_health $c trp_1 1\ntroop_set_health trp_1 500\nstore_troop_health $d trp_1 1\ntroop_set_class trp_2 2\ntroop_get_class $e trp_2\nstore_current_day $f",
        [("$a", 100), ("$b", 50), ("$c", 25), ("$d", 50), ("$e", 2), ("$f", 0)],
    );
}

#[test]
fn a_quest_keeps_its_texts_as_they_were_when_it_began() {
    let module = Module::default()
        .script("game_get_date_text", "store_script_param reg1 1\nstore_script_param reg2 2\nset_result_string \"day {reg1}, hour {reg2}\"")
        .script(
            "test",
            "str_store_string s1 \"Praven\"\nstart_quest 0 trp_2\nstr_store_string s1 \"Suno\"\ntry_begin\ncheck_quest_active 0\nassign $a 1\ntry_end\nstr_store_date s2 50\nfaction_set_name fac_1 \"Realm of {s1}\"\nfaction_set_color fac_1 255",
        );
    let (mut machine, global) = open("quest", module);
    run(&mut machine);
    let campaign = &machine.state.campaign;
    let quest = &campaign.quests[0];
    assert_eq!((global(&machine, "$a"), quest.giver, &*quest.text), (1, 2, "Go to Praven."));
    assert_eq!(machine.state.strings[2], "day 2, hour 50");
    assert_eq!((&*campaign.factions[1].name, campaign.factions[1].color), ("Realm of Suno", 255));
}

#[test]
fn parties_have_icons_and_targets() {
    gives(
        "icons",
        "spawn_around_party p_1 pt_1\nassign $new reg0\nparty_get_icon $a $new\nparty_set_icon $new 40\nparty_get_icon $b $new\nenable_party p_4\ntry_begin\nparty_is_active p_4\nassign $c 1\ntry_end\ninit_position pos1\nposition_set_x pos1 5000\nparty_set_ai_target_position $new pos1\nparty_get_ai_target_position pos2 $new\nposition_get_x $d pos2\nposition_get_z $e pos2",
        [("$a", 3), ("$b", 40), ("$c", 1), ("$d", 5000), ("$e", 500)],
    );
}

#[test]
fn water_that_is_nowhere_near_makes_the_operation_fail() {
    let script = "assign $a 0\nset_fixed_point_multiplier 100\nmap_get_water_position_around_position pos1 pos2 4\nposition_get_x $a pos1\nmap_get_water_position_around_position pos1 pos2 4\nassign $a 1";
    let (mut machine, global) = open("water", Module::default().script("test", script));
    machine.answers = Some(Answers::read("50 1250 300"));
    let part = machine.program().named("test").unwrap();
    assert!(!machine.run(part, &[]));
    assert_eq!(global(&machine, "$a"), 1250);
}

#[test]
fn notes_are_kept_for_what_there_is() {
    let module = Module::default().script(
        "test",
        "str_store_string s1 \"Praven\"\nadd_troop_note_from_sreg trp_1 2 \"Seen near {s1}\" 1\nadd_troop_note_from_sreg trp_99 2 \"nobody\" 0\nadd_troop_note_from_sreg trp_1 16 \"too many\" 0\nadd_party_note_from_sreg p_1 0 \"first\" 0\nadd_party_note_from_sreg p_1 15 \"last\" 0\nadd_party_note_from_sreg p_1 0 \"second\" 0\nadd_faction_note_from_sreg fac_1 0 \"gone\" 0\nadd_faction_note_from_sreg fac_1 0 \"\" 0\nadd_troop_note_tableau_mesh trp_1 7",
    );
    let (mut machine, _) = open("notes", module);
    machine.state.campaign.hours = 30.5;
    run(&mut machine);
    let notes = &machine.state.campaign.notes;
    let note = |about, which, number| {
        notes.get(about, which, number).map(|note| (note.text.as_str(), note.hours))
    };
    assert_eq!(note(About::Troop, 1, 2), Some(("Seen near Praven", Some(30.5))));
    assert_eq!(note(About::Party, 1, 0), Some(("second", None)));
    assert_eq!(note(About::Party, 1, 15), Some(("last", None)));
    let none = [(About::Troop, 99, 2), (About::Troop, 1, 16), (About::Faction, 1, 0)];
    assert!(none.iter().all(|(about, which, number)| note(*about, *which, *number).is_none()));
    assert_eq!(notes.picture(About::Troop, 1), Some(7));
}

/// Which of the five questions about a quest hold, as digits: active, succeeded, failed, concluded, finished.
#[track_caller]
fn quest_after(name: &str, operations: &str, wanted: i64) {
    let ask = |question: &str, digit: i64| {
        format!("\ntry_begin\ncheck_quest_{question} 0\nval_add $a {digit}\ntry_end")
    };
    let questions = ask("active", 10000)
        + &ask("succeeded", 1000)
        + &ask("failed", 100)
        + &ask("concluded", 10)
        + &ask("finished", 1);
    gives(name, &format!("assign $a 0\n{operations}{questions}"), [("$a", wanted)]);
}

#[test]
fn how_a_quest_has_ended_is_known_until_it_is_given_again() {
    quest_after("quest1", "start_quest 0 trp_1", 10000);
    quest_after("quest2", "start_quest 0 trp_1\nsucceed_quest 0", 11010);
    quest_after("quest3", "start_quest 0 trp_1\nfail_quest 0", 10110);
    quest_after("quest4", "start_quest 0 trp_1\nconclude_quest 0", 10010);
    quest_after("quest5", "start_quest 0 trp_1\nsucceed_quest 0\ncomplete_quest 0", 1011);
    quest_after("quest6", "start_quest 0 trp_1\ncancel_quest 0", 0);
    let again = "start_quest 0 trp_1\nfail_quest 0\ncomplete_quest 0\nstart_quest 0 trp_1";
    quest_after("quest7", again, 10000);
}

#[test]
fn visitors_wait_in_their_scene_and_do_not_say_where_the_player_goes() {
    let machine = gives(
        "visitors",
        "modify_visitors_at_site 4\nset_visitor 2 trp_1\nset_visitors 3 trp_2 5\nmodify_visitors_at_site 6\nset_visitor 2 trp_3 77\nset_visitor 256 trp_3\njump_to_scene 9 30\nset_jump_mission 8\nset_jump_entry 12\nmodify_visitors_at_site 4\nset_visitor 1 trp_1\nmodify_visitors_at_site 7\nset_visitor 0 trp_1\nreset_visitors",
        [],
    );
    let campaign = &machine.state.campaign;
    let visitors: Vec<_> = (campaign.visitors.iter())
        .map(|((scene, record), who)| (*scene, *record, who.troop, who.count, who.dna))
        .collect();
    let wanted =
        [(4, 1, 1, 1, None), (4, 2, 1, 1, None), (4, 3, 2, 5, None), (6, 2, 3, 1, Some(77))];
    assert_eq!(visitors, wanted);
    let next = campaign.next;
    assert_eq!((next.scene, next.mission, next.entry), (9, 8, 12));
}

#[test]
fn proficiencies_rise_as_far_as_weapon_master_allows() {
    // 60, and 40 for each level.
    gives(
        "proficiency",
        "troop_raise_proficiency trp_1 0 100\nstore_proficiency_level $a trp_1 0\ntroop_raise_skill trp_1 27 2\ntroop_raise_proficiency trp_1 0 100\nstore_proficiency_level $b trp_1 0\ntroop_raise_proficiency_linear trp_1 0 500\nstore_proficiency_level $c trp_1 0\ntroop_raise_proficiency trp_1 0 5\nstore_proficiency_level $d trp_1 0\ntroop_raise_proficiency trp_1 0 -600\nstore_proficiency_level $e trp_1 0",
        [("$a", 60), ("$b", 140), ("$c", 640), ("$d", 640), ("$e", 40)],
    );
}

#[test]
fn icons_above_a_party_and_wounded_heroes() {
    let machine = gives(
        "above",
        "party_set_extra_icon p_1 9 1 2 3 4\nparty_set_extra_icon p_2 9 1 2 3 4\nparty_set_extra_icon p_2 0 0 0 0 0\nassign $a 0\ntroop_set_health trp_1 15\ntry_begin\ntroop_is_wounded trp_1\nval_add $a 1\ntry_end\ntroop_set_health trp_1 14\ntry_begin\ntroop_is_wounded trp_1\nval_add $a 10\ntry_end\ntroop_set_health trp_0 14\ntry_begin\ntroop_is_wounded trp_0\nval_add $a 100\ntry_end\ntroop_set_health trp_2 1\ntry_begin\ntroop_is_wounded trp_2\nval_add $a 1000\ntry_end\ntroop_set_class trp_2 11\ntroop_get_class $b trp_2",
        [("$a", 10), ("$b", 8)],
    );
    let icons = [1, 2].map(|party| machine.state.campaign.parties[party].extra_icon);
    assert_eq!(icons, [Some([9, 1, 2, 3, 4]), None]);
}

#[test]
fn weapons_go_to_free_hands_and_then_take_the_place_of_the_cheapest() {
    let module = || {
        Module::default().script(
            "test",
            "troop_clear_inventory trp_1\ntroop_add_items trp_1 itm_6 3\ntroop_add_items trp_1 itm_7 2\ntroop_equip_items trp_1",
        )
    };
    let (mut machine, _) = open("weapons", module());
    run(&mut machine);
    let things = &machine.state.campaign.troops[1].things;
    let of = |range: std::ops::Range<usize>| -> Vec<i64> {
        things[range].iter().flatten().map(|thing| thing.item).collect()
    };
    // Three clubs and one sword, and the second sword sends a club back.
    assert_eq!(of(0..4), [7, 6, 6, 7]);
    assert_eq!(of(10..46), [6]);
}

#[test]
fn what_a_merchant_offers_is_set_for_all_at_once() {
    let machine = gives(
        "offered",
        "reset_item_probabilities 0\nset_item_probability_in_merchandise itm_2 70",
        [],
    );
    assert_eq!(machine.state.campaign.offered, [0, 0, 70, 0, 0, 0, 0, 0]);
}

#[test]
fn whatever_a_loop_repeats_comes_to_an_end() {
    let (mut machine, _) = open(
        "flood",
        Module::default()
            .script("test", "try_for_range :i 0 1000000\nspawn_around_party p_1 pt_1\ntry_end")
            .script(
                "others",
                "try_for_range :i 0 100000\nparty_add_members p_0 :i 1\nparty_add_leader p_1 :i\nset_visitor :i trp_1\ntroop_raise_skill trp_1 12 1000000000000\ntroop_add_items trp_1 itm_5 1000000\nadd_party_note_from_sreg p_1 :i \"note\" 0\ntry_end",
            ),
    );
    let run = |machine: &mut Machine, name| {
        let part = machine.program().named(name).unwrap();
        machine.run(part, &[])
    };
    assert!(!run(&mut machine, "test"));
    let stopped = machine.stopped().unwrap();
    assert_eq!((&*stopped.script, stopped.place), ("test", 1));
    assert!(stopped.why.en.starts_with("there are 16384 parties"), "{}", stopped.why.en);
    assert!(run(&mut machine, "others"));
    let campaign = &machine.state.campaign;
    let sizes = [&campaign.parties[0], &campaign.parties[1]].map(|party| party.members.len());
    assert!(sizes.iter().all(|size| *size <= 512), "{sizes:?}");
    assert!(campaign.visitors.len() <= 256 && campaign.troops[1].things.len() <= 130);
}
