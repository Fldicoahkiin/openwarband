//! What scripts share with others: functions in Lua, web pages, the editor, and tables that are read again.

use crate::{
    agents::{battle, rules, troops},
    campaign::open,
    shown::call,
    support::Module,
};
use glam::Vec3;
use openwarband_mission::{Entry, Frame, Mission};
use openwarband_script::{Event, LuaValue, Machine, Role, Stage};
use std::{cell::RefCell, rc::Rc};

fn globals<const N: usize>(
    machine: &Machine,
    global: impl Fn(&Machine, &str) -> i64,
    names: [&str; N],
) -> [i64; N] {
    names.map(|name| global(machine, name))
}

#[test]
fn values_lie_on_a_stack_and_functions_leave_theirs() {
    let module = Module::default().script("stack", "lua_push_int 1\nlua_push_str \"two\"\nlua_push_int 3\nlua_insert 1\nlua_to_int $first 1\nlua_to_int $last -1\nlua_get_type $text -1\nlua_remove 2\nlua_get_top $top\nlua_set_top 3\nlua_get_type $nil 3\nassign $holds 1\ntry_begin\nlua_test 3\nassign $holds 0\ntry_end\nlua_pop 1\ninit_position pos1\nposition_set_x pos1 700\nlua_push_pos pos1\nlua_call \"adds\" 2\nlua_get_top $after\nlua_to_int $sum -2\nlua_to_str s4 -1\nlua_get_type $none 9");
    let (mut machine, global) = open("stack", module);
    let seen = Rc::new(RefCell::new(vec![]));
    let kept = seen.clone();
    machine.lua.0 = Some(Rc::new(move |_, name: &str, values| {
        kept.borrow_mut().push((name.to_owned(), values));
        Some(vec![LuaValue::Number(42), LuaValue::Text("done".into())])
    }));
    call(&mut machine, "stack");
    let names = ["$first", "$last", "$text", "$top", "$nil", "$holds", "$after", "$sum", "$none"];
    assert_eq!(globals(&machine, &global, names), [3, 0, 4, 2, 0, 1, 3, 42, 0]);
    assert_eq!(machine.state.strings[4], "done");
    let (name, values) = seen.borrow_mut().pop().unwrap();
    assert_eq!((name.as_str(), &values[0]), ("adds", &LuaValue::Text("two".into())));
    assert!(matches!(&values[1], LuaValue::Position(position) if position.place[0] == 7.0));
}

#[test]
fn a_function_that_is_not_there_is_told_and_without_lua_calls_are_kept() {
    let module = || {
        Module::default().script("calls", "lua_push_int 1\nlua_call \"lost\" 1\nlua_get_top $left")
    };
    let (mut machine, global) = open("lost", module());
    machine.lua.0 = Some(Rc::new(|_, _, _| None));
    call(&mut machine, "calls");
    assert_eq!(machine.mistakes().next().unwrap().why.en, "there is no function `lost` in Lua");
    // The values stay where they were.
    assert_eq!(global(&machine, "$left"), 1);
    let (mut machine, _) = open("kept", module());
    call(&mut machine, "calls");
    let told = Event::Lua { function: "lost".into(), values: vec![LuaValue::Number(1)] };
    assert_eq!(machine.take_events(), [told]);
}

#[test]
fn a_function_can_make_the_call_fail() {
    let script = "lua_push_int 1\nassign $holds 1\ntry_begin\nlua_call \"a_b\" 1\nelse_try\nassign $holds 0\ntry_end\nlua_to_int $gives 1\nlua_call \"a b\" 0";
    let (mut machine, global) = open("fails", Module::default().script("calls", script));
    machine.lua.0 = Some(Rc::new(|machine, name, values| {
        machine.lua_fails = !values.is_empty();
        (name == "a_b").then(|| vec![LuaValue::Number(5)])
    }));
    call(&mut machine, "calls");
    assert_eq!(globals(&machine, &global, ["$holds", "$gives"]), [0, 5]);
    assert_eq!(machine.mistakes().count(), 0);
}

#[test]
fn an_answer_from_a_page_goes_to_the_script_that_has_asked() {
    let module = Module::default()
        .script("answers", "store_script_param $numbers 1\nstore_script_param $texts 2\nassign $first reg0\nval_add $times 1")
        .script("whole", "assign $whole 1\nval_add $times 1")
        .script("fails", "val_add $failed 1")
        .script("asks", "send_message_to_url_advanced \"http://a.b/c\" \"game\" script_answers script_fails\nsend_message_to_url_advanced \"http://a.b/d\" \"game\" script_whole script_fails 1 5\nsend_post_message_to_url_advanced \"http://a.b/e\" \"game\" \"x=1\" script_answers script_fails\nstr_store_string s9 \"a b&c\"\nstr_encode_url s9");
    let (mut machine, global) = open("pages", module);
    call(&mut machine, "asks");
    assert_eq!(machine.state.strings[9], "a%20b%26c");
    let asked = machine.take_requests();
    let about: Vec<_> =
        asked.iter().map(|own| (&*own.url, own.post.as_deref(), own.seconds)).collect();
    assert_eq!(
        about,
        [("http://a.b/c", None, 10), ("http://a.b/d", None, 5), ("http://a.b/e", Some("x=1"), 10)]
    );
    machine.answer_request(asked[0].number, Some("7|seven|8"));
    machine.answer_request(asked[1].number, Some("7|seven|8"));
    machine.answer_request(asked[2].number, None);
    // Nobody waits for these.
    machine.answer_request(asked[0].number, Some("1"));
    machine.answer_request(99, None);
    let names = ["$numbers", "$texts", "$first", "$whole", "$times", "$failed"];
    assert_eq!(globals(&machine, &global, names), [2, 1, 7, 1, 2, 1]);
    assert_eq!(machine.state.strings[0], "7|seven|8");
}

#[test]
fn scripts_know_what_is_selected_in_the_editor() {
    let module = Module::default().script("test", "edit_mode_select_prop_instance 1\nedit_mode_select_prop_instance 4\nedit_mode_select_prop_instance 1\nedit_mode_get_num_selected_prop_instances $count\nedit_mode_get_selected_prop_instance $second 1\nedit_mode_deselect_prop_instance 1\nedit_mode_get_selected_prop_instance $first 0\nedit_mode_get_selected_prop_instance $none 5\nedit_mode_set_highlighted_prop_instance 4\nedit_mode_get_highlighted_prop_instance $lit\nedit_mode_set_highlighted_prop_instance\nedit_mode_get_highlighted_prop_instance $dark\nedit_mode_set_enabled 1\nassign $on 0\ntry_begin\nis_edit_mode_enabled\nassign $on 1\ntry_end\nassign $open 0\ntry_begin\nedit_mode_window_open\nassign $open 1\ntry_end");
    let (mut machine, global) = crate::props::begin("editor", module, &[], &[]);
    (machine.editing.is_on, machine.editing.window_open) = (true, true);
    call(&mut machine, "test");
    let names = ["$count", "$second", "$first", "$none", "$lit", "$dark", "$on", "$open"];
    assert_eq!(globals(&machine, &global, names), [2, 4, 4, -1, 4, -1, 1, 1]);
}

#[test]
fn tables_are_read_again_while_the_game_goes_on() {
    let items = |value: i64| {
        let item = |name: &str| {
            format!(
                " itm_{name} {name} {name}s 1  {name} 0  2 0 {value} 0 1.000000 100 0 0 0 0 0 0 0 0 0 0 0\n 0\n0\n\n"
            )
        };
        format!(
            "itemsfile version 3\n8\n{}",
            ["a", "b", "c", "d", "e", "f", "g", "h"].map(item).concat()
        )
    };
    let module = Module::default()
        .file("item_kinds1.txt", move |_| items(10))
        .script("asks", "store_item_value $value itm_3")
        .script("again", "reload_item_kinds 1 \"other.txt\"")
        .script("troops", "troop_add_gold trp_1 90\ntroop_raise_attribute trp_1 0 5\ntroop_set_slot trp_1 3 5\nreload_troops\ntroop_get_slot $slot trp_1 3\nstore_troop_gold $gold trp_1\nstore_attribute_level $strength trp_1 0")
        .script("parties", "party_set_slot 1 3 5\nspawn_around_party 1 1\nparty_set_faction 1 0\nreload_parties\nparty_get_slot $slot 1 3\nstore_faction_of_party $faction 1\nassign $there 0\ntry_begin\nparty_is_active reg0\nassign $there 1\ntry_end")
        .script("outside", "reload_item_kinds 1 \"../troops.txt\"\nreload_item_kinds 1 \"lost.txt\"");
    let folder = std::env::temp_dir().join(format!("openwarband-reload-{}", std::process::id()));
    module.write(&folder);
    let names = module.globals().to_vec();
    let mut machine = Machine::open(&folder).unwrap();
    let global = move |machine: &Machine, name: &str| {
        machine.state.globals[names.iter().position(|own| own == name).unwrap()]
    };
    call(&mut machine, "asks");
    assert_eq!(global(&machine, "$value"), 10);
    std::fs::write(folder.join("other.txt"), items(25)).unwrap();
    call(&mut machine, "again");
    call(&mut machine, "asks");
    assert_eq!((global(&machine, "$value"), machine.mistakes().count()), (25, 0));
    // Nothing that he has earned or learned stays.
    call(&mut machine, "troops");
    let of_troop = ["$gold", "$strength", "$slot"].map(|name| global(&machine, name));
    assert_eq!(of_troop, [0, 7, 0]);
    // The band that has come since is gone.
    call(&mut machine, "parties");
    let of_party = ["$slot", "$faction", "$there"].map(|name| global(&machine, name));
    assert_eq!(of_party, [0, 1, 0]);
    call(&mut machine, "outside");
    assert_eq!(machine.mistakes().count(), 2);
    // A shorter table would leave numbers without a meaning.
    std::fs::write(folder.join("other.txt"), "itemsfile version 3\n0\n").unwrap();
    call(&mut machine, "again");
    assert_eq!(machine.mistakes().count(), 3);
    _ = std::fs::remove_dir_all(folder);
}

#[test]
fn troops_that_live_in_a_scene_are_there_when_the_player_comes() {
    let module = Module::default()
        .script("moves", "add_troop_to_site trp_1 4 1\nadd_troop_to_site trp_1 4 1\nadd_troop_to_site trp_2 4 1\nremove_troop_from_site trp_2 4\nadd_troop_to_site trp_1 9 1\nset_jump_mission 0\njump_to_scene 4")
        .file("mission_templates.txt", |_| {
            "missionsfile version 1\n 1\nmst_one one 2  -1\nOne \n\n2 0 4112 0 16 1 0  \n5 4 256 0 9 1 0  \n0\n\n\n".into()
        });
    let (mut machine, _) = open("residents", module);
    machine.state.campaign.troops = troops();
    call(&mut machine, "moves");
    machine.begin_mission(rules(), &Stage::default()).unwrap();
    let agents = &machine.mission.as_ref().unwrap().agents;
    assert_eq!(agents.origins.iter().map(|own| own.troop).collect::<Vec<_>>(), [1]);
}

#[test]
fn a_scene_can_stand_still_and_its_entry_points_move_on() {
    let module = Module::default().script("test", "shift_entry_point 5\nentry_point_get_position pos1 5 1\nposition_get_x $one pos1\nshift_entry_point 5\nentry_point_get_position pos1 5 1\nposition_get_x $two pos1\nstore_cur_mission_template_no $mission\nget_spectated_agent_no $seen\nset_ally_collision_threshold 70 30\nset_prop_collision_threshold 3 10 20\nset_prop_collision_threshold 9 10 20\nstop_time 1");
    let (mut machine, global) = open("still", battle(module, &[]));
    let mut mission = Mission::new(rules(), 0, 0);
    mission.set_entry(5, Entry { frame: Frame::upright(Vec3::ZERO, 0.0), generated: false });
    machine.mission = Some(Box::new(mission));
    call(&mut machine, "test");
    assert_eq!(
        globals(&machine, &global, ["$one", "$two", "$mission", "$seen"]),
        [120, 240, 0, -1]
    );
    assert_eq!((machine.touching.allies, machine.touching.props[3]), ([70, 30], [10, 20]));
    assert_eq!(machine.mistakes().count(), 0);
    // Only a player who may cheat stops time, and nobody does so on a server.
    let level = &openwarband_mission::Level;
    let time = |machine: &Machine| machine.mission.as_ref().unwrap().time;
    assert!(machine.go_on(level) && time(&machine) > 0.0);
    machine.options.cheat_mode = 1;
    call(&mut machine, "test");
    let stood = time(&machine);
    assert!(machine.go_on(level));
    assert_eq!(time(&machine), stood);
    machine.online.role = Role::Host;
    call(&mut machine, "test");
}

#[test]
fn another_party_can_become_that_of_the_player() {
    let module = Module::default().script("test", "party_add_members p_2 trp_1 1\nparty_add_members p_2 trp_2 7\nset_main_party p_2\nget_main_party $main\nstore_party_size $size\ntroop_join trp_3\nparty_get_num_companions $all p_2\nset_main_party 99\nset_campaign_time 250000\nstore_current_hours $hours\nset_random_seed 5\nstore_random_in_range $a 0 1000000\nset_random_seed 5\nstore_random_in_range $b 0 1000000");
    let (mut machine, global) = open("leads", module);
    call(&mut machine, "test");
    let names = ["$main", "$size", "$all", "$hours"];
    // One was in it already.
    assert_eq!(globals(&machine, &global, names), [2, 9, 10, 2]);
    assert_eq!(global(&machine, "$a"), global(&machine, "$b"));
    assert_eq!(machine.mistakes().count(), 1);
}
