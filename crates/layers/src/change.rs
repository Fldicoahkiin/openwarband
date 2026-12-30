//! Puts what a plugin wants to change into the tables.

use crate::{
    blocks::{self, Locals},
    log::{Change, Effect},
    path::path_names,
    rules, show,
    tables::{BEFORE, GONE, KEPT, REMOVED, Tables, is_marked, mark},
    things::{self, Kind},
};
use openwarband_module::{Block, Kind as Form, Row, Shape, Size, Text, Value as Cell, What};
use openwarband_table::{Kind as Is, Problem, Table, Value, meant};
use openwarband_words::{Words, say};
use std::collections::{BTreeMap, BTreeSet};

type Result<T, E = Problem> = std::result::Result<T, E>;

/// New rows of one plugin, and about how many bytes they may take together. Something small can be a copy of
/// something large.
const MOST_NEW: usize = 200_000;
const MOST_BYTES: usize = 128 << 20;

/// Files with a setting on each line.
pub const SETTINGS: [&str; 2] = ["module.ini", "game_variables.txt"];

/// What belongs to the change itself and not to what is changed.
const OWN: [&str; 5] = ["like", "new", "at", "where", "before"];

/// The names that authors write for blocks. Those of the layouts mean something else in Lua.
const BLOCKS: [(&str, &str); 2] = [("run", "do"), ("when", "if")];

/// The weapons of `proficiencies`, in the order of the table.
pub const WEAPONS: [&str; 7] = [
    "wpt_one_handed_weapon",
    "wpt_two_handed_weapon",
    "wpt_polearm",
    "wpt_archery",
    "wpt_crossbow",
    "wpt_throwing",
    "wpt_firearm",
];

/// Stands for the name of a row that has none yet.
const NO_NAME: &str = "\0";

/// One file of a plugin.
pub struct Source {
    /// With the name of the plugin in front.
    pub file: String,
    pub text: String,
    pub table: Table,
}

/// Texts for other languages: which one, or all of them, the name of the text, and what it says.
pub type Told = (Option<String>, String, String);

/// What a plugin has done.
#[derive(Default)]
pub struct Done {
    pub changes: Vec<Change>,
    pub notes: Vec<String>,
    /// The names of all that it has brought and others know by number.
    pub adds: Vec<String>,
    pub texts: Vec<Told>,
}

pub struct Laying<'a> {
    pub plugin: &'a str,
    pub tables: &'a mut Tables,
    pub done: Done,
    /// The present file.
    source: Option<&'a Source>,
    new: usize,
    bytes: usize,
}

/// Where a row is.
#[derive(Clone)]
struct Place {
    file: &'static str,
    /// The lists that lead to it.
    lists: Vec<&'static str>,
    /// What it is called in answers.
    path: String,
    /// The thing or the file that the path begins with.
    thing: String,
    /// The name of the row that has the texts, and the one of the first list.
    id: String,
}

impl Place {
    fn field(&self, name: &str) -> String {
        format!("{}.{name}", self.path)
    }
}

/// A text as the tables have it: without spaces, and with `^` for the end of a line.
pub fn plain(text: &str) -> String {
    text.replace("\r\n", "^").replace('\n', "^").replace([' ', '\t', '\r'], "_")
}

/// The name that authors write for a field.
pub fn shown_field(name: &str) -> &str {
    BLOCKS.iter().find(|(_, own)| *own == name).map_or(name, |(shown, _)| shown)
}

fn own_field(name: &str) -> &str {
    BLOCKS.iter().find(|(shown, _)| *shown == name).map_or(name, |(_, own)| own)
}

fn wrong(value: &Value, what: Words, hint: Words) -> Problem {
    Problem::new(value.line, what).hint(hint)
}

fn table(value: &Value) -> Result<&Table> {
    match &value.kind {
        Is::Table(table) => Ok(table),
        _ => {
            let is = value.what();
            Err(wrong(
                value,
                say!("this is {is}, and has to be a table", "这里是{is}，要写成表"),
                say!("Write `{{ value = 900 }}`.", "写成 `{{ value = 900 }}` 这样。"),
            ))
        }
    }
}

/// Something that the whole file is about, at its outermost.
#[derive(Clone, Copy)]
enum Target {
    Thing(&'static Kind),
    /// A list whose rows have no names.
    List(&'static str, &'static str),
    /// A table by the name of its file.
    File(&'static str),
    Settings(&'static str),
    Remove,
}

fn target(name: &str) -> Option<Target> {
    if name == "remove" {
        return Some(Target::Remove);
    }
    if let Some((_, file, list)) = things::SHORT.iter().find(|short| short.0 == name) {
        return Some(Target::List(file, list));
    }
    if let Some(file) = SETTINGS.iter().find(|file| **file == name) {
        return Some(Target::Settings(file));
    }
    if let Some(file) = openwarband_module::names().find(|file| *file == name) {
        return Some(Target::File(file));
    }
    things::kind_of(name).map(Target::Thing)
}

/// Whether somebody wants something new, and what it is like.
fn new_like(value: &Value) -> Result<Option<Option<&Value>>> {
    let Is::Table(table) = &value.kind else { return Ok(None) };
    match (table.get("like"), table.get("new")) {
        (Some(like @ Value { kind: Is::Text(_), .. }), None) => Ok(Some(Some(like))),
        (Some(like), None) => Err(wrong(
            like,
            say!("`like` has to be a name", "`like` 要写名称"),
            say!(
                "Write `like = \"itm_sword_medieval_a\"`.",
                "写成 `like = \"itm_sword_medieval_a\"`。"
            ),
        )),
        (None, Some(Value { kind: Is::Truth(true), .. })) => Ok(Some(None)),
        (None, None) => Ok(None),
        (_, Some(new)) => Err(wrong(
            new,
            say!(
                "`new` can only be `true`, and not beside `like`",
                "`new` 只能写 `true`，不能和 `like` 一起写"
            ),
            say!("Keep one of them.", "留下一个。"),
        )),
    }
}

/// One thing of a file, to be done once.
struct Wish<'a> {
    source: &'a Source,
    name: &'a str,
    value: &'a Value,
    kind: &'static Kind,
}

impl<'a> Laying<'a> {
    pub fn new(plugin: &'a str, tables: &'a mut Tables) -> Self {
        Self { plugin, tables, done: Done::default(), source: None, new: 0, bytes: 0 }
    }

    /// Does all that the files want. After a problem, the tables are not as they should be.
    pub fn lay(&mut self, sources: &'a [Source]) -> Result<()> {
        // Names first, so that everything can refer to everything.
        let mut wishes: Vec<Wish> = vec![];
        let mut others = vec![];
        for source in sources {
            self.source = Some(source);
            self.in_file(source, |lay| lay.sort(source, &mut wishes, &mut others))?;
        }
        let by_name: BTreeMap<&str, usize> =
            wishes.iter().enumerate().map(|(at, wish)| (wish.name, at)).collect();
        // What something is like comes before it.
        let mut state = vec![0_u8; wishes.len()];
        for first in 0..wishes.len() {
            let mut open = vec![first];
            while let Some(&at) = open.last() {
                let wish = &wishes[at];
                if state[at] == 2 {
                    open.pop();
                    continue;
                }
                let like = self.in_file(wish.source, |_| new_like(wish.value))?.flatten();
                let before = like.and_then(|like| match &like.kind {
                    Is::Text(name) => by_name.get(&**name).copied(),
                    _ => None,
                });
                match before {
                    Some(before) if before == at || state[before] == 1 => {
                        let name = wish.name;
                        let what = say!("`{name}` is like itself", "`{name}` 绕了一圈，又像它自己");
                        let file = &wish.source.file;
                        return Err(Problem::new(wish.value.line, what).in_file(file));
                    }
                    Some(before) if state[before] == 0 => {
                        state[at] = 1;
                        open.push(before);
                    }
                    _ => {
                        self.in_file(wish.source, |lay| lay.wish(wish))?;
                        state[at] = 2;
                        open.pop();
                    }
                }
            }
        }
        for (source, target, name, value) in others {
            self.in_file(source, |lay| lay.other(target, name, value))?;
        }
        Ok(())
    }

    fn in_file<T>(
        &mut self,
        source: &'a Source,
        what: impl FnOnce(&mut Self) -> Result<T>,
    ) -> Result<T> {
        self.source = Some(source);
        what(self).map_err(|problem| match problem.file.is_empty() {
            true => problem.in_file(&source.file),
            // A table of the module that cannot be read.
            false => problem,
        })
    }

    /// Looks at the outermost names of a file, and makes places for all that is new.
    fn sort(
        &mut self,
        source: &'a Source,
        wishes: &mut Vec<Wish<'a>>,
        others: &mut Vec<(&'a Source, Target, &'a str, &'a Value)>,
    ) -> Result<()> {
        if let Some(value) = source.table.listed.first() {
            return Err(wrong(
                value,
                say!("this has no name", "这一项没有写名称"),
                say!(
                    "Write what it changes in front, such as `itm_sword = {{ value = 900 }}`.",
                    "前面写上要改什么，例如 `itm_sword = {{ value = 900 }}`。"
                ),
            ));
        }
        for (name, value) in &source.table.named {
            let Some(target) = target(name) else {
                let known = things::KINDS.iter().map(|kind| kind.prefix);
                let short = things::SHORT.iter().map(|short| short.0);
                let known: Vec<_> = known.chain(short).collect();
                let known = known.join(", ");
                return Err(wrong(
                    value,
                    say!("nothing is called `{name}`", "没有叫 `{name}` 的东西"),
                    say!(
                        "Names begin with one of these: {known}. The name of a table stands in brackets, such as `[\"map.txt\"]`.",
                        "名称的开头是这些里的一个：{known}。表的文件名写在方括号里，例如 `[\"map.txt\"]`。"
                    ),
                ));
            };
            let Target::Thing(kind) = target else {
                others.push((source, target, name, value));
                continue;
            };
            if wishes.iter().any(|wish| wish.name == name) {
                let what = say!(
                    "`{name}` is in two files of this plugin",
                    "这个插件有两个文件都写了 `{name}`"
                );
                return Err(Problem::new(value.line, what));
            }
            let own = kind.written(name).expect("it is of this kind");
            let there = self.tables.find(kind, &own)?;
            match (new_like(value)?, there) {
                (Some(_), Some(at)) => {
                    let row = self.tables.row(kind.file, kind.list, at)?;
                    if !is_marked(&row, KEPT) {
                        return Err(wrong(
                            value,
                            say!("`{name}` is there already", "`{name}` 已经有了"),
                            say!(
                                "Take another name, or leave out `like` and `new` to change it.",
                                "换一个名称；要改它就不写 `like` 和 `new`。"
                            ),
                        ));
                    }
                }
                (Some(_), None) => {
                    self.make(kind, &own, value.line)?;
                }
                (None, Some(at)) => {
                    // Only a saved game knows it.
                    let row = self.tables.row(kind.file, kind.list, at)?;
                    if is_marked(&row, KEPT) {
                        return Err(blocks::missing(self.tables, kind, name, value.line)?);
                    }
                }
                (None, None) => {
                    let mut problem = blocks::missing(self.tables, kind, name, value.line)?;
                    let more = say!(
                        " For a new one, write `like = \"…\"` or `new = true`.",
                        "要新加，写上 `like = \"…\"` 或 `new = true`。"
                    );
                    problem.hint += &more.to_string();
                    return Err(problem);
                }
            }
            wishes.push(Wish { source, name, value, kind });
        }
        Ok(())
    }

    /// Room for something new.
    fn room(&mut self, bytes: usize, line: u32) -> Result<()> {
        self.new += 1;
        self.bytes += bytes;
        if self.new <= MOST_NEW && self.bytes <= MOST_BYTES {
            return Ok(());
        }
        let most = MOST_BYTES >> 20;
        let what = say!("this plugin adds too much", "这个插件加的东西太多");
        Err(Problem::new(line, what).hint(say!(
            "At most {MOST_NEW} rows, and {most} MB of them.",
            "最多 {MOST_NEW} 行，一共 {most} MB。"
        )))
    }

    /// An empty row with a name, behind the others.
    fn make(&mut self, kind: &'static Kind, own: &str, line: u32) -> Result<()> {
        if own.contains(char::is_whitespace) || own.contains('#') || own == kind.written {
            let what = say!("`{own}` cannot be a name", "`{own}` 不能当名称");
            return Err(Problem::new(line, what));
        }
        self.room(200, line)?;
        if kind.file == "factions.txt" {
            // Each of the others gets a relation to it.
            let factions = self.tables.table(kind.file)?.rows(kind.list).len();
            self.room(factions * 200, line)?;
        }
        add_empty(self.tables, kind, own)?;
        Ok(())
    }

    fn tell(&mut self, place: &Place, path: String, line: u32, effect: Effect) {
        self.done.changes.push(Change {
            path,
            thing: place.thing.clone(),
            plugin: self.plugin.to_owned(),
            file: self.source.map_or_else(String::new, |source| source.file.clone()),
            line,
            effect,
        });
    }

    fn wish(&mut self, wish: &Wish) -> Result<()> {
        let Wish { name, value, kind, .. } = *wish;
        let own = kind.written(name).expect("it is of this kind");
        let at = self.tables.find(kind, &own)?.expect("it was looked up or made");
        let mut row = self.tables.row(kind.file, kind.list, at)?;
        let shape = self.shape(kind.file, &[kind.list])?;
        let name = kind.name(&own);
        let place = Place {
            file: kind.file,
            lists: vec![kind.list],
            path: name.clone(),
            thing: name.clone(),
            id: own.clone(),
        };
        if is_marked(&row, GONE) || is_marked(&row, REMOVED) {
            // It stays away, and the log says that both wanted something.
            self.tell(&place, name, value.line, Effect::Set(say!("changes", "改动").to_string()));
            return Ok(());
        }
        let like = new_like(value)?;
        if let Some(like) = like {
            let mut from = None;
            if let Some(like @ Value { kind: Is::Text(other), .. }) = like {
                let of = kind.written(other).filter(|_| things::kind_of(other) == Some(kind));
                let there = of.map(|own| self.tables.find(kind, &own)).transpose()?.flatten();
                let Some(there) = there else {
                    return Err(blocks::missing(self.tables, kind, other, like.line)?);
                };
                let old = self.tables.table(kind.file)?.rows(kind.list).get(there);
                let bytes = old.map_or(0, rules::weight);
                self.room(bytes, like.line)?;
                let old = self.tables.row(kind.file, kind.list, there)?;
                row = copied(kind, &row, old, there, at);
                from = Some(other.clone());
            } else {
                row.0.retain(|(name, _)| *name != KEPT);
            }
            if kind.numbered {
                self.done.adds.push(name.clone());
            }
            self.tell(&place, name.clone(), value.line, Effect::New(from));
            // The others are to it as to what it is like.
            self.tables.put(kind.file, kind.list, at, row.clone())?;
            if kind.file == "factions.txt" {
                self.follow_relations(at, &row)?;
            }
        }
        match &value.kind {
            Is::Table(table) => {
                let is_new = like.is_some();
                self.fields(&place, shape, &mut row, table, is_new)?;
            }
            // The one text of a string.
            Is::Text(_) if row.text("text").is_some() && row.0.len() == 2 => {
                self.value(&place, shape, &mut row, "text", value)?;
            }
            _ => _ = self::table(value)?,
        }
        if kind.file == "factions.txt" {
            self.follow_relations(at, &row)?;
        }
        self.tables.put(kind.file, kind.list, at, row)
    }

    /// Relations are the same in both directions.
    fn follow_relations(&mut self, at: usize, row: &Row) -> Result<()> {
        let (file, list) = ("factions.txt", "factions");
        for (other, relation) in row.rows("relations").iter().enumerate() {
            if other == at {
                continue;
            }
            let mut their = self.tables.row(file, list, other)?;
            if let Some(Cell::Rows(relations)) = their.get_mut("relations")
                && let Some(own) = relations.get_mut(at)
                && own != relation
            {
                *own = relation.clone();
                self.tables.put(file, list, other, their)?;
            }
        }
        Ok(())
    }

    fn shape(&mut self, file: &'static str, lists: &[&str]) -> Result<Shape> {
        let mut shape = self.tables.table(file)?.shape();
        for list in lists {
            match shape.get(list) {
                Some((_, What::Rows(row, _))) => shape = row,
                _ => unreachable!("{file} has a list {list}"),
            }
        }
        Ok(shape)
    }

    fn other(&mut self, target: Target, name: &str, value: &Value) -> Result<()> {
        match target {
            Target::Thing(_) => unreachable!("things are done before"),
            Target::Remove => self.remove(value),
            Target::Settings(file) => {
                for (key, value) in &table(value)?.named {
                    self.setting(file, key, value)?;
                }
                Ok(())
            }
            Target::File(file) => {
                let mut all = self.tables.table(file)?.all().clone();
                let shape = self.shape(file, &[])?;
                let place = Place {
                    file,
                    lists: vec![],
                    path: file.to_owned(),
                    thing: file.to_owned(),
                    id: String::new(),
                };
                for (key, value) in &table(value)?.named {
                    match things::SHORT.iter().find(|short| short.1 == file && short.2 == key) {
                        Some((short, _, list)) => {
                            self.other(Target::List(file, list), short, value)?;
                        }
                        None => self.outermost(&place, shape, &mut all, key, value)?,
                    }
                }
                Ok(())
            }
            Target::List(file, list) => {
                let mut all = self.tables.table(file)?.all().clone();
                let shape = self.shape(file, &[])?;
                let place = Place {
                    file,
                    lists: vec![],
                    path: String::new(),
                    thing: name.to_owned(),
                    id: String::new(),
                };
                self.outermost(&place, shape, &mut all, list, value)
            }
        }
    }

    /// Changes a list or a value of a whole table.
    fn outermost(
        &mut self,
        place: &Place,
        shape: Shape,
        all: &mut Row,
        key: &str,
        value: &Value,
    ) -> Result<()> {
        let Some((name, what)) = shape.get(own_field(key)) else {
            return Err(no_field(shape, key, value.line));
        };
        if let Some(kind) = things::of_table(place.file, name).filter(|kind| kind.numbered) {
            let prefix = kind.prefix;
            return Err(wrong(
                value,
                say!("`{key}` have names", "`{key}` 有名称"),
                say!(
                    "Write the name of the thing instead, such as `{prefix}… = {{ }}`.",
                    "改为直接写它的名称，例如 `{prefix}… = {{ }}`。"
                ),
            ));
        }
        let before = all.rows(name).len();
        self.field(place, shape, all, name, value)?;
        // Only what was touched is written anew.
        match (what, all.get(name)) {
            (What::Rows(..), Some(Cell::Rows(rows))) => {
                let old = self.tables.table(place.file)?.clone();
                for (at, row) in rows.iter().enumerate() {
                    match old.rows(name).get(at) {
                        Some(old) if old == row => {}
                        Some(_) => self.tables.put(place.file, name, at, row.clone())?,
                        None => {
                            self.room(rules::weight(row), value.line)?;
                            self.tables.append(place.file, name, row.clone())?;
                        }
                    }
                }
                for at in rows.len()..before {
                    let mut row = self.tables.row(place.file, name, at)?;
                    mark(&mut row, GONE, 1);
                    self.tables.put(place.file, name, at, row)?;
                }
            }
            (_, Some(new)) => {
                let new = new.clone();
                if let Some(own) = self.tables.table_mut(place.file)?.field_mut(name) {
                    *own = new;
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn setting(&mut self, file: &'static str, key: &str, value: &Value) -> Result<()> {
        let text = match &value.kind {
            Is::Text(text) if !text.contains(['\n', '\r', '#', ';']) => text.trim().to_owned(),
            Is::Number(number) => number.to_string(),
            Is::Truth(truth) => u8::from(*truth).to_string(),
            _ => {
                let what =
                    say!("a setting is a number or a short text", "设置只能是数字或一行文字");
                return Err(Problem::new(value.line, what));
            }
        };
        let good = |c: char| c.is_ascii_alphanumeric() || c == '_';
        if key.is_empty() || !key.chars().all(good) || key.starts_with("load_") {
            return Err(wrong(
                value,
                say!("`{key}` cannot be set here", "`{key}` 不能在这里设"),
                say!(
                    "Archives in the folder `Resource` of the plugin are loaded without it.",
                    "插件的 `Resource` 文件夹里的资源包不用写，会自动载入。"
                ),
            ));
        }
        let settings = self.tables.settings_mut(file)?;
        settings.set(key, &text);
        let place = Place {
            file,
            lists: vec![],
            path: file.to_owned(),
            thing: file.to_owned(),
            id: String::new(),
        };
        self.tell(&place, format!("{file}.{key}"), value.line, Effect::Set(text));
        Ok(())
    }

    /// Takes things away by their names.
    fn remove(&mut self, value: &Value) -> Result<()> {
        for value in &table(value)?.listed {
            let Is::Text(name) = &value.kind else {
                let is = value.what();
                return Err(wrong(
                    value,
                    say!("{is} is no name", "{is}不是名称"),
                    say!(
                        "Write `remove = {{ \"itm_sword\" }}`.",
                        "写成 `remove = {{ \"itm_sword\" }}`。"
                    ),
                ));
            };
            let Some(kind) = things::kind_of(name) else {
                let what = say!("nothing is called `{name}`", "没有叫 `{name}` 的东西");
                return Err(Problem::new(value.line, what));
            };
            let own = kind.written(name).expect("it is of this kind");
            let Some(at) = self.tables.find(kind, &own)? else {
                return Err(blocks::missing(self.tables, kind, name, value.line)?);
            };
            let mut row = self.tables.row(kind.file, kind.list, at)?;
            if kind.numbered {
                // Others know it by its number, so an empty one stays.
                row = self.emptied(kind, row)?;
            }
            mark(&mut row, if kind.numbered { REMOVED } else { GONE }, 1);
            self.tables.put(kind.file, kind.list, at, row)?;
            let name = kind.name(&own);
            let place = Place {
                file: kind.file,
                lists: vec![kind.list],
                path: name.clone(),
                thing: name.clone(),
                id: own,
            };
            self.tell(&place, name, value.line, Effect::Removed);
        }
        Ok(())
    }

    /// A thing with its name and nothing else.
    fn emptied(&mut self, kind: &'static Kind, old: Row) -> Result<Row> {
        let shape = self.shape(kind.file, &[kind.list])?;
        let mut row = rules::blank(shape, kind.file, &[kind.list]);
        for (name, value) in &mut row.0 {
            let stays =
                ["id", "name", "plural", "title", "file", "relations", "number", "same_number"];
            if stays.contains(name)
                && let Some(old) = old.get(name)
            {
                *value = old.clone();
            }
        }
        Ok(row)
    }

    /// Changes all fields that a table names.
    fn fields(
        &mut self,
        place: &Place,
        shape: Shape,
        row: &mut Row,
        table: &Table,
        is_new: bool,
    ) -> Result<()> {
        if let Some(value) = table.listed.first() {
            return Err(wrong(
                value,
                say!("this has no name", "这一项没有写名称"),
                say!("Write `name = value`.", "写成 `名称 = 值`。"),
            ));
        }
        for (name, value) in &table.named {
            if OWN.contains(&&**name) {
                continue;
            }
            self.field(place, shape, row, name, value)?;
            for twin in rules::twins(place.file, &place.lists, name) {
                if table.get(twin).is_none()
                    && let Some(new) = row.get(name).cloned()
                    && let Some(own) = row.get_mut(twin)
                {
                    *own = new;
                }
            }
        }
        if is_new && place.lists.len() == 1 {
            // Whoever is called something is so in the plural as well, unless there is another word for it.
            if table.get("name").is_some()
                && table.get("plural").is_none()
                && let Some(new) = row.get("name").cloned()
                && let Some(own) = row.get_mut("plural")
            {
                *own = new;
            }
        }
        Ok(())
    }

    fn field(
        &mut self,
        place: &Place,
        shape: Shape,
        row: &mut Row,
        name: &str,
        value: &Value,
    ) -> Result<()> {
        match shape.get(own_field(name)) {
            None => Err(no_field(shape, name, value.line)),
            Some(("id" | "number" | "same_number", _)) if place.lists.len() == 1 => {
                let what = say!("`{name}` cannot be changed", "`{name}` 不能改");
                Err(Problem::new(value.line, what))
            }
            Some((name, What::Value(Form::Block))) => self.block(place, row, name, value),
            Some((name, What::Value(_))) => self.value(place, shape, row, name, value),
            Some((name, What::Rows(inner, size))) => {
                self.list(place, inner, size, row, name, value)
            }
        }
    }

    /// Sets a number or a text.
    fn value(
        &mut self,
        place: &Place,
        shape: Shape,
        row: &mut Row,
        name: &str,
        value: &Value,
    ) -> Result<()> {
        let Some((name, What::Value(form))) = shape.get(name) else {
            return Err(no_field(shape, name, value.line));
        };
        let new = match form {
            Form::Whole => {
                let number = self.whole(place, name, value)?;
                let whole = i64::try_from(number).map(Cell::Whole);
                whole.or_else(|_| u64::try_from(number).map(Cell::Large)).map_err(|_| {
                    let what = say!("{number} is too large", "{number} 太大");
                    Problem::new(value.line, what)
                })?
            }
            Form::Real => {
                let number = self.real(value)?;
                match row.get(name) {
                    // The same number stays as it was written.
                    Some(Cell::Real(old)) if old.value == number => Cell::Real(*old),
                    _ => Cell::Real(rules::real(number)),
                }
            }
            Form::Word | Form::Rest => {
                let text = self.text(place, name, value)?;
                if text.is_empty() && form == Form::Word {
                    let what = say!("this text cannot be empty", "这里的文字不能是空的");
                    return Err(Problem::new(value.line, what));
                }
                Cell::Text(Text::from(&*text))
            }
            Form::Block => unreachable!("blocks are read elsewhere"),
        };
        let shown = show::value(self.tables, place.file, &place.lists, name, &new);
        match row.get_mut(name) {
            Some(own) => *own = new,
            // Some rows do not have it as long as they are empty.
            None => row.0.push((name, new)),
        }
        self.tell(place, place.field(shown_field(name)), value.line, Effect::Set(shown));
        Ok(())
    }

    fn whole(&mut self, place: &Place, field: &str, value: &Value) -> Result<i128> {
        match &value.kind {
            Is::Truth(truth) => Ok((*truth).into()),
            Is::Number(number) if number.fract() == 0.0 && number.abs() < 9e15 => {
                Ok(*number as i128)
            }
            Is::Number(number) if number.fract() == 0.0 => {
                // Numbers of Lua lose some digits here. What was written has all of them.
                let text = self.source.and_then(|source| source.text.get(value.at.clone()));
                text.and_then(|text| things::whole(text.trim())).ok_or_else(|| {
                    wrong(
                        value,
                        say!("{number} is too large for a number", "{number} 太大，数字写不准"),
                        say!("Write it between quotes.", "写在引号里。"),
                    )
                })
            }
            Is::Number(number) => {
                let what = say!(
                    "this has to be a whole number, not {number}",
                    "这里要整数，不能是 {number}"
                );
                Err(Problem::new(value.line, what))
            }
            Is::Text(text) => self.named(place, field, text, value.line),
            _ => {
                let is = value.what();
                let what = say!("this has to be a number, not {is}", "这里要数字，不能是{is}");
                Err(Problem::new(value.line, what))
            }
        }
    }

    /// A number by names.
    fn named(&mut self, place: &Place, field: &str, text: &str, line: u32) -> Result<i128> {
        let lists: Vec<&str> = place.lists.clone();
        match (place.file, &*lists, field) {
            ("conversation.txt", ["lines"], "state" | "next_state")
                if things::whole(text).is_none() =>
            {
                let states = self.tables.table("dialog_states.txt")?.rows("states").iter();
                let known = states.filter_map(|row| row.text("name")).any(|own| own.is(text));
                if !known && (text.is_empty() || text.contains(char::is_whitespace)) {
                    let what = say!("`{text}` cannot be a state", "`{text}` 不能当状态的名称");
                    return Err(Problem::new(line, what));
                }
                let (at, new) = self.tables.line(["dialog_states.txt", "states", "name"], text)?;
                if new {
                    let note = say!("`{text}` is a new state of talks", "`{text}` 是新的对话状态");
                    self.done.notes.push(note.to_string());
                }
                return Ok(at as i128);
            }
            ("sounds.txt", ["sounds", "choices"], "file") if things::whole(text).is_none() => {
                return self.sound_file(text, line).map(|at| at as i128);
            }
            ("item_kinds1.txt", ["items"], "swing" | "thrust") => {
                // As `swing_damage(30, pierce)`.
                let kinds = [("cut", 0), ("pierce", 256), ("blunt", 512)];
                let mut damage = 0;
                for part in text.split('|').map(str::trim) {
                    let kind = kinds.iter().find(|(name, _)| *name == part).map(|kind| kind.1);
                    let number = kind.or_else(|| things::whole(part)).ok_or_else(|| {
                        let what = say!("`{part}` is no damage", "`{part}` 不是伤害");
                        Problem::new(line, what).hint(say!(
                            "Write `\"30|pierce\"`. The others are `cut` and `blunt`.",
                            "写成 `\"30|pierce\"`，还有 `cut` 和 `blunt`。"
                        ))
                    })?;
                    damage |= number;
                }
                return Ok(damage);
            }
            ("scenes.txt", ["scenes", "passages"], "scene") if text == "exit" => {
                return Ok(100_000);
            }
            _ => {}
        }
        if let Some(wanted) = things::reference(place.file, &lists, field) {
            for part in text.split('|').map(str::trim) {
                let known = things::whole(part).or_else(|| things::constant(part)).is_some();
                if !known && wanted.written(part).is_none() {
                    let prefix = wanted.prefix;
                    let what = say!(
                        "`{field}` has to name something with `{prefix}`, not `{part}`",
                        "`{field}` 要写 `{prefix}` 开头的名称，不能是 `{part}`"
                    );
                    return Err(Problem::new(line, what));
                }
            }
        }
        blocks::expression(self.tables, text, line)
    }

    /// The place of a file in the list of all that sounds are made of.
    fn sound_file(&mut self, name: &str, line: u32) -> Result<usize> {
        // It lies in the folder `Sounds`, and nowhere else.
        if !path_names(name).is_ok_and(|names| names == [name]) {
            let what = say!("`{name}` cannot be the name of a file", "`{name}` 不能当文件名");
            return Err(Problem::new(line, what));
        }
        let (file, list) = ("sounds.txt", "files");
        let rows = self.tables.table(file)?.rows(list);
        let is_it = |row: &Row| row.text("file").is_some_and(|own| own.is(name));
        if let Some(at) = rows.iter().position(is_it) {
            return Ok(at);
        }
        let row =
            Row(vec![("file", Cell::Text(Text::from(&*plain(name)))), ("flags", Cell::Whole(0))]);
        self.tables.append(file, list, row)
    }

    fn real(&self, value: &Value) -> Result<f64> {
        let named = match &value.kind {
            Is::Number(number) => Some(*number),
            Is::Text(text) => match text.trim().parse::<f64>() {
                Ok(number) => Some(number).filter(|number| number.is_finite()),
                Err(_) => things::constant(text).map(|number| number as f64),
            },
            _ => None,
        };
        named.ok_or_else(|| {
            let is = value.what();
            let what = say!("this has to be a number, not {is}", "这里要数字，不能是{is}");
            Problem::new(value.line, what)
        })
    }

    /// A text, or one for each language. It counts more than the translations that the module has.
    fn text(&mut self, place: &Place, field: &str, value: &Value) -> Result<String> {
        let inner = place.lists.get(1).copied().unwrap_or("");
        let list = place.lists.first().copied().unwrap_or("");
        let key = openwarband_module::text_name(place.file, [list, inner], field, &place.id);
        let one = |value: &Value| match &value.kind {
            Is::Text(text) => Ok(plain(text)),
            Is::Number(number) => Ok(number.to_string()),
            _ => {
                let is = value.what();
                let what = say!("this has to be a text, not {is}", "这里要文字，不能是{is}");
                Err(Problem::new(value.line, what))
            }
        };
        let Is::Table(table) = &value.kind else {
            let text = one(value)?;
            self.done.texts.extend(key.map(|key| (None, key, spoken(&text))));
            return Ok(text);
        };
        let Some(key) = key else {
            let what = say!("`{field}` is the same in all languages", "`{field}` 不分语言");
            return Err(Problem::new(value.line, what));
        };
        let texts = blocks::languages(value, table)?;
        let usual = texts.iter().find(|(language, _)| language == "en").unwrap_or(&texts[0]);
        let first = usual.1.clone();
        for (language, text) in texts {
            self.done.texts.push((Some(language), key.clone(), text));
        }
        self.done.texts.push((None, key, first.clone()));
        Ok(plain(&first))
    }

    /// Changes operations.
    fn block(
        &mut self,
        place: &Place,
        row: &mut Row,
        name: &'static str,
        value: &Value,
    ) -> Result<()> {
        let old = row.block(name).cloned().unwrap_or_default();
        let path = place.field(shown_field(name));
        let table = table(value)?;
        let (new, front) = if table.named.is_empty() {
            let mut locals = Locals::default();
            let new = blocks::read(self.tables, &table.listed, true, &mut locals, &mut self.done)?;
            // Modules have such slips as well, and what is copied from them has to go in.
            if let Err(problem) = locals.check() {
                self.done.notes.push(problem.to_string());
            }
            let said = show::operations(self.tables, &new);
            self.tell(place, path.clone(), value.line, Effect::Set(said));
            (new, 0)
        } else {
            if let Some(value) = table.listed.first() {
                let what = say!(
                    "`before` and `after` do not go together with operations of their own",
                    "写了 `before` 或 `after`，旁边就不能再直接写操作"
                );
                return Err(Problem::new(value.line, what));
            }
            let mut locals = Locals::behind(&old);
            let mut parts = [None, None];
            for (key, value) in &table.named {
                let at = match &**key {
                    "before" => 0,
                    "after" => 1,
                    _ => {
                        let known = ["before", "after"];
                        let what = say!("operations have no `{key}`", "操作没有 `{key}`");
                        return Err(Problem::new(value.line, what).hint(meant(key, known)));
                    }
                };
                let list = &self::table(value)?.listed;
                let read = blocks::read(self.tables, list, false, &mut locals, &mut self.done)?;
                let count = read.len();
                let effect = if at == 0 { Effect::Before(count) } else { Effect::After(count) };
                self.tell(place, path.clone(), value.line, effect);
                parts[at] = Some(read);
            }
            locals.check()?;
            // A condition that fails among them ends only them. Among conditions it counts as one of them.
            let whole = |part: Option<Block>| match (part, name) {
                (None, _) => Block::default(),
                (Some(part), "if") => part,
                (Some(part), _) => tried(&part),
            };
            let [before, after] = parts.map(whole);
            let front = self.tables.fronts.get(&path).copied().unwrap_or(0);
            let mut new = Block::default();
            let put = |new: &mut Block, (code, values): (u32, &[i64])| {
                new.push(code, values.iter().copied());
            };
            old.iter().take(front).for_each(|own| put(&mut new, own));
            before.iter().for_each(|own| put(&mut new, own));
            old.iter().skip(front).for_each(|own| put(&mut new, own));
            after.iter().for_each(|own| put(&mut new, own));
            (new, front + before.len())
        };
        self.tables.fronts.insert(path, front);
        match row.get_mut(name) {
            Some(own) => *own = Cell::Block(new),
            None => row.0.push((name, Cell::Block(new))),
        }
        Ok(())
    }

    /// Changes the rows of a list.
    fn list(
        &mut self,
        place: &Place,
        shape: Shape,
        size: Size,
        row: &mut Row,
        name: &'static str,
        value: &Value,
    ) -> Result<()> {
        let table = table(value)?;
        // Lists of whole tables are called by the name of their file or by a short one.
        let path = match place.path.is_empty() {
            true => place.thing.clone(),
            false => place.field(name),
        };
        let mut lists = place.lists.clone();
        lists.push(name);
        let inner = Place { lists, path: path.clone(), ..place.clone() };
        if self.keyed(&inner, row, name, table)? {
            return Ok(());
        }
        let blank = rules::blank(shape, place.file, &inner.lists);
        let mut rows = match row.get_mut(name) {
            Some(Cell::Rows(rows)) => std::mem::take(rows),
            _ => vec![],
        };
        let done =
            if table.named.is_empty() && table.listed.is_empty() && matches!(size, Size::Like(_)) {
                // Nothing to change in a list that is as long as another one.
                Ok(())
            } else if table.named.is_empty() {
                self.replaced(&inner, shape, size, &blank, value).map(|new| rows = new)
            } else if let Some(value) = table.listed.first() {
                Err(wrong(
                    value,
                    say!("this has no name, and others here have one", "这一项没有名称，旁边的有"),
                    say!(
                        "Put rows that are to come in addition into `add = {{ … }}`.",
                        "要在原有的基础上加，写进 `add = {{ … }}`。"
                    ),
                ))
            } else {
                self.edited(&inner, shape, size, &blank, &mut rows, table)
            };
        match row.get_mut(name) {
            Some(own) => *own = Cell::Rows(rows),
            None => row.0.push((name, Cell::Rows(rows))),
        }
        done
    }

    /// A list as somebody wants it, whatever it was before.
    fn replaced(
        &mut self,
        inner: &Place,
        shape: Shape,
        size: Size,
        blank: &Row,
        value: &Value,
    ) -> Result<Vec<Row>> {
        let listed = &table(value)?.listed;
        let mut rows = Vec::with_capacity(listed.len().min(1024));
        for value in listed {
            rows.push(self.element(inner, shape, blank, value)?.0);
        }
        let count = rows.len();
        match size {
            Size::Always(most) if count > most => {
                let what = say!(
                    "there is room for {most}, not for {count}",
                    "最多 {most} 个，写了 {count} 个"
                );
                return Err(Problem::new(value.line, what));
            }
            Size::Always(most) => rows.resize(most, blank.clone()),
            Size::Like(other) => {
                let what = say!(
                    "there are as many as `{other}`, and only single ones can be changed",
                    "它和 `{other}` 一样多，只能一个一个改"
                );
                return Err(Problem::new(value.line, what));
            }
            Size::Free => {}
        }
        let shown = rows.iter().take(count);
        let shown: Vec<_> =
            shown.map(|row| show::row(self.tables, inner.file, &inner.lists, row)).collect();
        let said = format!("{{ {} }}", shown.join(", "));
        self.tell(inner, inner.path.clone(), value.line, Effect::Set(said));
        Ok(rows)
    }

    /// What a row is called in answers: its name, or what stands first in it.
    fn show_row(&mut self, inner: &Place, shape: Shape, row: &Row) -> String {
        if let Some(id) = row.text("id") {
            return id.show().into_owned();
        }
        let first = shape.all().into_iter().find(|(_, what)| matches!(what, What::Value(_)));
        let Some((name, _)) = first else { return String::new() };
        let value = row.get(name).cloned();
        value.map_or_else(String::new, |value| {
            show::value(self.tables, inner.file, &inner.lists, name, &value)
        })
    }

    fn edited(
        &mut self,
        inner: &Place,
        shape: Shape,
        size: Size,
        blank: &Row,
        rows: &mut Vec<Row>,
        table: &Table,
    ) -> Result<()> {
        for (key, value) in &table.named {
            match &**key {
                "add" => {
                    for value in &self::table(value)?.listed {
                        let (mut row, before) = self.element(inner, shape, blank, value)?;
                        self.place(inner, size, blank, rows, &mut row, before, value)?;
                    }
                }
                "remove" => {
                    for value in &self::table(value)?.listed {
                        self.drop_row(inner, shape, size, blank, rows, value)?;
                    }
                }
                "change" => {
                    for value in &self::table(value)?.listed {
                        let table = self::table(value)?;
                        let at = self.pointed(inner, shape, rows, value, table)?;
                        self.change_row(inner, shape, &mut rows[at], at.to_string(), table)?;
                    }
                }
                name if shape.get("id").is_some() => {
                    let is_it = |row: &Row| row.text("id").is_some_and(|id| id.is(name));
                    let there = rows.iter().position(is_it);
                    match (there, new_like(value)?) {
                        (Some(at), None) => {
                            let table = self::table(value)?;
                            self.change_row(inner, shape, &mut rows[at], name.to_owned(), table)?;
                        }
                        (None, Some(like)) => {
                            let mut row = blank.clone();
                            if let Some(like @ Value { kind: Is::Text(other), .. }) = like {
                                let is_it =
                                    |row: &&Row| row.text("id").is_some_and(|i| i.is(other));
                                let old = rows.iter().find(is_it).ok_or_else(|| {
                                    let what =
                                        say!("there is no `{other}` here", "这里没有 `{other}`");
                                    Problem::new(like.line, what)
                                })?;
                                self.room(rules::weight(old), like.line)?;
                                row = old.clone();
                            }
                            if name.contains(char::is_whitespace) {
                                let what = say!("`{name}` cannot be a name", "`{name}` 不能当名称");
                                return Err(Problem::new(value.line, what));
                            }
                            if let Some(id) = row.get_mut("id") {
                                *id = Cell::Text(Text::from(name));
                            }
                            let table = self::table(value)?;
                            let mut own = inner.clone();
                            own.path = inner.field(name);
                            own.id = name.to_owned();
                            self.fields(&own, shape, &mut row, table, true)?;
                            let before = table.get("before").cloned();
                            self.place(inner, size, blank, rows, &mut row, before, value)?;
                        }
                        (Some(_), Some(_)) => {
                            let what = say!("`{name}` is there already", "`{name}` 已经有了");
                            return Err(Problem::new(value.line, what));
                        }
                        (None, None) => {
                            let names: Vec<_> = (rows.iter())
                                .filter_map(|row| Some(row.text("id")?.show().into_owned()))
                                .collect();
                            let what = say!("there is no `{name}` here", "这里没有 `{name}`");
                            let known = names.iter().map(String::as_str);
                            let known = known.chain(["add", "remove", "change"]);
                            return Err(Problem::new(value.line, what).hint(meant(name, known)));
                        }
                    }
                }
                name => {
                    let what = say!("a list has no `{name}`", "列表没有 `{name}`");
                    let known = ["add", "remove", "change"];
                    return Err(Problem::new(value.line, what).hint(meant(name, known)));
                }
            }
        }
        Ok(())
    }

    fn change_row(
        &mut self,
        inner: &Place,
        shape: Shape,
        row: &mut Row,
        name: String,
        table: &Table,
    ) -> Result<()> {
        let mut own = inner.clone();
        own.path = inner.field(&name);
        if let (Some(kind), 1) = (things::of_table(inner.file, inner.lists[0]), inner.lists.len())
            && let Some(id) = row.text("id")
        {
            own.path = kind.name(&id.show());
            own.thing = own.path.clone();
        }
        own.id = row.text("id").map_or(name, |id| id.show().into_owned());
        self.fields(&own, shape, row, table, false)
    }

    /// Makes a row of a list, and says what it has to come before.
    fn element(
        &mut self,
        inner: &Place,
        shape: Shape,
        blank: &Row,
        value: &Value,
    ) -> Result<(Row, Option<Value>)> {
        self.room(rules::weight(blank), value.line)?;
        let mut row = blank.clone();
        let mut own = inner.clone();
        own.path = inner.field("new");
        own.id = NO_NAME.to_owned();
        // What is done to a row that nobody knows yet is told as one thing.
        let (told, texts) = (self.done.changes.len(), self.done.texts.len());
        let mut before = None;
        let fields: Vec<_> = (shape.all().into_iter())
            .filter(|(name, what)| {
                // Lines of talks get their names by themselves.
                matches!(what, What::Value(_)) && (*name != "id" || inner.lists.len() > 1)
            })
            .map(|(name, _)| name)
            .collect();
        match &value.kind {
            Is::Table(table) => {
                let many = fields.len();
                if table.listed.len() > many {
                    let what = say!("a row has {many} values at most", "一行最多 {many} 个值");
                    return Err(Problem::new(value.line, what));
                }
                for (name, value) in fields.iter().zip(&table.listed) {
                    self.field(&own, shape, &mut row, name, value)?;
                }
                let named = Table { named: table.named.clone(), listed: vec![] };
                self.fields(&own, shape, &mut row, &named, true)?;
                before = table.get("before").cloned();
                if inner.file == "conversation.txt" {
                    self.name_line(&mut row)?;
                }
            }
            _ => self.field(&own, shape, &mut row, fields.first().unwrap_or(&""), value)?,
        }
        self.done.changes.truncate(told);
        if shape.get("id").is_some() && row.text("id") == blank.text("id") {
            let (plugin, number) = (self.plugin, self.new);
            let start = if inner.file == "menus.txt" { "mno_" } else { "" };
            let name = format!("{start}{plugin}_{number}");
            set(&mut row, "id", Cell::Text(Text::from(&*name)));
        }
        if let Some(id) = row.text("id").map(|id| id.show().into_owned()) {
            for (_, key, _) in &mut self.done.texts[texts..] {
                *key = key.replace(NO_NAME, &id);
            }
        }
        Ok((row, before))
    }

    /// The name that the compiler of the module system gives to a line of a talk.
    fn name_line(&mut self, row: &mut Row) -> Result<()> {
        let mut states = ["state", "next_state"].map(|field| row.whole(field).unwrap_or(0));
        let rows = self.tables.table("dialog_states.txt")?.rows("states");
        let names = states.each_mut().map(|state| {
            let row = usize::try_from(*state).ok().and_then(|at| rows.get(at));
            let name = row.and_then(|row| row.text("name")).map(|name| name.show().into_owned());
            name.unwrap_or_else(|| state.to_string())
        });
        let first = format!("dlga_{}:{}", names[0], names[1]);
        let kind = things::kind_of("dlga_").expect("lines have names");
        let mut name = first.clone();
        let mut number = 0;
        while self.tables.find(kind, &name)?.is_some() {
            number += 1;
            name = format!("{first}.{number}");
        }
        if let Some(id) = row.get_mut("id") {
            *id = Cell::Text(Text::from(&*name));
        }
        Ok(())
    }

    /// Puts a new row where it belongs.
    #[expect(clippy::too_many_arguments, reason = "all of them are about one row")]
    fn place(
        &mut self,
        inner: &Place,
        size: Size,
        blank: &Row,
        rows: &mut Vec<Row>,
        row: &mut Row,
        before: Option<Value>,
        value: &Value,
    ) -> Result<()> {
        let shape = self.shape(inner.file, &inner.lists)?;
        let shown = self.show_row(inner, shape, row);
        if let Some(before) = before {
            if size != Size::Free {
                let what = say!("rows here have no order", "这里的行不分先后");
                return Err(Problem::new(before.line, what));
            }
            let at = self.found(inner, shape, rows, &before)?;
            mark(row, BEFORE, at as i64);
        }
        match size {
            Size::Free => rows.push(std::mem::take(row)),
            Size::Always(most) => {
                let Some(free) = rows.iter_mut().find(|row| rules::is_free(row, blank)) else {
                    let what = say!("all {most} places are taken", "{most} 个位置都满了");
                    return Err(wrong(
                        value,
                        what,
                        say!("Take something out with `remove`.", "先用 `remove` 拿掉几个。"),
                    ));
                };
                *free = std::mem::take(row);
            }
            Size::Like(other) => {
                let what =
                    say!("there are always as many as `{other}`", "它总是和 `{other}` 一样多");
                return Err(Problem::new(value.line, what));
            }
        }
        self.tell(inner, inner.path.clone(), value.line, Effect::Added(shown));
        Ok(())
    }

    /// The place of a row by its name, or by its number counted from 0.
    fn found(&mut self, inner: &Place, shape: Shape, rows: &[Row], value: &Value) -> Result<usize> {
        let found = match &value.kind {
            Is::Number(number) if number.fract() == 0.0 && *number >= 0.0 => {
                Some(*number as usize).filter(|at| *at < rows.len())
            }
            Is::Text(name) if shape.get("id").is_some() => {
                let (name, nth) = match name.rsplit_once('#') {
                    Some((name, nth)) => (name, nth.parse::<usize>().unwrap_or(1).max(1)),
                    None => (&**name, 1),
                };
                let is_it = |row: &Row| row.text("id").is_some_and(|id| id.is(name));
                let mut all = rows.iter().enumerate().filter(|(_, row)| is_it(row));
                all.nth(nth - 1).map(|(at, _)| at)
            }
            Is::Text(_) => {
                let first =
                    shape.all().into_iter().find(|(_, what)| matches!(what, What::Value(_)));
                let (name, _) = first.expect("rows without values are in no table");
                let mut wanted = Row::default();
                let told = self.done.changes.len();
                self.value(inner, shape, &mut wanted, name, value)?;
                self.done.changes.truncate(told);
                rows.iter().position(|row| row.get(name) == wanted.get(name))
            }
            _ => None,
        };
        found.ok_or_else(|| {
            let is = match &value.kind {
                Is::Text(text) => format!("`{text}`"),
                _ => value.what(),
            };
            let what = say!("there is no {is} in this list", "这个列表里没有 {is}");
            let mut names: BTreeSet<String> = BTreeSet::new();
            for row in rows.iter().take(1000) {
                names.insert(self.show_row(inner, shape, row));
            }
            let hint = match &value.kind {
                Is::Text(text) => meant(text, names.iter().map(String::as_str)),
                _ => say!("Rows are counted from 0.", "从 0 数起。").to_string(),
            };
            Problem::new(value.line, what).hint(hint)
        })
    }

    /// The row that `at` or `where` means.
    fn pointed(
        &mut self,
        inner: &Place,
        shape: Shape,
        rows: &[Row],
        value: &Value,
        table: &Table,
    ) -> Result<usize> {
        if let Some(at) = table.get("at") {
            return self.found(inner, shape, rows, at);
        }
        let Some(wanted) = table.get("where") else {
            return Err(wrong(
                value,
                say!("this does not say which row it changes", "没有写要改哪一行"),
                say!(
                    "Write `at = 3`, counted from 0, or `where = {{ interval = 24, uses = \"script_…\" }}`.",
                    "写 `at = 3`，从 0 数起，或者 `where = {{ interval = 24, uses = \"script_…\" }}`。"
                ),
            ));
        };
        let line = wanted.line;
        let mut fits: Vec<bool> = rows.iter().map(|row| !is_marked(row, GONE)).collect();
        for (name, value) in &self::table(wanted)?.named {
            if name == "uses" {
                let Is::Text(text) = &value.kind else {
                    let what = say!("`uses` has to be a name", "`uses` 要写名称");
                    return Err(Problem::new(value.line, what));
                };
                let Some((kind, at)) = blocks::thing(self.tables, text, value.line)? else {
                    let what = say!("nothing is called `{text}`", "没有叫 `{text}` 的东西");
                    return Err(Problem::new(value.line, what));
                };
                let wanted = i64::from(kind.tag) << 56 | at as i64;
                let uses = |row: &Row| {
                    let blocks = row.0.iter().filter_map(|(_, value)| match value {
                        Cell::Block(block) => Some(block),
                        _ => None,
                    });
                    let mut values = blocks.flat_map(Block::iter).flat_map(|(_, values)| values);
                    values.any(|value| *value == wanted)
                };
                fits.iter_mut().zip(rows).for_each(|(fits, row)| *fits &= uses(row));
                continue;
            }
            let Some((name, What::Value(form))) = shape.get(own_field(name)) else {
                return Err(no_field(shape, name, value.line));
            };
            if form == Form::Block {
                let what = say!("operations are found with `uses`", "找操作要用 `uses`");
                return Err(Problem::new(value.line, what));
            }
            let mut own = Row::default();
            let told = self.done.changes.len();
            self.value(inner, shape, &mut own, name, value)?;
            self.done.changes.truncate(told);
            let same = |row: &Row| match (row.get(name), own.get(name)) {
                (Some(Cell::Real(a)), Some(Cell::Real(b))) => a.value == b.value,
                (a, b) => a == b,
            };
            fits.iter_mut().zip(rows).for_each(|(fits, row)| *fits &= same(row));
        }
        let found: Vec<_> = (0..rows.len()).filter(|at| fits[*at]).collect();
        match *found {
            [at] => Ok(at),
            [] => {
                let what = say!("no row is like this", "没有这样的行");
                Err(Problem::new(line, what))
            }
            _ => {
                let count = found.len();
                let some: Vec<_> = found.iter().take(10).map(usize::to_string).collect();
                let some = some.join(", ");
                let what =
                    say!("{count} rows are like this: {some}", "有 {count} 行是这样：{some}");
                Err(Problem::new(line, what).hint(say!(
                    "Say more in `where`, or take one with `at`.",
                    "在 `where` 里写得更细，或者用 `at` 指定一行。"
                )))
            }
        }
    }

    fn drop_row(
        &mut self,
        inner: &Place,
        shape: Shape,
        size: Size,
        blank: &Row,
        rows: &mut [Row],
        value: &Value,
    ) -> Result<()> {
        let at = self.found(inner, shape, rows, value)?;
        let shown = self.show_row(inner, shape, &rows[at]);
        match size {
            Size::Always(_) => rows[at] = blank.clone(),
            Size::Like(other) => {
                let what =
                    say!("there are always as many as `{other}`", "它总是和 `{other}` 一样多");
                return Err(Problem::new(value.line, what));
            }
            // Passages of scenes count the choices of a menu, so one that goes leaves its place.
            Size::Free if inner.file == "menus.txt" => {
                let mut never = Block::default();
                never.push(31, [0, 1]);
                if let Some(when) = rows[at].get_mut("if") {
                    *when = Cell::Block(never);
                }
            }
            Size::Free => mark(&mut rows[at], GONE, 1),
        }
        self.tell(inner, inner.path.clone(), value.line, Effect::Dropped(shown));
        Ok(())
    }

    /// Lists whose rows have names that stand elsewhere: skills, weapons, factions and faces. False if it is
    /// none of them, or if the table gives rows without names.
    fn keyed(&mut self, inner: &Place, row: &mut Row, name: &str, table: &Table) -> Result<bool> {
        let kind = match (inner.file, name) {
            _ if table.named.is_empty() => return Ok(false),
            ("troops.txt", "skills" | "proficiencies" | "faces")
            | ("factions.txt", "relations") => name,
            _ => return Ok(false),
        };
        let own = Place { path: String::new(), ..inner.clone() };
        for (key, value) in &table.named {
            let path = inner.field(key);
            let shown = match kind {
                "skills" => {
                    let skills = things::kind_of("skl_").expect("skills have names");
                    let at = match skills.written(key) {
                        Some(id) => self.tables.find(skills, &id)?,
                        None => None,
                    };
                    let Some(at) = at else {
                        return Err(blocks::missing(self.tables, skills, key, value.line)?);
                    };
                    let level = self.whole(&own, "", value)?;
                    if !(0..=15).contains(&level) {
                        let what = say!("a skill goes from 0 to 15", "技能是 0 到 15");
                        return Err(Problem::new(value.line, what));
                    }
                    // Eight in each number, four bits for each.
                    let place = (at / 8, at % 8 * 4);
                    let Some(Cell::Rows(words)) = row.get_mut(name) else { return Ok(false) };
                    let Some(word) = words.get_mut(place.0) else {
                        let what = say!("troops have no room for `{key}`", "兵种存不下 `{key}`");
                        return Err(Problem::new(value.line, what));
                    };
                    let points = word.whole("points").unwrap_or(0);
                    let points = points & !(15 << place.1) | (level as i64) << place.1;
                    set(word, "points", Cell::Whole(points));
                    level.to_string()
                }
                "proficiencies" => {
                    let at = WEAPONS.iter().position(|known| known == key).ok_or_else(|| {
                        let what = say!("there is no weapon `{key}`", "没有 `{key}` 这种武器");
                        Problem::new(value.line, what).hint(meant(key, WEAPONS))
                    })?;
                    let points = self.whole(&own, "", value)?;
                    if !(0..=1023).contains(&points) {
                        let what = say!("a proficiency goes from 0 to 1023", "熟练度是 0 到 1023");
                        return Err(Problem::new(value.line, what));
                    }
                    let Some(Cell::Rows(rows)) = row.get_mut(name) else { return Ok(false) };
                    set(&mut rows[at], "points", Cell::Whole(points as i64));
                    points.to_string()
                }
                "relations" => {
                    let factions = things::kind_of("fac_").expect("factions have names");
                    let at = match factions.written(key) {
                        Some(id) => self.tables.find(factions, &id)?,
                        None => None,
                    };
                    let Some(at) = at else {
                        return Err(blocks::missing(self.tables, factions, key, value.line)?);
                    };
                    let relation = self.real(value)?;
                    if !(-1.0..=1.0).contains(&relation) {
                        let what = say!("a relation goes from -1 to 1", "关系是 -1 到 1");
                        return Err(Problem::new(value.line, what));
                    }
                    let Some(Cell::Rows(rows)) = row.get_mut(name) else { return Ok(false) };
                    set(&mut rows[at], "relation", Cell::Real(rules::real(relation)));
                    relation.to_string()
                }
                _ => {
                    let first = match &**key {
                        "face_1" => 0,
                        "face_2" => 4,
                        _ => {
                            let what = say!("there is no face `{key}`", "没有 `{key}` 这张脸");
                            let known = ["face_1", "face_2"];
                            return Err(Problem::new(value.line, what).hint(meant(key, known)));
                        }
                    };
                    let code = match &value.kind {
                        Is::Text(code) => face(code),
                        _ => None,
                    };
                    let Some(numbers) = code else {
                        let what = say!("this is no code of a face", "这不是脸的代码");
                        return Err(Problem::new(value.line, what).hint(say!(
                            "Write the 64 digits that the game shows with Ctrl+E, with `0x` in front and between quotes.",
                            "在游戏的捏脸界面按 Ctrl+E，把那 64 位连同前面的 `0x` 写在引号里。"
                        )));
                    };
                    let Some(Cell::Rows(rows)) = row.get_mut(name) else { return Ok(false) };
                    for (row, number) in rows[first..].iter_mut().zip(numbers) {
                        let number = i64::try_from(number).map_or(Cell::Large(number), Cell::Whole);
                        set(row, "key", number);
                    }
                    format!("{:?}", if let Is::Text(code) = &value.kind { &**code } else { "" })
                }
            };
            self.tell(inner, path, value.line, Effect::Set(shown));
        }
        Ok(true)
    }
}

fn set(row: &mut Row, name: &str, value: Cell) {
    if let Some(own) = row.get_mut(name) {
        *own = value;
    }
}

/// The four numbers of the code of a face, the first digits first.
fn face(code: &str) -> Option<[u64; 4]> {
    let digits = code.trim().strip_prefix("0x")?;
    if digits.is_empty() || digits.len() > 64 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let digits = format!("{digits:0>64}");
    let part = |at: usize| u64::from_str_radix(&digits[at * 16..][..16], 16).unwrap_or(0);
    Some([part(0), part(1), part(2), part(3)])
}

/// Operations that end with themselves.
fn tried(part: &Block) -> Block {
    let mut whole = Block::default();
    whole.push(4, []);
    part.iter().for_each(|(code, values)| whole.push(code, values.iter().copied()));
    whole.push(3, []);
    whole
}

/// A text as people read it.
pub fn spoken(text: &str) -> String {
    text.replace('_', " ")
}

fn no_field(shape: Shape, name: &str, line: u32) -> Problem {
    let known = shape.all();
    let known = known.iter().map(|(name, _)| shown_field(name));
    let known = known.filter(|name| *name != "id" && !name.starts_with("same_"));
    let what = say!("there is no `{name}` here", "这里没有 `{name}`");
    Problem::new(line, what).hint(meant(name, known))
}

/// A new row made after an old one, which keeps what belongs to its own place.
fn copied(kind: &Kind, new: &Row, mut old: Row, from: usize, at: usize) -> Row {
    old.0.retain(|(name, _)| ![GONE, BEFORE, KEPT, REMOVED].contains(name));
    for name in ["id", "number", "same_number"] {
        if let (Some(own), Some(value)) = (old.get_mut(name), new.get(name)) {
            *own = value.clone();
        }
    }
    if kind.file == "music.txt"
        && let (Some(own), Some(value)) = (old.get_mut("file"), new.get("file"))
    {
        *own = value.clone();
    }
    if let Some(Cell::Rows(relations)) = old.get_mut("relations") {
        // To itself it is as the other one is to itself.
        if let (Some(own), true) = (relations.get(from).cloned(), at < relations.len()) {
            relations[at] = own;
        }
    }
    old
}

/// Puts an empty thing with a name behind the others, and says which number it has.
pub fn add_empty(tables: &mut Tables, kind: &'static Kind, own: &str) -> Result<usize> {
    let table = tables.table(kind.file)?;
    let at = table.rows(kind.list).len();
    let Some((_, What::Rows(shape, _))) = table.shape().get(kind.list) else {
        unreachable!("{} has a list {}", kind.file, kind.list)
    };
    let mut row = rules::blank(shape, kind.file, &[kind.list]);
    let text = |text: &str| Cell::Text(Text::from(text));
    set(&mut row, "id", text(own));
    let bare = own.strip_prefix(kind.written).unwrap_or(own);
    for name in ["name", "plural", "title"] {
        set(&mut row, name, text(bare));
    }
    match kind.file {
        "music.txt" => set(&mut row, "file", text(&format!("{own}.ogg"))),
        "parties.txt" => {
            set(&mut row, "number", Cell::Whole(at as i64));
            set(&mut row, "same_number", Cell::Whole(at as i64));
        }
        "factions.txt" => {
            let relation = Row(vec![("relation", Cell::Real(0.0.into()))]);
            for other in 0..at {
                let mut row = tables.row(kind.file, kind.list, other)?;
                if let Some(Cell::Rows(relations)) = row.get_mut("relations") {
                    relations.push(relation.clone());
                }
                tables.put(kind.file, kind.list, other, row)?;
            }
            set(&mut row, "relations", Cell::Rows(vec![relation; at + 1]));
        }
        _ => {}
    }
    mark(&mut row, KEPT, 1);
    tables.append(kind.file, kind.list, row)?;
    if kind.file == "parties.txt"
        && let Some(Cell::Whole(last)) = tables.table_mut(kind.file)?.field_mut("last_number")
    {
        *last += 1;
    }
    Ok(at)
}
