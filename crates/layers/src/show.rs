//! Values, rows and operations as authors write them.

use crate::{
    blocks,
    change::{WEAPONS, shown_field},
    rules,
    tables::Tables,
    things,
};
use openwarband_module::{Block, Row, Shape, Size, Value, What};

/// The longest line that is not divided.
const WIDE: usize = 100;
/// What nobody can change in a thing.
pub const FIXED: [&str; 3] = ["id", "number", "same_number"];

pub fn value(
    tables: &mut Tables,
    file: &str,
    lists: &[&str],
    field: &str,
    value: &Value,
) -> String {
    match value {
        Value::Whole(number) => whole(tables, file, lists, field, *number),
        // More than numbers in Lua can hold.
        Value::Large(number) => format!("\"{number:#x}\""),
        Value::Real(real) if real.power == 0 => {
            let text = real.to_string();
            let short = match text.contains('.') {
                true => text.trim_end_matches('0').trim_end_matches('.'),
                false => &text,
            };
            if matches!(short, "" | "-" | "-0") { "0".into() } else { short.to_owned() }
        }
        Value::Real(real) => real.to_string(),
        Value::Text(text) => quoted(&text.show().replace('_', " ")),
        Value::Block(block) => operations(tables, block),
        Value::Rows(rows) => list(tables, file, lists, field, rows),
    }
}

/// The rows of a list, by the names that stand elsewhere if they have such.
fn list(tables: &mut Tables, file: &str, lists: &[&str], field: &str, rows: &[Row]) -> String {
    if let Some(parts) = keyed(tables, file, field, rows) {
        return braces(&parts);
    }
    let lists: Vec<_> = lists.iter().copied().chain([field]).collect();
    // Places that are free are left out where there are always as many.
    let mut there = rows.len();
    if let Some((shape, Size::Always(_))) = shape(tables, file, &lists) {
        let blank = rules::blank(shape, file, &lists);
        let last = rows.iter().rposition(|row| !rules::is_free(row, &blank));
        // Without a sign of being free, such as -1, an empty one is as good as others.
        if blank.0.first().is_some_and(|(_, value)| *value == Value::Whole(-1)) {
            there = last.map_or(0, |last| last + 1);
        }
    }
    let rows: Vec<_> = rows[..there].iter().map(|own| element(tables, file, &lists, own)).collect();
    braces(&rows)
}

/// What the rows of a list have in them, and how many there are.
pub fn shape(tables: &mut Tables, file: &str, lists: &[&str]) -> Option<(Shape, Size)> {
    let mut shape =
        tables.table(openwarband_module::names().find(|own| *own == file)?).ok()?.shape();
    let mut size = Size::Free;
    for list in lists {
        let Some((_, What::Rows(row, own))) = shape.get(list) else { return None };
        (shape, size) = (row, own);
    }
    Some((shape, size))
}

/// Lists that authors change by names.
pub fn keyed(tables: &mut Tables, file: &str, list: &str, rows: &[Row]) -> Option<Vec<String>> {
    let number = |row: &Row| row.whole("points").unwrap_or(0);
    Some(match (file, list) {
        ("troops.txt", "skills") => {
            let kind = things::kind_of("skl_")?;
            let points = rows.iter().map(number);
            let levels: Vec<_> =
                points.flat_map(|word| (0..8).map(move |at| word >> (at * 4) & 15)).collect();
            let levels = levels.into_iter().zip(0..).filter(|(level, _)| *level > 0);
            levels
                .filter_map(|(level, at)| Some(format!("{} = {level}", tables.name(kind, at)?)))
                .collect()
        }
        ("troops.txt", "proficiencies") => {
            let points = WEAPONS.iter().zip(rows);
            points.map(|(weapon, row)| format!("{weapon} = {}", number(row))).collect()
        }
        ("troops.txt", "faces") => {
            let face = |rows: &[Row]| -> String {
                rows.iter().map(|row| format!("{:016x}", row.whole("key").unwrap_or(0))).collect()
            };
            let faces = rows.chunks(4).zip(1..);
            faces.map(|(rows, at)| format!("face_{at} = \"0x{}\"", face(rows))).collect()
        }
        ("factions.txt", "relations") => {
            let kind = things::kind_of("fac_")?;
            let relations = rows.iter().map(|row| row.real("relation").unwrap_or(0.0)).zip(0..);
            relations
                .filter(|(relation, _)| *relation != 0.0)
                .filter_map(|(relation, at)| {
                    Some(format!("{} = {relation}", tables.name(kind, at)?))
                })
                .collect()
        }
        _ => return None,
    })
}

/// A row of a list: its values one after the other if it has nothing else.
pub fn element(tables: &mut Tables, file: &str, lists: &[&str], own: &Row) -> String {
    let simple = |value: &Value| !matches!(value, Value::Rows(_) | Value::Block(_));
    let fields: Vec<_> = own.0.iter().filter(|(name, _)| !name.starts_with('(')).collect();
    if !fields.iter().all(|(_, value)| simple(value)) {
        return row(tables, file, lists, own);
    }
    let parts: Vec<_> =
        fields.iter().map(|(name, own)| value(tables, file, lists, name, own)).collect();
    match &*parts {
        [one] => one.clone(),
        _ => braces(&parts),
    }
}

/// A text of Lua.
pub fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

fn whole(tables: &mut Tables, file: &str, lists: &[&str], field: &str, number: i64) -> String {
    let state = matches!((file, field), ("conversation.txt", "state" | "next_state"));
    if state
        && let Ok(at) = usize::try_from(number)
        && let Ok(table) = tables.table("dialog_states.txt")
        && let Some(name) = table.rows("states").get(at).and_then(|row| row.text("name"))
    {
        return quoted(&name.show());
    }
    if (file, field) == ("sounds.txt", "file")
        && let Ok(at) = usize::try_from(number)
        && let Ok(table) = tables.table("sounds.txt")
        && let Some(name) = table.rows("files").get(at).and_then(|row| row.text("file"))
    {
        return quoted(&name.show());
    }
    // In these, 0 is nobody.
    let nobody = matches!(field, "upgrade" | "other_upgrade" | "menu" | "sound") && number == 0;
    if let Some(kind) = things::reference(file, lists, field)
        && !nobody
        && let Some(name) = tables.name(kind, number)
    {
        return quoted(&name);
    }
    let flags = matches!(field, "flags" | "capabilities" | "modifiers" | "personality" | "color");
    match number {
        // Beyond this, numbers in Lua lose digits.
        _ if number.unsigned_abs() >= 1 << 53 => format!("\"{number:#x}\""),
        4097.. if flags => format!("{number:#x}"),
        _ => number.to_string(),
    }
}

pub fn operations(tables: &mut Tables, block: &Block) -> String {
    braces(&blocks::show(tables, block))
}

/// Something in braces, in one line if it is short.
pub fn braces(parts: &[String]) -> String {
    let length: usize = parts.iter().map(|part| part.len() + 2).sum();
    if parts.is_empty() {
        return "{}".into();
    }
    if length < WIDE && !parts.iter().any(|part| part.contains('\n')) {
        return format!("{{ {} }}", parts.join(", "));
    }
    let inside: String =
        parts.iter().map(|part| format!("\t{},\n", part.replace('\n', "\n\t"))).collect();
    format!("{{\n{inside}}}")
}

/// A row with the names of its fields. Those of things leave out what nobody can change.
pub fn row(tables: &mut Tables, file: &str, lists: &[&str], row: &Row) -> String {
    braces(&fields(tables, file, lists, row))
}

/// The fields of a row that somebody can change, each with its value.
pub fn fields(tables: &mut Tables, file: &str, lists: &[&str], row: &Row) -> Vec<String> {
    (row.0.iter())
        .filter(|(name, _)| !name.starts_with('('))
        .filter(|(name, _)| lists.len() != 1 || !FIXED.contains(name))
        .map(|(name, own)| {
            let shown = value(tables, file, lists, name, own);
            format!("{} = {shown}", shown_field(name))
        })
        .collect()
}
