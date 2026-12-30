//! Tables that are read, changed and written, with small modules made up for it.

use openwarband_module::{Real, Row, Value, names, read};

const SCRIPTS: &str = "scriptsfile version 1\r\n2\r\ngame_start -1\r\n 2 2133 2 144115188075855872 -5 4 0 \r\nend -1\r\n 0 \r\n";

#[test]
fn a_script_is_added_and_the_number_of_scripts_follows() {
    let mut table = read("scripts.txt", SCRIPTS.into()).unwrap();
    let start = table.rows("scripts")[0].block("do").unwrap();
    let operations: Vec<_> = start.iter().collect();
    assert_eq!(operations, [(2133, &[2 << 56, -5][..]), (4, &[][..])]);
    let mut row = table.rows("scripts")[1].clone();
    *row.get_mut("id").unwrap() = Value::Text("probe".into());
    let Some(Value::Block(block)) = row.get_mut("do") else { panic!() };
    block.push(1, [13 << 56]);
    assert_eq!(table.append("scripts", row).unwrap(), 2);
    let text = String::from_utf8(table.write().unwrap()).unwrap();
    let more = "probe -1\r\n 1 1 1 936748722493063168 \r\n";
    assert_eq!(text, SCRIPTS.replace("1\r\n2\r\n", "1\r\n3\r\n") + more);
    assert_eq!(read("scripts.txt", text.into()).unwrap().rows("scripts").len(), 3);
}

#[test]
fn only_the_row_that_has_changed_is_written_anew() {
    // Somebody has spaced this by hand.
    let text = "partiesfile version 1\n2 2\n 1 0 0  p_a A 0 0 0 0 0 0 0 0 0 1.5 2 1.5 2 1.5 2 0.0 1 5 1 0 0 \n0.000000\n 1 1 1 p_b B 0 0 0 0 0 0 0 0 0 0.0 0.0 0.0 0.0 0.0 0.0 0.0 0 \n0.000000\n";
    let mut table = read("parties.txt", text.into()).unwrap();
    assert_eq!(table.write().unwrap(), text.as_bytes());
    assert_eq!(table.differences().unwrap().words, 0);
    let party = table.row_mut("parties", 1).unwrap();
    *party.get_mut("x").unwrap() = Value::Real(Real::from(17.25));
    let changed = String::from_utf8(table.write().unwrap()).unwrap();
    assert_eq!(
        changed,
        text.replace("0.0 0.0 0.0 0.0 0.0 0.0 0.0 0 ", "0.0 0.0 0.0 0.0 17.250000 0.0 0.0 0 ")
    );
}

#[test]
fn what_is_wrong_is_told_with_its_line_and_its_name() {
    let broken = SCRIPTS.replace("2133 2", "2133 two");
    let problem = read("scripts.txt", broken.into()).unwrap_err();
    assert_eq!(
        problem.to_string(),
        "scripts.txt:4: scripts 0 (game_start): `do` is two, and no whole number"
    );
    let short = "partytemplatesfile version 1\n2\npt_none none 2 0 1 7 -1 -1 -1 -1 -1 -1 \n";
    let problem = read("party_templates.txt", short.into()).unwrap_err();
    assert!(problem.what.contains("the file ends where `id` should be"), "{problem}");
    assert!(read("troops.txt", "troopsfile version 9\n0 ".into()).is_err());
    assert!(read("nothing.txt", vec![]).is_err());
    // Numbers of things that nobody has.
    for count in ["-1", "99999999999", "18446744073709551615"] {
        assert!(read("skills.txt", format!("{count}\n").into()).is_err(), "{count}");
    }
}

#[test]
fn names_with_spaces_and_empty_lines_do_not_move_the_others() {
    let text = "first\r\nfirst_time variable\r\n\r\nlast\r\n";
    let table = read("variables.txt", text.into()).unwrap();
    let names: Vec<_> =
        table.rows("variables").iter().map(|row| row.text("name").unwrap().show()).collect();
    assert_eq!(names, ["first", "first_time variable", "", "last"]);
    assert_eq!(table.differences().unwrap(), Default::default());
}

#[test]
fn numbers_keep_how_they_were_written() {
    let text = "2\n-4.014206E+100 -0.000000 7.613611E+090\n1e5 5 0.0\n0\n";
    let table = read("map.txt", text.into()).unwrap();
    assert_eq!(table.write().unwrap(), text.as_bytes());
    let first = &table.rows("vertices")[0];
    assert_eq!(first.real("z"), Some(7.613611e90));
    // Only the small letter of the power is lost.
    assert_eq!(table.differences().unwrap().words, 1);
}

#[test]
fn a_row_needs_all_of_its_values() {
    let mut table = read("skills.txt", "0\n".into()).unwrap();
    let mut row = Row(vec![("id", Value::Text("skl_swim".into()))]);
    assert!(table.append("skills", row.clone()).is_err());
    row.0.extend([
        ("name", Value::Text("Swimming".into())),
        ("flags", Value::Whole(0)),
        ("most", Value::Whole(10)),
        ("text", Value::Text("Keeps_you_up".into())),
    ]);
    table.append("skills", row).unwrap();
    assert_eq!(table.write().unwrap(), b"1\nskl_swim Swimming 0 10 Keeps_you_up\n");
    assert!(names().all(|name| openwarband_module::layout(name).is_some()));
}

#[test]
fn rows_that_nobody_numbers_can_change_places_and_go() {
    let text = "simple_triggers_file version 1\r\n3\r\n1.000000  1 4 0 \r\n2.000000  0 \r\n3.5  1 3 0 \r\n";
    let mut table = read("simple_triggers.txt", text.into()).unwrap();
    let mut new = table.rows("triggers")[1].clone();
    *new.get_mut("interval").unwrap() = Value::Real(24.0.into());
    table.append("triggers", new).unwrap();
    table.arrange("triggers", &[3, 2, 0]);
    let written = String::from_utf8(table.write().unwrap()).unwrap();
    // Rows of the file keep how they were written.
    assert_eq!(
        written,
        "simple_triggers_file version 1\r\n3\r\n24.000000  0 \r\n3.5  1 3 0 \r\n1.000000  1 4 0 \r\n"
    );
    let again = read("simple_triggers.txt", written.into()).unwrap();
    assert_eq!(again.rows("triggers"), table.rows("triggers"));
    table.arrange("nothing", &[0]);
}

#[test]
fn a_list_can_lose_all_of_its_rows() {
    let text = "triggersfile version 1\n1\n1.000000 0.000000 0.000000  0  0 \n";
    let mut table = read("triggers.txt", text.into()).unwrap();
    table.arrange("triggers", &[]);
    let written = table.write().unwrap();
    assert_eq!(String::from_utf8_lossy(&written), "triggersfile version 1\n0\n \n");
    assert!(read("triggers.txt", written).unwrap().rows("triggers").is_empty());
}
