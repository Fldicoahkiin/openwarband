//! What the engine does when something is missing or goes wrong.

mod support;

use openwarband_script::{Event, Handed, Kind};
use std::time::Instant;
use support::Module;

#[test]
fn an_operation_that_is_missing_is_as_if_it_were_not_there() {
    let mut ready = Module::default()
        .script(
            "test",
            "assign $a 0\ntroop_is_wounded trp_3\nneg|troop_is_wounded trp_3\nthis_or_next|troop_is_wounded trp_3\neq 1 1\nval_add $a 1\ntry_for_agents :i\nval_add $a 100\ntry_end\ntry_for_range :i 0 5\nagent_is_alive :i\nval_add $a 1\ntry_end",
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
            ("try_for_agents", "test", 6, 1),
            ("troop_is_wounded", "test", 1, 3),
            ("agent_is_alive", "test", 10, 5)
        ]
    );
}

#[test]
fn a_script_that_does_not_end_is_stopped() {
    let endless = "assign :n 10\ntry_for_range :i 0 :n\nstore_add :n :i 10\ntry_end";
    let mut ready = Module::default().script("endless", endless).machine();
    ready.machine.most = 100_000;
    assert!(!ready.run("endless"));
    assert_eq!(ready.machine.endless(), Some("endless"));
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
