//! Triggers, and plugins that take part in what a module does.

use crate::{campaign::open, support::Module};
use openwarband_script::{Enter, Happened, Machine, Operate, Place, Position, named};
use std::{cell::RefCell, rc::Rc};

/// A module with these scripts as triggers of its only presentation, each with its kind of event.
fn presentation(module: Module, triggers: &[(i64, &str)]) -> Module {
    module.file("presentations.txt", |module| {
        let triggers = triggers
            .iter()
            .map(|(kind, script)| format!("{kind}.000000  {} \n", module.operations(script)));
        let count = triggers.len();
        let triggers: String = triggers.collect();
        format!("presentationsfile version 1\n 1\nprsnt_first 0 0 {count}\n{triggers}\n\n")
    })
}

const FIRST: Place = Place::Presentation(0);

#[test]
fn an_event_runs_its_triggers_in_their_order_with_its_values() {
    let module = Module::default()
        .script("loads", "val_add $loads 1")
        .script("one", "store_trigger_param_1 $a\nstore_trigger_param_2 $b\nstore_trigger_param_3 $c\nstore_current_trigger $kind\nval_mul $order 10\nval_add $order 1")
        .script("two", "store_trigger_param $d 2\nval_mul $order 10\nval_add $order 2\neq 1 0\nassign $order -1");
    let module = presentation(module, &[(-60, "loads"), (-62, "one"), (-62, "two"), (-64, "one")]);
    let (mut machine, global) = open("events", module);
    assert!(machine.listens(FIRST, -62) && !machine.listens(FIRST, -61));
    assert_eq!(machine.event(FIRST, -62, &[7, 8]), None);
    let found = ["$a", "$b", "$c", "$d", "$kind", "$order", "$loads"];
    assert_eq!(found.map(|name| global(&machine, name)), [7, 8, 0, 8, -62, 12, 0]);
    // Nothing listens to these.
    machine.event(FIRST, -61, &[]);
    machine.event(Place::Presentation(9), -62, &[1]);
    assert_eq!(global(&machine, "$order"), 12);
}

#[test]
fn a_trigger_gives_a_result_and_is_named_when_something_is_wrong() {
    let module = Module::default()
        .script("halves", "store_trigger_param_1 :x\nval_div :x 2\nset_trigger_result :x")
        .script("lacks", "assign $a 1\nplayer_is_busy_with_menus 3");
    let module = presentation(module, &[(-28, "halves"), (-61, "lacks")]);
    let (mut machine, _) = open("result", module);
    machine.without("player_is_busy_with_menus");
    assert_eq!(machine.event(FIRST, -28, &[50]), Some(25));
    assert_eq!(machine.event(FIRST, -61, &[50]), None);
    let missing = machine.missing().next().unwrap();
    assert_eq!((&*missing.script, missing.place), ("prsnt_first, trigger 1", 1));
}

#[test]
fn a_condition_decides_and_some_triggers_run_only_once() {
    let module = Module::default()
        .script("ready", "eq $ready 1")
        .script("acts", "val_add $acts 1")
        .script("always", "val_add $always 1")
        .file("triggers.txt", |module| {
            let line = |rearm: &str, condition: &str, acts: &str| {
                let (condition, acts) = (module.operations(condition), module.operations(acts));
                format!("-6.000000 0.000000 {rearm}  {condition} {acts} \n")
            };
            let once = "100000000.000000";
            format!(
                "triggersfile version 1\n2\n{}{}",
                line(once, "ready", "acts"),
                line("0.000000", "", "always")
            )
        });
    let (mut machine, global) = open("once", module);
    let ready = machine.program().named("ready").unwrap();
    let state = |machine: &Machine| ["$acts", "$always"].map(|name| global(machine, name));
    machine.event(Place::Map, -6, &[]);
    assert_eq!(state(&machine), [0, 1]);
    machine.state.globals.fill(0);
    machine.state.globals[0] = 1;
    assert!(machine.run(ready, &[]), "the first global variable is the condition");
    machine.event(Place::Map, -6, &[]);
    machine.event(Place::Map, -6, &[]);
    assert_eq!(state(&machine), [1, 2]);
    // That is part of a saved game.
    let file = machine.save();
    machine.load(&file).unwrap();
    machine.event(Place::Map, -6, &[]);
    assert_eq!(state(&machine), [1, 3]);
    machine.rearm(Place::Map);
    machine.event(Place::Map, -6, &[]);
    assert_eq!(state(&machine), [2, 4]);
}

/// What hooks have seen.
type Seen = Rc<RefCell<Vec<String>>>;

fn code(name: &str) -> u32 {
    named(name).unwrap().code
}

#[test]
fn a_plugin_sees_an_operation_first_and_can_do_it_instead() {
    let mut ready = Module::default()
        .script(
            "test",
            "store_add $a 2 3\nassign $b 1\neq 1 1\nassign $c 1\nplayer_is_admin trp_4\nassign $d 1",
        )
        .machine();
    ready.machine.without("player_is_admin");
    let seen = Seen::default();
    let note = seen.clone();
    let add = ready.machine.hook_operation("first", code("store_add"), {
        Rc::new(move |_, values| {
            note.borrow_mut().push(format!("{values:?}"));
            Operate { run: false, holds: None, value: Some(values[1] * 100) }
        })
    });
    assert!(ready.run("test"));
    let state =
        |ready: &crate::support::Ready| ["$a", "$b", "$c", "$d"].map(|name| ready.global(name));
    assert_eq!((state(&ready), &*seen.borrow().concat()), ([200, 1, 1, 1], "[0, 2, 3]"));
    // A condition can be made to fail, and one that the engine lacks can be filled in.
    let fails = Operate { run: true, holds: Some(false), value: None };
    let condition = ready.machine.hook_operation("second", code("eq"), Rc::new(move |_, _| fails));
    ready.machine.state.globals.fill(0);
    assert!(!ready.run("test"));
    assert_eq!(state(&ready), [200, 1, 0, 0]);
    assert!(ready.machine.unhook(condition.unwrap()));
    let filled = Operate { run: false, holds: Some(false), value: None };
    ready.machine.hook_operation("third", code("player_is_admin"), Rc::new(move |_, _| filled));
    let before = ready.machine.missing().map(|missing| missing.times).sum::<u64>();
    ready.machine.state.globals.fill(0);
    assert!(!ready.run("test"));
    assert_eq!(state(&ready), [200, 1, 1, 0]);
    assert_eq!(ready.machine.missing().map(|missing| missing.times).sum::<u64>(), before);
    // Without the plugin all is as before.
    assert!(ready.machine.unhook(add.unwrap()) && !ready.machine.unhook(add.unwrap()));
    ready.run("test");
    assert_eq!(state(&ready)[0], 5);
    // The order of others is nothing that can be hooked.
    assert!(
        ready
            .machine
            .hook_operation("fourth", code("try_end"), Rc::new(|_, _| Operate::RUN))
            .is_none()
    );
}

#[test]
fn several_plugins_are_asked_in_their_order_until_one_says_no() {
    let mut ready = Module::default().script("test", "val_add $a 1").machine();
    let seen = Seen::default();
    for (name, run) in [("one", true), ("two", false), ("three", true)] {
        let seen = seen.clone();
        ready.machine.hook_operation(name, code("val_add"), {
            Rc::new(move |_, _| {
                seen.borrow_mut().push(name.into());
                Operate { run, ..Operate::RUN }
            })
        });
    }
    assert!(ready.run("test"));
    assert_eq!(
        (ready.global("$a"), &**seen.borrow()),
        (0, &["one".to_owned(), "two".to_owned()][..])
    );
    assert_eq!(ready.machine.who_hooks_operation(code("val_add")), ["one", "two", "three"]);
}

#[test]
fn a_plugin_can_change_or_stop_a_script() {
    let mut ready = Module::default()
        .script(
            "adds",
            "store_script_param_1 :a\nstore_script_param_2 :b\nval_add $a :a\nval_add $a :b",
        )
        .script("test", "assign $a 0\ncall_script script_adds 1 2\nassign $b 1")
        .machine();
    let adds = ready.machine.program().named("adds").unwrap();
    let double = ready.machine.hook_script("double", adds, {
        Rc::new(|_, values| Enter::With(values.iter().map(|value| value * 2).collect()))
    });
    ready.machine.hook_script("more", adds, {
        Rc::new(|_, values| Enter::With(vec![values[0] + 100, values[1]]))
    });
    assert!(ready.run("test"));
    assert_eq!((ready.global("$a"), ready.global("$b")), (106, 1));
    // It counts for whoever runs the script, not only for others that call it.
    ready.machine.state.globals.fill(0);
    ready.machine.run(adds, &[1, 1]);
    assert_eq!(ready.global("$a"), 104);
    assert_eq!(ready.machine.who_hooks_script(adds), ["double", "more"]);
    ready.machine.unhook(double);
    for (failed, wanted) in [(false, 1), (true, 0)] {
        let hook = Rc::new(move |_: &mut Machine, _: &[i64]| Enter::Skip { failed });
        let id = ready.machine.hook_script("skips", adds, hook);
        ready.machine.state.globals.fill(0);
        assert_eq!(ready.run("test"), !failed);
        assert_eq!((ready.global("$a"), ready.global("$b")), (0, wanted));
        ready.machine.unhook(id);
    }
}

#[test]
fn a_plugin_that_runs_what_it_has_hooked_comes_to_an_end() {
    let mut ready = Module::default().script("test", "val_add $a 1").machine();
    let test = ready.machine.program().named("test").unwrap();
    ready.machine.hook_operation("again", code("val_add"), {
        Rc::new(move |machine, _| {
            machine.run(test, &[]);
            Operate::RUN
        })
    });
    ready.run("test");
    assert_eq!(ready.global("$a"), 16);
}

#[test]
fn a_plugin_adds_triggers_and_takes_them_away() {
    let module = presentation(Module::default().script("own", "val_add $own 1"), &[(-62, "own")]);
    let (mut machine, global) = open("added", module);
    let seen = Seen::default();
    let (one, two) = (seen.clone(), seen.clone());
    let id = machine.add_trigger(
        FIRST,
        [-62.0, 0.0, 100_000_000.0],
        Rc::new(move |_, values| {
            one.borrow_mut().push(format!("asked {values:?}"));
            values[0] > 5
        }),
        Some(Rc::new(move |machine, _| {
            two.borrow_mut().push(format!("own ran {} times", machine.state.globals[0]));
            true
        })),
    );
    for value in [1, 6, 7] {
        machine.event(FIRST, -62, &[value]);
    }
    assert_eq!(**seen.borrow(), ["asked [1]", "asked [6]", "own ran 2 times"]);
    assert_eq!(global(&machine, "$own"), 3);
    assert!(machine.remove_trigger(id) && !machine.remove_trigger(id));
}

/// A module whose map has these triggers: check, delay, rearm, condition and what follows.
fn timed(module: Module, triggers: &[([f64; 3], &str, &str)]) -> Module {
    module.file("triggers.txt", |module| {
        let lines = triggers.iter().map(|([check, delay, rearm], condition, follows)| {
            let (condition, follows) = (module.operations(condition), module.operations(follows));
            format!("{check:.6} {delay:.6} {rearm:.6}  {condition} {follows} \n")
        });
        let count = triggers.len();
        format!("triggersfile version 1\n{count}\n{}", lines.collect::<String>())
    })
}

#[test]
fn time_passes_for_triggers_and_they_wait_as_their_table_says() {
    let module = Module::default()
        .script("a", "val_add $a 1")
        .script("b", "val_add $b 1")
        .script("c", "val_add $c 1")
        .script("d", "val_add $d 1")
        .script("e", "val_add $e 1")
        .script("ready", "eq $ready 1");
    let once = 100_000_000.0;
    let module = timed(
        module,
        &[
            // Every hour, and at each look.
            ([1.0, 0.0, 0.0], "", "a"),
            ([0.0, 0.0, 0.0], "", "b"),
            // Two hours after its condition holds, and then three hours of rest.
            ([1.0, 2.0, 3.0], "ready", "c"),
            ([0.0, 0.0, once], "", "d"),
            ([0.0, 1.5, once], "", "e"),
        ],
    );
    let (mut machine, global) = open("timed", module);
    let ready = machine.data().names.globals.iter().position(|name| name == "ready").unwrap();
    let after = |machine: &mut Machine, steps: usize| {
        (0..steps).for_each(|_| machine.pass(Place::Map, 0.5));
        ["$a", "$b", "$c", "$d", "$e"].map(|name| global(machine, name))
    };
    assert_eq!(after(&mut machine, 1), [0, 1, 0, 1, 0]);
    assert_eq!(after(&mut machine, 3), [2, 4, 0, 1, 1]);
    machine.state.globals[ready] = 1;
    // The condition holds at hour 3, and something follows at hour 5.
    assert_eq!(after(&mut machine, 5), [4, 9, 0, 1, 1]);
    assert_eq!(after(&mut machine, 1), [5, 10, 1, 1, 1]);
    // Where they have got to is part of a saved game.
    let file = machine.save();
    machine.pass(Place::Map, 100.0);
    machine.load(&file).unwrap();
    // It is looked at again at hour 9, and follows at hour 11.
    assert_eq!(after(&mut machine, 11), [10, 21, 1, 1, 1]);
    assert_eq!(after(&mut machine, 1), [11, 22, 2, 1, 1]);
}

#[test]
fn an_event_can_have_its_consequence_later_and_brings_its_registers() {
    let module = Module::default()
        .script("sees", "position_get_x $x pos1\nassign $weapon reg0")
        .script("later", "val_add $later 1");
    let module =
        timed(module, &[([-28.0, 0.0, 0.0], "", "sees"), ([-28.0, 1.0, 5.0], "", "later")]);
    let (mut machine, global) = open("later", module);
    let place = Position { place: [2.5, 0.0, 0.0], ..Position::default() };
    let hit = Happened {
        kind: -28,
        values: vec![1, 2, 30],
        registers: vec![(0, 77)],
        positions: vec![(1, place)],
        ..Happened::default()
    };
    machine.happen(Place::Map, &hit);
    let seen = |machine: &Machine| ["$x", "$weapon", "$later"].map(|name| global(machine, name));
    assert_eq!(seen(&machine), [250, 77, 0]);
    // It does not begin anew while it waits, nor in the five seconds behind that.
    machine.happen(Place::Map, &hit);
    machine.pass(Place::Map, 1.0);
    assert_eq!(seen(&machine), [250, 77, 1]);
    machine.happen(Place::Map, &hit);
    machine.pass(Place::Map, 1.0);
    assert_eq!(seen(&machine)[2], 1);
    machine.pass(Place::Map, 4.0);
    machine.happen(Place::Map, &hit);
    machine.pass(Place::Map, 1.0);
    assert_eq!(seen(&machine)[2], 2);
}

#[test]
fn a_campaign_begins_and_hours_pass_on_its_map() {
    let module = Module::default()
        .script("game_start", "assign $a 100")
        .script("hourly", "val_add $a 1\nstore_current_hours $hour")
        .script("daily", "val_add $day 1");
    let triggers = [([1.0, 0.0, 0.0], "", "hourly"), ([24.0, 0.0, 0.0], "", "daily")];
    let (mut machine, global) = open("travel", timed(module, &triggers));
    machine.begin();
    machine.travel(12.0);
    machine.travel(36.5);
    let found = ["$a", "$hour", "$day"].map(|name| global(&machine, name));
    assert_eq!(found, [148, 48, 2]);
}
