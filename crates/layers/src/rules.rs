//! What the compiler of the public module system does by itself when it writes a table: values that stand there
//! twice, and what somebody gets who leaves something out.

use openwarband_module::{Kind, Real, Row, Shape, Size, Text, Value, What};

/// Values that are something else than 0 or `none` if nobody gives them.
#[rustfmt::skip]
const USUAL: &[(&str, &[&str], &str, &str)] = &[
    ("item_kinds1.txt", &["items"], "abundance", "100"),
    // `def_attrib`
    ("troops.txt", &["troops"], "strength", "5"),
    ("troops.txt", &["troops"], "agility", "5"),
    ("troops.txt", &["troops"], "intelligence", "4"),
    ("troops.txt", &["troops"], "charisma", "4"),
    ("troops.txt", &["troops"], "level", "1"),
    ("troops.txt", &["troops"], "image", "0"),
    ("troops.txt", &["troops", "items"], "item", "-1"),
    ("party_templates.txt", &["templates", "members"], "troop", "-1"),
    ("parties.txt", &["parties"], "active", "1"),
    ("menus.txt", &["menus", "options"], "door", "."),
    ("conversation.txt", &["lines"], "text", "NO_TEXT"),
    ("conversation.txt", &["lines"], "voice", "NO_VOICEOVER"),
    ("scenes.txt", &["scenes"], "terrain", "0"),
    ("scenes.txt", &["scenes"], "surroundings", "0"),
    // The module system has none for these. Most scenes of Native are made so.
    ("scenes.txt", &["scenes"], "high_x", "100"),
    ("scenes.txt", &["scenes"], "high_y", "100"),
    ("scenes.txt", &["scenes"], "water", "-100"),
    ("map_icons.txt", &["icons"], "scale", "1"),
    ("scripts.txt", &["scripts"], "interval", "-1"),
];

/// Fields that follow others: the file, the list, a field, and the one that gets the same value.
#[rustfmt::skip]
const TWINS: &[(&str, &str, &str, &str)] = &[
    ("item_kinds1.txt", "items", "name", "plural"),
    ("parties.txt", "parties", "personality", "same_personality"),
    ("parties.txt", "parties", "target", "same_target"),
    ("parties.txt", "parties", "x", "target_x"),
    ("parties.txt", "parties", "y", "target_y"),
    ("parties.txt", "parties", "x", "same_target_x"),
    ("parties.txt", "parties", "y", "same_target_y"),
];

/// The fields that follow one of a row in the first list of a table.
pub fn twins(file: &str, lists: &[&str], field: &str) -> impl Iterator<Item = &'static str> {
    let is_it = move |known: &&(&str, &str, &str, &str)| {
        lists == [known.1] && known.0 == file && known.2 == field
    };
    TWINS.iter().filter(is_it).map(|known| known.3)
}

pub fn real(value: f64) -> Real {
    let mut digits = 6;
    while digits < 12 && format!("{value:.digits$}").parse() != Ok(value) {
        digits += 1;
    }
    Real { value, digits: digits as u8, power: 0 }
}

/// A row in which nobody has written anything yet.
pub fn blank(shape: Shape, file: &str, lists: &[&str]) -> Row {
    let value = |name: &'static str, what: What| match what {
        What::Value(kind) => {
            let usual = USUAL.iter().find(|u| u.0 == file && u.1 == lists && u.2 == name);
            let usual = usual.map(|usual| usual.3);
            let number = || usual.map_or(0, |usual| usual.parse().expect("a whole number"));
            match kind {
                Kind::Whole => Value::Whole(number()),
                Kind::Real => Value::Real(match (file, number()) {
                    ("scripts.txt", number) => Real { value: number as f64, digits: 0, power: 0 },
                    (_, number) => Real::from(number as f64),
                }),
                Kind::Word => Value::Text(Text::from(usual.unwrap_or("none"))),
                Kind::Rest => Value::Text(Text::default()),
                Kind::Block => Value::Block(Default::default()),
            }
        }
        What::Rows(row, size) => {
            let inner: Vec<_> = lists.iter().copied().chain([name]).collect();
            let count = if let Size::Always(count) = size { count } else { 0 };
            Value::Rows(vec![blank(row, file, &inner); count])
        }
    };
    Row(shape.all().into_iter().map(|(name, what)| (name, value(name, what))).collect())
}

/// Whether a place of a list that always has as many is still free.
pub fn is_free(row: &Row, blank: &Row) -> bool {
    match (row.0.first(), blank.0.first()) {
        (Some((_, own)), Some((_, usual))) => own == usual,
        _ => false,
    }
}

/// About how much memory a row takes.
pub fn weight(row: &Row) -> usize {
    let value = |value: &Value| match value {
        Value::Rows(rows) => rows.iter().map(weight).sum(),
        Value::Block(block) => block.iter().map(|(_, values)| 12 + values.len() * 8).sum(),
        Value::Text(text) => text.0.len(),
        _ => 0,
    };
    24 + row.0.iter().map(|(_, own)| 40 + value(own)).sum::<usize>()
}
