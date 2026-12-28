//! Texts and lists of texts that come from scripts.
//!
//! What a script has made lies in memory that Lua counts, and there is an end to that. A copy does not.
//! So everything here looks at how many there are and how long they are before it copies any of them.

use mlua::{LuaString, Table, Value};
use std::cell::Cell;

/// A text of at most so many bytes. `what` names it. The error is a sentence.
pub fn text(value: &LuaString, what: &str, longest: usize) -> Result<String, String> {
    let bytes = value.as_bytes();
    if bytes.len() > longest {
        return Err(format!("{what} has {} bytes; {longest} are the most", bytes.len()));
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// The start of a text, for messages and for the log.
pub fn start(value: &LuaString, longest: usize) -> String {
    let bytes = value.as_bytes();
    let mut text = String::from_utf8_lossy(&bytes[..bytes.len().min(longest)]).into_owned();
    if bytes.len() > longest {
        text.push('…');
    }
    text
}

/// How many entries a list has, if there are not too many.
pub fn count(list: &Table, what: &str, most: usize) -> Result<usize, String> {
    let count = list.raw_len();
    if count > most {
        return Err(format!("{what} has {count} entries; {most} are the most"));
    }
    Ok(count)
}

/// The texts in a list. The error is a sentence.
pub fn list(list: &Table, what: &str, most: usize, longest: usize) -> Result<Vec<String>, String> {
    let count = count(list, what, most)?;
    let entry = |i: usize| match list.raw_get::<Value>(i) {
        Ok(Value::String(value)) => Ok(value),
        _ => Err(format!("{what}[{i}] has to be a text")),
    };
    // The whole list first, then the copies.
    for i in 1..=count {
        let bytes = entry(i)?.as_bytes().len();
        if bytes > longest {
            return Err(format!("{what}[{i}] has {bytes} bytes; {longest} are the most"));
        }
    }
    (1..=count).map(|i| text(&entry(i)?, what, longest)).collect()
}

/// What all texts and lists of one manifest may take together. Each has a limit of its own too, but
/// many of them may still be a lot.
pub struct Allowance {
    entries: Cell<usize>,
    bytes: Cell<usize>,
    /// For the message.
    most: [usize; 2],
}

impl Allowance {
    pub fn new(entries: usize, bytes: usize) -> Self {
        Self { entries: entries.into(), bytes: bytes.into(), most: [entries, bytes] }
    }

    /// Has to be called before anything is copied. The error is a sentence that names what was too
    /// much.
    pub fn take(&self, what: &str, entries: usize, bytes: usize) -> Result<(), String> {
        let left = self.entries.get().checked_sub(entries).zip(self.bytes.get().checked_sub(bytes));
        let Some((entries, bytes)) = left else {
            let [entries, bytes] = self.most;
            return Err(format!(
                "{what} is too much: all lists together may have {entries} entries, and all texts \
                 {bytes} bytes"
            ));
        };
        self.entries.set(entries);
        self.bytes.set(bytes);
        Ok(())
    }

    pub fn text(&self, value: &LuaString, what: &str, longest: usize) -> Result<String, String> {
        self.take(what, 0, value.as_bytes().len().min(longest))?;
        text(value, what, longest)
    }

    /// The entries of a list, without what they hold.
    pub fn values(&self, list: &Table, what: &str, most: usize) -> Result<Vec<Value>, String> {
        let count = count(list, what, most)?;
        self.take(what, count, 0)?;
        Ok((1..=count).filter_map(|i| list.raw_get(i).ok()).collect())
    }
}
