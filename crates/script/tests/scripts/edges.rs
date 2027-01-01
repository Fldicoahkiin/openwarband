//! What operations do at the edge of what they take: numbers of things that are not there, numbers beyond a limit, empty
//! texts, and a register that is read and written at once.
//!
//! A row names the operation, a script with a `;` between its lines, and what comes of it, by the rules of WSE2
//! 1.1.5.9. The values that are named have to be these afterwards, such as `$a=5`, `reg3=5` or `s0=two_words`.
//! `fails` stands for a script that does not get to its end, and `says` for one that writes down what is wrong with
//! it. Without these words neither may happen.

use crate::{
    campaign::open,
    support::{Module, Ready},
};
use openwarband_script::{Kind, Machine};

type Row = (&'static str, &'static str, &'static str);

/// What is different from the row, or nothing.
fn wrong(
    row: &Row,
    machine: &Machine,
    holds: bool,
    global: impl Fn(&str) -> i64,
) -> Option<String> {
    let (name, script, wanted) = row;
    let mut wrong = vec![];
    let said: Vec<_> =
        machine.mistakes().map(|own| format!("{}: {}", own.operation, own.why.en)).collect();
    let words: Vec<_> = wanted.split(' ').filter(|word| !word.is_empty()).collect();
    if let Some(stopped) = machine.stopped() {
        wrong.push(format!("stopped: {}", stopped.why.en));
    }
    if holds == words.contains(&"fails") {
        wrong.push(format!("holds: {holds}"));
    }
    if said.is_empty() == words.contains(&"says") {
        wrong.push(format!("says: {said:?}"));
    }
    if machine.missing().count() > 0 {
        wrong.push(format!("missing: {:?}", machine.missing().next()));
    }
    for word in words.iter().filter(|word| !["fails", "says"].contains(word)) {
        let (place, value) = word.split_once('=').unwrap_or_else(|| panic!("{word}"));
        let found = if place.starts_with('$') {
            global(place).to_string()
        } else if let Some(register) = place.strip_prefix("reg") {
            machine.state.registers[register.parse::<usize>().unwrap()].to_string()
        } else {
            let register: usize = place.strip_prefix('s').unwrap().parse().unwrap();
            machine.state.strings[register].replace([' ', '\n'], "_")
        };
        if found != value {
            wrong.push(format!("{place} is {found:?} and not {value:?}"));
        }
    }
    (!wrong.is_empty()).then(|| format!("{name} | {script}\n    {}", wrong.join("; ")))
}

fn check(rows: &[Row], mut run: impl FnMut(&Row) -> Option<String>) {
    let wrong: Vec<_> = rows.iter().filter_map(&mut run).collect();
    assert!(wrong.is_empty(), "{} of {} rows:\n{}", wrong.len(), rows.len(), wrong.join("\n"));
}

/// The lines of a script. A `;` within a text stays.
fn lines(script: &str) -> String {
    let mut is_text = false;
    let line = |letter: char| {
        is_text ^= letter == '"';
        if letter == ';' && !is_text { '\n' } else { letter }
    };
    script.chars().map(line).collect()
}

/// Numbers, registers and texts. They need no module.
const PLAIN: &[Row] = &[
    ("is_vanilla_warband", "race_completed_by_player", "fails"),
    ("val_shr", "assign $a -9;val_shr $a 64;assign $b -9;val_shr $b -1", "$a=-9 $b=-1"),
    (
        "store_shr",
        "store_shr $a -9 64;store_shr $b -9 65;assign $c 2;store_shr $c 40 $c",
        "$a=-9 $b=-5 $c=10",
    ),
    ("val_lshr", "assign $a -1;val_lshr $a 63;assign $b -5;val_lshr $b 64", "$a=1 $b=-5"),
    ("store_lshr", "store_lshr $a -1 1;store_lshr $b -1 -1", "$a=9223372036854775807 $b=1"),
    (
        "val_shl",
        "assign $a 3;val_shl $a 64;assign $b 1;val_shl $b 63",
        "$a=3 $b=-9223372036854775808",
    ),
    ("store_shl", "store_shl $a 3 65;store_shl $b 1 -1", "$a=6 $b=-9223372036854775808"),
    ("val_xor", "assign $a -1;val_xor $a $a", "$a=0"),
    ("store_xor", "store_xor $a -1 1", "$a=-2"),
    ("val_not", "val_not $a", "$a=-1"),
    ("store_not", "assign $a 5;store_not $a $a", "$a=-6"),
    ("register_get", "assign $a 7;register_get $a 128;register_get $a -1", "$a=7 says"),
    ("register_get", "assign reg5 5;assign reg6 9;assign reg5 6;register_get reg5 reg5", "reg5=9"),
    ("register_set", "register_set 128 1;register_set 127 8", "reg127=8 says"),
    (
        "store_wse_version",
        "store_wse_version $a 0;store_wse_version $b 1;store_wse_version $c 2;store_wse_version $d -1",
        "$a=5 $b=1159 $c=0 $d=0",
    ),
    (
        "return_values",
        "return_values 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18;store_num_return_values $a;return_values;store_num_return_values $b",
        "$a=16 $b=0",
    ),
    ("store_num_return_values", "store_num_return_values $a", "$a=0"),
    (
        "store_return_value",
        "assign $a 7;return_values 4 5;store_return_value $a 3;store_return_value $b 2",
        "$a=7 $b=5 says",
    ),
    ("store_return_value", "assign $a 7;return_values 4 5;store_return_value $a", "$a=7 says"),
    ("store_current_trigger", "assign $a 7;store_current_trigger $a", "$a=0"),
    (
        "mtsrand",
        "mtsrand 5489;mtrand $a 0 1000000;mtsrand 4294972785;mtrand $b 0 1000000;val_sub $b $a",
        "$b=0",
    ),
    ("mtrand", "mtrand $a 5 6;mtrand $b 5 5;mtrand $c 5 -5", "$a=5 $b=5 $c=5"),
    ("get_time", "assign $a 7;get_time $a", "$a=0"),
    ("order_flag_is_active", "order_flag_is_active", "fails"),
    ("sleep_ms", "sleep_ms -5", ""),
    ("timer_reset", "timer_reset 128;timer_reset 127 1", "says"),
    (
        "timer_get_elapsed_time",
        "assign $a 7;timer_get_elapsed_time $a -1;timer_get_elapsed_time $b 3",
        "$a=7 $b=0 says",
    ),
    (
        "set_random_seed",
        "set_random_seed 4294967301;store_random $a 1000000;set_random_seed 5;store_random $b 1000000;val_sub $b $a",
        "$b=0",
    ),
    ("store_application_time", "assign $a 7;store_application_time $a", "$a=0"),
    ("profiler_start", "profiler_start;profiler_is_recording", ""),
    ("profiler_stop", "profiler_start;profiler_stop;profiler_is_recording", "fails"),
    ("profiler_is_recording", "profiler_is_recording", "fails"),
    ("profiler_mark", "profiler_mark s128", "says"),
    ("send_message_to_url_advanced", "send_message_to_url_advanced s128 \"me\"", "says"),
    (
        "send_post_message_to_url_advanced",
        "send_post_message_to_url_advanced \"a\" \"b\" str_9",
        "says",
    ),
    ("process_advanced_url_messages", "process_advanced_url_messages", ""),
    ("is_party_skill", "is_party_skill -1;is_party_skill 42", ""),
    (
        "shuffle_range",
        "assign reg0 4294967297;shuffle_range 0 1;shuffle_range 5 5;shuffle_range 120 129",
        "reg0=4294967297 says",
    ),
    (
        "store_mod",
        "assign $b 7;store_mod $a 7 -4;store_mod $c -7 4;store_mod $b 5 0",
        "$a=3 $b=7 $c=-3 says",
    ),
    // Keys.
    (
        "game_key_get_key",
        "assign $a 7;game_key_get_key $a 95;game_key_get_key $a 0 2;game_key_get_key $a 0 0 3;game_key_get_key $b 0;game_key_get_key $c 94;game_key_get_key $d 0 0 2",
        "$a=7 $b=17 $c=0 $d=0",
    ),
    ("key_released", "key_released -1;key_released 256;key_released 5", "fails"),
    ("key_released", "key_released -1;key_released 256", ""),
    ("game_key_released", "game_key_released -1;game_key_released 95", ""),
    ("game_key_released", "game_key_released 94", "fails"),
    ("key_is_down", "key_is_down 256;key_clicked -1;game_key_is_down 95;game_key_clicked -1", ""),
    (
        "game_key_get_mapped_key_name",
        "str_store_string s0 \"old\";game_key_get_mapped_key_name s0 95;game_key_get_mapped_key_name s0 0 2;game_key_get_mapped_key_name s1 0",
        "s0=old s1=W",
    ),
    ("game_key_set_disabled", "game_key_set_disabled 95 1;game_key_is_disabled 95", "fails"),
    (
        "game_key_is_disabled",
        "game_key_set_disabled 51 1;game_key_is_disabled 51;game_key_set_disabled 51 0;game_key_is_disabled 51",
        "fails",
    ),
    // Options.
    ("options_get_verbose_casualties", "assign $a 7;options_get_verbose_casualties $a", "$a=0"),
    (
        "options_set_verbose_casualties",
        "options_set_verbose_casualties -3;options_get_verbose_casualties $a",
        "$a=1",
    ),
    ("options_get_cheat_mode", "assign $a 7;options_get_cheat_mode $a", "$a=0"),
    ("options_set_cheat_mode", "options_set_cheat_mode 256;options_get_cheat_mode $a", "$a=1"),
    ("options_get_realistic_headshots", "assign $a 7;options_get_realistic_headshots $a", "$a=0"),
    (
        "options_set_realistic_headshots",
        "options_set_realistic_headshots -1;options_get_realistic_headshots $a",
        "$a=1",
    ),
    (
        "options_set_damage_to_player",
        "options_set_damage_to_player 0;options_set_damage_to_player 3;options_set_damage_to_player 101 1;options_get_damage_to_player $a 1;options_set_damage_to_player 74 1;options_get_damage_to_player $b",
        "$a=25 $b=1",
    ),
    (
        "options_set_damage_to_friends",
        "options_set_damage_to_friends 1;options_get_damage_to_friends $a 1;options_set_damage_to_friends -1;options_set_damage_to_friends 49 1;options_get_damage_to_friends $b",
        "$a=50 $b=0",
    ),
    (
        "options_set_battle_size",
        "options_set_battle_size 10000;options_set_battle_size 10001;options_set_battle_size -1;options_get_battle_size $a",
        "$a=10000",
    ),
    // Places.
    (
        "position_get_vector_to_position",
        "assign $a 7;position_get_vector_to_position $a pos1 pos2 pos128;position_get_vector_to_position $a 128 pos1 pos2",
        "$a=7 says",
    ),
    (
        "position_get_vector_to_position",
        "position_set_x pos1 100;position_set_y pos2 101;position_get_vector_to_position $a pos1 pos1 pos2;position_get_x $b pos1",
        "$a=142 $b=100",
    ),
    ("position_align_to_ground", "position_align_to_ground -1", "says"),
    (
        "position_get_length",
        "assign $a 7;position_get_length $a 128;position_set_x pos1 -300;position_get_length $b pos1",
        "$a=7 $b=300 says",
    ),
    (
        "get_dot_product_of_positions",
        "assign $a 7;get_dot_product_of_positions $a pos1 128",
        "$a=7 says",
    ),
    (
        "get_cross_product_of_positions",
        "position_set_x pos1 5;get_cross_product_of_positions pos1 pos2 128;position_get_x $a pos1",
        "$a=5 says",
    ),
    (
        "get_cross_product_of_positions",
        "position_set_x pos1 100;position_set_y pos2 100;get_cross_product_of_positions pos1 pos1 pos2;position_get_z $a pos1;position_get_x $b pos1",
        "$a=100 $b=0",
    ),
    // Numbers with digits behind the point.
    ("fld", "fld 0 5;fld 128 7;fst $a 0", "$a=5 says"),
    (
        "fld_str",
        "fld 0 700;fld_str 0 s128;fst $a 0;fld_str 0 \"x1\";fst $b 0;fld_str 0 \" -1.5e1m\";fst $c 0",
        "$a=700 $b=0 $c=-1500 says",
    ),
    (
        "fld_pos_x",
        "position_set_x pos1 250;fld_pos_x 0 pos1;fld_pos_x -1 pos1;fst $a 0",
        "$a=250 says",
    ),
    (
        "fld_pos_y",
        "position_set_y pos1 250;fld_pos_y 0 pos1;fld_pos_y -1 pos1;fst $a 0",
        "$a=250 says",
    ),
    (
        "fld_pos_z",
        "position_set_z pos1 250;fld_pos_z 0 pos1;fld_pos_z 128 pos1;fst $a 0",
        "$a=250 says",
    ),
    (
        "fst",
        "assign $a 7;fst $a 128;set_fixed_point_multiplier 2;fld 0 3;fld 1 -3;set_fixed_point_multiplier 1;fst $b 0;fst $c 1",
        "$a=7 $b=1 $c=-2 says",
    ),
    ("fcpy", "fld 0 5;fcpy 0 128;fst $a 0", "$a=5 says"),
    ("feq", "feq 0 128;feq -1 0", "says"),
    (
        "feq",
        "fld_str 0 \"1\";fld_str 1 \"1.0000001\";feq 0 1;fld_str 0 \"4\";fld_str 1 \"4.0000005\";neg|feq 0 1",
        "",
    ),
    ("feq", "fld 1 -100;fsqrt 0 1;feq 0 0", "fails"),
    ("fgt", "fgt 128 0", "says"),
    ("fgt", "fgt 0 0", "fails"),
    ("flt", "flt 0 128", "says"),
    ("flt", "fld 1 -100;fsqrt 0 1;flt 0 1", "fails"),
    ("fge", "fge 0 128;fge 0 0", "says"),
    ("fge", "fld 1 -100;fsqrt 0 1;fge 0 1", "fails"),
    ("fle", "fle 128 0;fld_str 0 \"1.0000001\";fld_str 1 \"1\";fle 0 1", "says"),
    ("fsub", "fld 0 5;fsub 0 0 128;fst $a 0;fsub 0 0 0;fst $b 0", "$a=5 $b=0 says"),
    ("fmul", "fld 0 300;fmul 0 128 0;fmul 0 0 0;fst $a 0", "$a=900 says"),
    ("fdiv", "fld 0 300;fdiv 0 0 1;fst $a 0", "$a=300 says"),
    ("fmin", "fld 0 300;fld 1 200;fmin 128 0 1;fmin 0 0 1;fst $a 0", "$a=200 says"),
    ("fmax", "fld 0 300;fld 1 200;fmax 1 0 128;fmax 1 0 1;fst $a 1", "$a=300 says"),
    (
        "fclamp",
        "fld 0 900;fld 1 200;fld 2 100;fclamp 3 0 1 2;fst $a 3;fclamp 3 0 1 128;fst $b 3",
        "$a=200 $b=200 says",
    ),
    ("fsqrt", "fld 0 900;fsqrt 0 0;fst $a 0;fsqrt 0 -1;fst $b 0", "$a=300 $b=300 says"),
    ("fabs", "fld 0 -900;fabs 0 0;fabs 0 128;fst $a 0", "$a=900 says"),
    ("fceil", "fld 0 -150;fceil 1 0;fst $a 1;fceil 1 128;fst $b 1", "$a=-100 $b=-100 says"),
    ("ffloor", "fld 0 -150;ffloor 1 0;fst $a 1;ffloor 128 0", "$a=-200 says"),
    ("fexp", "fexp 0 0;fst $a 0;fexp 0 128;fst $b 0", "$a=100 $b=100 says"),
    ("fpow", "fld 0 200;fpow 0 0 0;fst $a 0;fpow 0 0 128;fst $b 0", "$a=400 $b=400 says"),
    ("fln", "fld 0 100;fln 1 0;fst $a 1;fln 0 128;fst $b 0", "$a=0 $b=100 says"),
    (
        "flog",
        "fld 0 800;flog 1 0 2;fst $a 1;flog 1 0 1;flog 1 128;fst $b 1;fld 0 10000;flog 1 0;fst $c 1",
        "$a=300 $b=300 $c=200 says",
    ),
    (
        "fmod",
        "fld 0 -700;fld 1 400;fmod 2 0 1;fst $a 2;fmod 2 0 3;fst $b 2",
        "$a=-300 $b=-300 says",
    ),
    ("fsin", "fsin 0 0;fst $a 0;fsin 0 128", "$a=0 says"),
    ("fcos", "fcos 1 0;fst $a 1;fcos 1 -1;fst $b 1", "$a=100 $b=100 says"),
    ("ftan", "ftan 0 0;fst $a 0;ftan 0 128", "$a=0 says"),
    ("fsinh", "fsinh 0 0;fst $a 0;fsinh 0 128", "$a=0 says"),
    ("fcosh", "fcosh 1 0;fst $a 1;fcosh 1 128;fst $b 1", "$a=100 $b=100 says"),
    ("ftanh", "fld 0 100000;ftanh 1 0;fst $a 1;ftanh 128 0", "$a=100 says"),
    ("fasin", "fld 0 200;fasin 1 0;neg|feq 1 1;fasin 1 128", "says"),
    ("facos", "fld 0 100;facos 1 0;fst $a 1;facos 1 128", "$a=0 says"),
    ("fatan", "fatan 1 0;fst $a 1;fatan 1 128", "$a=0 says"),
    ("fatan2", "fld 0 -100;fatan2 2 1 0;fst $a 2;fatan2 2 1 128;fst $b 2", "$a=314 $b=314 says"),
    ("feval", "feval s128", "says"),
    (
        "feval",
        "assign reg0 5;feval \"fp1=2*{reg0},fp1=fp1+pos1x\";fst $a 1;feval \"fp1=)\";fst $b 1",
        "$a=1000 $b=1000 says",
    ),
    ("fadd", "fld 0 300;fadd 0 0 0;fst $a 0;fadd 0 0 128;fst $b 0", "$a=600 $b=600 says"),
    // Texts.
    ("str_equals", "str_equals \"a\" s128", "says"),
    ("str_equals", "str_equals \"Ärger\" \"ärger\" 1", "fails"),
    (
        "str_equals",
        "str_store_string s1 \"{s2}x\";str_store_string s2 \"y\";str_equals \"{s2}X\" \"yx\" 1",
        "",
    ),
    ("str_contains", "str_contains str_7 \"a\";str_contains \"\" \"\"", "says"),
    ("str_contains", "str_contains \"\" \"a\"", "fails"),
    ("str_starts_with", "str_starts_with s-1 \"a\";str_starts_with \"ab\" \"\"", "says"),
    ("str_starts_with", "str_starts_with \"a\" \"ab\"", "fails"),
    ("str_ends_with", "str_ends_with \"a\" s128;str_ends_with \"ab\" \"B\" 1", "says"),
    (
        "str_is_alpha",
        "str_is_alpha \"\";str_is_alpha \"王\";str_is_alpha \"a1\" 2;str_is_alpha s128",
        "says",
    ),
    ("str_is_alpha", "str_is_alpha \"a1\" 1", "fails"),
    ("str_is_digit", "str_is_digit \"\";str_is_digit \"1\" -2", "says"),
    ("str_is_digit", "str_is_digit \"１\"", "fails"),
    ("str_is_whitespace", "str_is_whitespace \"\";str_is_whitespace \"a\" 1", "says"),
    ("str_is_whitespace", "str_is_whitespace \"a \"", "fails"),
    (
        "str_length",
        "assign $a 7;str_length $a s128;str_length $b \"\";str_length $c \"王😀\"",
        "$a=7 $b=0 $c=3 says",
    ),
    (
        "str_index_of",
        "assign $a 7;str_index_of $a s128 \"a\";str_index_of $b \"😀a\" \"a\";str_index_of $c \"\" \"\";str_index_of $d \"abc\" \"c\" 0 3",
        "$a=7 $b=2 $c=-1 $d=-1 says",
    ),
    (
        "str_index_of",
        "str_index_of $a \"abca\" \"a\" 1;str_index_of $b \"abca\" \"a\" 2 1;str_index_of $c \"abca\" \"a\" -1",
        "$a=3 $b=-1 $c=-1",
    ),
    (
        "str_last_index_of",
        "assign $d 7;str_last_index_of $a \"aa\" \"a\";str_last_index_of $b \"aba\" \"a\" 0 1;str_last_index_of $c \"aba\" \"a\" 2 2;str_last_index_of $d \"a\" s128",
        "$a=1 $b=0 $c=2 $d=7 says",
    ),
    (
        "str_get_char",
        "assign $a 7;str_get_char $a \"ab\" 2;str_get_char $a s128;str_get_char $b \"ab\";str_get_char $c \"😀\" 1",
        "$a=7 $b=97 $c=56832 says",
    ),
    (
        "str_to_num",
        "str_to_num $a \"-2.9\";str_to_num $b \"2.999\" 1;str_to_num $c \"1e99\";str_to_num $d \"\"",
        "$a=-2 $b=299 $c=9223372036854775807 $d=0",
    ),
    ("str_to_num", "assign $a 7;str_to_num $a s128", "$a=7 says"),
    (
        "str_compare",
        "assign $a 7;str_compare $a \"a\" s128;str_compare $b \"\" \"\";str_compare $c \"a\" \"ab\";str_compare $d \"Z\" \"a\" 1",
        "$a=7 $b=0 $c=-1 $d=1 says",
    ),
    (
        "str_split",
        "str_split $a 127 \"a,b\" \",\";str_split $b 0 \"\" \",\";str_split $c 5 \",a,,b\" \",\" 1 1;str_split $d 7 \"\" \",\" 1",
        "$a=1 $b=1 $c=1 $d=0 s127=a s5=a",
    ),
    (
        "str_split",
        "assign $a 7;str_split $a 128 \"a\" \",\";str_split $a 0 s128 \",\";str_split $a 0 \"ab\" \"\"",
        "$a=7 says",
    ),
    (
        "str_sort",
        "str_store_string s0 \"b\";str_store_string s1 \"a\";str_sort 0;str_sort 0 -1;str_sort 128 2",
        "s0=b s1=a says",
    ),
    (
        "str_sort",
        "str_store_string s0 \"b\";str_store_string s1 \"C\";str_store_string s2 \"a\";str_sort 0 3;str_store_string s126 \"y\";str_store_string s127 \"x\";str_sort 126 9 0 0",
        "s0=C s1=a s2=b s126=x s127=y",
    ),
    (
        "str_sort",
        "str_store_string s0 \"b\";str_store_string s1 \"C\";str_store_string s2 \"a\";str_sort 0 3 1 1",
        "s0=C s1=b s2=a",
    ),
    (
        "str_store_lower",
        "str_store_lower s0 \"AÄ\";str_store_lower 128 \"A\";str_store_lower s0 s128",
        "s0=aÄ says",
    ),
    (
        "str_store_upper",
        "str_store_string s0 \"aä\";str_store_upper s0 s0;str_store_upper s0 s128",
        "s0=Aä says",
    ),
    (
        "str_store_trim",
        "str_store_trim s0 \" a \" 3;str_store_trim s1 \" a \" 1;str_store_trim s0 s128",
        "s0=_a_ s1=a_ says",
    ),
    (
        "str_store_replace",
        "str_store_replace s0 \"aAa\" \"a\" \"aa\";str_store_replace s1 \"ab\" \"\" \"x\";str_store_replace s0 \"a\" \"a\" s128",
        "s0=aaAaa s1=ab says",
    ),
    (
        "str_store_md5",
        "str_store_md5 s0 \"\";str_store_md5 s1 \"^\";str_store_md5 s0 s128",
        "s0=d41d8cd98f00b204e9800998ecf8427e s1=68b329da9893e34099c7d8ad5cb9c940 says",
    ),
    (
        "str_store_substring",
        "str_store_substring s0 \"abc\" 3;str_store_substring s1 \"abc\" 1 1;str_store_string s2 \"old\";str_store_substring s2 \"abc\" 2 2;str_store_substring s2 \"abc\" -1",
        "s0= s1=b s2=old says",
    ),
    (
        "str_store_reverse",
        "str_store_reverse s0 \"\";str_store_reverse s1 \"王a\";str_store_reverse s1 s128",
        "s0= s1=a王 says",
    ),
    (
        "str_store_join",
        "str_store_string s5 \"a\";str_store_string s127 \"{z}\";str_store_join s0 127 5 \",\";str_store_join s1 5 0;str_store_string s6 \"b\";str_store_join s2 5 2 s128;str_store_join s3 128 1",
        "s0={z} s1= s2=ab says",
    ),
    (
        "str_store_replace_spaces_with_underscores",
        "str_store_replace_spaces_with_underscores s0 \" a \";str_store_replace_spaces_with_underscores s0 s128",
        "s0=_a_ says",
    ),
    (
        "str_store_replace_underscores_with_spaces",
        "str_store_replace_underscores_with_spaces s0 \"a_b\";str_store_replace_underscores_with_spaces s0 s128",
        "s0=a_b says",
    ),
    (
        "str_store_multiplayer_profile_name",
        "str_store_string s0 \"old\";str_store_multiplayer_profile_name s0 5;str_store_multiplayer_profile_name s0 -1",
        "s0=old",
    ),
    (
        "str_store_skill_name",
        "str_store_string s0 \"old\";str_store_skill_name s0 42;str_store_skill_name s0 -1",
        "s0=old",
    ),
    (
        "str_store_skill_desc",
        "str_store_string s0 \"old\";str_store_skill_desc s0 42;str_store_skill_desc s0 -1",
        "s0=old",
    ),
    (
        "str_store_float",
        "fld 0 150;str_store_float s0 0;str_store_float s1 0 -3;str_store_float s2 0 0;str_store_float s0 128",
        "s0=1.50000 s1=1.50000 s2=2 says",
    ),
    (
        "str_sanitize",
        "str_store_string s0 \"{z}<a>^\";str_sanitize s0;str_sanitize 128",
        "s0=za^ says",
    ),
    ("str_is_integer", "str_is_integer s128;str_is_integer \" -42 \"", "says"),
    ("str_is_integer", "str_is_integer \"-\"", "fails"),
    ("str_is_integer", "str_is_integer \"\"", "fails"),
    ("str_is_integer", "str_is_integer \"--1\"", "fails"),
    (
        "str_regex_match",
        "str_regex_match s128 \"a\";str_regex_match \"a\" \"(\";str_regex_match \"王\" \"...\"",
        "says",
    ),
    ("str_regex_match", "str_regex_match \"abc\" \"b\"", "fails"),
    ("str_regex_search", "str_regex_search \"a\" \"[\"", "says"),
    (
        "str_regex_search",
        "str_regex_search \"王a\" \"\\w\";str_regex_search \"a^b\" \"a\\nb\";str_regex_search \"a^b\" \"^b\"",
        "",
    ),
    ("str_regex_search", "str_regex_search \"王\" \"[\\w]\"", "fails"),
    (
        "str_regex_get_matches",
        "str_regex_get_matches 126 \"a1b2c3\" \"[a-z]\\d\";str_regex_get_matches 0 \"a1b2c3\" \"\\d\" 2;str_store_string s5 \"old\";str_regex_get_matches 5 \"a\" \"(\";str_regex_get_matches 128 \"a\" \"a\"",
        "s126=a1 s127=b2 s0=1 s1=2 s2= s5=old says",
    ),
    (
        "str_store_regex_replace",
        "str_store_regex_replace s0 \"王ab\" \"(a)(b)\" \"$2$1$&\";str_store_string s1 \"old\";str_store_regex_replace s1 \"a\" \"(\" \"b\";str_store_regex_replace s1 \"a\" \"a\" s128",
        "s0=王baab s1=old says",
    ),
    (
        "str_decode_url",
        "str_decode_url s0 \"a%20b+%zz%E7%8E%8B\";str_decode_url s0 s128",
        "s0=a_b+%zz王 says",
    ),
    (
        "str_store_savegame_md5",
        "str_store_string s0 \"old\";str_store_savegame_md5 s0 77;str_store_savegame_md5 128 0",
        "s0= says",
    ),
    (
        "face_keys_get_hair",
        "assign $c 7;face_keys_get_hair $a \"00000075090420c5300000000000000560000000000000010000000000000000\";face_keys_get_hair $c s128",
        "$a=5 $c=7 says",
    ),
    (
        "face_keys_set_hair",
        "str_store_string s1 \"00000075090420c5300000000000000560000000000000010000000000000000\";face_keys_set_hair s1 70",
        "s1=00000075090420c6300000000000000560000000000000010000000000000000",
    ),
    (
        "face_keys_set_hair",
        "str_store_string s1 \"00000075090420c5300000000000000560000000000000010000000000000000\";face_keys_set_hair s1 -1;face_keys_set_hair s128 1",
        "s1=00000075090420ff300000000000000560000000000000010000000000000000 says",
    ),
    (
        "face_keys_get_beard",
        "assign $c 7;face_keys_get_beard $a \"00000075090420c5300000000000000560000000000000010000000000000000\";face_keys_get_beard $c s128",
        "$a=3 $c=7 says",
    ),
    (
        "face_keys_set_beard",
        "str_store_string s1 \"00000075090420c5300000000000000560000000000000010000000000000000\";face_keys_set_beard s1 68",
        "s1=0000007509042105300000000000000560000000000000010000000000000000",
    ),
    (
        "face_keys_set_beard",
        "str_store_string s1 \"00000075090420c5300000000000000560000000000000010000000000000000\";face_keys_set_beard s1 -1;face_keys_set_beard s128 1",
        "s1=0000007509042fc5300000000000000560000000000000010000000000000000 says",
    ),
    (
        "face_keys_get_face_texture",
        "assign $c 7;face_keys_get_face_texture $a \"00000075090420c5300000000000000560000000000000010000000000000000\";face_keys_get_face_texture $c s128",
        "$a=2 $c=7 says",
    ),
    (
        "face_keys_set_face_texture",
        "str_store_string s1 \"00000075090420c5300000000000000560000000000000010000000000000000\";face_keys_set_face_texture s1 67",
        "s1=00000075090430c5300000000000000560000000000000010000000000000000",
    ),
    (
        "face_keys_set_face_texture",
        "str_store_string s1 \"00000075090420c5300000000000000560000000000000010000000000000000\";face_keys_set_face_texture s1 -1;face_keys_set_face_texture s128 1",
        "s1=000000750907f0c5300000000000000560000000000000010000000000000000 says",
    ),
    (
        "face_keys_get_hair_texture",
        "assign $c 7;face_keys_get_hair_texture $a \"00000075090420c5300000000000000560000000000000010000000000000000\";face_keys_get_hair_texture $c s128",
        "$a=1 $c=7 says",
    ),
    (
        "face_keys_set_hair_texture",
        "str_store_string s1 \"00000075090420c5300000000000000560000000000000010000000000000000\";face_keys_set_hair_texture s1 66",
        "s1=00000075090820c5300000000000000560000000000000010000000000000000",
    ),
    (
        "face_keys_set_hair_texture",
        "str_store_string s1 \"00000075090420c5300000000000000560000000000000010000000000000000\";face_keys_set_hair_texture s1 -1;face_keys_set_hair_texture s128 1",
        "s1=0000007509fc20c5300000000000000560000000000000010000000000000000 says",
    ),
    (
        "face_keys_get_hair_color",
        "assign $c 7;face_keys_get_hair_color $a \"00000075090420c5300000000000000560000000000000010000000000000000\";face_keys_get_hair_color $c s128",
        "$a=9 $c=7 says",
    ),
    (
        "face_keys_set_hair_color",
        "str_store_string s1 \"00000075090420c5300000000000000560000000000000010000000000000000\";face_keys_set_hair_color s1 74",
        "s1=000000750a0420c5300000000000000560000000000000010000000000000000",
    ),
    (
        "face_keys_set_hair_color",
        "str_store_string s1 \"00000075090420c5300000000000000560000000000000010000000000000000\";face_keys_set_hair_color s1 -1;face_keys_set_hair_color s128 1",
        "s1=000000753f0420c5300000000000000560000000000000010000000000000000 says",
    ),
    (
        "face_keys_get_age",
        "assign $c 7;face_keys_get_age $a \"00000075090420c5300000000000000560000000000000010000000000000000\";face_keys_get_age $c s128",
        "$a=20 $c=7 says",
    ),
    (
        "face_keys_set_age",
        "str_store_string s1 \"00000075090420c5300000000000000560000000000000010000000000000000\";face_keys_set_age s1 85",
        "s1=00000075490420c5300000000000000560000000000000010000000000000000",
    ),
    (
        "face_keys_set_age",
        "str_store_string s1 \"00000075090420c5300000000000000560000000000000010000000000000000\";face_keys_set_age s1 -1;face_keys_set_age s128 1",
        "s1=0000007fc90420c5300000000000000560000000000000010000000000000000 says",
    ),
    (
        "face_keys_get_skin_color",
        "assign $c 7;face_keys_get_skin_color $a \"00000075090420c5300000000000000560000000000000010000000000000000\";face_keys_get_skin_color $c s128",
        "$a=7 $c=7 says",
    ),
    (
        "face_keys_set_skin_color",
        "str_store_string s1 \"00000075090420c5300000000000000560000000000000010000000000000000\";face_keys_set_skin_color s1 72",
        "s1=00000085090420c5300000000000000560000000000000010000000000000000",
    ),
    (
        "face_keys_set_skin_color",
        "str_store_string s1 \"00000075090420c5300000000000000560000000000000010000000000000000\";face_keys_set_skin_color s1 -1;face_keys_set_skin_color s128 1",
        "s1=000003f5090420c5300000000000000560000000000000010000000000000000 says",
    ),
    (
        "face_keys_get_morph_key",
        "assign $d 9;assign $e 9;str_store_string s1 \"00000075090420c5300000000000000560000000000000010000000000000000\";face_keys_get_morph_key $a s1 0;face_keys_get_morph_key $b s1 20;face_keys_get_morph_key $c s1 41;face_keys_get_morph_key $d s1 42;face_keys_get_morph_key $e s1 -1",
        "$a=5 $b=3 $c=6 $d=9 $e=9",
    ),
    (
        "face_keys_set_morph_key",
        "str_store_string s1 \"00000075090420c5300000000000000560000000000000010000000000000000\";face_keys_set_morph_key s1 0 8;face_keys_set_morph_key s1 21 -1;face_keys_set_morph_key s1 42 3;face_keys_set_morph_key s1 -1 3",
        "s1=00000075090420c5300000000000000060000000000000070000000000000000",
    ),
    ("face_keys_set_morph_key", "face_keys_set_morph_key s128 0 1", "says"),
    (
        "position_rotate_y",
        "position_rotate_y 1 90;set_fixed_point_multiplier 100;position_move_x 1 200;position_get_z $a 1;position_get_x $b 1",
        "$a=-200 $b=0",
    ),
    (
        "position_rotate_y",
        "position_rotate_z 1 90;position_rotate_y 1 90 1;set_fixed_point_multiplier 100;position_move_y 1 200;position_get_z $a 1;position_get_y $b 1",
        "$a=200 $b=0",
    ),
    ("position_rotate_y", "position_rotate_y 128 90;position_rotate_y -1 90", "says"),
    (
        "position_rotate_x_floating",
        "set_fixed_point_multiplier 100;position_rotate_x_floating 1 9000;position_move_y 1 200;position_get_z $a 1;position_get_y $b 1",
        "$a=200 $b=0",
    ),
    (
        "position_rotate_x_floating",
        "set_fixed_point_multiplier 100;position_rotate_z 1 90;position_rotate_x_floating 1 9000 1;position_move_x 1 200;position_get_z $a 1;position_rotate_x_floating 128 1",
        "$a=200 says",
    ),
    (
        "position_rotate_y_floating",
        "set_fixed_point_multiplier 100;position_rotate_y_floating 1 9000;position_move_x 1 200;position_get_z $a 1;position_rotate_y_floating 128 1",
        "$a=-200 says",
    ),
    (
        "str_encode_url",
        "str_store_string s1 \"a b/1\";str_encode_url s1;str_encode_url s128",
        "s1=a%20b%2F1 says",
    ),
];

#[test]
fn numbers_registers_and_texts() {
    check(PLAIN, |row| {
        let mut ready: Ready = Module::default().script("go", &lines(row.1)).machine();
        let holds = ready.run("go");
        wrong(row, &ready.machine, holds, |name| ready.global(name))
    });
}

/// Dictionaries, arrays and the stack of Lua. The first dictionary or array of a script has the number 15.
const DATA: &[Row] = &[
    (
        "dict_create",
        "dict_create $a;array_create $b 0 1;dict_free $a;dict_create $c",
        "$a=15 $b=14 $c=15",
    ),
    ("dict_free", "dict_free 15;dict_create $a;dict_free $a;dict_free $a", "$a=15 says"),
    (
        "dict_load_file",
        "dict_create $d;dict_set_int $d \"a\" 1;dict_save $d \"own\";dict_set_int $d \"a\" 2;dict_set_int $d \"b\" 3;dict_load_file $d \"own\" 7;dict_get_int $a $d \"a\";dict_load_file $d \"own\" 1;dict_get_int $b $d \"a\";dict_get_size $c $d;dict_load_file $d \"own\";dict_get_size $e $d",
        "$a=2 $b=1 $c=2 $e=1",
    ),
    (
        "dict_load_file",
        "dict_create $d;dict_set_int $d \"a\" 1;dict_load_file $d \"none\" 1;dict_get_size $a $d;dict_load_file $d \"none\";dict_get_size $b $d",
        "$a=1 $b=0",
    ),
    (
        "dict_load_file",
        "dict_create $d;dict_load_file $d \"\";dict_load_file $d \"../own\";dict_load_file $d s128;dict_load_file 3 \"own\"",
        "says",
    ),
    (
        "dict_load_dict",
        "dict_create $d;dict_create $e;dict_set_int $d \"a\" 1;dict_set_int $e \"a\" 2;dict_load_dict $d $e;dict_load_dict $d $e 3;dict_get_int $a $d \"a\";dict_load_dict $d $e 2;dict_get_int $b $d \"a\";dict_load_dict $d $e 1;dict_get_int $c $d \"a\"",
        "$a=1 $b=1 $c=2",
    ),
    (
        "dict_load_dict",
        "dict_create $d;dict_set_int $d \"a\" 1;dict_load_dict $d 3 1;dict_get_size $a $d",
        "$a=1 says",
    ),
    (
        "dict_save",
        "dict_create $d;dict_set_str $d \";x\" \" y \";dict_save $d \"own\" 1;dict_create $e;dict_load_file $e \"own\" 0 1;dict_get_str s0 $e \";x\";dict_save $d \"a:b\"",
        "s0=y says",
    ),
    (
        "dict_clear",
        "dict_create $d;dict_set_int $d \"a\" 1;dict_clear $d;dict_is_empty $d;dict_clear 3",
        "says",
    ),
    ("dict_is_empty", "dict_is_empty 3", "says"),
    ("dict_is_empty", "dict_create $d;dict_set_int $d \"a\" 1;dict_is_empty $d", "fails"),
    (
        "dict_has_key",
        "dict_create $d;dict_set_int $d \"\" 1;dict_has_key $d \"\";dict_has_key $d s128",
        "says",
    ),
    ("dict_has_key", "dict_has_key 3 \"a\"", "fails says"),
    ("dict_has_key", "dict_create $d;dict_set_int $d \"a\" 1;dict_has_key $d \"A\"", "fails"),
    ("dict_get_size", "assign $a 7;dict_get_size $a 3", "$a=0 says"),
    (
        "dict_delete_file",
        "dict_create $d;dict_set_int $d \"a\" 1;dict_save $d \"own\";dict_save $d \"own\" 1;dict_delete_file \"own\";dict_load_file $d \"own\";dict_get_size $a $d;dict_load_file $d \"own\" 0 1;dict_get_size $b $d;dict_delete_file \"own\"",
        "$a=0 $b=1",
    ),
    ("dict_delete_file", "dict_delete_file \"\"", "says"),
    (
        "dict_get_str",
        "dict_create $d;str_store_string s0 \"old\";dict_get_str s1 $d \"a\" s0;dict_get_str s0 $d \"a\" s128;dict_get_str s0 3 \"a\";dict_get_str s0 $d s128",
        "s0=old s1=old says",
    ),
    (
        "dict_get_str",
        "dict_create $d;str_store_string s0 \"old\";dict_get_str s0 $d \"a\";dict_get_str 128 $d \"a\"",
        "s0= says",
    ),
    (
        "dict_get_int",
        "assign $a 7;dict_get_int $a 3 \"a\" 5;assign $b 7;dict_create $d;dict_get_int $b $d s128;dict_get_int $c $d \"a\" 5",
        "$a=0 $b=7 $c=5 says",
    ),
    (
        "dict_get_int",
        "dict_create $d;dict_set_str $d \"a\" \"3000000000\";dict_set_str $d \"b\" \"-3000000000\";dict_set_str $d \"c\" \" -12x\";dict_set_str $d \"e\" \"x\";dict_get_int $a $d \"a\";dict_get_int $b $d \"b\";dict_get_int $c $d \"c\";dict_get_int $e $d \"e\" 4",
        "$a=2147483647 $b=-2147483648 $c=-12 $e=0",
    ),
    (
        "dict_set_str",
        "dict_create $d;dict_set_str $d \"a\" \"x\";dict_set_str $d \"a\" s128;dict_set_str 3 \"a\" \"y\";dict_get_str s0 $d \"a\"",
        "s0=x says",
    ),
    (
        "dict_set_int",
        "dict_create $d;dict_set_int $d \"a\" 4294967301;dict_get_int $a $d \"a\";dict_set_int $d \"b\" 2147483648;dict_get_str s0 $d \"b\";dict_set_int $d s128 1;dict_get_size $b $d",
        "$a=5 s0=-2147483648 $b=2 says",
    ),
    (
        "dict_get_key_by_iterator",
        "dict_create $d;dict_set_int $d \"b\" 1;dict_set_int $d \"B\" 1;dict_get_key_by_iterator s0 $d -5;dict_get_key_by_iterator s1 $d 1;str_store_string s2 \"old\";dict_get_key_by_iterator s2 $d 2;str_store_string s3 \"old\";dict_get_key_by_iterator s3 3 0",
        "s0=B s1=b s2= s3=old says",
    ),
    (
        "dict_get_pos",
        "dict_create $d;position_set_x pos1 500;position_set_scale_y pos1 200;dict_set_pos $d \"a\" pos1;dict_get_pos pos2 $d \"a\";position_get_x $a pos2;position_get_scale_y $b pos2;dict_set_str $d \"b\" \"1,2\";dict_get_pos pos2 $d \"b\" pos1;position_get_x $c pos2;dict_get_pos pos2 $d \"c\";position_get_x $e pos2;dict_get_pos pos1 $d \"a\" 128",
        "$a=500 $b=100 $c=500 $e=0 says",
    ),
    (
        "dict_set_pos",
        "dict_create $d;position_set_x pos1 -50;dict_set_pos $d \"a\" pos1;dict_get_str s0 $d \"a\";dict_set_pos $d \"b\" 128;dict_get_size $a $d",
        "s0=-0.500000,0.000000,0.000000,0.000000,1.000000,0.000000,0.000000,0.000000,1.000000 $a=1 says",
    ),
    (
        "dict_load_file_json",
        "dict_create $d;dict_set_int $d \"a\" 1;dict_save_json $d \"own\";dict_set_int $d \"a\" 2;dict_load_file_json $d \"own\" 9;dict_get_int $a $d \"a\";dict_load_file_json $d \"none\";dict_get_size $b $d;dict_load_file_json $d \"\"",
        "$a=2 $b=0 says",
    ),
    ("dict_save_json", "dict_save_json 3 \"own\"", "says"),
    (
        "dict_from_url_encoded_json",
        "dict_create $d;dict_set_int $d \"a\" 1;dict_from_url_encoded_json $d \"%7B!%22a%22:true,%22b%22:null,%22c%22:[1],%22d+%22:1.5%7D\" 1;dict_get_size $a $d;dict_get_str s0 $d \"a\";dict_get_str s1 $d \"d \";dict_from_url_encoded_json $d \"[1]\" 1;dict_get_size $b $d;dict_from_url_encoded_json $d s128",
        "$a=1 $b=1 s0=1 says",
    ),
    (
        "dict_to_url_encoded_json",
        "dict_create $d;dict_set_int $d \"a b\" 1;dict_to_url_encoded_json s0 $d;dict_create $e;dict_from_url_encoded_json $e s0;dict_get_int $a $e \"a b\";str_store_string s1 \"old\";dict_to_url_encoded_json s1 3",
        "$a=1 s1=old says",
    ),
    (
        "dict_erase",
        "dict_create $d;dict_set_int $d \"a\" 1;dict_erase $d \"b\";dict_erase $d \"a\";dict_get_size $a $d;dict_erase 3 \"a\"",
        "$a=0 says",
    ),
    ("dict_delete_file_json", "dict_delete_file_json \"none\";dict_delete_file_json s128", "says"),
    (
        "try_for_dict_keys",
        "dict_create $d;dict_set_int $d \"b\" 1;dict_set_int $d \"a\" 1;str_store_string s0 \"-\";try_for_dict_keys s1 $d;str_store_string s0 \"{s0}{s1}\";try_end;try_for_dict_keys s1 3;val_add $a 1;try_end;try_for_dict_keys 128 $d;val_add $a 1;try_end",
        "s0=-ab $a=0 says",
    ),
    (
        "array_create",
        "array_create $a 0 0;array_create $b 0 -1;array_create $c 0 1 0",
        "$a=15 $b=0 $c=0",
    ),
    (
        "array_create",
        "assign $a 7;array_create $a 3 1;assign $b 7;array_create $b 0",
        "$a=0 $b=0 says",
    ),
    ("array_free", "dict_create $d;array_free $d;dict_free $d", "says"),
    (
        "array_copy",
        "array_create $a 0 1;array_copy $b $a;array_set_val $b 5 0;array_get_val $c $a 0;array_get_val $d $b 0;assign $e 7;array_copy $e 3",
        "$b=14 $c=0 $d=5 $e=7 says",
    ),
    (
        "array_save_file",
        "array_create $a 0 1;array_save_file 3 \"own\";array_save_file $a \"\"",
        "says",
    ),
    (
        "array_load_file",
        "array_create $a 0 2;array_set_val $a 4294967297 1;array_save_file $a \"own\";array_load_file $b \"own\";array_get_val $c $b 1;assign $d 7;array_load_file $d \"none\";assign $e 7;array_load_file $e \"\"",
        "$b=14 $c=1 $d=0 $e=7 says",
    ),
    ("array_delete_file", "array_delete_file \"none\";array_delete_file \"a|b\"", "says"),
    (
        "array_set_val",
        "array_create $a 0 2 2;array_set_val $a 4294967301 1 1;array_get_val $b $a 1 1;array_set_val $a 5 2 0;array_set_val $a 5 0;array_set_val $a 5 0 -1;array_get_val $c $a 0 0",
        "$b=5 $c=0 says",
    ),
    (
        "array_set_val",
        "array_create $a 1 1;array_set_val $a \"x\" 0;array_set_val $a s128 0;array_get_val s0 $a 0;array_create $b 2 1;array_set_val $b 128 0;array_set_val 3 1 0",
        "s0=x says",
    ),
    (
        "array_set_val_all",
        "array_create $a 1 2;array_set_val_all $a \"x\";array_set_val_all $a s128;array_get_val s0 $a 1;array_create $b 0 1;array_set_val_all $b -4294967297;array_get_val $c $b 0;array_set_val_all 3 1",
        "s0=x $c=-1 says",
    ),
    (
        "array_get_val",
        "array_create $a 0 1;assign $b 7;array_get_val $b $a 1;array_get_val $b $a;array_get_val $b 3 0;array_create $c 1 1;array_get_val 128 $c 0",
        "$b=7 says",
    ),
    (
        "array_push",
        "array_create $a 0 1 2;array_create $b 0 2;array_push $a $b;array_get_dim_size $c $a 0;array_push $a 5;array_create $d 0 3;array_push $a $d;array_get_dim_size $e $a 0",
        "$c=2 $e=2 says",
    ),
    (
        "array_push",
        "array_create $a 0 0;array_push $a 4294967296;array_get_val $b $a 0;array_create $c 1 0;array_push $c s128;array_get_dim_size $d $c 0",
        "$b=0 $d=0 says",
    ),
    (
        "array_pop",
        "array_create $a 0 0;assign $b 7;array_pop $b $a;array_create $c 1 1;array_pop 128 $c;array_get_dim_size $d $c 0;array_pop $b 3",
        "$b=7 $d=1 says",
    ),
    (
        "array_pop",
        "array_create $a 0 2 3;array_pop $b $a;array_get_dim_count $c $b;array_get_dim_size $d $b 0;array_get_dim_size $e $a 0",
        "$c=1 $d=3 $e=1",
    ),
    (
        "array_resize_dim",
        "array_create $a 0 2 2;array_set_val_all $a 5;array_resize_dim $a 1 3;array_get_val $b $a 1 2;array_get_val $c $a 1 1;array_resize_dim $a 0 0;array_resize_dim $a 0 -1;array_resize_dim $a 2 1;array_get_dim_size $d $a 0",
        "$b=0 $c=5 $d=2 says",
    ),
    (
        "array_get_dim_size",
        "array_create $a 0 2;array_get_dim_size $b $a 1;array_get_dim_size $c $a -1;assign $d 7;array_get_dim_size $d 3 0",
        "$b=-1 $c=-1 $d=7 says",
    ),
    ("array_get_dim_count", "assign $a 7;dict_create $d;array_get_dim_count $a $d", "$a=7 says"),
    (
        "array_get_type_id",
        "assign $a 7;array_get_type_id $a 3;array_create $b 2 1;array_get_type_id $c $b",
        "$a=7 $c=2 says",
    ),
    (
        "array_sort",
        "array_create $a 1 3;array_set_val $a \"b\" 0;array_set_val $a \"B\" 1;array_set_val $a \"a\" 2;array_sort $a 0;array_get_val s0 $a 0;array_get_val s1 $a 1;array_sort $a 3;array_get_val s2 $a 0;array_get_val s3 $a 1;array_sort $a 4",
        "s0=B s1=a s2=B s3=b says",
    ),
    (
        "array_sort",
        "array_create $a 0 2;array_set_val $a 5 0;array_sort $a 2;array_get_val $b $a 0;array_create $c 2 2;array_sort $c 0;array_create $d 0 2 2;array_sort $d 0;array_sort $d 0 2",
        "$b=5 says",
    ),
    (
        "array_sort_custom",
        "array_create $a 0 2;array_set_val $a 5 0;array_sort_custom $a 99;array_sort_custom 3 script_go;array_get_val $b $a 0",
        "$b=5 says",
    ),
    ("array_eq", "array_create $a 0 1;array_eq $a 4294967296 0", ""),
    ("array_eq", "array_create $a 0 1;array_eq $a 0 1", "fails says"),
    ("array_eq", "array_create $a 2 1;position_set_scale_x pos1 300;array_eq $a pos1 0", ""),
    ("array_neq", "array_create $a 0 1;array_neq $a 1 5", "fails says"),
    ("array_neq", "array_neq 3 1 0", "fails says"),
    ("array_neq", "array_create $a 1 1;array_neq $a \"x\" 0", ""),
    ("array_gt", "array_create $a 2 1;array_gt $a pos1 0", "fails says"),
    ("array_gt", "array_create $a 0 1;array_gt $a 2147483648 0", ""),
    ("array_ge", "array_create $a 1 1;array_ge $a s128 0", "fails says"),
    ("array_ge", "array_create $a 1 1;array_ge $a \"\" 0", ""),
    ("array_lt", "array_lt 3 1 0", "fails says"),
    ("array_lt", "array_create $a 0 1;array_lt $a 4294967296 0", "fails"),
    ("array_le", "array_create $a 0 1;array_le $a 1 -1", "fails says"),
    ("array_le", "array_create $a 0 1;array_le $a 4294967296 0", ""),
    ("lua_get_top", "lua_push_int 1;lua_get_top $a;lua_set_top 0;lua_get_top $b", "$a=1 $b=0"),
    (
        "lua_set_top",
        "lua_push_int 1;lua_set_top 3;lua_get_top $a;lua_get_type $b 3;lua_set_top -3;lua_get_top $c;lua_set_top -9;lua_get_top $d",
        "$a=3 $b=0 $c=1 $d=0",
    ),
    (
        "lua_insert",
        "lua_push_int 1;lua_push_int 2;lua_insert 0;lua_insert 3;lua_insert -2;lua_to_int $a 1",
        "$a=2 says",
    ),
    (
        "lua_remove",
        "lua_push_int 1;lua_push_int 2;lua_remove 0;lua_remove -3;lua_remove 1;lua_to_int $a 1",
        "$a=2 says",
    ),
    ("lua_pop", "lua_push_int 1;lua_pop -1;lua_get_top $a;lua_pop 9;lua_get_top $b", "$a=1 $b=0"),
    (
        "lua_to_int",
        "lua_push_str \"-2.9\";lua_to_int $a 1;lua_push_pos pos1;assign $b 7;lua_to_int $b -1;assign $c 7;lua_to_int $c 0;lua_to_int $c 3",
        "$a=-2 $b=0 $c=7 says",
    ),
    (
        "lua_to_str",
        "lua_push_int 5;lua_to_str s0 1;lua_push_pos pos1;str_store_string s1 \"old\";lua_to_str s1 2;lua_to_str s1 9;lua_to_str 128 1",
        "s0=5 s1=old says",
    ),
    (
        "lua_to_pos",
        "position_set_x pos1 500;lua_push_int 1;lua_to_pos pos1 1;lua_to_pos pos1 2;position_get_x $a pos1;lua_push_pos pos1;lua_to_pos 128 2",
        "$a=500 says",
    ),
    ("lua_push_int", "lua_push_int 4294967297;lua_to_int $a 1", "$a=4294967297"),
    ("lua_push_str", "lua_push_str s128;lua_get_top $a", "$a=0 says"),
    ("lua_push_pos", "lua_push_pos 128;lua_get_top $a", "$a=0 says"),
    (
        "lua_get_type",
        "assign $a 7;lua_get_type $a 1;lua_push_str \"\";lua_get_type $b -1",
        "$a=7 $b=4 says",
    ),
    (
        "lua_call",
        "lua_push_int 1;lua_call \"f\" 2;lua_call \"f\" -1;lua_call s128 0;lua_get_top $a",
        "$a=1 says",
    ),
    ("lua_triggerCallback", "lua_triggerCallback 5 1", ""),
    ("lua_test", "lua_test 1", "fails says"),
    ("lua_test", "lua_push_int 0;lua_test 1", ""),
    ("lua_test", "lua_set_top 1;lua_test 1", "fails"),
];

#[test]
fn dictionaries_arrays_and_the_stack_of_lua() {
    let folder = std::env::temp_dir().join(format!("openwarband-edges-{}", std::process::id()));
    check(DATA, |row| {
        let mut ready: Ready = Module::default().script("go", &lines(row.1)).machine();
        ready.machine.storage = Some(folder.clone());
        let holds = ready.run("go");
        // Each script begins without any files.
        _ = std::fs::remove_dir_all(&folder);
        wrong(row, &ready.machine, holds, |name| ready.global(name))
    });
}

/// The player with a sword and a shield on a horse, which is number 4, one of his own men with a bow, arrows and an axe,
/// and two enemies with swords. See `agents::field`.
const PEOPLE: &[Row] = &[
    ("agent_slot_gt", "agent_slot_gt 9 1 -5", "fails says"),
    ("agent_slot_gt", "agent_set_slot 1 3 7;agent_slot_gt 1 3 6;agent_slot_gt 1 4 -1", ""),
    ("agent_slot_gt", "agent_slot_gt 1 1048576 -5", "fails"),
    ("team_slot_gt", "team_slot_gt 1 1 -1", ""),
    ("team_slot_gt", "team_slot_gt 8 1 -1", "fails"),
    (
        "agent_get_item_modifier",
        "assign $a 7;agent_get_item_modifier $a 9;agent_get_item_modifier $b 1;agent_get_item_modifier $c 4",
        "$a=7 $b=-1 $c=0 says",
    ),
    (
        "agent_get_item_slot_modifier",
        "assign $a 7;agent_get_item_slot_modifier $a 0 10;agent_get_item_slot_modifier $a 0 -1;agent_get_item_slot_modifier $b 0 9;agent_get_item_slot_modifier $a 9 0",
        "$a=7 $b=0 says",
    ),
    (
        "agent_get_animation_progress",
        "assign $a 7;agent_get_animation_progress $a 1 2;agent_get_animation_progress $a -1;agent_set_animation 1 1;set_fixed_point_multiplier 1000;agent_set_animation_progress 1 289;agent_get_animation_progress $b 1",
        "$a=7 $b=28 says",
    ),
    ("agent_get_dna", "assign $a 7;agent_get_dna $a 9;agent_get_dna $b 1", "$a=7 $b=1234 says"),
    (
        "agent_get_ground_scene_prop",
        "assign $a 7;agent_get_ground_scene_prop $a 9;agent_get_ground_scene_prop $b 1",
        "$a=7 $b=-1 says",
    ),
    (
        "agent_set_item_slot_ammo",
        "agent_set_item_slot_ammo 1 1 999;agent_get_item_cur_ammo $a 1 1;agent_set_item_slot_ammo 1 1 -1;agent_get_item_cur_ammo $b 1 1;agent_set_item_slot_ammo 1 10 5;agent_set_item_slot_ammo 9 1 5",
        "$a=30 $b=0 says",
    ),
    (
        "agent_get_item_slot_hit_points",
        "assign $a 7;agent_get_item_slot_hit_points $a 0 10;agent_get_item_slot_hit_points $b 0 1;agent_set_item_slot_ammo 1 1 20;agent_get_item_slot_hit_points $c 1 1;agent_get_item_slot_hit_points $a 9 1",
        "$a=7 $b=200 $c=10 says",
    ),
    (
        "agent_set_item_slot_hit_points",
        "agent_set_item_slot_hit_points 0 1 999;agent_get_item_slot_hit_points $a 0 1;agent_set_item_slot_hit_points 1 1 4;agent_get_item_cur_ammo $b 1 1;agent_set_item_slot_hit_points 0 11 4;agent_set_item_slot_hit_points 9 1 4",
        "$a=200 $b=26 says",
    ),
    (
        "agent_get_wielded_item_slot_no",
        "assign $a 7;agent_get_wielded_item_slot_no $a 0 2;agent_get_wielded_item_slot_no $b 0;agent_get_wielded_item_slot_no $c 0 1;agent_get_wielded_item_slot_no $d 1 1;agent_get_wielded_item_slot_no $a 9",
        "$a=7 $b=0 $c=1 $d=-1 says",
    ),
    (
        "agent_get_scale",
        "assign $a 7;agent_get_scale $a 9;agent_get_scale $b 1",
        "$a=7 $b=100 says",
    ),
    (
        "agent_set_forced_lod",
        "agent_set_forced_lod 1 6;agent_set_forced_lod 1 -1;agent_set_forced_lod 9 1",
        "says",
    ),
    (
        "agent_get_item_slot_flags",
        "assign $a 7;agent_get_item_slot_flags $a 0 10;agent_set_item_slot_hit_points 0 1 150;agent_get_item_slot_flags $b 0 1;agent_set_item_slot_modifier 1 1 42;agent_set_item_slot_ammo 1 1 30;agent_get_item_slot_flags $c 1 1;agent_get_item_slot_flags $d 1 7",
        "$a=7 $b=150 $c=704643076 $d=0",
    ),
    (
        "agent_ai_get_move_target_position",
        "position_set_x pos1 500;agent_ai_get_move_target_position pos1 9;position_get_x $a pos1",
        "$a=500 says",
    ),
    (
        "agent_set_horse",
        "agent_set_horse 0 77;agent_get_horse $a 0;agent_get_rider $b 4;agent_set_horse 1 4;agent_get_horse $c 1;agent_set_horse 9 4",
        "$a=-1 $b=-1 $c=4 says",
    ),
    (
        "agent_ai_set_simple_behavior",
        "agent_ai_set_simple_behavior 1 16;agent_ai_set_simple_behavior 1 -1;agent_ai_set_simple_behavior 9 1",
        "says",
    ),
    ("agent_accelerate", "agent_accelerate 1 128;agent_accelerate 9 pos1", "says"),
    (
        "agent_set_item_slot_modifier",
        "agent_set_item_slot_hit_points 0 1 5;agent_set_item_slot_modifier 0 1 43;agent_get_item_slot_hit_points $a 0 1;agent_set_item_slot_modifier 0 1 25;agent_get_item_slot_hit_points $b 0 1;agent_get_item_slot_modifier $c 0 1;agent_set_item_slot_modifier 0 10 1",
        "$a=5 $b=247 $c=25 says",
    ),
    (
        "agent_body_meta_mesh_set_vertex_keys_time_point",
        "agent_body_meta_mesh_set_vertex_keys_time_point 1 4 30;agent_body_meta_mesh_get_current_deform_frame $a 1 4;agent_body_meta_mesh_set_vertex_keys_time_point 1 28 1;agent_body_meta_mesh_set_vertex_keys_time_point 9 1 1",
        "$a=30 says",
    ),
    (
        "agent_body_meta_mesh_set_visibility",
        "agent_body_meta_mesh_set_visibility 1 28 0;agent_body_meta_mesh_set_visibility 1 -1 0;agent_body_meta_mesh_set_visibility 9 1 0",
        "says",
    ),
    (
        "agent_set_personal_animation",
        "agent_set_personal_animation 1 0 2;agent_set_personal_animation 1 -1 1;agent_get_personal_animation $a 1 0",
        "$a=0 says",
    ),
    (
        "agent_get_personal_animation",
        "assign $a 7;agent_get_personal_animation $a 1 2;agent_get_personal_animation $a 9 1;agent_set_personal_animation 1 0 1;agent_get_personal_animation $b 1 0",
        "$a=7 $b=1 says",
    ),
    (
        "agent_set_default_animations",
        "agent_set_personal_animation 1 0 1;agent_set_default_animations 1;agent_get_personal_animation $a 1 0;agent_set_default_animations 9",
        "$a=0 says",
    ),
    (
        "agent_cancel_current_animation",
        "agent_set_animation 1 1;agent_cancel_current_animation 1 2;agent_get_animation $a 1;agent_cancel_current_animation 1 0;agent_get_animation $b 1;agent_cancel_current_animation 9 0",
        "$a=1 $b=-1 says",
    ),
    (
        "agent_get_ranged_damage_modifier",
        "assign $a 7;agent_get_ranged_damage_modifier $a 9;agent_get_ranged_damage_modifier $b 1",
        "$a=7 $b=100 says",
    ),
    ("agent_add_stun", "agent_add_stun 1 0;agent_add_stun 9 100", "says"),
    (
        "agent_body_meta_mesh_deform_in_range",
        "agent_body_meta_mesh_deform_in_range 1 4 -5 30 0;agent_body_meta_mesh_get_current_deform_frame $a 1 4;agent_body_meta_mesh_deform_in_range 1 4 1 2 -1;agent_body_meta_mesh_get_current_deform_frame $b 1 4;agent_body_meta_mesh_deform_in_range 9 4 1 2 1",
        "$a=30 $b=30 says",
    ),
    (
        "agent_body_meta_mesh_deform_in_cycle_loop",
        "agent_body_meta_mesh_deform_in_cycle_loop 1 4 1 2 0;agent_body_meta_mesh_get_current_deform_progress $a 1 4;agent_body_meta_mesh_deform_in_cycle_loop 1 4 -7 20 100;agent_body_meta_mesh_get_current_deform_progress $b 1 4;agent_body_meta_mesh_get_current_deform_frame $c 1 4",
        "$a=100 $b=0 $c=0",
    ),
    (
        "agent_body_meta_mesh_get_current_deform_progress",
        "assign $a 7;agent_body_meta_mesh_get_current_deform_progress $a 1 28;agent_body_meta_mesh_get_current_deform_progress $a 1 3;agent_body_meta_mesh_get_current_deform_progress $a 9 4",
        "$a=7 says",
    ),
    (
        "agent_body_meta_mesh_get_current_deform_frame",
        "assign $a 7;agent_body_meta_mesh_get_current_deform_frame $a 1 -1;agent_body_meta_mesh_get_current_deform_frame $b 1 4",
        "$a=7 $b=0",
    ),
    (
        "agent_set_footstep_sound",
        "agent_set_footstep_sound 1 5 -1;agent_set_footstep_sound 1 0 -1;agent_set_footstep_sound 1 0 99",
        "says",
    ),
    (
        "agent_get_horse_rotation_velocity",
        "assign $a 7;agent_get_horse_rotation_velocity $a 9;agent_get_horse_rotation_velocity $b 4",
        "$a=7 $b=0 says",
    ),
    (
        "agent_get_current_vertical_speed",
        "assign $a 7;agent_get_current_vertical_speed $a 9;agent_get_current_vertical_speed $b 1",
        "$a=7 $b=0 says",
    ),
    (
        "agent_set_current_vertical_speed",
        "agent_set_current_vertical_speed 1 -250;agent_get_current_vertical_speed $a 1;agent_set_current_vertical_speed 9 1",
        "$a=-250 says",
    ),
    (
        "agent_get_position_in_group",
        "position_set_x pos1 500;agent_get_position_in_group pos1 9;position_get_x $a pos1;agent_get_position_in_group 128 1",
        "$a=500 says",
    ),
    (
        "agent_get_current_ai_mesh_face_group",
        "assign $a 7;agent_get_current_ai_mesh_face_group $a 9;agent_get_current_ai_mesh_face_group $b 1",
        "$a=7 $b=-1 says",
    ),
    (
        "agent_set_time_speed_multiplier",
        "agent_set_time_speed_multiplier 1 250;agent_set_time_speed_multiplier 1 -1;agent_get_time_speed_multiplier $a 1;agent_set_time_speed_multiplier 9 1",
        "$a=250 says",
    ),
    (
        "agent_get_time_speed_multiplier",
        "assign $a 7;agent_get_time_speed_multiplier $a 9;agent_get_time_speed_multiplier $b 1",
        "$a=7 $b=100 says",
    ),
    ("agent_kick", "agent_kick 0;agent_kick 9", "says"),
    (
        "agent_set_dropped_items_prune_time",
        "agent_set_dropped_items_prune_time 1 -1;agent_set_dropped_items_prune_time 9 1",
        "says",
    ),
    (
        "agent_set_missile_items_prune_time",
        "agent_set_missile_items_prune_time 1 -1;agent_set_missile_items_prune_time 9 1",
        "says",
    ),
    (
        "agent_set_action_speed_modifier",
        "agent_set_action_speed_modifier 1 1000;agent_set_action_speed_modifier 1 1001;agent_set_action_speed_modifier 1 -1;agent_get_action_speed_modifier $a 1",
        "$a=1000",
    ),
    (
        "agent_get_action_speed_modifier",
        "assign $a 7;agent_get_action_speed_modifier $a 9;agent_get_action_speed_modifier $b 1",
        "$a=7 $b=100 says",
    ),
    ("agent_set_left_hand_weapon_collision", "agent_set_left_hand_weapon_collision 9 1", "says"),
    ("agent_ai_set_can_weapon_switch", "agent_ai_set_can_weapon_switch 9 1", "says"),
    ("agent_ai_set_can_fight", "agent_ai_set_can_fight 9 1", "says"),
    ("agent_fade_out_advanced", "agent_fade_out_advanced 1 -5;agent_fade_out_advanced 9 1", "says"),
    ("agent_fade_in_advanced", "agent_fade_in_advanced 9 1", "says"),
    ("agent_set_voice_sound", "agent_set_voice_sound 1 8 -1;agent_set_voice_sound 9 0 -1", "says"),
    ("agent_set_enable_tilt", "agent_set_enable_tilt 9 0", "says"),
    (
        "agent_set_rider_rotation_angles",
        "agent_set_rider_rotation_angles 0 12 1 1;agent_set_rider_rotation_angles 0 3 9000 4550;agent_get_rider_rotation_angles $a 0 3 0;agent_get_rider_rotation_angles $b 0 3 1;agent_get_rider_rotation_angles $c 0 9 0;agent_set_rider_rotation_angles 9 1 1 1",
        "$a=9000 $b=4550 $c=3724 says",
    ),
    (
        "agent_get_rider_rotation_angles",
        "assign $a 7;agent_get_rider_rotation_angles $a 0 12 0;agent_get_rider_rotation_angles $a 0 1 2;agent_get_rider_rotation_angles $a 9 1 0",
        "$a=7 says",
    ),
    (
        "agent_set_default_rider_rotation_angles",
        "agent_set_rider_rotation_angles 0 5 1 1;agent_set_default_rider_rotation_angles 0;set_fixed_point_multiplier 1;agent_get_rider_rotation_angles $a 0 5 1;agent_set_default_rider_rotation_angles 9",
        "$a=114 says",
    ),
    ("agent_ai_set_can_aim", "agent_ai_set_can_aim 9 1", "says"),
    (
        "agent_set_can_multihit",
        "agent_set_can_multihit 1 1 -4;agent_has_multihit 1;agent_set_can_multihit 9 1",
        "says",
    ),
    ("agent_has_multihit", "agent_has_multihit 9", "says"),
    (
        "agent_has_multihit",
        "agent_set_can_multihit 1 1;agent_set_can_multihit 1 0;agent_has_multihit 1",
        "fails",
    ),
    (
        "agent_set_crush_through",
        "agent_set_crush_through 1 2;agent_set_crush_through 1 3;agent_set_crush_through 1 -1;agent_get_crush_through $a 1",
        "$a=2",
    ),
    (
        "agent_get_crush_through",
        "assign $a 7;agent_get_crush_through $a 9;agent_get_crush_through $b 1",
        "$a=7 $b=0 says",
    ),
    (
        "agent_set_trigger_disabled",
        "agent_set_trigger_disabled 1 -28 1;agent_is_trigger_disabled 1 -28",
        "fails",
    ),
    (
        "agent_set_trigger_disabled",
        "agent_set_trigger_disabled 1 -102 5;agent_set_trigger_disabled 1 -109 1;agent_set_trigger_disabled 1 -109 0;agent_is_trigger_disabled 1 -102;neg|agent_is_trigger_disabled 1 -109;neg|agent_is_trigger_disabled 2 -102",
        "",
    ),
    ("agent_is_trigger_disabled", "agent_is_trigger_disabled 9 -102", "says"),
    (
        "agent_set_can_piercing",
        "agent_set_can_piercing 1 1;agent_has_piercing 1;agent_set_can_piercing 9 1",
        "says",
    ),
    ("agent_has_piercing", "agent_has_piercing 9", "says"),
    ("agent_has_piercing", "agent_has_piercing 1", "fails"),
    (
        "agent_set_bone_rotation",
        "agent_set_bone_rotation 1 99 pos1;agent_set_bone_rotation 9 1 pos1",
        "says",
    ),
    (
        "agent_clear_bone_rotations",
        "agent_clear_bone_rotations 1 -5;agent_clear_bone_rotations 9",
        "says",
    ),
    (
        "agent_add_view_rotation",
        "agent_add_view_rotation 1 100 100;agent_add_view_rotation 9 1 1",
        "says",
    ),
    (
        "agent_set_stand_animation",
        "agent_set_stand_animation 1 -1;agent_set_stand_animation 1 2",
        "says",
    ),
    (
        "agent_set_walk_forward_animation",
        "agent_set_walk_forward_animation 1 1;agent_set_walk_forward_animation 9 1",
        "says",
    ),
    (
        "agent_set_animation_progress",
        "agent_set_animation 1 1;agent_set_animation_progress 1 150;agent_set_animation_progress 1 90 2;agent_get_animation_progress $a 1;agent_set_animation_progress 1 100;agent_get_animation_progress $b 1;agent_set_animation_progress 9 1",
        "$a=50 $b=0 says",
    ),
    (
        "agent_set_scripted_destination_no_attack",
        "agent_set_scripted_destination_no_attack 1 128;agent_is_in_special_mode 1",
        "fails says",
    ),
    (
        "agent_get_attached_scene_prop",
        "assign $a 7;agent_get_attached_scene_prop $a 1 4;agent_get_attached_scene_prop $a 9;agent_get_attached_scene_prop $b 1 3",
        "$a=7 $b=-1 says",
    ),
    (
        "agent_set_attached_scene_prop",
        "agent_set_attached_scene_prop 1 5;agent_get_attached_scene_prop $a 1;agent_set_attached_scene_prop 1 -1 9",
        "$a=-1 says",
    ),
    (
        "agent_set_attached_scene_prop_x",
        "agent_set_attached_scene_prop_x 1 5 4;agent_set_attached_scene_prop_x 9 5",
        "says",
    ),
    (
        "agent_set_attached_scene_prop_y",
        "agent_set_attached_scene_prop_y 1 5 -1;agent_set_attached_scene_prop_y 9 5",
        "says",
    ),
    (
        "agent_set_attached_scene_prop_z",
        "agent_set_attached_scene_prop_z 1 5;agent_set_attached_scene_prop_z 9 5",
        "says",
    ),
    (
        "agent_get_ammo_for_slot",
        "assign $a 7;agent_get_ammo_for_slot $a 1 10;agent_get_ammo_for_slot $b 1 1;agent_get_ammo_for_slot $c 1 9;agent_get_ammo_for_slot $a 9 1",
        "$a=7 $b=30 $c=0 says",
    ),
    (
        "agent_get_item_cur_ammo",
        "assign $a 7;agent_get_item_cur_ammo $a 1 -1;agent_get_item_cur_ammo $b 1 2",
        "$a=7 $b=30",
    ),
    (
        "agent_get_damage_modifier",
        "assign $a 7;agent_get_damage_modifier $a 9;agent_set_damage_modifier 1 79;agent_get_damage_modifier $b 1",
        "$a=7 $b=79 says",
    ),
    (
        "agent_get_accuracy_modifier",
        "agent_set_accuracy_modifier 1 10;agent_get_accuracy_modifier $a 1",
        "$a=10",
    ),
    (
        "agent_get_speed_modifier",
        "agent_set_speed_modifier 1 9;agent_get_speed_modifier $a 1",
        "$a=9",
    ),
    (
        "agent_get_reload_speed_modifier",
        "agent_set_reload_speed_modifier 1 58;agent_get_reload_speed_modifier $a 1",
        "$a=58",
    ),
    (
        "agent_get_use_speed_modifier",
        "agent_set_use_speed_modifier 1 29;agent_get_use_speed_modifier $a 1",
        "$a=29",
    ),
    (
        "agent_ai_get_behavior_target",
        "assign $a 7;agent_ai_get_behavior_target $a 9;agent_ai_get_behavior_target $b 1",
        "$a=7 $b=-1 says",
    ),
    ("mission_cam_set_target_agent", "mission_cam_set_target_agent 9 1", "says"),
    ("mission_cam_clear_target_agent", "mission_cam_clear_target_agent", ""),
    ("mission_cam_set_animation", "mission_cam_set_animation 99", "says"),
];

#[test]
fn people_in_a_mission() {
    check(PEOPLE, |row| {
        let mut ready: Ready = Module::default().script("go", &lines(row.1)).machine();
        ready.machine.mission = Some(Box::new(crate::agents::field(crate::agents::rules())));
        ready.machine.state.slots_mut(Kind::Agent).room(5);
        ready.machine.state.slots_mut(Kind::Team).room(8);
        let holds = ready.run("go");
        wrong(row, &ready.machine, holds, |name| ready.global(name))
    });
}

/// A module with four troops, eight items and five parties, of which the last one is not there. See `Module::write`.
const MAP: &[Row] = &[
    ("item_slot_gt", "item_set_slot 1 2 3;item_slot_gt 1 2 2;item_slot_gt 1 0 -1", ""),
    ("item_slot_gt", "item_slot_gt 99 0 -1", "fails says"),
    ("party_template_slot_gt", "party_template_slot_gt 1 0 -1", ""),
    ("party_template_slot_gt", "party_template_slot_gt 2 0 -1", "fails says"),
    ("troop_slot_gt", "troop_slot_gt 1 1048575 -1", ""),
    ("troop_slot_gt", "troop_slot_gt 1 1048576 -1", "fails"),
    ("troop_slot_gt", "troop_slot_gt -1 0 -1", "fails says"),
    ("faction_slot_gt", "faction_slot_gt 1 0 -1", ""),
    ("faction_slot_gt", "faction_slot_gt 2 0 -1", "fails says"),
    ("quest_slot_gt", "quest_slot_gt 0 0 -1", ""),
    ("quest_slot_gt", "quest_slot_gt 1 0 -1", "fails says"),
    ("scene_slot_gt", "scene_slot_gt 0 0 -1", "fails says"),
    ("party_slot_gt", "party_slot_gt 1 0 -1", ""),
    ("party_slot_gt", "party_slot_gt 1 0 0", "fails"),
    ("party_slot_gt", "party_slot_gt 77 0 -1", "fails says"),
    (
        "set_main_party",
        "set_main_party 77;get_main_party $a;set_main_party 1;get_main_party $b",
        "$a=0 $b=1 says",
    ),
    ("get_main_party", "get_main_party $a", "$a=0"),
    ("is_party_skill", "is_party_skill 42;is_party_skill 3", "fails"),
    (
        "get_campaign_time",
        "assign $a 7;set_campaign_time 250000;get_campaign_time $a;store_current_hours $b",
        "$a=250000 $b=2",
    ),
    ("set_campaign_time", "set_campaign_time 7200000;store_current_day $a", "$a=3"),
    (
        "get_mouse_map_coordinates",
        "position_set_x pos1 500;position_rotate_z pos1 90;get_mouse_map_coordinates pos1;position_get_x $a pos1;position_get_rotation_around_z $b pos1;get_mouse_map_coordinates 128",
        "$a=0 $b=90 says",
    ),
    (
        "troop_get_skill_points",
        "assign $a 7;troop_get_skill_points $a 99;troop_get_skill_points $b 1",
        "$a=7 $b=0 says",
    ),
    (
        "troop_set_skill_points",
        "troop_set_skill_points 1 5;troop_set_skill_points 1 -1;troop_get_skill_points $a 1;troop_set_skill_points -1 5",
        "$a=5 says",
    ),
    ("troop_get_attribute_points", "assign $a 7;troop_get_attribute_points $a -1", "$a=7 says"),
    (
        "troop_set_attribute_points",
        "troop_set_attribute_points 1 5;troop_set_attribute_points 1 -1;troop_get_attribute_points $a 1;troop_set_attribute_points 4 5",
        "$a=5 says",
    ),
    ("troop_get_proficiency_points", "assign $a 7;troop_get_proficiency_points $a 4", "$a=7 says"),
    (
        "troop_set_proficiency_points",
        "troop_set_proficiency_points 1 5;troop_set_proficiency_points 1 -1;troop_get_proficiency_points $a 1;troop_set_proficiency_points 4 5",
        "$a=5 says",
    ),
    ("troop_has_flag", "troop_has_flag 1 17;troop_has_flag 9 1", "says"),
    ("troop_has_flag", "troop_has_flag 1 1", "fails"),
    (
        "troop_set_skill",
        "troop_set_skill 1 3 99;store_skill_level $a 3 1;troop_set_skill 1 3 -5;store_skill_level $b 3 1;troop_set_skill 1 42 5;troop_set_skill 9 3 5",
        "$a=10 $b=0 says",
    ),
    (
        "troop_set_attribute",
        "troop_set_attribute 1 0 -5;store_attribute_level $a 1 0;troop_set_attribute 1 0 500;store_attribute_level $b 1 0;troop_set_attribute 1 4 9;troop_set_attribute 9 0 9",
        "$a=0 $b=500 says",
    ),
    (
        "troop_set_proficiency",
        "troop_set_proficiency 1 0 5000;store_proficiency_level $a 1 0;troop_set_proficiency 1 7 5;troop_set_proficiency 9 0 5",
        "$a=999 says",
    ),
    (
        "item_set_thrust_damage",
        "item_set_thrust_damage_type 7 1;item_set_thrust_damage 7 256;item_get_thrust_damage $a 7;item_get_thrust_damage_type $b 7;item_set_thrust_damage 99 1",
        "$a=0 $b=1 says",
    ),
    (
        "item_set_thrust_damage_type",
        "item_set_thrust_damage_type 7 6;item_get_thrust_damage_type $a 7;item_set_thrust_damage_type -1 1",
        "$a=2 says",
    ),
    (
        "item_set_swing_damage",
        "item_set_swing_damage 7 -1;item_get_swing_damage $a 7;item_set_swing_damage 99 1",
        "$a=255 says",
    ),
    (
        "item_set_swing_damage_type",
        "item_set_swing_damage_type 7 4;item_get_swing_damage_type $a 7;item_set_swing_damage_type 99 1",
        "$a=0 says",
    ),
    (
        "item_set_head_armor",
        "item_set_head_armor 2 -7;item_get_head_armor $a 2;item_set_head_armor 99 1",
        "$a=-7 says",
    ),
    (
        "item_set_body_armor",
        "item_set_body_armor 2 700;item_get_body_armor $a 2;item_set_body_armor 99 1",
        "$a=700 says",
    ),
    (
        "item_set_leg_armor",
        "item_set_leg_armor 2 7;item_get_leg_armor $a 2;item_set_leg_armor 99 1",
        "$a=7 says",
    ),
    (
        "item_set_speed_rating",
        "item_set_speed_rating 7 107;item_get_speed_rating $a 7;item_set_speed_rating 99 1",
        "$a=107 says",
    ),
    (
        "item_set_missile_speed",
        "item_set_missile_speed 7 107;item_get_missile_speed $a 7;item_set_missile_speed 99 1",
        "$a=107 says",
    ),
    ("item_set_horse_blood_particles", "item_set_horse_blood_particles 99 0 0", "says"),
    ("item_set_horse_blood_color", "item_set_horse_blood_color 99 255", "says"),
    ("item_set_horse_skeleton_model", "item_set_horse_skeleton_model 99 \"x\"", "says"),
    ("item_set_horse_skeleton_model", "item_set_horse_skeleton_model 1 s128", "says"),
    (
        "item_get_horse_scale",
        "assign $a 7;item_get_horse_scale $a 99;item_get_horse_scale $b 1;set_fixed_point_multiplier 1000;item_get_horse_scale $c 1",
        "$a=7 $b=100 $c=1000 says",
    ),
    (
        "item_get_shield_height",
        "assign $a 7;item_get_shield_height $a 99;item_get_shield_height $b 1",
        "$a=7 $b=0 says",
    ),
    (
        "party_stack_get_experience",
        "assign $a 7;party_add_members 1 2 5;party_stack_get_experience $a 1 9;party_stack_get_experience $a 77 0;party_stack_get_experience $b 1 0",
        "$a=7 $b=0 says",
    ),
    (
        "party_stack_get_num_upgradeable",
        "assign $a 7;party_add_members 1 2 5;party_stack_get_num_upgradeable $a 1 9;party_stack_get_num_upgradeable $a 77 0;party_stack_get_num_upgradeable $b 1 0",
        "$a=7 $b=0 says",
    ),
    ("party_has_flag", "party_has_flag 77 1", "says"),
    ("party_has_flag", "party_has_flag 1 16", "fails"),
    (
        "party_heal_members",
        "party_add_members 1 2 5;party_wound_members 1 2 4;party_add_prisoners 1 2 3;party_heal_members 1 2 0;party_heal_members 1 2 3;party_stack_get_num_wounded $a 1 1;party_heal_members 1 99 3;party_heal_members 77 2 3",
        "$a=1 says",
    ),
    (
        "party_switch_stacks",
        "party_add_members 1 2 5;party_add_members 1 3 5;party_switch_stacks 1 1 2;party_stack_get_troop_id $a 1 1;party_switch_stacks 1 1 3;party_switch_stacks 1 -1 0;party_stack_get_troop_id $b 1 1;party_switch_stacks 77 0 1",
        "$a=3 $b=3 says",
    ),
    (
        "party_stack_upgrade",
        "party_add_members 1 2 5;party_stack_upgrade 1 1 5 0;party_stack_upgrade 1 9 5 0;party_stack_upgrade 77 0 5 0;party_stack_get_troop_id $a 1 1",
        "$a=2 says",
    ),
    (
        "party_stack_set_num_upgradeable",
        "party_add_members 1 2 5;party_stack_set_num_upgradeable 1 0 99;party_stack_set_num_upgradeable 1 9 1;party_stack_set_num_upgradeable 77 0 1",
        "says",
    ),
    (
        "party_get_banner_icon",
        "assign $a 7;party_get_banner_icon $a 77;party_get_banner_icon $b 1",
        "$a=7 $b=0 says",
    ),
    (
        "party_get_extra_icon",
        "assign $a 7;party_get_extra_icon $a 77;party_get_extra_icon $b 1",
        "$a=7 $b=0 says",
    ),
    (
        "party_get_player_id",
        "assign $a 7;party_get_player_id $a 77;party_get_player_id $b 1;party_get_player_id $c 0",
        "$a=7 $b=-1 $c=-1 says",
    ),
    ("party_is_non_player", "party_is_non_player 1;party_is_non_player 77", "says"),
    ("party_is_non_player", "party_is_non_player 0", "fails"),
    (
        "party_get_current_terrain_variant",
        "assign $a 7;party_get_current_terrain_variant $a 77;party_get_current_terrain_variant $b 1",
        "$a=7 $b=0 says",
    ),
    (
        "str_store_item_id",
        "str_store_string s0 \"old\";str_store_item_id s0 99;str_store_item_id 128 1;str_store_item_id s1 1",
        "s0=old s1=itm_plain_dress says",
    ),
    (
        "str_store_item_mesh_name",
        "str_store_string s0 \"old\";str_store_item_mesh_name s0 -1;str_store_item_mesh_name s1 1",
        "s0=old s1=plain_dress says",
    ),
    (
        "str_store_skill_name",
        "str_store_skill_name 128 1;str_store_skill_name s0 41",
        "s0=Some says",
    ),
    (
        "str_store_skill_desc",
        "str_store_skill_desc 128 1;str_store_skill_desc s0 41",
        "s0=About_it. says",
    ),
    (
        "str_store_module_setting",
        "str_store_string s0 \"old\";str_store_module_setting s0 \"a\" s128;str_store_module_setting s1 \"a\" \"b\"",
        "s0=old s1= says",
    ),
    (
        "str_store_game_variable",
        "str_store_string s0 \"old\";str_store_game_variable s0 s128;str_store_game_variable s1 \"a\"",
        "s0=old s1= says",
    ),
    // Those of the original that WSE2 has changed.
    ("entering_town", "entering_town 1", "fails"),
    ("entering_town", "entering_town 77", "fails"),
    (
        "map_get_land_position_around_position",
        "map_get_land_position_around_position 128 pos1 5;map_get_land_position_around_position pos1 pos1 -1",
        "says",
    ),
    (
        "map_get_land_position_around_position",
        "map_get_land_position_around_position pos1 pos2 5",
        "",
    ),
    (
        "map_get_water_position_around_position",
        "map_get_water_position_around_position pos1 pos2 5",
        "fails",
    ),
    ("party_ignore_player", "party_ignore_player 77 99999999", "says"),
    (
        "party_get_battle_opponent",
        "assign $a 7;party_get_battle_opponent $a 77;party_get_battle_opponent $b 1",
        "$a=7 $b=-1 says",
    ),
    (
        "party_get_skill_level",
        "assign $a 7;party_get_skill_level $a 77 1;assign $b 7;party_get_skill_level $b 1 42",
        "$a=0 $b=0 says",
    ),
    ("store_skill_level", "assign $a 7;store_skill_level $a 1 99", "$a=7 says"),
    (
        "store_num_regular_prisoners",
        "party_add_prisoners 0 2 3;party_add_prisoners 0 1 1;party_add_prisoners 1 2 9;store_num_regular_prisoners $a 1",
        "$a=3",
    ),
    (
        "store_troop_kind_count",
        "party_add_members 0 2 4;party_add_prisoners 0 2 3;store_troop_kind_count $a 2",
        "$a=7",
    ),
    (
        "store_random_party_in_range",
        "store_random_party_in_range $a 1 2;store_random_party_in_range $b 77 99;store_random_party_in_range $c 3 3",
        "$a=1 $b=-1 $c=-1",
    ),
    ("store01_random_parties_in_range", "store01_random_parties_in_range 1 2", "reg0=1 reg1=1"),
    ("store01_random_parties_in_range", "store01_random_parties_in_range 50 60", "reg0=-1 reg1=-1"),
    (
        "store_num_parties_created",
        "assign $a 7;store_num_parties_created $a 9;store_num_parties_destroyed $a 9;store_num_parties_destroyed_by_player $a -1;store_num_parties_created $b 1",
        "$a=7 $b=0 says",
    ),
    (
        "store_random_horse",
        "store_random_horse $a;store_random_equipment $b;store_random_armor $c",
        "$a=-1 $b=-1 $c=-1",
    ),
    (
        "troop_inventory_slot_set_item_amount",
        "troop_inventory_slot_set_item_amount 99 0 5;troop_inventory_slot_set_item_amount 1 999 5;troop_add_item 1 7;troop_inventory_slot_set_item_amount 1 10 0;troop_get_inventory_slot $a 1 10",
        "$a=-1 says",
    ),
    (
        "troop_set_inventory_slot",
        "troop_set_inventory_slot 1 10 7;troop_set_inventory_slot 1 10 99;troop_get_inventory_slot $a 1 10;troop_set_inventory_slot 1 10 -1;troop_get_inventory_slot $b 1 10;troop_set_inventory_slot 9 10 7",
        "$a=7 $b=-1 says",
    ),
    ("troop_set_age", "troop_set_age 99 5", "says"),
    ("set_quest_progression", "set_quest_progression 9 5", "says"),
    ("start_encounter", "start_encounter 77", "says"),
    ("encounter_attack", "encounter_attack;add_gold_to_party 100 1;party_get_slot $a 1 0", "$a=0"),
    ("troop_ensure_inventory_space", "troop_ensure_inventory_space 77 5", "says"),
    ("troop_sort_inventory", "troop_sort_inventory 77", "says"),
    (
        "troop_sort_inventory",
        "troop_clear_inventory 0;troop_add_item 0 2 0;troop_add_item 0 3 0;troop_add_item 0 1 0;troop_sort_inventory 0;troop_get_inventory_slot $a 0 10;troop_get_inventory_slot $b 0 11;troop_get_inventory_slot $c 0 12;troop_get_inventory_slot $d 0 13",
        "$a=3 $b=1 $c=2 $d=-1",
    ),
    ("party_upgrade_with_xp", "party_upgrade_with_xp 77 100", "says"),
    ("party_add_xp", "party_add_xp 77 100", "says"),
    (
        "add_quest_note_from_dialog",
        "add_quest_note_from_dialog 0 16 0;add_quest_note_from_dialog 0 -1 0",
        "",
    ),
    ("add_quest_note_from_dialog", "add_quest_note_from_dialog 99 0 0", "says"),
    ("add_info_page_note_from_dialog", "add_info_page_note_from_dialog 999 0 0", "says"),
    ("set_camera_follow_party", "set_camera_follow_party 77", "says"),
    (
        "troop_set_face_keys",
        "troop_set_face_keys 1 \"00000075090420c5300000000000000560000000000000010000000000000000\";str_store_troop_face_keys s1 1;troop_set_face_keys 1 \"0000000000000000100000000000000650000000000000035c02409057000000\" 1;str_store_troop_face_keys s2 1;str_store_troop_face_keys s3 1 1",
        "s1=00000075090420c5300000000000000560000000000000010000000000000000 s2=00000075090420c5300000000000000560000000000000010000000000000000 s3=0000000000000000100000000000000650000000000000035c02409057000000",
    ),
    (
        "troop_set_face_keys",
        "troop_set_face_keys 77 \"00000075090420c5300000000000000560000000000000010000000000000000\"",
        "says",
    ),
    ("troop_set_face_keys", "troop_set_face_keys 1 s128", "says"),
];

#[test]
fn troops_items_and_parties() {
    check(MAP, |row| {
        let module = Module::default().script("go", &lines(row.1));
        let (mut machine, global) = open("edges", module);
        let go = machine.program().named("go").unwrap();
        let holds = machine.run(go, &[]);
        let machine = &machine;
        wrong(row, machine, holds, |name| match row.1.contains(name) {
            true => global(machine, name),
            false => panic!("{name} is not in {}", row.1),
        })
    });
}

/// A scene with two doors, the props 1 and 4, a wall, which is 3, and a sword that lies there, 5. The agents are those
/// of [`PEOPLE`]. See `props::begin`.
const SCENE: &[Row] = &[
    (
        "scene_set_height_fog",
        "scene_set_height_fog 300 1000 99900;scene_set_height_fog 300 1000 0",
        "",
    ),
    ("scene_set_water_waves", "scene_set_water_waves 200 3000 100", ""),
    ("scene_set_flora_wind", "scene_set_flora_wind 30 1000 400", ""),
    ("scene_rebake_sky_cube", "scene_rebake_sky_cube", ""),
    (
        "scene_set_weather_direction",
        "scene_set_weather_direction 90;scene_set_weather_direction -1",
        "",
    ),
    ("scene_prop_slot_gt", "scene_prop_set_slot 1 2 5;scene_prop_slot_gt 1 2 4", ""),
    ("scene_prop_slot_gt", "scene_prop_slot_gt 99 2 -1", "fails says"),
    ("store_cur_mission_template_no", "store_cur_mission_template_no $a", "$a=0"),
    (
        "set_ally_collision_threshold",
        "set_ally_collision_threshold 101 5;set_ally_collision_threshold 5 -1;set_ally_collision_threshold 60 20",
        "",
    ),
    ("get_spectated_agent_no", "get_spectated_agent_no $a", "$a=-1"),
    (
        "prop_instance_set_forced_lod",
        "prop_instance_set_forced_lod 1 6;prop_instance_set_forced_lod 1 -1;prop_instance_set_forced_lod 99 1",
        "says",
    ),
    (
        "prop_instance_set_variation_id",
        "prop_instance_set_variation_id 1 77;prop_instance_get_variation_id $a 1;prop_instance_set_variation_id 99 1",
        "$a=77 says",
    ),
    (
        "prop_instance_set_variation_id_2",
        "prop_instance_set_variation_id_2 1 -7;prop_instance_get_variation_id_2 $a 1;prop_instance_set_variation_id_2 99 1",
        "$a=-7 says",
    ),
    ("stop_time", "stop_time 1", ""),
    ("missile_get_path_point_position", "missile_get_path_point_position pos1 0 99", "says"),
    ("get_water_level", "get_water_level $a", "$a=0"),
    ("missile_remove_on_hit", "missile_remove_on_hit", ""),
    ("missile_is_valid", "missile_is_valid 99", "fails"),
    (
        "missile_get_cur_position",
        "position_set_x pos1 500;missile_get_cur_position pos1 99;position_get_x $a pos1",
        "$a=500 says",
    ),
    (
        "set_prop_collision_threshold",
        "set_prop_collision_threshold 4 1 2;set_prop_collision_threshold -1 1 2;set_prop_collision_threshold 0 101 2",
        "",
    ),
    ("get_camera_position", "get_camera_position 128", "says"),
    (
        "prop_instance_remove_particle_system",
        "prop_instance_remove_particle_system 1;prop_instance_remove_particle_system 99 1",
        "says",
    ),
    (
        "prop_instance_remove_light",
        "prop_instance_remove_light 1;prop_instance_remove_light 99",
        "says",
    ),
    (
        "prop_instance_get_sound_progress",
        "assign $a 7;prop_instance_get_sound_progress $a 99;prop_instance_get_sound_progress $b 1",
        "$a=7 $b=-1 says",
    ),
    ("set_horse_friendly_fire", "set_horse_friendly_fire 5", ""),
    (
        "cast_ray_agents",
        "assign $a 7;assign reg0 5;cast_ray_agents $a pos1 pos2",
        "fails $a=-1 reg0=5",
    ),
    ("cast_ray_agents", "assign $a 7;cast_ray_agents $a pos1 128", "$a=7 says"),
    (
        "ai_mesh_face_group_translate",
        "ai_mesh_face_group_translate 1 pos1;ai_mesh_face_group_translate 1 128",
        "says",
    ),
    ("shift_entry_point", "shift_entry_point 128;shift_entry_point -1", ""),
    ("missile_remove", "missile_remove 99", "says"),
    (
        "scene_prop_remove",
        "scene_prop_get_num_instances $a 0;scene_prop_remove 1;scene_prop_get_num_instances $b 0;scene_prop_remove 99;scene_prop_remove 5;prop_instance_is_valid 5",
        "$a=2 $b=1 says",
    ),
    ("particle_system_remove", "particle_system_remove", ""),
    (
        "prop_instance_get_scene_prop_kind",
        "assign $a 7;prop_instance_get_scene_prop_kind $a 99;prop_instance_get_scene_prop_kind $b 3",
        "$a=7 $b=1 says",
    ),
    (
        "prop_instance_receive_damage",
        "prop_instance_receive_damage 1 -1 -20;scene_prop_get_hit_points $a 1;prop_instance_receive_damage 1 -1 20 1;scene_prop_get_hit_points $b 1;prop_instance_receive_damage 1 99 5;prop_instance_receive_damage 99 -1 5;scene_prop_get_hit_points $c 1",
        "$a=50 $b=30 $c=30 says",
    ),
    (
        "prop_instance_intersects_with_prop_instance",
        "prop_instance_intersects_with_prop_instance 99 1;prop_instance_intersects_with_prop_instance 1 99",
        "says",
    ),
    (
        "prop_instance_intersects_with_prop_instance",
        "prop_instance_intersects_with_prop_instance 1 1",
        "fails",
    ),
    (
        "prop_instance_get_current_deform_progress",
        "assign $a 7;prop_instance_get_current_deform_progress $a 99;prop_instance_get_current_deform_frame $a 99",
        "$a=7 says",
    ),
    ("scene_prop_enable_after_time", "scene_prop_enable_after_time 99 50", "says"),
    ("cast_ray", "assign $a 7;cast_ray $a pos1 pos2", "fails $a=-1"),
    ("cast_ray", "assign $a 7;cast_ray $a 128 pos2", "$a=7 says"),
    (
        "entry_point_get_position",
        "position_set_x pos1 500;entry_point_get_position pos1 200;position_get_x $a pos1;entry_point_get_position 128 0",
        "$a=500 says",
    ),
    (
        "entry_point_get_position",
        "entry_point_get_position pos1 0;position_get_x $a pos1;shift_entry_point 0;entry_point_get_position pos1 0;position_get_x $b pos1;entry_point_get_position pos1 0 1;position_get_x $c pos1;val_sub $b $a;val_sub $c $a",
        "$b=0 $c=120",
    ),
    (
        "team_get_hold_fire_order",
        "team_give_order 1 0 12;team_get_hold_fire_order $a 1 9;assign $b 7;team_get_hold_fire_order $b 99 0",
        "$a=1 $b=7 says",
    ),
    (
        "team_get_movement_order",
        "team_give_order 1 0 1;team_get_movement_order $a 1 9;assign $b 7;team_get_movement_order $b -1 0",
        "$a=1 $b=7 says",
    ),
    ("team_get_riding_order", "assign $b 7;team_get_riding_order $b 99 0", "$b=7 says"),
    ("team_get_weapon_usage_order", "assign $b 7;team_get_weapon_usage_order $b 99 0", "$b=7 says"),
    (
        "team_get_gap_distance",
        "team_get_gap_distance $a 1 0;team_give_order 1 0 7;team_get_gap_distance $b 1 9;assign $c 7;team_get_gap_distance $c 99 0",
        "$a=4 $b=3 $c=7 says",
    ),
    ("set_jump_mission", "set_jump_mission 99", "says"),
    ("spawn_item_without_refill", "spawn_item_without_refill 99 0", "says"),
    (
        "agent_get_bone_position",
        "position_set_x pos1 500;agent_get_bone_position pos1 0 99;position_get_x $a pos1;agent_get_bone_position pos1 9 1",
        "$a=500 says",
    ),
    ("agent_play_sound", "agent_play_sound 9 0", "says"),
    (
        "agent_set_attached_scene_prop",
        "agent_set_attached_scene_prop 1 4 2 99;agent_get_attached_scene_prop $a 1 2;agent_get_attached_scene_prop $b 1;agent_set_attached_scene_prop 1 -1 2;agent_get_attached_scene_prop $c 1 2",
        "$a=4 $b=-1 $c=-1",
    ),
    ("cur_item_add_mesh", "cur_item_add_mesh \"x\"", ""),
    ("cur_item_set_material", "cur_item_set_material \"x\" 0", ""),
    ("cur_item_mesh_set_color", "cur_item_mesh_set_color 0 255", ""),
    ("cur_item_add_mesh_with_material", "cur_item_add_mesh_with_material \"x\" \"y\"", ""),
    ("cur_item_add_mesh_with_material", "cur_item_add_mesh_with_material s128 \"y\"", "says"),
    ("add_point_light", "add_point_light -1 5", ""),
    ("finish_mission", "finish_mission 99999999999", ""),
    ("question_box", "question_box s128", "says"),
    ("context_menu_add_item", "context_menu_add_item s128 1", "says"),
    (
        "set_spawn_effector_scene_prop_id",
        "set_spawn_effector_scene_prop_id 19 1;set_spawn_effector_scene_prop_id 19 -1;set_spawn_effector_scene_prop_id 20 1;set_spawn_effector_scene_prop_id -1 1",
        "",
    ),
    ("set_spawn_effector_scene_prop_id", "set_spawn_effector_scene_prop_id 0 99", "says"),
    (
        "cur_agent_set_banner_tableau_material",
        "cur_agent_set_banner_tableau_material 999 0",
        "says",
    ),
    (
        "add_point_light_to_entity",
        "set_current_color 100 100 100;add_point_light_to_entity -1 5;add_point_light_to_entity 5 -1;add_point_light_to_entity 5 5 -3",
        "says",
    ),
];

#[test]
fn props_and_what_else_is_in_a_scene() {
    check(SCENE, |row| {
        let module = Module::default().script("go", &lines(row.1));
        let (mut machine, global) = crate::props::begin("edges", module, &[], &[]);
        let things = machine.mission.take().unwrap();
        let mut field = crate::agents::field(things.rules.clone());
        field.set_entry(0, things.entry(0).unwrap());
        (field.things, field.template) = (things.things, things.template);
        machine.mission = Some(Box::new(field));
        let go = machine.program().named("go").unwrap();
        let holds = machine.run(go, &[]);
        let machine = &machine;
        wrong(row, machine, holds, |name| global(machine, name))
    });
}

/// What is asked of the computer of the player, and whether he hears of it. A mistake is written down for the others.
const WISHES: &[(&str, &str)] = &[
    ("shell_open_url \"https://example.com/a?b=1\"", "https://example.com/a?b=1"),
    ("shell_open_url \"HTTP://example.com\"", "HTTP://example.com"),
    ("shell_open_url \"ts3server://example.com\"", "ts3server://example.com"),
    ("shell_open_url \"https://\"", ""),
    ("shell_open_url \"file:///etc/hosts\"", ""),
    ("shell_open_url \"javascript:alert(1)\"", ""),
    ("shell_open_url \"example.com https://example.com\"", ""),
    ("shell_open_url \"https://example.com/a_b\"", "https://example.com/a b"),
    ("shell_open_url s128", ""),
    ("make_screenshot 3 \"after the battle\"", "3|after the battle"),
    ("make_screenshot 4 \"after\"", ""),
    ("make_screenshot -1 \"after\"", ""),
    ("make_screenshot 0 \"\"", ""),
    ("make_screenshot 0 \"../after\"", ""),
    ("make_screenshot 0 \"a..b\"", ""),
    ("make_screenshot 0 \"c:after\"", ""),
    ("make_screenshot 0 s128", ""),
    ("play_bink_file \"Movies/intro.bik\" 500", "Movies/intro.bik|500"),
    ("play_bink_file \"../intro.bik\"", ""),
    ("play_bink_file \"/intro.bik\"", ""),
    ("play_bink_file \"C:\\intro.bik\"", ""),
    ("item_set_horse_skeleton_model 1 \"skel_horse\"", "1|skel horse"),
    ("update_material \"wood\" s128", ""),
    ("update_material \"wood\" \"stone\"", "wood|stone"),
];

#[test]
fn only_what_does_no_harm_is_asked_of_the_computer_of_the_player() {
    let found = |(script, _): &(&str, &str)| {
        let (mut machine, _) = open("wishes", Module::default().script("go", script));
        let go = machine.program().named("go").unwrap();
        assert!(machine.run(go, &[]), "{script}");
        let words = |value: &openwarband_script::Handed| match value {
            openwarband_script::Handed::Number(number) => number.to_string(),
            openwarband_script::Handed::Text(text) => text.clone(),
        };
        let asked = machine.take_events().into_iter().find_map(|event| match event {
            openwarband_script::Event::Asked { values, .. } => {
                Some(values.iter().map(words).collect::<Vec<_>>().join("|"))
            }
            _ => None,
        });
        assert_eq!(asked.is_none(), machine.mistakes().count() == 1, "{script}");
        asked.unwrap_or_default()
    };
    let all: Vec<_> = WISHES.iter().map(found).collect();
    assert_eq!(all, WISHES.iter().map(|(_, told)| *told).collect::<Vec<_>>());
}

/// A server at which player 0 plays, with Ada, who is player 1 and leads it as well. Player 2 is Bo.
const HOSTED: &[Row] = &[
    ("player_slot_gt", "player_set_slot 1 0 5;player_slot_gt 1 0 4", ""),
    ("player_slot_gt", "player_slot_gt 9 0 -1", "fails says"),
    (
        "player_set_skin",
        "player_set_skin 2 0;player_get_gender $a 2;player_set_skin 2 9;player_set_skin 9 0",
        "$a=0 says",
    ),
    (
        "player_stop_controlling_agent",
        "player_stop_controlling_agent 2;player_stop_controlling_agent 9",
        "says",
    ),
    (
        "player_set_banner_id",
        "player_set_banner_id 2 9999;player_get_banner_id $a 2;player_set_banner_id 9 1",
        "$a=9999 says",
    ),
    (
        "player_set_username",
        "player_set_username 2 \"Carl\";str_store_player_username s1 2;player_set_username 2 s128",
        "s1=Carl says",
    ),
    (
        "player_temp_ban",
        "player_temp_ban 2 0;player_temp_ban 1 60;player_temp_ban 0 60;player_is_active 0;player_is_active 1;player_is_active 2;player_temp_ban 2 1;assign $a 1;try_begin;player_is_active 2;assign $a 2;try_end;player_temp_ban 9 60",
        "$a=1 says",
    ),
    (
        "player_get_wse2_version",
        "assign $a 7;player_get_wse2_version $a 9;player_get_wse2_version $b 1",
        "$a=7 $b=1159 says",
    ),
    (
        "player_get_party_id",
        "assign $a 7;player_get_party_id $a 9;player_get_party_id $b 2",
        "$a=7 $b=-1 says",
    ),
    (
        "player_set_party_id",
        "player_set_party_id 2 1;player_get_party_id $a 2;player_set_party_id 2 99;player_set_party_id 9 1;player_set_party_id 2 -1;player_get_party_id $b 2",
        "$a=1 $b=-1 says",
    ),
    (
        "player_get_anticheat_stat",
        "assign $a 7;player_get_anticheat_stat $a 9 0;player_get_anticheat_stat $b 2 99",
        "$a=7 $b=0 says",
    ),
    (
        "player_anticheat_report",
        "player_anticheat_report 2 5;player_is_active 2;player_anticheat_report 9 5",
        "says",
    ),
    (
        "multiplayer_send_chat_message_to_player",
        "multiplayer_send_chat_message_to_player 0 1 \"x\";multiplayer_send_chat_message_to_player 2 9 \"x\";multiplayer_send_chat_message_to_player 2 1 s128",
        "says",
    ),
    (
        "multiplayer_send_composite_message_to_player",
        "multiplayer_send_composite_message_to_player 0 8 3;multiplayer_send_composite_message_to_player 2 8 128;multiplayer_send_composite_message_to_player 9 8 3;multiplayer_send_composite_message_to_player 0 256 3",
        "$heard=1 $kind=8 says",
    ),
    (
        "multiplayer_send_composite_message_to_server",
        "multiplayer_send_composite_message_to_server 255 3;multiplayer_send_composite_message_to_server 256 3;multiplayer_send_composite_message_to_server -1 3;multiplayer_send_composite_message_to_server 8 -1",
        "$heard=1 $kind=255 says",
    ),
    ("multiplayer_get_cur_profile", "multiplayer_get_cur_profile $a", "$a=0"),
    ("multiplayer_get_num_profiles", "multiplayer_get_num_profiles $a", "$a=1"),
    (
        "multiplayer_message_init",
        "multiplayer_message_init 127;multiplayer_message_init 128;multiplayer_message_init -1",
        "says",
    ),
    (
        "multiplayer_message_put_string",
        "multiplayer_message_put_string 3 s128;multiplayer_message_put_string 128 \"x\";str_store_string s1 \"ab\";try_for_range :i 0 9;str_store_string s1 \"{s1}{s1}\";try_end;multiplayer_message_put_string 3 s1;multiplayer_send_composite_message_to_server 1 3;str_length $a s60",
        "$a=299 says",
    ),
    (
        "multiplayer_message_put_int",
        "multiplayer_message_put_int 3 5 33;multiplayer_message_put_int 3 5 0;multiplayer_message_put_int 3 -1 8;multiplayer_message_put_int 128 5;multiplayer_send_composite_message_to_server 2 3",
        "$number=255 says",
    ),
    (
        "multiplayer_message_put_position",
        "position_set_x pos1 1239;position_set_y pos1 -1;multiplayer_message_put_position 3 pos1;multiplayer_send_composite_message_to_server 3 3;position_get_x $a pos60;position_get_y $b pos60;multiplayer_message_put_position 3 128;multiplayer_message_put_position 128 pos1",
        "$a=1239 $b=-1 says",
    ),
    (
        "multiplayer_message_put_coordinate",
        "set_fixed_point_multiplier 1000;position_set_x pos1 1239;position_set_y pos1 -1;multiplayer_message_put_coordinate 3 pos1 1;multiplayer_send_composite_message_to_server 4 3;position_get_x $a pos60;position_get_y $b pos60;multiplayer_message_put_coordinate 128 pos1",
        "$a=1220 $b=-20 says",
    ),
    (
        "multiplayer_cur_message_get_string",
        "str_store_string s1 \"old\";multiplayer_cur_message_get_string s1;multiplayer_send_composite_message_to_server 1 3",
        "s1=old s60= says",
    ),
    (
        "multiplayer_cur_message_get_int",
        "assign $a 7;multiplayer_cur_message_get_int $a;multiplayer_send_composite_message_to_server 2 3",
        "$a=0 $number=0 says",
    ),
    (
        "multiplayer_cur_message_get_position",
        "position_set_x pos1 500;multiplayer_cur_message_get_position pos1;position_get_x $a pos1",
        "$a=500 says",
    ),
    (
        "multiplayer_cur_message_get_coordinate",
        "position_set_x pos1 500;multiplayer_cur_message_get_coordinate pos1;position_get_x $a pos1",
        "$a=500 says",
    ),
    ("multiplayer_cur_profile_get_skin", "multiplayer_cur_profile_get_skin $a", "$a=0"),
    (
        "multiplayer_connect_to_server",
        "multiplayer_connect_to_server \"\" \"x\";multiplayer_connect_to_server s128 \"x\"",
        "says",
    ),
    ("multiplayer_is_campaign", "multiplayer_is_campaign", "fails"),
    (
        "server_set_password_admin",
        "server_set_password_admin \"good1\";server_set_password_admin \"not_so\";server_set_password_admin \"\";server_set_password_admin s128;str_store_server_password_admin s1",
        "s1= says",
    ),
    (
        "server_set_password_private",
        "server_set_password_private \"good1\";server_set_password_private \"n-o\";server_set_password_private \"01234567890123456789012345678901234567890123456789\";str_store_server_password_private s1",
        "s1=good1",
    ),
    ("str_store_server_password_admin", "str_store_server_password_admin 128", "says"),
    ("str_store_server_password_private", "str_store_server_password_private 128", "says"),
    ("server_map_rotation_get_count", "server_map_rotation_get_count $a", "$a=-1"),
    ("server_map_rotation_get_index", "server_map_rotation_get_index $a", "$a=-1"),
    (
        "server_map_rotation_set_index",
        "server_map_rotation_set_index 9;server_map_rotation_get_index $a",
        "$a=-1",
    ),
    ("server_map_rotation_get_map", "server_map_rotation_get_map $a 9", "$a=-1"),
    (
        "server_map_rotation_add_map",
        "server_map_rotation_add_map 1;server_map_rotation_get_count $a;server_map_rotation_add_map 9",
        "$a=-1 says",
    ),
    (
        "server_map_rotation_remove_map",
        "server_map_rotation_remove_map;server_map_rotation_get_count $a",
        "$a=-1",
    ),
    ("server_get_horse_friendly_fire", "server_get_horse_friendly_fire $a", "$a=0"),
    (
        "server_set_horse_friendly_fire",
        "server_set_horse_friendly_fire 5;server_get_horse_friendly_fire $a",
        "$a=1",
    ),
    ("server_get_show_crosshair", "server_get_show_crosshair $a", "$a=1"),
    (
        "server_set_show_crosshair",
        "server_set_show_crosshair 0;server_get_show_crosshair $a",
        "$a=0",
    ),
    ("get_server_option_at_connect", "assign $a 7;get_server_option_at_connect $a 1", "$a=7"),
    (
        "server_set_password_rcon",
        "server_set_password_rcon \"x\";server_set_password_rcon s128",
        "says",
    ),
    (
        "str_store_server_password_rcon",
        "str_store_string s1 \"old\";str_store_server_password_rcon s1;str_store_server_password_rcon 128",
        "s1=old says",
    ),
    (
        "execute_server_console_command",
        "str_store_string s1 \"old\";execute_server_console_command s1 \"help\"",
        "s1=old",
    ),
    (
        "add_anonymous_player",
        "player_get_unique_id $a 2;add_anonymous_player $a \"Nobody\";str_store_player_username s1 2;str_store_player_username s2 2 1;add_anonymous_player $a s128",
        "s1=Nobody s2=Bo says",
    ),
    (
        "remove_anonymous_player",
        "remove_anonymous_player 77;player_get_unique_id $a 2;add_anonymous_player $a \"Nobody\";remove_anonymous_player $a;str_store_player_username s1 2",
        "s1=Bo",
    ),
    (
        "clear_anonymous_players",
        "player_get_unique_id $a 2;add_anonymous_player $a \"Nobody\";clear_anonymous_players;str_store_player_username s1 2",
        "s1=Bo",
    ),
    ("server_set_ghost_mode_advanced", "server_set_ghost_mode_advanced 1 1 0 0 1", ""),
    (
        "server_set_anticheat_option",
        "server_set_anticheat_option 0 9;server_get_anticheat_option $a 0;server_set_anticheat_option 33 0;server_get_anticheat_option $b 33;server_set_anticheat_option 99 5;server_get_anticheat_option $c 99",
        "$a=2 $b=1 $c=0",
    ),
    ("server_get_anticheat_option", "server_get_anticheat_option $a -5", "$a=0"),
    (
        "str_store_player_ip",
        "str_store_string s1 \"old\";str_store_player_ip s1 9;str_store_player_ip 128 1",
        "s1=old says",
    ),
    (
        "str_store_multiplayer_profile_face_keys",
        "str_store_string s1 \"old\";str_store_multiplayer_profile_face_keys s1 9;str_store_multiplayer_profile_face_keys 128 0",
        "s1=old says",
    ),
    ("multiplayer_send_message_to_player", "multiplayer_send_message_to_player 9 1", "says"),
    ("multiplayer_send_2_int_to_player", "multiplayer_send_2_int_to_player 9 1 2 3", "says"),
    ("multiplayer_send_3_int_to_player", "multiplayer_send_3_int_to_player 9 1 2 3 4", "says"),
    ("multiplayer_send_4_int_to_player", "multiplayer_send_4_int_to_player 9 1 2 3 4 5", "says"),
    ("multiplayer_send_string_to_player", "multiplayer_send_string_to_player 9 1 \"x\"", "says"),
    (
        "multiplayer_send_string_to_player",
        "multiplayer_send_string_to_player 2 1 \"x\";multiplayer_send_4_int_to_player 1 1 2 3 4 5",
        "",
    ),
    (
        "player_add_spawn_item",
        "player_add_spawn_item 2 9 1;player_get_item_id $a 2 9;player_add_spawn_item 2 10 1;player_add_spawn_item 2 -1 1",
        "$a=1",
    ),
    (
        "player_add_spawn_item",
        "player_add_spawn_item 2 0 1;player_add_spawn_item 2 0 999;player_get_item_id $a 2 0",
        "$a=1 says",
    ),
    ("player_add_spawn_item", "player_add_spawn_item 9 0 1", "says"),
    (
        "player_get_item_id",
        "assign $a 7;player_get_item_id $a 2 10;player_get_item_id $a 2 -1;player_get_item_id $b 2 0",
        "$a=7 $b=-1",
    ),
    ("player_get_item_id", "assign $a 7;player_get_item_id $a 9 0", "$a=7 says"),
    (
        "multiplayer_set_my_troop",
        "multiplayer_set_my_troop 2;multiplayer_get_my_troop $a;multiplayer_set_my_troop -2;multiplayer_get_my_troop $b;multiplayer_set_my_troop -1;multiplayer_get_my_troop $c",
        "$a=2 $b=2 $c=-1",
    ),
    (
        "server_set_control_block_dir",
        "server_set_control_block_dir 1;server_set_control_block_dir 2;server_get_control_block_dir $a;server_set_control_block_dir 0;server_set_control_block_dir -1;server_get_control_block_dir $b",
        "$a=1 $b=0",
    ),
    (
        "server_set_max_num_players",
        "server_set_max_num_players 50 60;server_set_max_num_players 1;server_set_max_num_players 9999;server_set_max_num_players 40 30;server_get_max_num_players $a",
        "$a=50",
    ),
    ("server_get_anti_cheat", "server_set_anti_cheat 1;server_get_anti_cheat $a", "$a=0"),
    ("server_set_anti_cheat", "server_set_anti_cheat 1", ""),
    (
        "player_set_face_keys",
        "player_set_face_keys 2 \"00000075090420c5300000000000000560000000000000010000000000000000\";str_store_player_face_keys s1 2;player_set_face_keys 2 \"00000075090420c53000000000000005600000000000000100000000000000000\";player_set_face_keys 2 \"12\";str_store_player_face_keys s2 2",
        "s1=00000075090420c5300000000000000560000000000000010000000000000000 s2=00000075090420c5300000000000000560000000000000010000000000000000 says",
    ),
    (
        "player_set_face_keys",
        "player_set_face_keys 9 \"00000075090420c5300000000000000560000000000000010000000000000000\";player_set_face_keys 2 s128",
        "says",
    ),
];

#[test]
fn players_servers_and_messages_that_are_put_together() {
    let skins = "skins_file version 1\n2\n".to_owned()
        + &"man 0\n body calf hand\n head 0 \n0\n 0\n 0  0  0  0  skel 1.0 \n0 0\n0\n".repeat(2);
    let reads = "val_add $heard 1\nstore_script_param $kind 2\ntry_begin\neq $kind 1\nmultiplayer_cur_message_get_string s60\nelse_try\neq $kind 2\nmultiplayer_cur_message_get_int $number 8\nelse_try\neq $kind 3\nmultiplayer_cur_message_get_position pos60\nelse_try\neq $kind 4\nmultiplayer_cur_message_get_coordinate pos60 1\ntry_end";
    check(HOSTED, |row| {
        let skins = skins.clone();
        let module = crate::sites::scenes(Module::default())
            .file("skins.txt", move |_| skins.clone())
            .script("go", &lines(row.1))
            .script("wse_multiplayer_message_received", reads);
        let (mut machine, global) = open("hosted", module);
        let named = |name: &str, is_admin| openwarband_script::Newcomer {
            name: name.into(),
            identity: name.into(),
            is_admin,
            gender: 1,
            ..Default::default()
        };
        machine.host(Some(named("Host", true)));
        machine.join(named("Ada", true)).unwrap();
        machine.join(named("Bo", false)).unwrap();
        let go = machine.program().named("go").unwrap();
        let holds = machine.run(go, &[]);
        let machine = &machine;
        wrong(row, machine, holds, |name| global(machine, name))
    });
}

const FIRST_CODE: &str = "0x0000000030081763000589620000338e00004f2c00005cfb";

/// Scene 1 and its terrain code after a script, which is [`FIRST_CODE`] before it.
const GROUNDS: &[Row] = &[
    ("scene_set_flags", "scene_set_flags 1 -1;scene_set_flags 3 1", "says"),
    ("scene_set_water_level", "scene_set_water_level 3 1", "says"),
    ("scene_set_bounds", "scene_set_bounds 1 5 5 1 1;scene_set_bounds -1 1 1 2 2", "says"),
    (
        "scene_set_outer_terrain",
        "scene_set_outer_terrain 1 s128;scene_set_outer_terrain 3 \"x\"",
        "says",
    ),
    (
        "scene_set_terrain_seed",
        "scene_set_terrain_seed 1 -1;scene_set_terrain_seed 3 1",
        "s2=7fffffff says",
    ),
    ("scene_set_river_seed", "scene_set_river_seed 1 2147483648", "s3=00000000"),
    ("scene_set_flora_seed", "scene_set_flora_seed 1 2147483649", "s4=00000001"),
    ("scene_set_deep_water", "scene_set_deep_water 1 9", "s3=80004f2c"),
    (
        "scene_set_place_river",
        "scene_set_place_river 1 -5;scene_set_place_river 1 2",
        "s5=80058962",
    ),
    ("scene_set_disable_grass", "scene_set_disable_grass 1 9", "s7=00000008"),
    (
        "scene_set_valley_size",
        "scene_set_valley_size 1 0;scene_set_valley_size 1 120",
        "s6=30081763",
    ),
    ("scene_set_hill_height", "scene_set_hill_height 1 999", "s6=30083fe3"),
    ("scene_set_ruggedness", "scene_set_ruggedness 1 -1", "s6=30081763 says"),
    ("scene_set_ruggedness", "scene_set_ruggedness 1 999", "s6=301fd763"),
    ("scene_set_vegetation", "scene_set_vegetation 1 -3;scene_set_vegetation 1 127", "s6=3c681763"),
    ("scene_set_size", "scene_set_size 1 -1 5", "s5=00058962 says"),
    ("scene_set_size", "scene_set_size 1 5000 0", "s5=000003ff"),
    ("scene_set_region_type", "scene_set_region_type 1 16", "s6=00081763"),
    ("scene_set_region_type", "scene_set_region_type 1 -1", "s6=30081763 says"),
    ("scene_set_region_detail", "scene_set_region_detail 1 9", "s7=00000003"),
    ("scene_set_region_detail", "scene_set_region_detail 1 -1", "says"),
    (
        "scene_set_region_variant",
        "scene_set_region_variant 1 200;scene_set_region_variant 3 1",
        "s7=7f000000 says",
    ),
    (
        "scene_set_region_variant",
        "scene_set_region_variant 1 5;scene_set_region_variant 1 -1",
        "s7=00000000",
    ),
];

#[test]
fn what_the_ground_of_a_scene_is_made_from() {
    check(GROUNDS, |row| {
        let module = crate::sites::scenes(Module::default()).script("go", &lines(row.1));
        let (mut machine, global) = open("grounds", module);
        let go = machine.program().named("go").unwrap();
        let holds = machine.run(go, &[]);
        // The numbers of the code, from the one behind, in the registers from the second one on.
        let code = machine.scene_change(1).terrain.unwrap_or_else(|| FIRST_CODE.into());
        for (at, start) in (2..8).zip((2..code.len()).step_by(8).collect::<Vec<_>>().iter().rev()) {
            machine.state.strings[at] = code[*start..start + 8].to_owned();
        }
        let machine = &machine;
        wrong(row, machine, holds, |name| global(machine, name))
    });
}

/// The same scene as of [`SCENE`], which is being changed. On the presentation 0 stand a slider, a text, a button, a
/// combo box of two lines and a text that scrolls.
const SHOWN: &[Row] = &[
    (
        "overlay_get_val",
        "overlay_set_val 0 7;overlay_get_val $a 0;overlay_get_val $b 1;assign $c 7;overlay_get_val $c 9",
        "$a=7 $b=-1 $c=7 says",
    ),
    ("presentation_activate", "presentation_activate 0;presentation_activate 9", "says"),
    (
        "overlay_button_set_type",
        "overlay_button_set_type 2 1 1;overlay_button_set_type 1 1 1;overlay_button_set_type 9 1 1",
        "says",
    ),
    (
        "overlay_get_scroll_pos",
        "overlay_get_scroll_pos $a 1;overlay_get_scroll_pos $b 4;overlay_get_scroll_pos $c 4 1;assign $d 7;overlay_get_scroll_pos $d 9",
        "$a=-1 $b=0 $c=-1 $d=7 says",
    ),
    (
        "overlay_set_scroll_pos",
        "overlay_set_scroll_pos 4 25;overlay_get_scroll_pos $a 4;overlay_set_scroll_pos 4 -5;overlay_get_scroll_pos $b 4;overlay_set_scroll_pos 1 25;overlay_set_scroll_pos 9 25",
        "$a=25 $b=0 says",
    ),
    ("overlay_enable", "overlay_enable 2 0;overlay_enable 9 1", "says"),
    (
        "overlay_item_set_text",
        "overlay_item_set_text 3 1 \"x\";overlay_item_set_text 3 2 \"x\";overlay_item_set_text 1 0 \"x\";overlay_item_set_text 3 0 s128;overlay_item_set_text 9 0 \"x\"",
        "says",
    ),
    (
        "str_store_overlay_text",
        "str_store_string s0 \"old\";str_store_overlay_text s0 9;str_store_overlay_text s1 1",
        "s0=old s1=words says",
    ),
    (
        "start_conversation_presentation",
        "start_conversation_presentation 0;start_conversation_presentation 9",
        "says",
    ),
    (
        "menu_create_new",
        "assign $a 7;menu_create_new $a s128 \"none\";menu_create_new $b \"x\" \"none\" 0 999999",
        "$a=7 $b=0 says",
    ),
    (
        "menu_add_item",
        "menu_create_new $b \"x\" \"none\";menu_add_item $b s128;menu_add_item 99 \"x\"",
        "$b=0 says",
    ),
    ("menu_clear_items", "menu_clear_items 99", "says"),
    (
        "menu_clear_generated",
        "menu_create_new $b \"x\" \"none\";menu_clear_generated;menu_add_item $b \"x\"",
        "$b=0 says",
    ),
    (
        "edit_mode_get_num_selected_prop_instances",
        "edit_mode_get_num_selected_prop_instances $a",
        "$a=0",
    ),
    (
        "edit_mode_get_selected_prop_instance",
        "edit_mode_select_prop_instance 1;edit_mode_get_selected_prop_instance $a 0;edit_mode_get_selected_prop_instance $b 1;edit_mode_get_selected_prop_instance $c -1",
        "$a=1 $b=-1 $c=-1",
    ),
    (
        "edit_mode_select_prop_instance",
        "edit_mode_select_prop_instance 1;edit_mode_select_prop_instance 1;edit_mode_select_prop_instance 99;edit_mode_get_num_selected_prop_instances $a",
        "$a=1 says",
    ),
    (
        "edit_mode_deselect_prop_instance",
        "edit_mode_select_prop_instance 1;edit_mode_set_highlighted_prop_instance 1;edit_mode_deselect_prop_instance 1;edit_mode_get_highlighted_prop_instance $a;edit_mode_deselect_prop_instance 99",
        "$a=-1 says",
    ),
    (
        "edit_mode_get_highlighted_prop_instance",
        "edit_mode_get_highlighted_prop_instance $a",
        "$a=-1",
    ),
    (
        "edit_mode_set_highlighted_prop_instance",
        "edit_mode_select_prop_instance 1;edit_mode_set_highlighted_prop_instance 1;edit_mode_get_highlighted_prop_instance $a;edit_mode_set_highlighted_prop_instance 4;edit_mode_get_highlighted_prop_instance $b",
        "$a=1 $b=-1",
    ),
    ("edit_mode_set_enabled", "edit_mode_set_enabled 5;is_edit_mode_enabled", ""),
    ("edit_mode_in_edit_objects_mode", "edit_mode_in_edit_objects_mode", "fails"),
    ("edit_mode_get_mode", "edit_mode_get_mode $a", "$a=0"),
    ("edit_mode_window_open", "edit_mode_window_open", "fails"),
    ("reload_item_kinds", "reload_item_kinds 1 s128;reload_item_kinds 1 \"../x\"", "says"),
    ("reload_troops", "reload_troops 1 s128;reload_troops 1 \"..\"", "says"),
    ("reload_parties", "reload_parties 1 \"c:x\"", "says"),
    (
        "overlay_set_container_overlay",
        "create_text_overlay $n \"in\";overlay_set_container_overlay $n 4;overlay_set_container_overlay $n -1",
        "",
    ),
    ("overlay_set_container_overlay", "overlay_set_container_overlay 1 0", "says"),
];

#[test]
fn screens_menus_and_tables_that_are_read_again() {
    let opens = "create_slider_overlay $x 0 100\ncreate_text_overlay $x \"words\"\ncreate_game_button_overlay $x \"press\"\ncreate_combo_button_overlay $x\noverlay_add_item $x \"one\"\noverlay_add_item $x \"two\"\ncreate_text_overlay $x \"long\" 8192\nposition_set_x pos9 10\nposition_set_y pos9 10\noverlay_set_area_size $x pos9";
    check(SHOWN, |row| {
        let module = Module::default().script("opens", opens).script("go", &lines(row.1)).file(
            "presentations.txt",
            |module| {
                let opens = module.operations("opens");
                format!("presentationsfile version 1\n1\nprsnt_one 0 0 1\n-60.000000  {opens}\n\n")
            },
        );
        let (mut machine, global) = crate::props::begin("shown", module, &[], &[]);
        machine.editing.is_on = true;
        machine.screens.open(crate::screens::opened(0)).unwrap();
        crate::shown::call(&mut machine, "opens");
        let go = machine.program().named("go").unwrap();
        let holds = machine.run(go, &[]);
        let machine = &machine;
        wrong(row, machine, holds, |name| global(machine, name))
    });
}

/// Operations of WSE2 without a row above, and why.
const ELSEWHERE: &[(&str, &str)] = &[
    ("break_loop", "rules::loops_can_be_left_and_rounds_skipped"),
    ("continue_loop", "rules::loops_can_be_left_and_rounds_skipped"),
    ("set_forced_lod", "hits::scripts_give_things_other_meshes_materials_and_colours"),
    (
        "conversation_screen_auto_update_choice",
        "shown::a_talk_goes_on_by_itself_where_there_is_nothing_to_choose",
    ),
    ("play_bink_file", "WISHES"),
    ("shell_open_url", "WISHES"),
    ("make_screenshot", "WISHES"),
    ("update_material", "WISHES"),
    ("show_hud", "it has one value, which can be any"),
    ("set_show_use_tooltip", "it has nothing to say about a kind that is not there"),
    ("set_show_crosshair", "it has one value, which can be any"),
    ("skin_set_blood_color", "it is only told"),
    ("skeleton_model_set_bone_body_section", "it is only told"),
    ("skeleton_model_clean_body_sections", "it is only told"),
];

#[test]
fn every_operation_runs_and_those_of_wse2_have_an_edge_that_is_looked_at() {
    let (machine, _) = open("all", Module::default());
    let all = openwarband_script::operations();
    let lacking: Vec<_> =
        all.iter().filter(|own| !machine.can(own.code)).map(|own| own.name).collect();
    assert_eq!(lacking, [""; 0]);
    let rows = [PLAIN, DATA, PEOPLE, MAP, SCENE, HOSTED, GROUNDS, SHOWN];
    let looked_at = |name: &str| {
        rows.iter().flat_map(|table| table.iter()).any(|row| row.0 == name)
            || ELSEWHERE.iter().any(|(own, _)| *own == name)
    };
    let added = all.iter().filter(|own| own.added);
    let without: Vec<_> = added.map(|own| own.name).filter(|name| !looked_at(name)).collect();
    assert_eq!(without, [""; 0]);
}
