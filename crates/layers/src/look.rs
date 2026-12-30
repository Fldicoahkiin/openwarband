//! Finds what a path such as `itm_sword.value` leads to.

use crate::{
    blocks,
    change::shown_field,
    path::path_names,
    show,
    tables::{Tables, id},
    things::{self, KINDS, Kind},
};
use openwarband_module::{Row, Translation, Value, text_name};
use openwarband_table::Problem;

/// The first part of a path.
#[derive(Clone, Debug, PartialEq)]
pub enum Root {
    Thing(&'static Kind, String),
    /// A list with a short name, and the file and the list that it stands for.
    List(&'static str, &'static str, &'static str),
    Table(&'static str),
    Settings(&'static str),
    /// A file that is no table.
    File(String),
}

fn own(name: &str) -> &str {
    match name {
        "run" => "do",
        "when" => "if",
        name => name,
    }
}

/// The parts of a path that something can begin with, the longest first. Names may have dots in them.
fn starts(path: &str) -> impl Iterator<Item = (&str, &str)> {
    let dots = path.match_indices('.').map(|(at, _)| (&path[..at], &path[at + 1..]));
    let mut starts: Vec<_> = dots.chain([(path, "")]).collect();
    starts.reverse();
    starts.into_iter()
}

/// Divides a path into what it begins with and the rest. The tables are those in which the thing may be.
pub fn root<'a>(tables: &mut Tables, path: &'a str) -> Result<Option<(Root, &'a str)>, Problem> {
    for (start, rest) in starts(path) {
        if let Some((name, file, list)) = things::SHORT.iter().find(|short| short.0 == start) {
            return Ok(Some((Root::List(name, file, list), rest)));
        }
        if let Some(file) = crate::change::SETTINGS.iter().find(|file| **file == start) {
            return Ok(Some((Root::Settings(file), rest)));
        }
        if let Some(file) = openwarband_module::names().find(|file| *file == start) {
            return Ok(Some((Root::Table(file), rest)));
        }
        // Whoever asks may name any path, so it is looked at before the disk is.
        if start.contains('/') && path_names(start).is_ok() && tables.has(start) {
            return Ok(Some((Root::File(start.to_owned()), rest)));
        }
        for kind in things::kinds_of(start) {
            let own = kind.written(start).expect("it is of this kind");
            if tables.has(kind.file) && tables.find(kind, &own)?.is_some() {
                return Ok(Some((Root::Thing(kind, own), rest)));
            }
        }
    }
    Ok(None)
}

/// What stands at the end of a path, as authors write it. Nothing if it is not there.
pub fn at(tables: &mut Tables, root: &Root, rest: &str) -> Result<Option<String>, Problem> {
    match root {
        Root::File(name) => Ok(tables.has(name).then(|| name.clone())),
        Root::Settings(file) => {
            if !tables.has(file) {
                return Ok(None);
            }
            let settings = tables.settings_mut(file)?;
            Ok(settings.get(rest).map(|value| value.show().into_owned()))
        }
        Root::Thing(kind, own) => {
            if !tables.has(kind.file) {
                return Ok(None);
            }
            let Some(number) = tables.find(kind, own)? else { return Ok(None) };
            let row = tables.row(kind.file, kind.list, number)?;
            Ok(within(tables, kind.file, &[kind.list], &row, rest))
        }
        Root::List(_, file, list) => {
            if !tables.has(file) {
                return Ok(None);
            }
            let row = tables.table(file)?.all().clone();
            let rest = if rest.is_empty() { (*list).to_owned() } else { format!("{list}.{rest}") };
            Ok(within(tables, file, &[], &row, &rest))
        }
        Root::Table(file) => {
            if !tables.has(file) {
                return Ok(None);
            }
            let row = tables.table(file)?.all().clone();
            Ok(within(tables, file, &[], &row, rest))
        }
    }
}

fn within(
    tables: &mut Tables,
    file: &str,
    lists: &[&'static str],
    row: &Row,
    rest: &str,
) -> Option<String> {
    if rest.is_empty() {
        return Some(show::row(tables, file, lists, row));
    }
    let (field, rest) = rest.split_once('.').unwrap_or((rest, ""));
    let (name, value) = row.0.iter().find(|(name, _)| *name == own(field))?;
    let Value::Rows(rows) = value else {
        return rest.is_empty().then(|| show::value(tables, file, lists, name, value));
    };
    if rest.is_empty() {
        return Some(show::value(tables, file, lists, name, value));
    }
    let (key, rest) = rest.split_once('.').unwrap_or((rest, ""));
    if let Some(shown) = keyed(tables, file, name, rows, key) {
        return Some(shown);
    }
    let named = |row: &Row| row.text("id").is_some_and(|id| id.is(key));
    let place = key.parse().ok().or_else(|| rows.iter().position(named))?;
    let lists: Vec<_> = lists.iter().copied().chain([*name]).collect();
    within(tables, file, &lists, rows.get(place)?, rest)
}

/// Values that have names which stand elsewhere.
fn keyed(tables: &mut Tables, file: &str, list: &str, rows: &[Row], key: &str) -> Option<String> {
    match (file, list) {
        ("troops.txt", "skills") => {
            let kind = things::kind_of("skl_")?;
            let at = tables.find(kind, &kind.written(key)?).ok()??;
            let points = rows.get(at / 8)?.whole("points")?;
            Some((points >> (at % 8 * 4) & 15).to_string())
        }
        ("troops.txt", "proficiencies") => {
            let at = crate::change::WEAPONS.iter().position(|known| *known == key)?;
            rows.get(at)?.whole("points").map(|points| points.to_string())
        }
        ("factions.txt", "relations") => {
            let kind = things::kind_of("fac_")?;
            let at = tables.find(kind, &kind.written(key)?).ok()??;
            Some(rows.get(at)?.real("relation")?.to_string())
        }
        ("troops.txt", "faces") => {
            let first = match key {
                "face_1" => 0,
                "face_2" => 4,
                _ => return None,
            };
            let parts = rows.get(first..first + 4)?.iter();
            let parts = parts.map(|row| format!("{:016x}", row.whole("key").unwrap_or(0)));
            Some(format!("\"0x{}\"", parts.collect::<String>()))
        }
        _ => None,
    }
}

/// Things that have this text in their name, or in what the player calls them in his language or in that of the
/// module.
pub fn find(
    tables: &mut Tables,
    words: &Translation,
    text: &str,
    most: usize,
) -> (Vec<(String, String)>, usize) {
    let wanted = text.to_lowercase();
    // The original divides Chinese lines at spaces, so its texts have one between any two letters.
    let has = |text: &str| {
        let text = text.to_lowercase();
        text.contains(&wanted) || !text.is_ascii() && text.replace(' ', "").contains(&wanted)
    };
    let (mut found, mut more) = (vec![], 0);
    for kind in KINDS.iter().filter(|kind| *kind != things::QUICK_STRINGS) {
        let Ok(table) = tables.table(kind.file) else { continue };
        let table = table.clone();
        for row in table.rows(kind.list) {
            let Some(id) = id(kind, row) else { continue };
            let name = kind.name(&id);
            let field = ["name", "title", "text"].into_iter().find(|f| row.text(f).is_some());
            let own = field.and_then(|field| row.text(field));
            let own = own.map(|text| crate::change::spoken(&text.show())).unwrap_or_default();
            let key = field.and_then(|field| text_name(kind.file, [kind.list, ""], field, &id));
            let told = key.and_then(|key| words.text(&key)).unwrap_or(&own);
            if !has(&name) && !has(&own) && !has(told) {
                continue;
            }
            match found.len() < most {
                true => found.push((name, told.to_owned())),
                false => more += 1,
            }
        }
    }
    (found, more)
}

/// Names that a path could have been meant to begin with.
pub fn meant(tables: &mut Tables, path: &str) -> String {
    let start = path.split('.').next().unwrap_or_default();
    match things::kinds_of(start).find(|kind| tables.has(kind.file)) {
        Some(kind) => match blocks::missing(tables, kind, start, 0) {
            Ok(problem) | Err(problem) => problem.hint,
        },
        None => {
            let known = KINDS.iter().map(|kind| kind.prefix);
            openwarband_table::meant(start, known.chain(things::SHORT.iter().map(|short| short.0)))
        }
    }
}

/// The fields that a path can go on with, for a hint.
pub fn fields(tables: &mut Tables, root: &Root) -> Vec<String> {
    let row = match root {
        Root::Thing(kind, own) => {
            let at = tables.find(kind, own).ok().flatten();
            at.and_then(|at| tables.row(kind.file, kind.list, at).ok())
        }
        Root::Table(file) => tables.table(file).ok().map(|table| table.all().clone()),
        _ => None,
    };
    row.iter().flat_map(|row| &row.0).map(|(name, _)| shown_field(name).to_owned()).collect()
}
