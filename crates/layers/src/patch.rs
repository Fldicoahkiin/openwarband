//! Makes a plugin of files that are meant to be copied over those of a module.
//!
//! Such files have whole tables, in which things are known by their numbers. Both are read with their own tables
//! beside them, compared by names, and only what is different is written down.

use crate::{
    Found, Manifest, Plugin, blocks,
    change::{SETTINGS, shown_field},
    lay,
    lay::BRINGS,
    rules, show,
    tables::{Tables, id as id_of},
    things::{self, KINDS, Kind, QUICK_STRINGS, SHORT},
};
use openwarband_module::{Block, File, Folder, Row, Size, Text, Value};
use openwarband_table::Problem;
use openwarband_words::say;
use serde_json::{Map, Value as Json, json};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    hash::Hash,
    io,
    path::{Path, PathBuf},
};

/// Bytes of one file with changes.
const MOST_IN_FILE: usize = 900_000;
/// Bytes of one file that is read, and files that are looked at.
const MOST_BYTES: u64 = 256 << 20;
const MOST_FILES: usize = 20_000;
/// Folders around the files that are gone through.
const DEEPEST: usize = 12;
/// Names that an answer lists.
const MOST_TOLD: usize = 20;

fn failed(path: &Path, error: &io::Error) -> Problem {
    Problem::new(0, say!("it cannot be read or written: {error}", "读写不了：{error}"))
        .in_file(path.display().to_string())
}

/// `name = value`, with brackets around names that Lua would not take for one.
fn named(name: &str, value: &str) -> String {
    let good = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let plain = name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(good)
        && !matches!(name, "do" | "end" | "if" | "in" | "or" | "and" | "not" | "for" | "nil");
    if plain { format!("{name} = {value}") } else { format!("[{}] = {value}", show::quoted(name)) }
}

/// Which rows of two lists are the same, in their order.
fn align<T: Eq + Hash>(old: &[T], new: &[T]) -> Vec<(usize, usize)> {
    let mut pairs = vec![];
    let mut open = vec![(0, old.len(), 0, new.len())];
    while let Some((mut a, mut b, mut c, mut d)) = open.pop() {
        while a < b && c < d && old[a] == new[c] {
            pairs.push((a, c));
            (a, c) = (a + 1, c + 1);
        }
        while a < b && c < d && old[b - 1] == new[d - 1] {
            (b, d) = (b - 1, d - 1);
            pairs.push((b, d));
        }
        // Those that are there once in both hold the rest in place.
        let mut seen: HashMap<&T, (usize, usize, usize, usize)> = HashMap::new();
        for (at, row) in old[a..b].iter().enumerate() {
            let own = seen.entry(row).or_default();
            (own.0, own.1) = (own.0 + 1, a + at);
        }
        for (at, row) in new[c..d].iter().enumerate() {
            let own = seen.entry(row).or_default();
            (own.2, own.3) = (own.2 + 1, c + at);
        }
        let mut anchors: Vec<(usize, usize)> = seen
            .values()
            .filter(|own| own.0 == 1 && own.2 == 1)
            .map(|own| (own.1, own.3))
            .collect();
        anchors.sort_unstable();
        // The longest run of them that also goes up in the other list.
        let (mut ends, mut from): (Vec<usize>, Vec<Option<usize>>) = (vec![], vec![]);
        for (at, (_, place)) in anchors.iter().enumerate() {
            let length = ends.partition_point(|end| anchors[*end].1 < *place);
            from.push(length.checked_sub(1).map(|before| ends[before]));
            if length == ends.len() { ends.push(at) } else { ends[length] = at }
        }
        let mut last = ends.last().copied();
        let (mut end_old, mut end_new) = (b, d);
        while let Some(at) = last {
            let (x, y) = anchors[at];
            pairs.push((x, y));
            open.push((x + 1, end_old, y + 1, end_new));
            (end_old, end_new) = (x, y);
            last = from[at];
        }
        if !ends.is_empty() {
            open.push((a, end_old, c, end_new));
        }
    }
    pairs.sort_unstable();
    pairs
}

/// What has become of a list: which rows stand for each other, which are gone, and which are new, with the row
/// of the old list that each comes before.
#[derive(Default)]
struct Moves {
    pairs: Vec<(usize, usize)>,
    gone: Vec<usize>,
    new: Vec<(usize, Option<usize>)>,
}

/// Rows between two that are the same stand for each other if their keys are.
fn moves<T: Eq + Hash, K: Eq + Hash>(old: &[T], new: &[T], keys: [&[K]; 2]) -> Moves {
    let mut moves = Moves::default();
    let (mut a, mut c) = (0, 0);
    let mut same = align(old, new);
    same.push((old.len(), new.len()));
    for (b, d) in same {
        let mut like = align(&keys[0][a..b], &keys[1][c..d]);
        like.iter_mut().for_each(|(x, y)| (*x, *y) = (*x + a, *y + c));
        like.push((b, d));
        for (x, y) in like {
            moves.gone.extend(a..x);
            moves.new.extend((c..y).map(|at| (at, (x < old.len()).then_some(x))));
            if x < old.len() && y < new.len() {
                moves.pairs.push((x, y));
            }
            (a, c) = (x + 1, y + 1);
        }
    }
    moves
}

/// What is different between two modules, as authors write it.
#[derive(Default)]
struct Different {
    /// The name on the left and what stands on the right.
    things: Vec<(String, String)>,
    made: Vec<String>,
    gone: Vec<String>,
    /// Of each table: things that have changed, and all.
    shares: Vec<(&'static str, usize, usize)>,
    notes: Vec<String>,
}

struct Both<'a> {
    old: &'a mut Tables,
    new: &'a mut Tables,
    /// Names that are left out, and those that stand for them.
    again: Vec<(String, String)>,
}

impl Both<'_> {
    fn all(&mut self, files: &[&'static str]) -> Result<Different, Problem> {
        let mut found = Different::default();
        self.words()?;
        // Names first, since anything can refer to anything.
        for kind in KINDS.iter().filter(|kind| files.contains(&kind.file) && kind.numbered) {
            self.names(kind, &mut found)?;
        }
        for kind in KINDS.iter().filter(|kind| files.contains(&kind.file) && *kind != QUICK_STRINGS)
        {
            if kind.numbered {
                self.things(kind, &mut found)?;
            } else {
                self.lines(kind, &mut found)?;
            }
        }
        for (name, file, list) in SHORT.iter().filter(|short| files.contains(&short.1)) {
            if things::of_table(file, list).is_some() {
                continue;
            }
            let old = self.old.table(file)?.rows(list).to_vec();
            let new = self.new.table(file)?.rows(list).to_vec();
            if let Some(shown) = self.rows(file, &[], list, &old, &new) {
                found.things.push(((*name).to_owned(), shown));
            }
        }
        for (_, value) in &mut found.things {
            self.same_names(value);
        }
        Ok(found)
    }

    /// New variables and states of talks with a space in their names get another one, since nobody could write them.
    fn words(&mut self) -> Result<(), Problem> {
        for (file, list) in [("variables.txt", "variables"), ("dialog_states.txt", "states")] {
            if !self.new.has(file) {
                continue;
            }
            let names = |tables: &mut Tables| -> Result<Vec<String>, Problem> {
                let rows = tables.table(file)?.rows(list).iter();
                let name =
                    |row: &Row| row.text("name").map_or_else(String::new, |t| t.show().into());
                Ok(rows.map(name).collect())
            };
            let known = if self.old.has(file) { names(self.old)? } else { vec![] };
            for (at, name) in names(self.new)?.iter().enumerate() {
                if !name.contains(char::is_whitespace) || known.contains(name) {
                    continue;
                }
                let own = name.replace(char::is_whitespace, "_");
                if let Some(row) = self.new.table_mut(file)?.row_mut(list, at)
                    && let Some(value) = row.get_mut("name")
                {
                    *value = Value::Text(Text::from(&*own));
                }
            }
        }
        Ok(())
    }

    /// Gives each new thing a name of its own. Some have the same name as another one, and only their numbers tell
    /// them apart.
    fn names(&mut self, kind: &'static Kind, found: &mut Different) -> Result<(), Problem> {
        let mut many: HashMap<String, usize> = HashMap::new();
        let rows = self.new.table(kind.file)?.rows(kind.list);
        let ids: Vec<_> = rows.iter().map(|row| id_of(kind, row)).collect();
        for (at, id) in ids.iter().enumerate() {
            let Some(id) = id else { continue };
            let nth = many.entry(id.clone()).or_default();
            *nth += 1;
            if *nth == 1 || self.old.find(kind, &format!("{id}#{nth}"))?.is_some() {
                continue;
            }
            if kind.file == "music.txt" {
                // Pieces are called by their files, and the same one sounds the same.
                let name = kind.name(id);
                self.again.push((format!("{name}#{nth}"), name));
                continue;
            }
            let mut own = format!("{id}_{nth}");
            while ids.iter().flatten().any(|id| *id == own) || self.old.find(kind, &own)?.is_some()
            {
                own.push('_');
            }
            self.new.rename(kind, at, &own)?;
            let (name, own) = (kind.name(id), kind.name(&own));
            let what = say!(
                "there is more than one `{name}`; a new one is called `{own}`",
                "有不止一个 `{name}`，新加的那个改叫 `{own}`"
            );
            found.notes.push(what.to_string());
        }
        Ok(())
    }

    /// Things with numbers. Their places do not count.
    fn things(&mut self, kind: &'static Kind, found: &mut Different) -> Result<(), Problem> {
        let (old, new) = (self.old.table(kind.file)?.clone(), self.new.table(kind.file)?.clone());
        let (old, new) = (old.rows(kind.list), new.rows(kind.list));
        let mut known = HashSet::new();
        let mut changed = 0;
        for (at, row) in new.iter().enumerate() {
            let Some(name) = self.new.name(kind, at as i64) else { continue };
            let own = kind.written(&name).expect("it is of this kind");
            known.insert(name.clone());
            let lists = [kind.list];
            match self.old.find(kind, &own)? {
                Some(at) => {
                    let parts = self.fields(kind.file, &lists, &old[at], row);
                    if !parts.is_empty() {
                        changed += 1;
                        found.things.push((name, show::braces(&parts)));
                    }
                }
                None if self.again.iter().any(|(own, _)| *own == name) => {}
                None => {
                    let mut parts = vec!["new = true".to_owned()];
                    parts.extend(show::fields(self.new, kind.file, &lists, row));
                    found.made.push(name.clone());
                    found.things.push((name, show::braces(&parts)));
                }
            }
        }
        for at in 0..old.len() {
            let name = self.old.name(kind, at as i64);
            found.gone.extend(name.filter(|name| !known.contains(name)));
        }
        found.shares.push((kind.file, changed, old.len()));
        Ok(())
    }

    /// Lines of talks, whose order counts.
    fn lines(&mut self, kind: &'static Kind, found: &mut Different) -> Result<(), Problem> {
        let (old, new) = (self.old.table(kind.file)?.clone(), self.new.table(kind.file)?.clone());
        let (old, new) = (old.rows(kind.list), new.rows(kind.list));
        let lists = [kind.list];
        let shown = |tables: &mut Tables, rows: &[Row]| -> Vec<_> {
            rows.iter().map(|row| plain(show::row(tables, kind.file, &lists, row))).collect()
        };
        // Some compilers put a number behind a name that is there already, and others do not.
        let names = |rows: &[Row]| -> Vec<_> {
            let bare = |id: String| match id.rsplit_once('.') {
                Some((name, number)) if number.parse::<u32>().is_ok() => name.to_owned(),
                _ => id,
            };
            rows.iter().map(|row| id_of(kind, row).map(bare)).collect()
        };
        let keys = [names(old), names(new)];
        let (before, after) = (shown(self.old, old), shown(self.new, new));
        let moves = moves(&before, &after, [&keys[0], &keys[1]]);
        let mut changed = 0;
        for (a, c) in &moves.pairs {
            let parts = self.fields(kind.file, &lists, &old[*a], &new[*c]);
            if let Some(name) = self.old.name(kind, *a as i64).filter(|_| !parts.is_empty()) {
                changed += 1;
                found.things.push((name, show::braces(&parts)));
            }
        }
        let mut parts = vec![];
        let gone: Vec<_> =
            moves.gone.iter().filter_map(|at| self.old.name(kind, *at as i64)).collect();
        if !gone.is_empty() {
            let gone: Vec<_> = gone.iter().map(|name| show::quoted(name)).collect();
            parts.push(format!("remove = {}", show::braces(&gone)));
        }
        let mut added = vec![];
        for (at, before) in &moves.new {
            let before = before.and_then(|before| self.old.name(kind, before as i64));
            let mut row: Vec<_> =
                before.iter().map(|name| format!("before = {}", show::quoted(name))).collect();
            row.extend(show::fields(self.new, kind.file, &lists, &new[*at]));
            added.push(show::braces(&row));
        }
        if !parts.is_empty() {
            found.things.push(("dialogs".into(), show::braces(&parts)));
        }
        // As many at a time as go into one file.
        let mut rest = &added[..];
        while !rest.is_empty() {
            let mut size = 0;
            let fits = rest.iter().take_while(|row| {
                size += row.len() * 5 / 4;
                size < MOST_IN_FILE
            });
            let (first, more) = rest.split_at(fits.count().max(1));
            let part = format!("add = {}", show::braces(first));
            found.things.push(("dialogs".into(), show::braces(&[part])));
            rest = more;
        }
        found.shares.push((kind.file, changed + moves.gone.len(), old.len()));
        Ok(())
    }

    /// The fields of a row that have changed.
    fn fields(
        &mut self,
        file: &'static str,
        lists: &[&'static str],
        before: &Row,
        after: &Row,
    ) -> Vec<String> {
        let mut parts: Vec<(&str, String)> = vec![];
        for (name, value) in &after.0 {
            if name.starts_with('(') || lists.len() == 1 && show::FIXED.contains(name) {
                continue;
            }
            let shown = match (before.get(name), value) {
                (Some(Value::Rows(old)), Value::Rows(new)) => {
                    self.rows(file, lists, name, old, new)
                }
                (Some(Value::Block(old)), Value::Block(new)) => self.block(old, new),
                (old, new) => {
                    let old = old.map(|old| show::value(self.old, file, lists, name, old));
                    let mut shown = show::value(self.new, file, lists, name, new);
                    // The number of a sound that is not there. With more sounds it would become one of them.
                    if *name == "sound" && shown.parse::<i64>().is_ok_and(|number| number > 0) {
                        "0".clone_into(&mut shown);
                    }
                    (old.as_ref() != Some(&shown)).then_some(shown)
                }
            };
            parts.extend(shown.map(|shown| (*name, shown)));
        }
        // Some follow others unless they are written as well.
        let follow: Vec<_> =
            parts.iter().flat_map(|(name, _)| rules::twins(file, lists, name)).collect();
        for name in follow {
            if let Some(value) = after.get(name).filter(|_| !parts.iter().any(|own| own.0 == name))
            {
                let shown = show::value(self.new, file, lists, name, value);
                parts.push((name, shown));
            }
        }
        parts.iter().map(|(name, shown)| named(shown_field(name), shown)).collect()
    }

    /// What has changed in a list, or nothing.
    fn rows(
        &mut self,
        file: &'static str,
        lists: &[&'static str],
        field: &'static str,
        old: &[Row],
        new: &[Row],
    ) -> Option<String> {
        if let Some(after) = show::keyed(self.new, file, field, new) {
            let before = show::keyed(self.old, file, field, old).unwrap_or_default();
            let split = |part: &String| {
                let (name, value) = part.split_once(" = ")?;
                Some((name.to_owned(), value.to_owned()))
            };
            let before: BTreeMap<_, _> = before.iter().filter_map(split).collect();
            let after: BTreeMap<_, _> = after.iter().filter_map(split).collect();
            let changed = after.iter().filter(|(name, value)| before.get(*name) != Some(value));
            let gone = before.keys().filter(|name| !after.contains_key(*name));
            let parts: Vec<_> = (changed.map(|(name, value)| named(name, value)))
                .chain(gone.map(|name| named(name, "0")))
                .collect();
            return (!parts.is_empty()).then(|| show::braces(&parts));
        }
        let inner: Vec<_> = lists.iter().copied().chain([field]).collect();
        let (shape, size) = show::shape(self.new, file, &inner)?;
        let shown = |tables: &mut Tables, rows: &[Row]| -> Vec<_> {
            rows.iter().map(|row| plain(show::row(tables, file, &inner, row))).collect()
        };
        let (before, after) = (shown(self.old, old), shown(self.new, new));
        if before == after {
            return None;
        }
        let whole = |both: &mut Self| {
            Some(show::value(both.new, file, lists, field, &Value::Rows(new.to_vec())))
        };
        let blank = rules::blank(shape, file, &inner);
        let has_free = blank.0.first().is_some_and(|(_, value)| *value == Value::Whole(-1));
        if matches!(size, Size::Always(_)) && has_free {
            let by_names = self.places(file, &inner, old, new, &blank);
            return by_names.unwrap_or_else(|| whole(self));
        }
        let ids = |rows: &[Row]| -> Option<Vec<String>> {
            let ids: Option<Vec<_>> =
                rows.iter().map(|row| Some(row.text("id")?.show().into_owned())).collect();
            let mut once = HashSet::new();
            ids.filter(|ids| ids.iter().all(|id| once.insert(id.clone())))
        };
        if shape.get("id").is_some() {
            let (Some(a), Some(c)) = (ids(old), ids(new)) else { return whole(self) };
            let found = moves(&a, &c, [&a, &c]);
            // One that is gone here and new there has moved.
            let moved = found.gone.iter().any(|at| c.contains(&a[*at]));
            // A choice that is taken away by its name would keep its place.
            let stays = file == "menus.txt" && !found.gone.is_empty();
            if size != Size::Free || moved || stays {
                return whole(self);
            }
            let mut parts = vec![];
            for (x, y) in &found.pairs {
                let fields = self.fields(file, &inner, &old[*x], &new[*y]);
                if !fields.is_empty() {
                    parts.push(named(&a[*x], &show::braces(&fields)));
                }
            }
            if !found.gone.is_empty() {
                let gone: Vec<_> = found.gone.iter().map(|at| show::quoted(&a[*at])).collect();
                parts.push(format!("remove = {}", show::braces(&gone)));
            }
            for (at, before) in &found.new {
                let mut fields = vec!["new = true".to_owned()];
                fields.extend(before.map(|at| format!("before = {}", show::quoted(&a[at]))));
                let own = show::fields(self.new, file, &inner, &new[*at]);
                fields.extend(own.into_iter().filter(|field| !field.starts_with("id = ")));
                parts.push(named(&c[*at], &show::braces(&fields)));
            }
            return (!parts.is_empty()).then(|| show::braces(&parts));
        }
        let found = match size {
            Size::Free => moves(&before, &after, [&vec![(); old.len()], &vec![(); new.len()]]),
            // Single ones can be changed, and nothing else.
            _ if old.len() == new.len() => {
                Moves { pairs: (0..old.len()).map(|at| (at, at)).collect(), ..Moves::default() }
            }
            _ => return whole(self),
        };
        let mut changed = vec![];
        for (x, y) in found.pairs.iter().filter(|(x, y)| before[*x] != after[*y]) {
            let mut fields = vec![format!("at = {x}")];
            fields.extend(self.fields(file, &inner, &old[*x], &new[*y]));
            if fields.len() > 1 {
                changed.push(show::braces(&fields));
            }
        }
        let gone: Vec<_> = found.gone.iter().map(usize::to_string).collect();
        let mut added = vec![];
        for (at, before) in &found.new {
            let mut fields: Vec<_> = before.iter().map(|at| format!("before = {at}")).collect();
            fields.extend(show::fields(self.new, file, &inner, &new[*at]));
            added.push(show::braces(&fields));
        }
        let parts = [("change", changed), ("remove", gone), ("add", added)];
        let parts: Vec<_> = (parts.iter())
            .filter(|(_, rows)| !rows.is_empty())
            .map(|(name, rows)| format!("{name} = {}", show::braces(rows)))
            .collect();
        (!parts.is_empty()).then(|| show::braces(&parts))
    }

    /// What has changed in a list with a number of places, such as what a troop has with him. Their order does not
    /// count. Nothing inside if that cannot be said by names.
    fn places(
        &mut self,
        file: &'static str,
        inner: &[&'static str],
        old: &[Row],
        new: &[Row],
        blank: &Row,
    ) -> Option<Option<String>> {
        // The first value alone where the others say nothing.
        let taken = |rows: &[Row], tables: &mut Tables| -> Vec<String> {
            let rows = rows.iter().filter(|row| !rules::is_free(row, blank));
            rows.map(|row| match row.0.first() {
                Some((name, value)) if row.0[1..] == blank.0[1..] => {
                    show::value(tables, file, inner, name, value)
                }
                _ => show::element(tables, file, inner, row),
            })
            .collect()
        };
        let before = taken(old, self.old);
        let mut added = taken(new, self.new);
        let many = added.len();
        let mut gone = vec![];
        for row in before {
            match added.iter().position(|own| *own == row) {
                Some(at) => _ = added.remove(at),
                None => gone.push(row),
            }
        }
        if gone.is_empty() && added.is_empty() {
            return Some(None);
        }
        // `remove` goes by the first value alone.
        if gone.iter().any(|row| !row.starts_with('"')) || gone.len() + added.len() > many.max(2) {
            return None;
        }
        let parts = [("remove", gone), ("add", added)];
        let parts: Vec<_> = (parts.iter())
            .filter(|(_, rows)| !rows.is_empty())
            .map(|(name, rows)| format!("{name} = {}", show::braces(rows)))
            .collect();
        Some(Some(show::braces(&parts)))
    }

    /// Names that stand for those that are left out.
    fn same_names(&self, shown: &mut String) {
        for (name, own) in &self.again {
            let (name, own) = (show::quoted(name), show::quoted(own));
            if shown.contains(&name) {
                *shown = shown.replace(&name, &own);
            }
        }
    }

    /// What has changed in operations: what is in front or behind if that is all, or else all of them.
    fn block(&mut self, old: &Block, new: &Block) -> Option<String> {
        let (before, mut after) = (blocks::show(self.old, old), blocks::show(self.new, new));
        after.iter_mut().for_each(|line| self.same_names(line));
        if plain(bare(&before).join("\n")) == plain(bare(&after).join("\n")) {
            return None;
        }
        if !before.is_empty() && after.len() > before.len() {
            let more = after.len() - before.len();
            for (name, part) in [("before", 0..more), ("after", before.len()..after.len())] {
                let rest = if name == "before" { &after[more..] } else { &after[..before.len()] };
                if rest == before && keeps_to_itself(&after[part.clone()], &before) {
                    return Some(show::braces(&[format!(
                        "{name} = {}",
                        show::braces(&after[part])
                    )]));
                }
            }
        }
        Some(show::braces(&after))
    }
}

/// Operations without a `try_begin` around others that keep to themselves as they are.
fn bare(lines: &[String]) -> Vec<&str> {
    let mut left = Vec::with_capacity(lines.len());
    let mut at = 0;
    while at < lines.len() {
        let mut depth = 0;
        let end = lines[at..].iter().position(|line| {
            let name = name_of(line);
            depth += i32::from(name == "try_begin" || name.starts_with("try_for_"));
            depth -= i32::from(name == "try_end");
            depth <= 0
        });
        match end {
            Some(length @ 2..)
                if name_of(&lines[at]) == "try_begin"
                    && keeps_to_itself(&lines[at + 1..at + length], &[]) =>
            {
                left.extend(bare(&lines[at + 1..at + length]));
                at += length + 1;
            }
            _ => {
                let length = end.map_or(lines.len() - at, |length| length + 1);
                left.extend(lines[at..at + length].iter().map(String::as_str));
                at += length;
            }
        }
    }
    left
}

/// What an operation is called, as it is shown.
fn name_of(line: &str) -> &str {
    line.split('"').nth(1).unwrap_or_default()
}

/// What is shown, with its local variables called by the order in which they come.
fn plain(shown: String) -> String {
    if !shown.contains("\":") {
        return shown;
    }
    let mut known: HashMap<&str, usize> = HashMap::new();
    let mut plain = String::with_capacity(shown.len());
    for (at, part) in shown.split('"').enumerate() {
        if at > 0 {
            plain.push('"');
        }
        match part.strip_prefix(':').filter(|name| name.bytes().all(|b| b.is_ascii_digit())) {
            Some(name) => {
                let next = known.len();
                plain += &format!(":{}", known.entry(name).or_insert(next));
            }
            None => plain += part,
        }
    }
    plain
}

/// Whether operations do the same between others as in a `try_begin` of their own: none of them outside of one can
/// fail, and no local variable is one of the others.
fn keeps_to_itself(part: &[String], others: &[String]) -> bool {
    let locals = |lines: &[String]| -> HashSet<String> {
        let words =
            lines.iter().flat_map(|line| line.split('"')).filter(|word| word.starts_with(':'));
        words.map(str::to_owned).collect()
    };
    let mut depth = 0;
    for line in part {
        match name_of(line) {
            "try_end" => depth -= 1,
            name if name == "try_begin" || name.starts_with("try_for_") => depth += 1,
            _ if depth <= 0 => return false,
            _ => {}
        }
    }
    depth == 0 && locals(part).is_disjoint(&locals(others))
}

/// Files of a folder by their names in small letters.
fn entries(folder: &Path) -> Result<Vec<(String, PathBuf)>, Problem> {
    let all = fs::read_dir(folder).map_err(|error| failed(folder, &error))?;
    let mut entries = vec![];
    for entry in all.take(MOST_FILES) {
        let entry = entry.map_err(|error| failed(folder, &error))?;
        // Links could lead anywhere.
        if entry.file_type().is_ok_and(|kind| !kind.is_symlink()) {
            entries.push((entry.file_name().to_string_lossy().to_lowercase(), entry.path()));
        }
    }
    entries.sort();
    Ok(entries)
}

fn is_table(name: &str) -> bool {
    SETTINGS.contains(&name) || openwarband_module::names().any(|file| file == name)
}

/// The folder that has the files themselves. Archives often have others around it.
fn heart(folder: &Path) -> Result<PathBuf, Problem> {
    let mut folder = folder.to_owned();
    for _ in 0..DEEPEST {
        let entries = entries(&folder)?;
        let known = |(name, path): &(String, PathBuf)| match path.is_dir() {
            true => {
                name == "languages" || BRINGS.iter().any(|(own, _)| own.eq_ignore_ascii_case(name))
            }
            false => is_table(name),
        };
        if entries.iter().any(known) {
            return Ok(folder);
        }
        let mut folders = entries.into_iter().filter(|(_, path)| path.is_dir());
        match (folders.next(), folders.next()) {
            (Some((_, only)), None) => folder = only,
            _ => break,
        }
    }
    let what = say!("there is nothing in it that belongs to a module", "里面没有剧本用得上的文件");
    Err(Problem::new(0, what).in_file(folder.display().to_string()).hint(say!(
        "Name the folder that has files such as troops.txt, or folders such as Textures.",
        "写 troops.txt 这类文件或 Textures 这类文件夹所在的那个文件夹。"
    )))
}

fn read(path: &Path) -> Result<Vec<u8>, Problem> {
    let about = fs::metadata(path).map_err(|error| failed(path, &error))?;
    if about.len() > MOST_BYTES {
        let what = say!("it is larger than {MOST_BYTES} bytes", "它超过 {MOST_BYTES} 字节");
        return Err(Problem::new(0, what).in_file(path.display().to_string()));
    }
    fs::read(path).map_err(|error| failed(path, &error))
}

/// The name of a plugin for a folder of any name.
fn plugin_id(folder: &Path, plugins: &Path) -> String {
    let name = folder.file_name().map(|name| name.to_string_lossy().to_lowercase());
    let good = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    let id: String =
        name.unwrap_or_default().chars().map(|c| if good(c) { c } else { '_' }).collect();
    let parts: Vec<_> = id.split('_').filter(|part| !part.is_empty()).collect();
    let id: String = parts.join("_").chars().take(40).collect();
    let id = if Manifest::check_id(&id).is_ok() { id } else { "patch".to_owned() };
    let free = |id: &String| !plugins.join(id).exists();
    let more = (2..).map(|number| format!("{id}_{number}"));
    [id.clone()].into_iter().chain(more).find(free).expect("there is always another number")
}

/// Lines of a translation that the module does not have like this.
fn new_lines(own: &[u8], of_module: &[u8]) -> Vec<u8> {
    let known: HashSet<&[u8]> = of_module.split(|b| *b == b'\n').map(<[u8]>::trim_ascii).collect();
    let lines = own.split(|b| *b == b'\n').map(<[u8]>::trim_ascii);
    let mut new = vec![];
    for line in lines.filter(|line| line.contains(&b'|') && !known.contains(line)) {
        new.extend_from_slice(line);
        new.push(b'\n');
    }
    new
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), Problem> {
    let folder = path.parent().expect("it is in a folder");
    fs::create_dir_all(folder).map_err(|error| failed(folder, &error))?;
    fs::write(path, bytes).map_err(|error| failed(path, &error))
}

/// Copies what belongs beside the tables, if the module does not have the same. Gives how many files that are.
fn bring(
    patch: &Path,
    module: &Folder,
    to: &Path,
    notes: &mut Vec<String>,
) -> Result<usize, Problem> {
    let mut count = 0;
    for (name, folder) in entries(patch)?.into_iter().filter(|(_, path)| path.is_dir()) {
        if name == "languages" {
            for (language, folder) in
                entries(&folder)?.into_iter().filter(|(_, path)| path.is_dir())
            {
                for (file, path) in entries(&folder)? {
                    if !file.ends_with(".csv") {
                        continue;
                    }
                    let place = Path::new("languages").join(&language).join(&file);
                    let old = fs::read(module.path().join(&place)).unwrap_or_default();
                    let new = new_lines(&read(&path)?, &old);
                    if !new.is_empty() {
                        write(&to.join(place), &new)?;
                        count += 1;
                    }
                }
            }
            continue;
        }
        let Some((own, ends)) = BRINGS.iter().find(|(own, _)| own.eq_ignore_ascii_case(&name))
        else {
            continue;
        };
        for (file, path) in entries(&folder)? {
            let end = file.rsplit_once('.').map_or("", |(_, end)| end);
            if !path.is_file() || !ends.contains(&end) {
                continue;
            }
            let shown = path.file_name().expect("it has a name").to_string_lossy().into_owned();
            if shown.contains(char::is_whitespace) {
                let what = say!(
                    "{own}/{shown} is left out: its name has a space in it",
                    "没有带上 {own}/{shown}：文件名里有空格"
                );
                notes.push(what.to_string());
                continue;
            }
            let bytes = read(&path)?;
            if module.read(&format!("{own}/{shown}")).is_ok_and(|old| old == bytes) {
                continue;
            }
            write(&to.join(own).join(&shown), &bytes)?;
            count += 1;
        }
    }
    Ok(count)
}

/// Settings that are different. Archives are loaded by themselves.
fn settings(
    old: &mut Tables,
    new: &mut Tables,
    file: &'static str,
) -> Result<Vec<String>, Problem> {
    let old = old.settings_mut(file)?.clone();
    let mut parts = BTreeMap::new();
    for (name, value) in new.settings_mut(file)?.iter() {
        let (name, value) = (name.show().into_owned(), value.show().into_owned());
        let same = old.get(&name).is_some_and(|own| own.show() == value);
        if !same && !name.starts_with("load_") {
            parts.insert(name, show::quoted(&value));
        }
    }
    Ok(parts.iter().map(|(name, value)| named(name, value)).collect())
}

/// Writes changes into as many files as they need.
fn put(things: &[(String, String)], to: &Path) -> Result<(), Problem> {
    let mut files = vec![String::new()];
    let mut last = "";
    for (name, value) in things {
        let line = format!("\t{},\n", named(name, &value.replace('\n', "\n\t")));
        let full = |file: &String| !file.is_empty() && file.len() + line.len() > MOST_IN_FILE;
        // A name can only stand once in a file.
        if files.last().is_some_and(full) || last == name {
            files.push(String::new());
        }
        *files.last_mut().expect("there is one") += &line;
        last = name;
    }
    let many = files.len() > 1;
    for (number, text) in files.iter().enumerate().filter(|(_, text)| !text.is_empty()) {
        let name = match many {
            true => format!("module/{:02}.lua", number + 1),
            false => "changes.lua".to_owned(),
        };
        write(&to.join(name), format!("return {{\n{text}}}\n").as_bytes())?;
    }
    Ok(())
}

/// Turns the files in a folder into a plugin. The module and the folder stay as they are. `before` is told the name
/// of the plugin right before it is there.
pub fn import(
    module: &Folder,
    patch: &Path,
    plugins: &Path,
    before: impl FnOnce(&str) -> Result<(), Problem>,
) -> Result<Map<String, Json>, Problem> {
    let heart = heart(patch)?;
    let id = plugin_id(patch, plugins);
    let (part, to) = (plugins.join(format!("{id}.part")), plugins.join(&id));
    fs::create_dir_all(plugins).map_err(|error| failed(plugins, &error))?;
    // Only a folder that was made here is taken away again.
    fs::create_dir(&part).map_err(|error| failed(&part, &error))?;
    let done = fill(module, &heart, &part, &id, patch)
        .and_then(|answer| before(&id).map(|()| answer))
        .and_then(|answer| fs::rename(&part, &to).map(|()| answer).map_err(|e| failed(&to, &e)));
    match done {
        Ok(mut answer) => {
            answer.insert("folder".into(), json!(to));
            Ok(answer)
        }
        Err(problem) => {
            let _ = fs::remove_dir_all(&part);
            Err(problem)
        }
    }
}

fn fill(
    module: &Folder,
    heart: &Path,
    to: &Path,
    id: &str,
    patch: &Path,
) -> Result<Map<String, Json>, Problem> {
    let mut patched = module.clone();
    let (mut files, mut same) = (vec![], 0);
    for (name, path) in entries(heart)?.into_iter().filter(|(_, path)| path.is_file()) {
        let table = openwarband_module::names().find(|file| *file == name);
        let Some(file) = SETTINGS.into_iter().find(|file| *file == name).or(table) else {
            continue;
        };
        let bytes = read(&path)?;
        if module.read(file).is_ok_and(|old| old == bytes) {
            same += 1;
            continue;
        }
        patched.put(file, File::Here(bytes.into()));
        files.push(file);
    }
    let (mut old, mut new) = (Tables::of(module.clone()), Tables::of(patched));
    let mut found = Both { old: &mut old, new: &mut new, again: vec![] }.all(&files)?;
    let mut count = bring(heart, module, to, &mut found.notes)?;
    for file in SETTINGS.into_iter().filter(|file| files.contains(file)) {
        let parts = settings(&mut old, &mut new, file)?;
        if !parts.is_empty() {
            found.things.push((file.to_owned(), show::braces(&parts)));
        }
    }
    if files.contains(&"map.txt") {
        write(&to.join("map.txt"), &new.folder.read("map.txt").map_err(|e| failed(heart, &e))?)?;
        count += 1;
    }
    let mut things = found.things.clone();
    if !found.gone.is_empty() {
        let gone: Vec<_> = found.gone.iter().map(|name| show::quoted(name)).collect();
        things.push(("remove".into(), show::braces(&gone)));
    }
    if things.is_empty() && count == 0 {
        let what = say!("it has nothing that the module does not have", "里面的东西剧本都已经有了");
        return Err(Problem::new(0, what).in_file(patch.display().to_string()));
    }
    put(&things, to)?;
    let shown =
        patch.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let name = named("name", &show::quoted(&shown));
    let modules = named("modules", &show::braces(&[show::quoted(&module.name())]));
    write(&to.join("plugin.lua"), format!("return {{\n\t{name},\n\t{modules},\n}}\n").as_bytes())?;

    // What came of it has to be what the files wanted.
    let mut plugins = Found::default();
    let manifest = Manifest::bare(id);
    plugins.plugins.insert(id.to_owned(), Plugin { folder: to.to_owned(), manifest });
    let laid = lay(module, &plugins, &[id.to_owned()], None)?;
    if let Some(problem) = laid.refused.get(id) {
        return Err(problem.clone());
    }
    let mut made = Tables::of(laid.folder.clone());
    let left = Both { old: &mut made, new: &mut new, again: vec![] }.all(&files)?;
    let unlike: Vec<_> = left.things.iter().map(|(name, _)| name.clone()).collect();

    for (file, changed, all) in &found.shares {
        if *all >= 30 && *changed * 2 > *all {
            let what = say!(
                "{changed} of {all} things in {file} are different. It was probably made for another version of the module, and brings back what that one had",
                "{file} 里 {all} 项有 {changed} 项不同。它多半是照这个剧本的另一个版本做的，会把那个版本的内容带回来"
            );
            found.notes.push(what.to_string());
        }
    }
    let count_of = |list: &[String]| list.len();
    let some = |list: &[String]| -> Vec<String> { list.iter().take(MOST_TOLD).cloned().collect() };
    let mut answer = Map::new();
    answer.insert("plugin".into(), id.into());
    answer.insert("changes".into(), (found.things.len() - count_of(&found.made)).into());
    answer.insert("files".into(), count.into());
    for (name, list) in [("new", &found.made), ("removed", &found.gone), ("unlike", &unlike)] {
        if !list.is_empty() {
            answer.insert(name.into(), json!({ "count": list.len(), "some": some(list) }));
        }
    }
    if same > 0 {
        answer.insert("same".into(), same.into());
    }
    if !found.notes.is_empty() {
        answer.insert("notes".into(), json!(some(&found.notes)));
    }
    Ok(answer)
}
