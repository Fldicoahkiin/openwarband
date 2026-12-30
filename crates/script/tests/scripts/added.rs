//! Operations that WSE adds for numbers, texts, places, dictionaries and arrays. What they give follows from the
//! source of WSE 4.8.5 and the descriptions of WSE2.

use crate::support::{Module, Ready};
use openwarband_script::Machine;
use std::path::PathBuf;

/// Runs a script after something was done to the machine. Nothing in it may be missing.
#[track_caller]
fn after(script: &str, prepare: impl FnOnce(&mut Machine)) -> Ready {
    let mut ready = Module::default().script("test", script).machine();
    prepare(&mut ready.machine);
    assert!(ready.run("test"), "{:?}\n{script}", ready.machine.stopped());
    let missing: Vec<_> = ready.machine.missing().map(|missing| missing.name()).collect();
    assert!(missing.is_empty(), "{missing:?}");
    ready
}

#[track_caller]
fn gives<const N: usize>(script: &str, wanted: [(&str, i64); N]) {
    let ready = after(script, |_| ());
    let found = wanted.map(|(name, _)| (name, ready.global(name)));
    assert_eq!(found, wanted, "{script}");
}

/// The texts in the registers from s0 on after a script.
#[track_caller]
fn writes<const N: usize>(script: &str, wanted: [&str; N]) {
    let ready = after(script, |_| ());
    assert_eq!(ready.machine.state.strings[..N], wanted, "{script}");
}

/// What scripts have done wrong.
fn mistakes(ready: &Ready) -> Vec<&str> {
    ready.machine.mistakes().map(|mistake| mistake.why.en.as_str()).collect()
}

/// Which of these conditions hold, as digits.
fn hold(conditions: &[&str], wanted: &str, before: &str) {
    let each = |condition: &&str| {
        format!("val_mul $a 10\ntry_begin\n{condition}\nval_add $a 1\ntry_end\n")
    };
    let script =
        format!("{before}\nassign $a 1\n{}", conditions.iter().map(each).collect::<String>());
    gives(&script, [("$a", format!("1{wanted}").parse().unwrap())]);
}

#[test]
fn bits_are_moved_and_turned() {
    gives(
        "store_shr $a -9 1\nstore_lshr $b -9 1\nstore_shl $c 3 4\nstore_xor $d 12 10\nstore_not $e 5\nstore_shr $f -9 64\nstore_lshr $g -9 64\nstore_shl $h 1 64",
        [
            ("$a", -5),
            ("$b", (-9i64 as u64 >> 1) as i64),
            ("$c", 48),
            ("$d", 6),
            ("$e", -6),
            ("$f", -1),
            ("$g", 0),
            ("$h", 0),
        ],
    );
    gives(
        "assign $a 40\nval_shr $a 2\nassign $b 40\nval_lshr $b 3\nassign $c 5\nval_shl $c 1\nassign $d 7\nval_xor $d 2\nassign $e 0\nval_not $e",
        [("$a", 10), ("$b", 5), ("$c", 10), ("$d", 5), ("$e", -1)],
    );
}

#[test]
fn registers_are_reached_by_their_number() {
    let ready = after(
        "register_set 5 77\nassign $n 5\nregister_get $a $n\nassign $b 3\nregister_get $b 128\nregister_set -1 4",
        |_| (),
    );
    assert_eq!(["$a", "$b"].map(|name| ready.global(name)), [77, 3]);
    assert_eq!(mistakes(&ready), ["there is no register reg128", "there is no register reg-1"]);
}

#[test]
fn a_range_of_registers_is_shuffled_and_the_others_stay() {
    let ready = after("shuffle_range 10 20", |machine| {
        machine.state.registers.iter_mut().zip(0..).for_each(|(register, at)| *register = at);
    });
    let registers = &ready.machine.state.registers;
    let mut inside = registers[10..20].to_vec();
    assert_ne!(inside, (10..20).collect::<Vec<i64>>());
    inside.sort_unstable();
    assert_eq!(inside, (10..20).collect::<Vec<i64>>());
    assert!(registers.iter().zip(0..).all(|(n, at)| (10..20).contains(&at) || *n == at));
}

#[test]
fn scripts_return_several_values() {
    let mut ready = Module::default()
        .script("three", "return_values 7 8 9")
        .script("test", "call_script script_three\nstore_num_return_values $n\nstore_return_value $a\nstore_return_value $b 3\nassign $c 5\nstore_return_value $c 4\nstore_wse_version $v 2")
        .machine();
    assert!(ready.run("test"));
    assert_eq!(["$n", "$a", "$b", "$c", "$v"].map(|name| ready.global(name)), [3, 7, 9, 5, 5]);
    assert_eq!(mistakes(&ready), ["the last script has returned 3 values, and no number 4"]);
}

#[test]
fn positions_are_measured_and_turned() {
    // Three to the right, four ahead and twelve up from the first one.
    let two = "init_position pos1\nposition_set_x pos1 100\ncopy_position pos2 pos1\nposition_set_x pos2 400\nposition_set_y pos2 400\nposition_set_z pos2 1200\n";
    gives(
        &format!(
            "{two}position_get_vector_to_position $a pos3 pos1 pos2\nposition_move_y pos3 1300\nget_distance_between_positions $b pos3 pos2\nposition_get_x $c pos3\nget_sq_distance_between_position_heights $d pos1 pos2"
        ),
        [("$a", 1300), ("$b", 0), ("$c", 400), ("$d", 14400)],
    );
    gives(
        "init_position pos1\nposition_set_x pos1 300\nposition_set_y pos1 400\nposition_get_length $a pos1\nposition_normalize_origin $b pos1\nposition_get_x $c pos1\nposition_get_y $d pos1\ninit_position pos2\nposition_set_y pos2 200\nget_dot_product_of_positions $e pos1 pos2\nget_cross_product_of_positions pos3 pos1 pos2\nposition_get_z $f pos3",
        [("$a", 500), ("$b", 500), ("$c", 60), ("$d", 80), ("$e", 160), ("$f", 120)],
    );
    gives(
        "init_position pos1\nposition_rotate_z pos1 170\ninit_position pos2\nposition_rotate_z pos2 -160\nget_angle_between_positions $a pos1 pos2\nget_angle_between_positions $b pos2 pos1\ninit_position pos3\nposition_rotate_x pos3 -30\nposition_get_rotation_around_x $c pos3\ninit_position pos4\nposition_rotate_y pos4 45\nposition_get_rotation_around_y $d pos4",
        [("$a", 3000), ("$b", -3000), ("$c", 330), ("$d", 45)],
    );
    gives(
        "init_position pos1\nposition_get_scale_x $a pos1\nposition_set_scale_x pos1 250\nposition_set_scale_x pos1 150\nposition_get_scale_x $b pos1\nposition_set_scale_z pos1 0\nposition_set_scale_z pos1 80\nposition_get_scale_z $c pos1\nposition_get_scale_y $d pos1",
        [("$a", 100), ("$b", 150), ("$c", 80), ("$d", 100)],
    );
}

#[test]
fn texts_are_compared_and_searched() {
    hold(
        &[
            "str_equals \"Abc\" \"abc\"",
            "str_equals \"Abc\" \"aBC\" 1",
            "str_contains \"Praven\" \"rav\"",
            "str_contains \"Praven\" \"RAV\"",
            "str_starts_with \"Praven\" \"pra\" 1",
            "str_ends_with \"Praven\" \"en\"",
            "str_ends_with \"en\" \"Praven\"",
        ],
        "0110110",
        "",
    );
    hold(
        &[
            "str_is_alpha \"abc\"",
            "str_is_alpha \"ab1\"",
            "str_is_alpha \"ab1\" 1",
            "str_is_digit \"ab1\" 2",
            "str_is_whitespace \"a b\" 1",
            "str_is_digit \"12\" 2",
            "str_is_integer \" -42 \"",
            "str_is_integer \"4.2\"",
        ],
        "10111010",
        "",
    );
    gives(
        "str_length $a \"abcabc\"\nstr_index_of $b \"abcabc\" \"c\"\nstr_index_of $c \"abcabc\" \"c\" 3\nstr_index_of $d \"abcabc\" \"c\" 3 4\nstr_last_index_of $e \"abcabc\" \"bc\"\nstr_last_index_of $f \"abcabc\" \"bc\" 0 3\nstr_index_of $g \"abc\" \"x\"\nstr_get_char $h \"abc\" 1",
        [("$a", 6), ("$b", 2), ("$c", 5), ("$d", -1), ("$e", 4), ("$f", 1), ("$g", -1), ("$h", 98)],
    );
    gives(
        "str_to_num $a \" -12.75 men\"\nstr_to_num $b \"-12.75\" 1\nstr_to_num $c \"men\"\nstr_to_num $d \"1.5e3\"\nstr_compare $e \"a\" \"b\"\nstr_compare $f \"b\" \"B\"\nstr_compare $g \"b\" \"B\" 1",
        [("$a", -12), ("$b", -1275), ("$c", 0), ("$d", 1500), ("$e", -1), ("$f", 1), ("$g", 0)],
    );
}

#[test]
fn letters_are_counted_and_not_bytes() {
    let ready = after(
        "str_length $a s9\nstr_index_of $b s9 s8\nstr_store_substring s0 s9 1 2\nstr_store_reverse s1 s9\nstr_get_char $c s9 0",
        |machine| {
            machine.state.strings[9] = "骑马与砍杀".into();
            machine.state.strings[8] = "砍".into();
        },
    );
    assert_eq!(["$a", "$b", "$c"].map(|name| ready.global(name)), [5, 3, '骑' as i64]);
    assert_eq!(ready.machine.state.strings[..2], ["马与", "杀砍与马骑"]);
}

#[test]
fn texts_are_taken_apart_and_put_together() {
    let ready = after(
        "str_split $a 0 \"a,,b,c\" \",\"\nstr_split $b 10 \"a,,b,c\" \",\" 1\nstr_split $c 20 \"a,,b,c\" \",\" 0 2\nstr_split $d 126 \"a b c d\" \" \"\nstr_split $e 30 \"abc\" \"\"",
        |_| (),
    );
    let strings = &ready.machine.state.strings;
    assert_eq!(["$a", "$b", "$c", "$d", "$e"].map(|name| ready.global(name)), [4, 3, 2, 2, 0]);
    assert_eq!(strings[..4], ["a", "", "b", "c"]);
    assert_eq!(strings[10..14], ["a", "b", "c", ""]);
    assert_eq!(strings[20..23], ["a", "", ""]);
    assert_eq!(strings[126..], ["a", "b"]);
    assert_eq!(mistakes(&ready).len(), 1);
    writes(
        "str_store_string s5 \"x\"\nstr_store_string s6 \"y\"\nstr_store_string s7 \"z\"\nstr_store_join s0 5 3 \", \"\nstr_store_join s1 5 2\nstr_store_lower s2 \"AbC\"\nstr_store_upper s3 \"AbC\"",
        ["x, y, z", "xy", "abc", "ABC"],
    );
    writes(
        "str_store_trim s0 \"  a \"\nstr_store_trim s1 \"  a \" 1\nstr_store_trim s2 \"  a \" 2\nstr_store_replace s3 \"aXbXc\" \"X\" \"--\"\nstr_store_substring s4 \"Praven\" 2\nstr_store_md5 s5 \"abc\"\nstr_store_replace_spaces_with_underscores s6 \"a b c\"\nstr_store_replace_underscores_with_spaces s7 \"a_b\"",
        ["a", "a ", "  a", "a--b--c", "aven", "900150983cd24fb0d6963f7d28e17f72", "a_b_c", "a b"],
    );
    let sorted =
        "str_store_string s0 \"b\"\nstr_store_string s1 \"C\"\nstr_store_string s2 \"a\"\n";
    writes(&format!("{sorted}str_sort 0 3"), ["C", "a", "b"]);
    writes(&format!("{sorted}str_sort 0 3 1"), ["a", "b", "C"]);
    writes(&format!("{sorted}str_sort 0 3 1 1"), ["C", "b", "a"]);
    let ready = after("str_sanitize s0\nstr_decode_url s1 s2", |machine| {
        machine.state.strings[0] = "{s1}<b>x".into();
        machine.state.strings[2] = "a%20b%zz+%E7%A0%8D".into();
    });
    assert_eq!(ready.machine.state.strings[..2], ["s1bx", "a b%zz+砍"]);
}

#[test]
fn regular_expressions_search_and_replace() {
    hold(
        &[
            "str_regex_match \"gold 120\" \"gold [0-9]+\"",
            "str_regex_match \"gold 120!\" \"gold [0-9]+\"",
            "str_regex_match \"ab\" \"a|ab\"",
            "str_regex_search \"gold 120!\" \"[0-9]+\"",
            "str_regex_search \"aa\" \"(a)\\1\"",
            "str_regex_search \"ab\" \"(a)\\1\"",
        ],
        "101110",
        "",
    );
    let ready = after(
        "str_regex_get_matches $a 0 \"a1 b22 c333\" \"[0-9]+\"\nstr_regex_get_matches $b 10 \"a1 b22 c333\" \"[0-9]+\" 2\nstr_store_regex_replace s5 \"Harlaus of Praven\" \"(\\w+) of (\\w+)\" \"$2: $1 ($&) $$ $3\"\ntry_begin\nstr_regex_search \"a\" \"(\"\ntry_end",
        |_| (),
    );
    let strings = &ready.machine.state.strings;
    assert_eq!(["$a", "$b"].map(|name| ready.global(name)), [3, 2]);
    assert_eq!(strings[..3], ["1", "22", "333"]);
    assert!(mistakes(&ready)[0].starts_with("this regular expression makes no sense"));
    assert_eq!(strings[5], "Praven: Harlaus (Harlaus of Praven) $ $3");
}

#[test]
fn searching_and_replacing_come_to_an_end() {
    let ready = after("try_begin\nstr_regex_search s0 \"(a|aa)+\\1$\"\ntry_end", |machine| {
        machine.state.strings[0] = "a".repeat(5000) + "b";
    });
    assert_eq!(mistakes(&ready), ["this regular expression takes too long for this text"]);
    let ready = after("str_store_replace s0 s0 \"a\" s0", |machine| {
        machine.state.strings[0] = "a".repeat(1 << 20);
    });
    assert_eq!(ready.machine.state.strings[0].len(), 1 << 20);
}

#[test]
fn numbers_with_digits_behind_the_point_have_registers() {
    gives(
        "fld 1 250\nfld 2 -50\nfadd 3 1 2\nfst $a 3\nfmul 4 1 2\nfst $b 4\nfdiv 5 1 2\nfst $c 5\nfmin 6 1 2\nfst $d 6\nfmax 7 1 2\nfst $e 7\nfld 8 900\nfsqrt 9 8\nfst $f 9\nfclamp 10 8 1 2\nfst $g 10",
        [
            ("$a", 200),
            ("$b", -125),
            ("$c", -500),
            ("$d", -50),
            ("$e", 250),
            ("$f", 300),
            ("$g", 250),
        ],
    );
    gives(
        "fld_str 1 \"1000\"\nflog 2 1\nfst $a 2\nfld_str 3 \"8\"\nflog 4 3 2\nfst $b 4\nfln 5 3\nfst $c 5\nfatan2 6 3 1\nfst $d 6\nfld 7 -250\nfceil 8 7\nfst $e 8\nffloor 9 7\nfst $f 9\nfabs 10 7\nfst $g 10",
        [("$a", 300), ("$b", 300), ("$c", 208), ("$d", 1), ("$e", -200), ("$f", -300), ("$g", 250)],
    );
    hold(
        &["feq 1 2", "fgt 1 2", "flt 1 2", "fge 1 1", "fle 2 1", "feq 1 1"],
        "010111",
        "fld 1 250\nfld 2 100",
    );
    let ready = after(
        "init_position pos1\nposition_set_y pos1 325\nfld_pos_y 1 pos1\nstr_store_float s0 1\nstr_store_float s1 1 1\nfld 2 0\nfdiv 3 1 2\nfst $a 3\nstr_store_float s2 3\nfld 128 5",
        |_| (),
    );
    assert_eq!(ready.machine.state.strings[..3], ["3.25000", "3.2", "inf"]);
    assert_eq!(mistakes(&ready), ["there is no register fp128"]);
}

#[test]
fn formulas_are_worked_out() {
    for (formula, wanted) in [
        ("fp0 = 1 + 2 * 3", 7.0),
        ("fp0 = -2 ^ 2", -4.0),
        ("fp0 = 2 ^ 3 ^ 2", 512.0),
        ("fp0 = 2 * -3 + 1", -5.0),
        ("fp0 = (1 + 2) * 3 - 4 / 8", 8.5),
        ("fp0 = 3 > 2 && 1 == 2 || 5 != 5", 0.0),
        ("fp0 = fp1 > 1 ? 10 : 20", 10.0),
        ("fp0 = max(1, fp1, 2) + min(4, 3) + avg(1, 3)", 7.5),
        ("fp0 = clamp(5, 3, 1)", 3.0),
        ("fp0 = sin(_pi / 2) + rint(1.5) + sign(-3)", 2.0),
        ("fp0 = fp2 = 1.5e1", 15.0),
        ("fp2 = 4, fp0 = fp2 * 2", 8.0),
        ("fp0 = pos1x + pos1fy", 3.0),
        ("1 > 2 ? fp0 = 5 : fp0 = 6", 6.0),
    ] {
        let ready = after("feval s1", |machine| {
            machine.state.strings[1] = formula.into();
            machine.state.floats[1] = 2.5;
            machine.state.positions[1].place[0] = 2.0;
        });
        assert_eq!(ready.machine.state.floats[0], wanted, "{formula}: {:?}", mistakes(&ready));
    }
    let ready = after("feval \"pos3z = 1.25\"\nposition_get_z $a pos3", |_| ());
    assert_eq!(ready.global("$a"), 125);
    for (formula, why) in [
        ("fp0 = 1 +", "lacks a value at letter 10"),
        ("fp0 = (1", "is not closed"),
        ("fp0 = foo(1)", "no function `foo` with 1 values"),
        ("fp0 = fp200", "no value `fp200`"),
        ("fp0 = 1 2", "cannot go on with `2`, at letter 9"),
        (&*format!("fp0 = {}1", "(".repeat(500)), "more than 64 brackets"),
    ] {
        let ready = after("feval s1", |machine| machine.state.strings[1] = formula.into());
        assert!(mistakes(&ready)[0].contains(why), "{formula}: {:?}", mistakes(&ready));
    }
}

#[test]
fn dictionaries_keep_texts_numbers_and_positions() {
    let ready = after(
        "dict_create $d\ndict_set_str $d \"name\" \"Ymira\"\ndict_set_int $d \"gold\" -350\ndict_set_str $d \"hex\" \"0x1F rest\"\ndict_get_str s0 $d \"name\"\ndict_get_str s1 $d \"none\" \"nobody\"\ndict_get_int $a $d \"gold\"\ndict_get_int $b $d \"hex\"\ndict_get_int $c $d \"none\" 7\ndict_get_size $e $d\ndict_get_key_by_iterator s2 $d 1\ndict_erase $d \"gold\"\ndict_get_size $f $d\ninit_position pos1\nposition_rotate_z pos1 90\nposition_set_x pos1 1234\ndict_set_pos $d \"at\" pos1\ndict_get_pos pos2 $d \"at\"\nposition_get_x $g pos2\nposition_get_rotation_around_z $h pos2\ndict_get_pos pos3 $d \"none\" pos2\nposition_get_x $i pos3",
        |_| (),
    );
    let numbers = ["$a", "$b", "$c", "$e", "$f", "$g", "$h", "$i"].map(|name| ready.global(name));
    assert_eq!(numbers, [-350, 31, 7, 3, 2, 1234, 90, 1234]);
    assert_eq!(ready.machine.state.strings[..3], ["Ymira", "nobody", "hex"]);
    hold(
        &["dict_is_empty $d", "dict_has_key $d \"a\"", "dict_has_key $d \"b\"", "dict_is_empty 5"],
        "0100",
        "dict_create $d\ndict_set_int $d \"a\" 1",
    );
    let ready =
        after("dict_create $d\ndict_free $d\ndict_set_int $d \"a\" 1\ndict_get_size $a 99", |_| ());
    assert_eq!(mistakes(&ready), ["15 is no dictionary", "99 is no dictionary"]);
}

#[test]
fn a_loop_goes_through_the_keys_of_a_dictionary() {
    let begin = "dict_create $d\ndict_set_int $d \"c\" 3\ndict_set_int $d \"a\" 1\ndict_set_int $d \"b\" 2\nstr_clear s0\nassign $n 0\n";
    let ready = after(
        &format!(
            "{begin}try_for_dict_keys s5 $d\nstr_store_string s0 \"{{s0}}{{s5}}\"\ndict_get_int :v $d s5\nval_add $n :v\ntry_end"
        ),
        |_| (),
    );
    assert_eq!((&*ready.machine.state.strings[0], ready.global("$n")), ("abc", 6));
    // Loops within each other, one that is left early, and keys that go meanwhile.
    let ready = after(
        &format!(
            "{begin}try_for_dict_keys s5 $d\ntry_for_dict_keys s6 $d\nstr_store_string s0 \"{{s0}}{{s6}}\"\nstr_equals s6 s5\nbreak_loop\ntry_end\nstr_store_string s0 \"{{s0}}.\"\ntry_end\ntry_for_dict_keys s7 $d\ndict_erase $d s7\nval_add $n 1\ntry_end\ndict_get_size $m $d\ntry_for_dict_keys s7 $d\nval_add $n 100\ntry_end"
        ),
        |_| (),
    );
    assert_eq!(ready.machine.state.strings[0], "a.ab.abc.");
    assert_eq!(["$n", "$m"].map(|name| ready.global(name)), [3, 0]);
}

/// A folder for the files of scripts. It goes away with this.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let name = format!("openwarband-storage-{}-{name}", std::process::id());
        Self(std::env::temp_dir().join(name))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn dictionaries_go_into_files_and_come_back() {
    let folder = Folder::new("dictionaries");
    let into = |machine: &mut Machine| machine.storage = Some(folder.0.clone());
    after(
        "dict_create $d\ndict_set_str $d \"a\" \"1\"\ndict_set_str $d \"b c\" \"two = 2\"\ndict_save $d \"one\"\ndict_save $d \"one\" 1\ndict_save_json $d \"..one\"",
        into,
    );
    let file = std::fs::read(folder.0.join("one.wsedict")).unwrap();
    let wanted = b"DESW\x02\0\0\0\x02\0\0\0\x01\0\0\0\x01\0\0\0a1\x03\0\0\0\x07\0\0\0b ctwo = 2";
    assert_eq!(file, wanted);
    let load = |how: &str| {
        format!(
            "dict_create $d\ndict_set_str $d \"a\" \"old\"\ndict_set_str $d \"z\" \"last\"\n{how}\nstr_clear s0\ntry_for_dict_keys s1 $d\ndict_get_str s2 $d s1\nstr_store_string s0 \"{{s0}}{{s1}}={{s2}};\"\ntry_end"
        )
    };
    for (how, wanted) in [
        ("dict_load_file $d \"one\"", "a=1;b c=two = 2;"),
        ("dict_load_file $d \"one\" 1", "a=1;b c=two = 2;z=last;"),
        ("dict_load_file $d \"one\" 2", "a=old;b c=two = 2;z=last;"),
        ("dict_load_file $d \"one\" 0 1", "a=1;b c=two = 2;"),
        ("dict_load_file_json $d \"one\"", "a=1;b c=two = 2;"),
        ("dict_load_file $d \"none\"", ""),
        ("dict_create $e\ndict_set_int $e \"q\" 5\ndict_load_dict $d $e 1", "a=old;q=5;z=last;"),
        ("dict_delete_file \"one\"\ndict_load_file $d \"one\"", ""),
    ] {
        assert_eq!(after(&load(how), into).machine.state.strings[0], wanted, "{how}");
    }
    let ready = after(
        "dict_create $d\ndict_save $d \"../one\"\ndict_save $d \"C:one\"\ndict_save $d \" . \"",
        into,
    );
    assert_eq!(mistakes(&ready).len(), 3, "{:?}", mistakes(&ready));
    let ready = after("dict_create $d\ndict_save $d \"one\"", |_| ());
    assert_eq!(mistakes(&ready), ["there is no folder for files here"]);
}

#[test]
fn dictionaries_travel_as_json_in_an_address() {
    let ready = after(
        "dict_create $d\ndict_set_str $d \"a b\" \"1&2\"\ndict_to_url_encoded_json s0 $d\ndict_from_url_encoded_json $d s9\ndict_get_str s1 $d \"x\"\ndict_get_int $a $d \"n\"\ndict_get_size $b $d",
        |machine| {
            machine.state.strings[9] = "%7B%22x%22:%22a+b%22,%22n%22:12,%22l%22:[1]%7D".into()
        },
    );
    let strings = &ready.machine.state.strings;
    assert_eq!(strings[0], "%7B%22a%20b%22%3A%221%262%22%7D%0A");
    assert_eq!(strings[1], "a b");
    assert_eq!(["$a", "$b"].map(|name| ready.global(name)), [12, 2]);
}

#[test]
fn arrays_have_dimensions() {
    gives(
        "array_create $x 0 2 3\narray_set_val $x 7 1 2\narray_get_val $a $x 1 2\narray_get_val $b $x 0 2\narray_get_dim_size $c $x 1\narray_get_dim_size $d $x 2\narray_get_dim_count $e $x\narray_get_type_id $f $x\narray_set_val_all $x 4\narray_get_val $g $x 0 0",
        [("$a", 7), ("$b", 0), ("$c", 3), ("$d", -1), ("$e", 2), ("$f", 0), ("$g", 4)],
    );
    // Rows are added and taken off as arrays of their own.
    gives(
        "array_create $x 0 0 2\narray_create $row 0 2\narray_set_val $row 5 0\narray_set_val $row 6 1\narray_push $x $row\narray_set_val $row 8 1\narray_push $x $row\narray_get_dim_size $a $x 0\narray_get_val $b $x 0 1\narray_pop $last $x\narray_get_val $c $last 1\narray_get_dim_size $d $x 0\narray_get_dim_count $e $last",
        [("$a", 2), ("$b", 6), ("$c", 8), ("$d", 1), ("$e", 1)],
    );
    // Whatever still has a place stays where it was.
    let grid = "array_create $x 0 2 2\narray_set_val $x 1 0 0\narray_set_val $x 2 0 1\narray_set_val $x 3 1 0\narray_set_val $x 4 1 1\n";
    gives(
        &format!(
            "{grid}array_resize_dim $x 1 3\narray_get_val $a $x 1 1\narray_get_val $b $x 0 2\narray_resize_dim $x 0 3\narray_get_val $c $x 1 0\narray_get_val $d $x 2 2\narray_resize_dim $x 1 1\narray_get_val $e $x 1 0"
        ),
        [("$a", 4), ("$b", 0), ("$c", 3), ("$d", 0), ("$e", 3)],
    );
}

#[test]
fn arrays_hold_texts_and_positions_as_well() {
    let ready = after(
        "array_create $x 1 0\narray_push $x \"b\"\narray_push $x \"a\"\narray_copy $y $x\narray_pop s0 $x\narray_get_val s1 $x 0\narray_get_dim_size $a $y 0\narray_create $p 2 1\ninit_position pos1\nposition_set_z pos1 55\narray_set_val $p pos1 0\narray_push $p pos1\narray_pop pos2 $p\nposition_get_z $b pos2",
        |_| (),
    );
    assert_eq!(ready.machine.state.strings[..2], ["a", "b"]);
    assert_eq!(["$a", "$b"].map(|name| ready.global(name)), [2, 55]);
    hold(
        &[
            "array_eq $x 5 0",
            "array_neq $x 5 0",
            "array_gt $x 4 0",
            "array_ge $x 6 0",
            "array_lt $x 6 0",
            "array_le $x 5 0",
            "array_eq $x 5 1",
            "array_neq $x 5 1",
        ],
        "10101100",
        "array_create $x 0 1\narray_set_val $x 5 0",
    );
    hold(
        &[
            "array_eq $x \"b\" 0",
            "array_lt $x \"c\" 0",
            "array_eq $p pos1 0",
            "array_neq $p pos2 0",
            "array_gt $p pos2 0",
        ],
        "11110",
        "array_create $x 1 1\narray_set_val $x \"b\" 0\ninit_position pos1\nposition_move_x pos1 5\ninit_position pos2\narray_create $p 2 1\narray_set_val $p pos1 0",
    );
}

#[test]
fn arrays_are_sorted() {
    let numbers = "array_create $x 0 0\narray_push $x 3\narray_push $x 1\narray_push $x 2\n";
    let read = "\nassign $a 0\ntry_for_range :i 0 3\narray_get_val :v $x :i\nval_mul $a 10\nval_add $a :v\ntry_end";
    gives(&format!("{numbers}array_sort $x 0{read}"), [("$a", 123)]);
    gives(&format!("{numbers}array_sort $x 1{read}"), [("$a", 321)]);
    let ready = after(
        "array_create $x 1 0\narray_push $x \"b\"\narray_push $x \"C\"\narray_push $x \"a\"\narray_copy $y $x\narray_sort $x 0\narray_sort $y 3\narray_get_val s0 $x 0\narray_get_val s1 $x 2\narray_get_val s2 $y 0\narray_get_val s3 $y 2\narray_sort $x 4",
        |_| (),
    );
    assert_eq!(ready.machine.state.strings[..4], ["C", "b", "C", "a"]);
    assert_eq!(mistakes(&ready), ["an array of this kind cannot be sorted by mode 4"]);
    // By how far they are from 5, and only the second column.
    let mut ready = Module::default()
        .script("nearer", "store_sub :a reg0 5\nval_abs :a\nstore_sub :b reg1 5\nval_abs :b\nassign :first 0\ntry_begin\nle :a :b\nassign :first 1\ntry_end\nreturn_values :first")
        .script("test", "array_create $x 0 4 2\ntry_for_range :i 0 4\nstore_mul :v :i 3\narray_set_val $x :v :i 1\narray_set_val $x :i :i 0\ntry_end\narray_sort_custom $x script_nearer 1\nassign $a 0\ntry_for_range :i 0 4\narray_get_val :v $x :i 1\nval_mul $a 10\nval_add $a :v\narray_get_val :v $x :i 0\nval_mul $a 10\nval_add $a :v\ntry_end")
        .machine();
    assert!(ready.run("test"));
    // 0, 3, 6 and 9 come as 6, 3, 9 and 0. The first column is as it was.
    assert_eq!(ready.global("$a"), 6031_9203);
}

#[test]
fn a_script_for_sorting_that_never_ends_is_stopped() {
    let mut ready = Module::default()
        .script("never", "try_for_range :i 0 100000000\nassign :j 0\ntry_end\nreturn_values 1")
        .script("test", "array_create $x 0 100\narray_sort_custom $x script_never")
        .machine();
    ready.machine.most = 100_000;
    assert!(!ready.run("test") || ready.machine.count() < 1_000_000);
    assert!(ready.machine.count() < 1_000_000);
}

#[test]
fn arrays_go_into_files_and_come_back() {
    let folder = Folder::new("arrays");
    let into = |machine: &mut Machine| machine.storage = Some(folder.0.clone());
    after(
        "array_create $x 0 2\narray_set_val $x -2 1\narray_save_file $x \"n\"\narray_create $y 1 1\narray_set_val $y \"xyz\" 0\narray_save_file $y \"t\"\narray_create $p 2 1\ninit_position pos1\nposition_rotate_z pos1 90\nposition_set_y pos1 150\narray_set_val $p pos1 0\narray_save_file $p \"p\"",
        into,
    );
    let file = std::fs::read(folder.0.join("n.wsearray")).unwrap();
    let numbers = file.as_chunks().0.iter().map(|bytes| i32::from_le_bytes(*bytes));
    assert_eq!(numbers.collect::<Vec<_>>(), [0x5753_4541, 1, 0, 1, 2, 4, 0, 4, -2]);
    let ready = after(
        "array_load_file $x \"n\"\narray_get_val $a $x 1\narray_load_file $y \"t\"\narray_get_val s0 $y 0\narray_load_file $p \"p\"\narray_get_val pos2 $p 0\nposition_get_y $b pos2\nposition_get_rotation_around_z $c pos2\narray_delete_file \"n\"\narray_load_file $z \"n\"",
        into,
    );
    assert_eq!(["$a", "$b", "$c"].map(|name| ready.global(name)), [-2, 150, 90]);
    assert_eq!(ready.machine.state.strings[0], "xyz");
    assert_eq!(mistakes(&ready), ["there is no file n.wsearray with an array"]);
    // A file that asks for more than it has.
    let mut large = file.clone();
    large[16..20].copy_from_slice(&i32::MAX.to_le_bytes());
    std::fs::write(folder.0.join("large.wsearray"), large).unwrap();
    let ready = after("array_load_file $x \"large\"", into);
    assert_eq!(mistakes(&ready).len(), 1);
}

#[test]
fn arrays_and_dictionaries_have_a_limit_together() {
    for script in [
        "try_for_range :i 0 100000000\narray_create :x 0 1000000\ntry_end",
        "array_create $x 1 1000\nstr_store_string s0 \"0123456789\"\ntry_for_range :i 0 20\nstr_store_string s0 \"{s0}{s0}\"\ntry_end\narray_set_val_all $x s0",
        "array_create $x 0 1000000\ntry_for_range :i 0 100\narray_create :y 0 0 1000000\ntry_for_range :j 0 100\narray_push :y $x\ntry_end\ntry_end",
        "dict_create $d\nstr_store_string s0 \"0123456789\"\ntry_for_range :i 0 16\nstr_store_string s0 \"{s0}{s0}\"\ntry_end\ntry_for_range :i 0 100000000\nassign reg0 :i\nstr_store_string s1 \"{reg0}\"\ndict_set_str $d s1 s0\ntry_end",
    ] {
        let mut ready = Module::default().script("test", script).machine();
        assert!(!ready.run("test"), "{script}");
        let why = &ready.machine.stopped().unwrap().why.en;
        assert!(why.ends_with("more than 256 MB"), "{script}: {why}");
    }
}

#[test]
fn dictionaries_and_arrays_are_part_of_a_saved_game() {
    let script = "dict_create $d\ndict_set_int $d \"a\" 1\narray_create $x 1 1 2\narray_set_val $x \"b\" 0 1\ndict_create $e\ndict_free $d\nfld 1 0\nfdiv 2 1 1\nfld 3 125\nreturn_values 4 5";
    let ready = after(script, |_| ());
    let mut other = Module::default().script("test", script).machine().machine;
    other.load(&ready.machine.save()).unwrap();
    // One that is no number is not equal to itself.
    assert!(other.state.floats[2].is_nan());
    let (mut one, mut two) = (other.state.clone(), ready.machine.state.clone());
    (one.floats[2], two.floats[2]) = (0.0, 0.0);
    assert_eq!(one, two);
    // A file in which something does not fit together does no harm.
    let mut file: serde_json::Value = serde_json::from_slice(&ready.machine.save()).unwrap();
    let list = file.pointer_mut("/state/objects/list").unwrap().as_array_mut().unwrap();
    for object in list.iter_mut().filter(|object| object.get("Texts").is_some()) {
        object["Texts"]["sizes"] = serde_json::json!([1000, 1000]);
    }
    file["state"]["objects"]["free"] = serde_json::json!([3, 3, 99, 14]);
    other.load(file.to_string().as_bytes()).unwrap();
    let count = other.state.objects.count();
    for _ in 0..40 {
        let zero = openwarband_script::Handed::Number(0);
        other.call("dict_create", &[zero]).unwrap();
    }
    assert_eq!(other.state.objects.count(), count + 40);
}

#[test]
fn what_the_module_calls_things_is_told() {
    let module = Module::default()
        .file("game_variables.txt", |_| "base_companion_limit = 20\n".into())
        .file("module.ini", |_| "module_name = Small\n".into())
        .script("test", "str_store_item_id s0 itm_7\nstr_store_item_mesh_name s1 itm_7\nstr_store_skill_name s2 3\nstr_store_skill_desc s3 3\nstr_store_module_setting s4 \"module name\"\nstr_store_game_variable s5 \"base companion limit\"\nstr_store_item_id s6 itm_99\noptions_get_cheat_mode $a\noptions_set_cheat_mode 1\noptions_get_cheat_mode $b\noptions_get_verbose_casualties $c\noptions_get_realistic_headshots $d");
    let (mut machine, global) = crate::campaign::open("called", module);
    let part = machine.program().named("test").unwrap();
    assert!(machine.run(part, &[]));
    assert_eq!(
        machine.state.strings[..6],
        ["itm_sword", "sword", "Some", "About it.", "Small", "20"]
    );
    assert_eq!(machine.mistakes().count(), 1);
    assert_eq!(["$a", "$b", "$c", "$d"].map(|name| global(&machine, name)), [0, 1, 0, 0]);
}

#[test]
fn one_operation_cannot_take_all_memory() {
    // Among them sizes whose product, or whose product with the size of an element, is too large to be counted.
    for script in [
        "array_create $x 1 1000\narray_resize_dim $x 0 1000000000000",
        "array_create $x 0 1 100000\narray_resize_dim $x 0 100000",
        "array_create $x 0 4294967296 4294967296",
        "assign $n 1\nval_shl $n 60\narray_create $x 0 $n",
        "assign $n 1\nval_shl $n 61\nval_add $n 1\narray_create $x 0 $n",
        "array_create $x 2 100000 100000",
    ] {
        let mut ready = Module::default().script("test", script).machine();
        assert!(!ready.run("test"), "{script}");
        let why = &ready.machine.stopped().unwrap().why.en;
        assert_eq!(why, "one operation asks for more than 256 MB", "{script}");
    }
}

#[test]
fn whatever_is_made_takes_time() {
    // What each of these makes is thrown away again, so only time can end it.
    let long = "str_store_string s0 \"0123456789abcdef\"\ntry_for_range :i 0 16\nstr_store_string s0 \"{s0}{s0}\"\ntry_end\n";
    for (name, before, body) in [
        ("made", "", "array_create :x 0 1000 1000\narray_free :x"),
        (
            "resized",
            "array_create $x 0 1 100000\n",
            "array_resize_dim $x 0 10\narray_resize_dim $x 0 1",
        ),
        ("copied", "array_create $x 0 1000000\n", "array_copy :y $x\narray_free :y"),
        ("sorted", "array_create $x 0 1000000\n", "array_sort $x 0"),
        ("filled", "array_create $x 0 1000000\n", "array_set_val_all $x 1"),
        ("joined", long, "str_store_join s1 0 1 \"x\""),
        ("replaced", long, "str_store_replace s1 s0 \"a\" \"bb\""),
        ("turned", long, "str_store_reverse s1 s0"),
    ] {
        let script = format!("{before}try_for_range :i 0 100000000\n{body}\ntry_end");
        let mut ready = Module::default().script("test", &script).machine();
        ready.machine.most = 5_000_000;
        assert!(!ready.run("test"), "{name}");
        // Sixty-four bytes take as long as an operation.
        assert!(ready.machine.count() < 8_000_000, "{name}: {}", ready.machine.count());
    }
}

#[test]
fn what_is_found_can_be_repeated_only_so_often() {
    let ready = after("str_store_regex_replace s1 s0 \"(.*)\" s2", |machine| {
        machine.state.strings[0] = "a".repeat(60_000);
        machine.state.strings[2] = "$1".repeat(500_000);
    });
    assert_eq!(ready.machine.state.strings[1].len(), 1 << 20);
}
