//! The tables of a module while plugins change them.

use crate::things::{KINDS, Kind};
use openwarband_module::{File, Folder, Row, Settings, Table, Text, Value};
use openwarband_table::Problem;
use openwarband_words::say;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::Arc,
};

/// Marks of rows that no layout knows, so that they are never written. A row that is to go, and the row that
/// one is to come before. Both wait until all plugins are through, so that numbers of rows mean the same for
/// each of them.
pub const GONE: &str = "(gone)";
pub const BEFORE: &str = "(before)";
/// A row that keeps a number for what a saved game knows and nobody has brought.
pub const KEPT: &str = "(kept)";
/// A thing that a plugin has taken away. Its number stays, and nothing else.
pub const REMOVED: &str = "(removed)";

const MARKS: [&str; 4] = [GONE, BEFORE, KEPT, REMOVED];

type Places = HashMap<String, Vec<usize>>;

/// Copies are cheap: what has not changed since is shared.
#[derive(Clone, Debug)]
pub struct Tables {
    pub folder: Folder,
    tables: BTreeMap<&'static str, Arc<Table>>,
    settings: BTreeMap<&'static str, Arc<Settings>>,
    /// Where each name is, by the file of its kind.
    places: BTreeMap<&'static str, Arc<Places>>,
    pub changed: BTreeSet<&'static str>,
    /// How many rows the first named list of a table had in the module.
    pub first: BTreeMap<&'static str, usize>,
    /// How many operations plugins have put in front of a block, by its path.
    pub fronts: BTreeMap<String, usize>,
}

/// The name of a row in its table.
pub fn id(kind: &Kind, row: &Row) -> Option<String> {
    if kind.file == "music.txt" {
        let file = row.text("file")?.show().into_owned();
        return Some(file.rsplit_once('.').map_or(file.as_str(), |(stem, _)| stem).to_owned());
    }
    row.text("id").map(|id| id.show().into_owned())
}

pub fn is_marked(row: &Row, mark: &str) -> bool {
    row.0.iter().any(|(name, _)| *name == mark)
}

pub fn mark(row: &mut Row, mark: &'static str, value: i64) {
    row.0.retain(|(name, _)| *name != mark);
    row.0.push((mark, Value::Whole(value)));
}

impl Tables {
    pub fn of(folder: Folder) -> Self {
        Self {
            folder,
            tables: BTreeMap::new(),
            settings: BTreeMap::new(),
            places: BTreeMap::new(),
            changed: BTreeSet::new(),
            first: BTreeMap::new(),
            fronts: BTreeMap::new(),
        }
    }

    pub fn table(&mut self, file: &'static str) -> Result<&Arc<Table>, Problem> {
        if !self.tables.contains_key(file) {
            let table = self.folder.table(file)?;
            let kind = KINDS.iter().find(|kind| kind.file == file).map(|kind| kind.list);
            let list = if file == "variables.txt" { Some("variables") } else { kind };
            self.first.extend(list.map(|list| (file, table.rows(list).len())));
            self.tables.insert(file, Arc::new(table));
        }
        Ok(&self.tables[file])
    }

    pub fn table_mut(&mut self, file: &'static str) -> Result<&mut Table, Problem> {
        self.table(file)?;
        self.changed.insert(file);
        Ok(Arc::make_mut(self.tables.get_mut(file).expect("it was just read")))
    }

    pub fn settings_mut(&mut self, file: &'static str) -> Result<&mut Settings, Problem> {
        if !self.settings.contains_key(file) {
            let bytes = match self.folder.has(file) {
                true => self.folder.read(file).map_err(|error| {
                    let what = say!("it cannot be read: {error}", "读不了：{error}");
                    Problem::new(0, what).in_file(file)
                })?,
                false => vec![],
            };
            self.settings.insert(file, Arc::new(Settings::read(&bytes)));
        }
        self.changed.insert(file);
        Ok(Arc::make_mut(self.settings.get_mut(file).expect("it was just read")))
    }

    /// Takes a whole table from elsewhere. What has been done to the one before is gone.
    pub fn replace(&mut self, name: &str, file: File) {
        self.tables.retain(|own, _| *own != name);
        self.places.retain(|own, _| *own != name);
        self.changed.retain(|own| *own != name);
        self.folder.put(name, file);
    }

    pub fn has(&self, file: &str) -> bool {
        self.folder.has(file)
    }

    fn places(&mut self, kind: &'static Kind) -> Result<&Places, Problem> {
        if !self.places.contains_key(kind.file) {
            let rows = self.table(kind.file)?.rows(kind.list);
            let mut places = Places::with_capacity(rows.len());
            for (at, row) in rows.iter().enumerate() {
                if let Some(id) = id(kind, row) {
                    places.entry(id).or_default().push(at);
                }
            }
            self.places.insert(kind.file, Arc::new(places));
        }
        Ok(&self.places[kind.file])
    }

    /// The number of a thing by its name in the table. If several have the same name, the first is meant, and
    /// `name#2` is the second.
    pub fn find(&mut self, kind: &'static Kind, id: &str) -> Result<Option<usize>, Problem> {
        let places = self.places(kind)?;
        if let Some(found) = places.get(id) {
            return Ok(found.first().copied());
        }
        let Some((id, count)) = id.rsplit_once('#') else { return Ok(None) };
        let nth = count.parse::<usize>().ok().and_then(|count| count.checked_sub(1));
        Ok(nth.and_then(|nth| places.get(id)?.get(nth).copied()))
    }

    /// The names of a kind as authors write them.
    pub fn names(&mut self, kind: &'static Kind) -> Result<Vec<String>, Problem> {
        let rows = self.table(kind.file)?.rows(kind.list);
        Ok(rows.iter().filter_map(|row| id(kind, row)).map(|id| kind.name(&id)).collect())
    }

    /// The name of the thing with this number, for [`Self::find`].
    pub fn name(&mut self, kind: &'static Kind, number: i64) -> Option<String> {
        let at = usize::try_from(number).ok()?;
        let id = id(kind, self.table(kind.file).ok()?.rows(kind.list).get(at)?)?;
        let nth = self.places(kind).ok()?.get(&id)?.iter().position(|own| *own == at)?;
        let name = kind.name(&id);
        Some(if nth == 0 { name } else { format!("{name}#{}", nth + 1) })
    }

    /// Gives a thing another name in its table.
    pub fn rename(&mut self, kind: &'static Kind, at: usize, id: &str) -> Result<(), Problem> {
        if let Some(own) = self.table_mut(kind.file)?.row_mut(kind.list, at)
            && let Some(value) = own.get_mut("id")
        {
            *value = Value::Text(Text::from(id));
        }
        self.places.remove(kind.file);
        Ok(())
    }

    pub fn row(&mut self, file: &'static str, list: &str, at: usize) -> Result<Row, Problem> {
        let row = self.table(file)?.rows(list).get(at).cloned();
        row.ok_or_else(|| {
            let what = say!("`{list}` has no row {at}", "`{list}` 没有第 {at} 项");
            Problem::new(0, what).in_file(file)
        })
    }

    pub fn put(
        &mut self,
        file: &'static str,
        list: &str,
        at: usize,
        row: Row,
    ) -> Result<(), Problem> {
        if let Some(place) = self.table_mut(file)?.row_mut(list, at) {
            *place = row;
        }
        Ok(())
    }

    /// Adds a row behind the others, and remembers its name.
    pub fn append(
        &mut self,
        file: &'static str,
        list: &'static str,
        row: Row,
    ) -> Result<usize, Problem> {
        let kind = crate::things::of_table(file, list);
        let name = kind.and_then(|kind| id(kind, &row));
        if let Some(kind) = kind {
            self.places(kind)?;
        }
        let at = self.table_mut(file)?.append(list, row).map_err(|error| error.in_file(file))?;
        if let (Some(kind), Some(name)) = (kind, name)
            && let Some(places) = self.places.get_mut(kind.file)
        {
            Arc::make_mut(places).entry(name).or_default().push(at);
        }
        Ok(at)
    }

    /// The place of a text in a table that has nothing else in its rows, such as `variables.txt`. One that is
    /// not there comes behind the others, and then the answer is true.
    pub fn line(
        &mut self,
        [file, list, field]: [&'static str; 3],
        text: &str,
    ) -> Result<(usize, bool), Problem> {
        let rows = self.table(file)?.rows(list);
        let is_it = |row: &Row| row.text(field).is_some_and(|own| own.is(text));
        if let Some(at) = rows.iter().position(is_it) {
            return Ok((at, false));
        }
        let row = Row(vec![(field, Value::Text(Text::from(text)))]);
        Ok((self.append(file, list, row)?, true))
    }

    /// What has changed, for the engine. Rows that were taken away are gone now.
    pub fn finish(mut self) -> Result<Vec<(&'static str, Vec<u8>)>, Problem> {
        let mut files = vec![];
        for file in std::mem::take(&mut self.changed) {
            if let Some(settings) = self.settings.get(file) {
                files.push((file, settings.write()));
                continue;
            }
            let table = Arc::make_mut(self.tables.get_mut(file).expect("it has changed"));
            sweep(table);
            let bytes = table.write().map_err(|error| error.in_file(file))?;
            check(file, table, &bytes)?;
            files.push((file, bytes));
        }
        Ok(files)
    }
}

/// The order of rows after those that are gone have left and those that were put before others are there.
fn arranged(rows: &[Row]) -> Option<Vec<usize>> {
    if !rows.iter().any(|row| is_marked(row, GONE) || is_marked(row, BEFORE)) {
        return None;
    }
    let mut before: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (at, row) in rows.iter().enumerate() {
        if let Some(target) = row.whole(BEFORE) {
            before.entry(target as usize).or_default().push(at);
        }
    }
    let mut order = Vec::with_capacity(rows.len());
    // Some come before others that themselves come before others.
    fn put(at: usize, before: &mut BTreeMap<usize, Vec<usize>>, order: &mut Vec<usize>) {
        let mut open = vec![(at, before.remove(&at).unwrap_or_default().into_iter())];
        while let Some((at, first)) = open.last_mut() {
            match first.next() {
                Some(next) => {
                    let own = before.remove(&next).unwrap_or_default();
                    open.push((next, own.into_iter()));
                }
                None => {
                    order.push(*at);
                    open.pop();
                }
            }
        }
    }
    for (at, row) in rows.iter().enumerate() {
        if !is_marked(row, BEFORE) {
            put(at, &mut before, &mut order);
        }
    }
    order.retain(|at| !is_marked(&rows[*at], GONE));
    Some(order)
}

fn unmark(row: &mut Row) {
    row.0.retain(|(name, _)| !MARKS.contains(name));
    for (_, value) in &mut row.0 {
        let Value::Rows(rows) = value else { continue };
        if let Some(order) = arranged(rows) {
            let mut old: Vec<_> = std::mem::take(rows).into_iter().map(Some).collect();
            rows.extend(order.into_iter().filter_map(|at| old[at].take()));
        }
        rows.iter_mut().for_each(unmark);
    }
}

fn sweep(table: &mut Table) {
    let lists: Vec<_> = (table.all().0.iter())
        .filter_map(|(name, value)| matches!(value, Value::Rows(_)).then_some(*name))
        .collect();
    fn marked(row: &Row) -> bool {
        row.0.iter().any(|(name, value)| match value {
            Value::Rows(rows) => rows.iter().any(marked),
            _ => MARKS.contains(name),
        })
    }
    for list in lists {
        let order = arranged(table.rows(list));
        let marked: Vec<_> = (table.rows(list).iter().enumerate())
            .filter_map(|(at, row)| marked(row).then_some(at))
            .collect();
        for at in marked {
            unmark(table.row_mut(list, at).expect("it is there"));
        }
        if let Some(order) = order {
            table.arrange(list, &order);
        }
    }
}

/// Reads what was written, so that no text or number can have moved all that comes behind it.
fn check(file: &'static str, table: &Table, bytes: &[u8]) -> Result<(), Problem> {
    let again = openwarband_module::read(file, bytes.to_vec())?;
    for (name, value) in &again.all().0 {
        let same = match (value, table.all().get(name)) {
            (Value::Rows(there), Some(Value::Rows(wanted))) => {
                there.len() == wanted.len() && there.iter().zip(wanted).all(|(a, b)| holds(a, b))
            }
            (there, Some(wanted)) => there == wanted,
            _ => false,
        };
        if !same {
            let what = say!(
                "`{name}` would not be read as it was written. This is a mistake of the engine",
                "`{name}` 写出来以后读不回原样。这是引擎的错误"
            );
            return Err(Problem::new(0, what).in_file(file));
        }
    }
    Ok(())
}

/// Whether a row that was read has what another one says. That one may have more: what is written only if
/// something else is there.
fn holds(there: &Row, wanted: &Row) -> bool {
    there.0.iter().all(|(name, value)| match (value, wanted.get(name)) {
        (Value::Rows(there), Some(Value::Rows(wanted))) => {
            there.len() == wanted.len() && there.iter().zip(wanted).all(|(a, b)| holds(a, b))
        }
        (Value::Real(there), Some(Value::Real(wanted))) => there.to_string() == wanted.to_string(),
        (there, Some(wanted)) => there == wanted,
        _ => false,
    })
}
