//! `plugin.lua` of plugins that work it out with Lua instead of writing plain data.

use super::texts::Allowance;
use mlua::Value;
use openwarband_table::{Kind, MOST_DEPTH, Table, Value as Plain, parse};
use openwarband_words::say;

pub use openwarband_layers::{
    Choice, Manifest, Order, Place, Said, Setting, Version, Wanted, sort,
};

/// Entries and bytes of a whole manifest.
const ALL_ENTRIES: usize = 5000;
const ALL_BYTES: usize = 500_000;

/// The table that Lua has made, without what is no data. The error is a sentence.
pub fn plain(table: &mlua::Table) -> Result<Table, String> {
    copy(table, "", &Allowance::new(ALL_ENTRIES, ALL_BYTES), 0)
}

fn copy(
    table: &mlua::Table,
    path: &str,
    allowance: &Allowance,
    depth: usize,
) -> Result<Table, String> {
    if depth >= MOST_DEPTH {
        let why = say!("more than {MOST_DEPTH} tables in each other", "表套了超过 {MOST_DEPTH} 层");
        return Err(why.to_string());
    }
    // What a value looks like as text gives it a place in the file, and it has none here.
    let value = |kind| {
        let mut plain = parse("{ x = nil }").expect("this is a table").named.remove(0).1;
        plain.kind = kind;
        plain.line = 0;
        plain
    };
    let read = |own: &Value, path: &str| -> Result<Plain, String> {
        Ok(value(match own {
            Value::Boolean(truth) => Kind::Truth(*truth),
            Value::Integer(number) => Kind::Number(*number as f64),
            Value::Number(number) => Kind::Number(*number),
            Value::String(text) => {
                allowance.take(path, 0, text.as_bytes().len())?;
                Kind::Text(text.to_string_lossy())
            }
            Value::Table(table) => Kind::Table(copy(table, path, allowance, depth + 1)?),
            _ => Kind::Nothing,
        }))
    };
    let mut plain = Table::default();
    let count = table.raw_len();
    for at in 1..=count {
        allowance.take(path, 1, 0)?;
        let own = table.raw_get::<Value>(at).map_err(|error| error.to_string())?;
        plain.listed.push(read(&own, path)?);
    }
    for pair in table.pairs::<Value, Value>() {
        let (key, own) = pair.map_err(|error| error.to_string())?;
        let Value::String(key) = key else { continue };
        allowance.take(path, 1, key.as_bytes().len())?;
        let key = key.to_string_lossy();
        let path = if path.is_empty() { key.clone() } else { format!("{path}.{key}") };
        plain.named.push((key, read(&own, &path)?));
    }
    // Lua has no order for them.
    plain.named.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(plain)
}
