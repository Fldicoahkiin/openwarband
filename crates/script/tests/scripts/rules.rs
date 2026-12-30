//! The rules by which scripts run. All of them were measured in WSE2 1.1.5.9, in the 64-bit and the 32-bit
//! version, twice each. The two differ only in how wide numbers are, and these are those of 64 bits.

use crate::support::Module;
use openwarband_script::Kind;

/// Runs a single script, and gives the values of these global variables. They begin with -999.
fn results<const N: usize>(module: Module, script: &str, globals: [&str; N]) -> [i64; N] {
    let mut ready = module.script("test", script).machine();
    ready.machine.state.globals = vec![-999; ready.globals.len()];
    ready.run("test");
    globals.map(|name| ready.global(name))
}

#[track_caller]
fn gives<const N: usize>(module: Module, script: &str, wanted: [(&str, i64); N]) {
    let found = results(module, script, wanted.map(|(name, _)| name));
    assert_eq!(
        found,
        wanted.map(|(_, value)| value),
        "{:?}\n{script}",
        wanted.map(|(name, _)| name)
    );
}

fn none() -> Module {
    Module::default()
}

/// Scripts that fail and scripts that do not.
fn failing() -> Module {
    none()
        .script("first", "eq 1 0\nassign $x 1")
        .script("last", "assign $x 1\neq 1 0")
        .script("register", "assign reg0 77\neq 1 0")
        .script("good", "assign $x 1")
}

#[test]
fn a_script_that_fails_makes_its_call_fail() {
    gives(
        failing(),
        "assign $a 0\ncall_script script_first\nassign $a 1",
        [("$a", 0), ("$x", -999)],
    );
    gives(
        failing(),
        "try_begin\ncall_script script_first\nassign $a 1\nelse_try\nassign $a 2\ntry_end\nassign $b 1",
        [("$a", 2), ("$b", 1)],
    );
    gives(failing(), "assign $a 0\ncall_script script_last\nassign $a 1", [("$a", 0), ("$x", 1)]);
    // What it has written before stays.
    gives(
        failing(),
        "assign reg0 5\ntry_begin\ncall_script script_register\ntry_end\nassign $a reg0",
        [("$a", 77)],
    );
}

#[test]
fn a_call_does_not_heed_neg() {
    gives(
        failing(),
        "assign $a 0\ntry_begin\nneg|call_script script_good\nassign $b 1\nelse_try\nassign $b 2\ntry_end\nneg|call_script script_first\nassign $a 1",
        [("$a", 0), ("$b", 1)],
    );
}

/// Whether what comes behind these conditions runs.
#[track_caller]
fn goes_on(conditions: &str, wanted: bool) {
    let script = format!("assign $a 0\n{conditions}\nassign $a 1");
    gives(none(), &script, [("$a", i64::from(wanted))]);
}

#[test]
fn one_of_several_conditions_is_enough() {
    let (yes, no) = ("eq 1 1", "eq 1 0");
    let or = |a: &str, b: &str| format!("this_or_next|{a}\n{b}");
    goes_on(&or(yes, no), true);
    goes_on(&or(no, yes), true);
    goes_on(&or(no, no), false);
    goes_on(&or(yes, &or(no, no)), true);
    goes_on(&or(no, &or(no, yes)), true);
    goes_on(&format!("{}\n{no}", or(yes, &or(no, no))), false);
    goes_on(&format!("{}\n{yes}", or(yes, no)), true);
    goes_on(&or("neg|eq 1 1", no), false);
    goes_on(&or("neg|eq 1 0", no), true);
    goes_on(&or(yes, "neg|eq 1 1"), true);
}

#[test]
fn the_next_operation_is_passed_over_even_if_it_is_no_condition() {
    gives(
        none(),
        "try_begin\nthis_or_next|eq 1 0\nassign $a 1\nassign $b 1\ntry_end\ntry_begin\nthis_or_next|eq 1 1\nassign $c 1\nassign $d 1\ntry_end",
        [("$a", 1), ("$b", 1), ("$c", -999), ("$d", 1)],
    );
}

#[test]
fn a_call_is_carried_out_and_nothing_is_passed_over_behind_it() {
    let module = || none().script("side", "assign $b 1").script("fails", "assign $b 1\neq 1 0");
    gives(
        module(),
        "assign $a 0\nthis_or_next|eq 1 1\ncall_script script_side\nassign $a 1",
        [("$a", 1), ("$b", 1)],
    );
    // The next condition counts again.
    for condition in ["eq 1 1", "eq 1 0"] {
        let script = format!(
            "assign $a 0\nthis_or_next|{condition}\ncall_script script_side\neq 1 0\nassign $a 1"
        );
        gives(module(), &script, [("$a", 0), ("$b", 1)]);
    }
    // One that fails is not saved by the condition before.
    for condition in ["eq 1 1", "eq 1 0"] {
        let script =
            format!("assign $a 0\nthis_or_next|{condition}\ncall_script script_fails\nassign $a 1");
        gives(module(), &script, [("$a", 0), ("$b", 1)]);
    }
}

#[test]
fn beginnings_are_no_operations_that_could_be_passed_over() {
    gives(
        none(),
        "this_or_next|eq 1 1\ntry_begin\nassign $a 1\ntry_end\nassign $b 1",
        [("$a", -999), ("$b", 1)],
    );
    gives(
        none(),
        "assign $a 0\nthis_or_next|eq 1 1\ntry_for_range :i 0 3\nval_add $a 1\ntry_end\nassign $b 1",
        [("$a", 2), ("$b", 1)],
    );
}

#[test]
fn passing_over_goes_on_behind_the_end_of_a_script() {
    let module = none().script("holds", "this_or_next|eq 1 1").script("not", "this_or_next|eq 1 0");
    gives(
        module,
        "call_script script_holds\nassign $a 1\nassign $b 1\ntry_begin\ncall_script script_not\nassign $c 1\nelse_try\nassign $c 2\ntry_end",
        [("$a", -999), ("$b", 1), ("$c", 1)],
    );
}

#[test]
fn neg_makes_an_operation_fail_that_cannot_fail() {
    gives(none(), "neg|assign $b 5\nassign $a 1", [("$a", -999), ("$b", 5)]);
}

#[test]
fn a_loop_leaves_its_variable_at_the_last_round() {
    let after = |script: &str, wanted: i64| {
        let script = format!("assign :i -5\n{script}\ntry_end\nassign $a :i");
        gives(none(), &script, [("$a", wanted)]);
    };
    after("try_for_range :i 0 3", 2);
    after("try_for_range_backwards :i 0 3", 0);
    // Without a round it is set all the same.
    after("try_for_range :i 3 3", 3);
    after("try_for_range :i 5 2", 5);
    after("try_for_range_backwards :i 3 3", 2);
    after("try_for_range_backwards :i 5 2", 1);
}

#[test]
fn a_loop_counts_for_itself_and_looks_up_its_end_in_every_round() {
    let rounds = |head: &str, body: &str, wanted: i64| {
        let script = format!("assign $a 0\n{head}\nval_add $a 1\n{body}\ntry_end");
        gives(none(), &script, [("$a", wanted)]);
    };
    rounds("try_for_range :i 0 10", "val_add :i 1", 10);
    rounds("try_for_range_backwards :i 0 10", "val_sub :i 1", 10);
    rounds("assign :n 3\ntry_for_range :i 0 :n", "assign :n 6", 6);
    rounds("assign :n 6\ntry_for_range :i 0 :n", "assign :n 3", 3);
    rounds("assign :n 3\ntry_for_range_backwards :i :n 6", "assign :n 0", 6);
    rounds("assign :n 0\ntry_for_range_backwards :i :n 6", "assign :n 3", 3);
}

#[test]
fn what_fails_in_a_loop_ends_only_the_round() {
    for head in ["try_for_range", "try_for_range_backwards"] {
        let script = format!(
            "assign $a 0\nassign $b 0\n{head} :i 0 4\nval_add $a 1\nneq :i 1\nval_add $b 1\ntry_end\nassign $c 1"
        );
        gives(none(), &script, [("$a", 4), ("$b", 3), ("$c", 1)]);
    }
    // A script that fails does the same.
    let module = none().script("two", "val_add $a 1\neq $a 2\nval_add $b 1");
    gives(
        module,
        "assign $a 0\nassign $b 0\ntry_for_range :i 0 4\ncall_script script_two\nval_add $b 10\ntry_end",
        [("$a", 4), ("$b", 11)],
    );
}

/// WSE2 does so unless its setting `bLocalVariablesZeroInitialization` is switched off.
#[test]
fn local_variables_begin_with_nothing_and_belong_to_one_call() {
    let fill = none().script("fill", "assign :a 1234\nassign :b 1235\nassign $x :a\nassign $x :b");
    gives(fill, "assign $a :u\ncall_script script_fill\nassign $b :w", [("$a", 0), ("$b", 0)]);
    let keep = none().script("keep", "assign $a :v\nassign :v 42");
    gives(keep, "call_script script_keep\ncall_script script_keep", [("$a", 0)]);
    let again = none().script(
        "again",
        "store_script_param_1 :n\ntry_begin\ngt :n 0\nstore_sub :m :n 1\ncall_script script_again :m\ntry_end\nval_mul $a 10\nval_add $a :n",
    );
    gives(again, "assign $a 0\ncall_script script_again 3", [("$a", 123)]);
}

#[test]
fn calls_go_256_deep_and_the_next_one_is_passed_over() {
    let deep = || {
        none().script(
            "deep",
            "store_script_param_1 :most\nval_add $a 1\ntry_begin\nlt $a :most\ncall_script script_deep :most\ntry_end\nval_add $b 1",
        )
    };
    for (asked, went) in [(200, 200), (260, 256), (5000, 256)] {
        let script =
            format!("assign $a 0\nassign $b 0\ncall_script script_deep {asked}\nassign $c 1");
        gives(deep(), &script, [("$a", went), ("$b", went), ("$c", 1)]);
    }
}

#[test]
fn a_parameter_that_was_not_given_leaves_the_variable_alone() {
    let module = none()
        .script("second", "store_script_param $a 2")
        .script("fresh", "store_script_param :x 2\nassign $b :x")
        .script("held", "assign :x 5\nstore_script_param :x 2\nassign $c :x\nassign $d 1");
    gives(
        module,
        "call_script script_second 11 22\ncall_script script_second 33\ncall_script script_fresh 33\ncall_script script_held 33",
        [("$a", 22), ("$b", 0), ("$c", 5), ("$d", 1)],
    );
    // A call within does not touch those of the caller.
    let module = none().script("inner", "store_script_param $x 2").script(
        "outer",
        "call_script script_inner 8 9\nstore_script_param_1 $a\nstore_script_param_2 $b",
    );
    gives(module, "call_script script_outer 11 22", [("$a", 11), ("$b", 22)]);
}

#[test]
fn numbers_have_64_bits_in_every_kind_of_variable() {
    for variable in ["reg10", "$x", ":x"] {
        let script = format!(
            "assign {variable} 2147483647\nval_add {variable} 1\nassign $a {variable}\nassign {variable} 100000\nval_mul {variable} 100000\nassign $b {variable}\nassign {variable} 3000000000\nval_div {variable} 1000\nassign $c {variable}"
        );
        gives(none(), &script, [("$a", 2_147_483_648), ("$b", 10_000_000_000), ("$c", 3_000_000)]);
    }
}

#[test]
fn division_goes_towards_nothing_and_by_nothing_it_gives_forty_millions() {
    for (a, b, quotient, remainder) in [
        (-7, 2, -3, -1),
        (7, -2, -3, 1),
        (-7, 3, -2, -1),
        (7, -3, -2, 1),
        (7, 0, 40_000_000, 5),
        (0, 0, 40_000_000, 5),
        (-1, 0, 40_000_000, 5),
    ] {
        let script = format!(
            "store_div $a {a} {b}\nassign $b {a}\nval_div $b {b}\nassign $c 5\nstore_mod $c {a} {b}\nassign :d {a}\nval_mod :d {b}\nassign $d :d"
        );
        let rest = if b == 0 { a } else { remainder };
        gives(
            none(),
            &script,
            [("$a", quotient), ("$b", quotient), ("$c", remainder), ("$d", rest)],
        );
    }
}

#[test]
fn numbers_with_digits_behind_the_point_are_rounded_to_the_nearest_unit() {
    let of = |multiplier: i64, operation: &str, wanted: i64| {
        let (name, values) = operation.split_once(' ').unwrap();
        let script = format!("set_fixed_point_multiplier {multiplier}\n{name} $a {values}");
        gives(none(), &script, [("$a", wanted)]);
    };
    for (operation, at_100) in [
        ("store_sqrt 2", 14),
        ("store_sqrt 200", 141),
        ("store_sqrt 3", 17),
        ("store_sqrt 5", 22),
        // The angle has digits behind the point as well.
        ("store_sin 30", 1),
        ("store_sin -30", -1),
        ("store_sin 3000", 50),
        ("store_cos 30", 100),
        ("store_pow 2 50", 14),
        ("store_pow 200 50", 141),
        ("store_pow 2 2", 92),
        ("store_pow 300 50", 173),
        ("store_pow 250 100", 250),
    ] {
        of(100, operation, at_100);
    }
    for (operation, at_1000) in [
        ("store_sqrt 2", 45),
        ("store_sqrt 200", 447),
        ("store_sin 30", 1),
        ("store_sin 30000", 500),
        ("store_pow 2 500", 45),
        ("store_pow 2000 500", 1414),
        ("store_pow 2 2", 988),
    ] {
        of(1000, operation, at_1000);
    }
    // From right between two units, the lower one.
    for (multiplier, operation, wanted) in
        [(4, "store_pow 2 12", 0), (4, "store_pow -2 12", -1), (2, "store_pow 1 4", 0)]
    {
        of(multiplier, operation, wanted);
    }
    // The root of a negative number leaves the variable alone.
    gives(none(), "assign $a 5\nstore_sqrt $a -4", [("$a", 5)]);
}

#[test]
fn the_multiplier_is_100_at_first_and_stays_as_it_was_set() {
    let module = none().script("ten", "set_fixed_point_multiplier 10");
    let mut ready = module
        .script(
            "test",
            "init_position pos10\nposition_move_x pos10 100\nposition_get_x $a pos10\ncall_script script_ten\nposition_get_x $b pos10",
        )
        .script("later", "position_get_x $c pos10")
        .machine();
    ready.run("test");
    ready.run("later");
    assert_eq!(["$a", "$b", "$c"].map(|name| ready.global(name)), [100, 10, 10]);
}

#[test]
fn moving_goes_by_hundredths_whatever_the_multiplier_is() {
    gives(
        none(),
        "init_position pos10\nset_fixed_point_multiplier 1000\nposition_move_x pos10 1\nposition_get_x $a pos10\nposition_get_x $b pos50\nposition_set_x pos127 127\nposition_get_x $c pos127",
        [("$a", 10), ("$b", 0), ("$c", 127)],
    );
}

#[test]
fn random_numbers_leave_out_the_upper_end() {
    let range = |low: i64, high: i64, least: i64, most: i64| {
        let script = format!(
            "assign $a 99\nassign $b -99\ntry_for_range :i 0 1000\nstore_random_in_range :v {low} {high}\nval_min $a :v\nval_max $b :v\ntry_end"
        );
        gives(none(), &script, [("$a", least), ("$b", most)]);
    };
    range(0, 3, 0, 2);
    range(5, 5, 5, 5);
    range(5, 2, 5, 5);
}

#[test]
fn registers_for_texts_go_up_to_127() {
    let mut ready = none()
        .script(
            "test",
            "str_store_string s127 \"at_{reg3?A:B}\"\nstr_store_string s1 \"{s127}\"\nstr_store_string s128 \"lost\"\nstr_store_string s2 \"{s128}{s59}\"",
        )
        .machine();
    ready.run("test");
    let strings = &ready.machine.state.strings;
    assert_eq!((&*strings[1], &*strings[2]), ("at_B", "TOKEN EXCEEDS MAX REGISTERS: <s128>"));
}

#[test]
fn slots_hold_what_was_written_and_nothing_goes_wrong_beyond_them() {
    let mut ready = none()
        .script(
            "test",
            "assign :d 5\ntroop_get_slot :d 99999 0\nassign $a :d\ntroop_get_slot $b trp_3 900\ntroop_set_slot trp_3 5000 7\ntroop_get_slot $c trp_3 5000\ntroop_get_slot $d trp_3 4999\ntroop_set_slot trp_3 -1 7\ntroop_get_slot $e trp_3 -1\ntroop_set_slot 99999 0 7\ntroop_get_slot $f 99999 0\ntroop_slot_eq trp_3 5000 7\ntroop_slot_ge trp_3 5000 6\nneg|troop_slot_ge trp_3 5000 8\nassign $g 1",
        )
        .machine();
    ready.machine.state.slots_mut(Kind::Troop).room(10);
    ready.run("test");
    let found = ["$a", "$b", "$c", "$d", "$e", "$f", "$g"].map(|name| ready.global(name));
    assert_eq!(found, [0, 0, 7, 0, 0, 0, 1]);
}

#[test]
fn a_variable_does_not_keep_what_a_number_stands_for() {
    gives(
        none(),
        "assign $a trp_3\nassign $b 3\ntry_begin\neq $a $b\nassign $c 1\ntry_end",
        [("$a", 3), ("$c", 1)],
    );
    // So a text by a variable is one of the module, and by a plain number one of the registers.
    let mut ready = none()
        .script(
            "test",
            "assign :x 5\nstr_store_string s5 \"five\"\nstr_store_string s1 :x\nstr_store_string s2 5",
        )
        .strings(["", "", "", "", "", "of the module"])
        .machine();
    ready.run("test");
    let strings = &ready.machine.state.strings;
    assert_eq!((&*strings[1], &*strings[2]), ("of the module", "five"));
}

/// Two places that are so many thousandths of a metre apart.
fn apart(thousandths: i64) -> String {
    format!(
        "init_position pos10\ninit_position pos11\nset_fixed_point_multiplier 1000\nposition_set_x pos11 {thousandths}\nset_fixed_point_multiplier 100\n"
    )
}

#[test]
fn distances_are_cut_off() {
    for (thousandths, hundredths, metres) in
        [(1231, 123, 1), (1235, 123, 1), (1239, 123, 1), (1700, 170, 1), (2500, 250, 2)]
    {
        let script = apart(thousandths)
            + "get_distance_between_positions $a pos10 pos11\nget_distance_between_positions_in_meters $b pos10 pos11";
        gives(none(), &script, [("$a", hundredths), ("$b", metres)]);
    }
    let script = apart(1239) + "get_sq_distance_between_positions $a pos10 pos11";
    gives(none(), &script, [("$a", 153)]);
}

#[test]
fn from_right_between_two_units_a_place_goes_to_the_lower_one() {
    for (thousandths, tenths) in
        [(1239, 12), (1250, 12), (1251, 13), (-1239, -12), (-1250, -13), (-1251, -13)]
    {
        let script = apart(thousandths) + "set_fixed_point_multiplier 10\nposition_get_x $a pos11";
        gives(none(), &script, [("$a", tenths)]);
    }
}

#[test]
fn turning_goes_against_the_clock_and_is_told_in_whole_degrees() {
    gives(
        none(),
        "init_position pos10\nposition_rotate_z pos10 90\nposition_move_x pos10 100\nposition_get_x $a pos10\nposition_get_y $b pos10",
        [("$a", 0), ("$b", 100)],
    );
    for (turns, wanted) in [
        ("position_rotate_z pos10 30", 30),
        ("position_rotate_z pos10 90", 90),
        ("position_rotate_z pos10 200", 200),
        ("position_rotate_z pos10 -30", 330),
        ("position_rotate_z pos10 30\nposition_rotate_z pos10 45", 75),
        ("position_rotate_z_floating pos10 1250", 12),
    ] {
        let script =
            format!("init_position pos10\n{turns}\nposition_get_rotation_around_z $a pos10");
        gives(none(), &script, [("$a", wanted)]);
    }
}

/// They come from a time when numbers had 32 bits.
#[test]
fn colours_are_numbers_below_nothing() {
    gives(
        none(),
        "assign $a 4294967295\nassign $b 4287579441\nassign $c 4278190079\nstore_add $d 4278190079 1",
        [("$a", -1), ("$b", -7_387_855), ("$c", 4_278_190_079), ("$d", 4_278_190_080)],
    );
}

/// By the description of WSE 1: they leave the loop, or its round, however many `try_begin` there are.
#[test]
fn loops_can_be_left_and_rounds_skipped() {
    let body = |what: &str| {
        format!(
            "assign $a 0\nassign $b 0\ntry_for_range :i 0 5\nval_add $a 1\ntry_begin\ntry_begin\neq :i 2\n{what}\ntry_end\ntry_end\nval_add $b 1\ntry_end\nassign $c :i\ntry_for_range_backwards :j 0 3\nval_add $a 100\ntry_end"
        )
    };
    gives(none(), &body("break_loop"), [("$a", 303), ("$b", 2), ("$c", 2)]);
    gives(none(), &body("continue_loop"), [("$a", 305), ("$b", 4), ("$c", 4)]);
    // Only the innermost loop is meant, and outside of loops nothing.
    gives(
        none(),
        "assign $a 0\nbreak_loop\ncontinue_loop\ntry_for_range :i 0 3\ntry_for_range :j 0 10\nval_add $a 1\neq :j 1\nbreak_loop\ntry_end\ntry_end",
        [("$a", 6)],
    );
}
