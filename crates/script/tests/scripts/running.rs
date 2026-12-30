//! What the engine does when something is missing or goes wrong.

use crate::support::Module;
use openwarband_script::{Event, Handed, Kind};
use std::time::Instant;

#[test]
fn an_operation_that_is_missing_is_as_if_it_were_not_there() {
    let mut ready = Module::default()
        .script(
            "test",
            "assign $a 0\nplayer_is_admin trp_3\nneg|player_is_admin trp_3\nthis_or_next|player_is_admin trp_3\neq 1 1\nval_add $a 1\ntry_for_players :i\nval_add $a 100\ntry_end\ntry_for_range :i 0 5\nplayer_is_busy_with_menus :i\nval_add $a 1\ntry_end",
        )
        .machine();
    assert!(ready.run("test"));
    assert_eq!(ready.global("$a"), 6);
    let missing: Vec<_> = (ready.machine.missing())
        .map(|missing| (missing.name(), &*missing.script, missing.place, missing.times))
        .collect();
    assert_eq!(
        missing,
        [
            ("try_for_players", "test", 6, 1),
            ("player_is_admin", "test", 1, 3),
            ("player_is_busy_with_menus", "test", 10, 5)
        ]
    );
}

#[test]
fn a_script_that_does_not_end_is_stopped() {
    let endless = "assign :n 10\ntry_for_range :i 0 :n\nstore_add :n :i 10\ntry_end";
    let mut ready = Module::default().script("endless", endless).machine();
    ready.machine.most = 100_000;
    assert!(!ready.run("endless"));
    let stopped = ready.machine.stopped().unwrap();
    assert_eq!((&*stopped.script, stopped.place), ("endless", 1));
    // The next one runs as if nothing had been.
    let calls =
        Module::default().script("calls", "call_script script_calls\ncall_script script_calls");
    let mut ready = calls.machine();
    ready.machine.most = 100_000;
    assert!(!ready.run("calls"));
}

#[test]
fn ends_that_are_missing_or_too_many_do_no_harm() {
    let mut ready = Module::default()
        .script(
            "test",
            "try_end\nelse_try\ntry_for_range :i 0 3\nelse_try\nval_add $a 1\ntry_end\ntry_end\ntry_begin\neq 1 0\nelse_try\nval_add $a 10",
        )
        .machine();
    assert!(ready.run("test"));
    assert_eq!(ready.global("$a"), 13);
}

#[test]
fn what_a_script_says_can_be_heard() {
    let mut ready = Module::default()
        .script(
            "test",
            "assign reg5 12\ndisplay_message \"{reg5}_men\" 255\nlua_push_int -3\nlua_push_str \"name\"\nlua_call \"dump\" 2",
        )
        .machine();
    ready.run("test");
    let events = ready.machine.take_events();
    let text = "12_men".to_owned();
    assert_eq!(events[0], Event::Message { text, color: Some(255), logged: false });
    let values = vec![Handed::Number(-3), Handed::Text("name".into())];
    assert_eq!(events[1], Event::Lua { function: "dump".into(), values });
    assert!(ready.machine.take_events().is_empty());
}

/// Nothing here fails on a slow machine: the numbers are for whoever changes the engine.
#[test]
#[ignore = "prints how long a million operations take"]
fn a_million_operations() {
    let loops = |body: &str, lines: i64| {
        (
            format!("try_for_range :i 0 {}\n{body}\ntry_end", 1_000_000 / (lines + 1)),
            body.to_owned(),
        )
    };
    for (name, (script, body)) in [
        ("numbers", loops("val_add :a 3\nval_mul :b 5\nstore_sub :c :a :b\nassign $x :c", 4)),
        (
            "conditions",
            loops(
                "try_begin\neq :i 7\nassign :a 1\nelse_try\ngt :i 9\nis_between :i 10 20\nassign :a 2\ntry_end",
                4,
            ),
        ),
        (
            "slots",
            loops(
                "troop_get_slot :a trp_5 40\ntroop_set_slot trp_6 41 :a\ntroop_slot_ge trp_5 40 0",
                3,
            ),
        ),
        ("calls", loops("call_script script_empty :i", 2)),
        ("texts", loops("str_store_string s1 \"{reg0}_men\"", 1)),
    ] {
        let mut ready = Module::default().script("empty", "").script("test", &script).machine();
        ready.machine.state.slots_mut(Kind::Troop).room(10);
        let before = ready.machine.count();
        let start = Instant::now();
        assert!(ready.run("test"), "{body}");
        let (time, count) = (start.elapsed(), ready.machine.count() - before);
        let each = time.as_secs_f64() / count as f64;
        println!("{name}: {count} operations in {time:.1?}, {:.1} ms for a million", each * 1e9);
    }
}

#[test]
fn a_text_that_doubles_itself_stays_within_bounds() {
    let mut ready = Module::default()
        .script(
            "test",
            "str_store_string s1 \"ab\"\ntry_for_range :i 0 20\nstr_store_string s1 \"{s1}{s1}\"\ntry_end",
        )
        .machine();
    assert!(ready.run("test"));
    let length = ready.machine.state.strings[1].len();
    assert!(length <= 1 << 20, "{length} bytes");
}

#[test]
fn brackets_within_brackets_do_not_use_up_the_stack() {
    let deep = |count: usize| "{reg0?a:".repeat(count) + "b" + &"}".repeat(count);
    let mut ready = Module::default()
        .script("few", &format!("str_store_string s1 \"{}\"", deep(20)))
        .script("many", &format!("str_store_string s2 \"{}\"", deep(100_000)))
        .machine();
    assert!(ready.run("few") && ready.run("many"));
    assert_eq!(ready.machine.state.strings[1], "b");
}

#[test]
fn a_text_that_is_not_there_is_empty() {
    let mut ready = Module::default()
        .script(
            "test",
            "str_store_string s1 \"full\"\nstr_store_string s2 \"full\"\nassign :x 1\nstr_store_string s1 :x\nassign :x -1\nstr_store_string s2 :x\nassign :x 0\nstr_store_string s3 :x",
        )
        .strings(["the only one"])
        .machine();
    assert!(ready.run("test"));
    assert_eq!(ready.machine.state.strings[1..4], ["", "", "the only one"]);
}

/// The script that was stopped, the operation in it, and why.
fn stopped(ready: &crate::support::Ready) -> (String, u32, String) {
    let stopped = ready.machine.stopped().expect("it was not stopped");
    (stopped.script.clone(), stopped.place, stopped.why.en.clone())
}

#[test]
fn a_script_that_floods_whoever_listens_is_stopped() {
    let mut ready = Module::default()
        .script("speaks", "try_for_range :i 0 100000000\ndisplay_message \"again\"\ntry_end")
        .script("keeps", "try_for_range :i 0 100000000\nassign :a 1\nlua_push_int :i\ntry_end")
        .script("counts", "lua_push_int 7\nlua_call \"count\" 5")
        .machine();
    assert!(!ready.run("speaks"));
    let (script, place, why) = stopped(&ready);
    assert_eq!((&*script, place), ("speaks", 1));
    assert!(why.starts_with("100000 messages"), "{why}");
    assert_eq!(ready.machine.take_events().len(), 100_000);
    assert!(!ready.run("keeps"));
    let (script, place, why) = stopped(&ready);
    assert_eq!((&*script, place), ("keeps", 2));
    assert!(why.starts_with("4096 values"), "{why}");
    // Nothing of it is left for the next one.
    assert!(ready.run("counts") && ready.machine.stopped().is_none());
    let values = vec![Handed::Number(7)];
    assert_eq!(ready.machine.take_events(), [Event::Lua { function: "count".into(), values }]);
}

#[test]
fn time_spent_on_long_texts_counts_as_well() {
    // Each round copies as much as a text may have, which takes as long as some thousand operations.
    let text = "x".repeat(1 << 16);
    let script = format!("try_for_range :i 0 100000000\nstr_store_string s1 \"{text}\"\ntry_end");
    let mut ready = Module::default().script("test", &script).machine();
    ready.machine.most = 10_000_000;
    let begun = Instant::now();
    assert!(!ready.run("test"));
    println!("stopped after {:.1?}", begun.elapsed());
    assert!(ready.machine.count() < 10_100_000);
}

#[test]
fn slots_do_not_use_up_the_memory() {
    let mut ready = Module::default()
        .script(
            "test",
            "try_for_range :i 0 1000\ntroop_set_slot :i 8000000 1\ntry_end\ntroop_set_slot 5 3 9\ntroop_get_slot $a 0 8000000\ntroop_get_slot $b 1 8000000\ntroop_get_slot $c 5 3",
        )
        .machine();
    ready.machine.state.slots_mut(Kind::Troop).room(1000);
    assert!(ready.run("test"));
    assert_eq!(["$a", "$b", "$c"].map(|name| ready.global(name)), [1, 0, 9]);
}

#[test]
fn long_messages_are_stopped_earlier() {
    let text = "x".repeat(1 << 16);
    let mut ready = Module::default()
        .script(
            "speaks",
            &format!("try_for_range :i 0 100000\ndisplay_message \"{text}\"\ntry_end"),
        )
        .script("keeps", &format!("try_for_range :i 0 4000\nlua_push_str \"{text}\"\ntry_end"))
        .machine();
    assert!(!ready.run("speaks"));
    assert_eq!(ready.machine.take_events().len(), 1024);
    // What was thrown away with a script that was stopped takes no room later.
    for _ in 0..3 {
        assert!(!ready.run("keeps"));
        assert!(stopped(&ready).2.starts_with("1024 values"));
    }
    assert!(ready.machine.take_events().is_empty());
}

#[test]
fn whoever_shows_the_game_is_asked_with_the_texts_of_that_moment() {
    let mut ready = Module::default()
        .script(
            "test",
            "assign reg1 3\nplay_sound 12\ntutorial_box \"{reg1} men\" \"Title\"\nassign reg1 4\nchange_screen_quit\nset_show_messages 0\ndisplay_message \"unseen\"\nset_show_messages 1\ndisplay_message \"seen\"",
        )
        .machine();
    assert!(ready.run("test"));
    let events = ready.machine.take_events();
    let text = |text: &str| Handed::Text(text.into());
    let asked = |operation, values| Event::Asked { operation, values };
    let message = Event::Message { text: "seen".into(), color: None, logged: false };
    let wanted = [
        asked("play_sound", vec![Handed::Number(12)]),
        asked("tutorial_box", vec![text("3 men"), text("Title")]),
        asked("change_screen_quit", vec![]),
        message,
    ];
    assert_eq!(events, wanted);
}

#[test]
fn a_message_without_a_text_shows_the_first_register_and_some_are_kept() {
    let mut ready = Module::default()
        .script(
            "test",
            "str_store_string s0 \"first\"\ndisplay_message\nset_show_messages 0\ndisplay_log_message \"kept\" 255\ntutorial_message -1",
        )
        .machine();
    ready.machine.state.campaign.hours = 12.0;
    assert!(ready.run("test"));
    let events = ready.machine.take_events();
    let message = Event::Message { text: "first".into(), color: None, logged: false };
    let asked = Event::Asked { operation: "tutorial_message", values: vec![Handed::Number(-1)] };
    assert_eq!(events, [message, asked]);
    let log: Vec<_> = (ready.machine.state.campaign.log.iter())
        .map(|line| (line.hours, line.text.as_str(), line.color))
        .collect();
    assert_eq!(log, [(12.0, "kept", Some(255))]);
}

#[test]
fn damage_can_be_set_as_a_choice_or_in_hundredths() {
    let mut ready = Module::default()
        .script(
            "test",
            "options_set_damage_to_player 0\noptions_get_damage_to_player $a 1\noptions_set_damage_to_player 60 1\noptions_get_damage_to_player $b 1\noptions_get_damage_to_player $c\noptions_set_damage_to_friends 1\noptions_get_damage_to_friends $d 1\noptions_get_damage_to_friends $e",
        )
        .machine();
    assert!(ready.run("test"));
    let found = ["$a", "$b", "$c", "$d", "$e"].map(|name| ready.global(name));
    assert_eq!(found, [25, 60, 2, 75, 1]);
}

#[test]
fn options_and_keys_belong_to_the_player() {
    let mut ready = Module::default()
        .script(
            "test",
            "options_set_campaign_ai 7\noptions_get_campaign_ai $a\noptions_get_battle_size $b\nassign $c 0\ntry_begin\nkey_is_down 17\nval_add $c 1\ntry_end\ntry_begin\nkey_clicked 17\nval_add $c 10\ntry_end",
        )
        .machine();
    ready.machine.options.battle_size = 350;
    ready.machine.keys.down.insert(17);
    assert!(ready.run("test"));
    assert_eq!(["$a", "$b", "$c"].map(|name| ready.global(name)), [2, 350, 1]);
}
