//! Presets: files with the values that differ from those that a pack starts with.

use crate::{
    Pack,
    file::{Answer, Fields, read},
};
use openwarband_table::{Kind, MOMENTS, Problem, Table, Value, Words, meant, parse, say, short};
use std::path::Path;

/// The folder that they are in.
pub(crate) const PRESETS: &str = "presets";
/// Values of a preset, and scenes that have some of their own.
const MOST_VALUES: usize = 1000;
const MOST_SCENES: usize = 1000;

/// A value for a parameter, by its name.
pub type Given = (String, Vec<f64>);

/// One set of values.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Preset {
    /// That of its file.
    pub id: String,
    pub name: Words,
    pub about: Words,
    /// `effect.value`, or `effect.value@night` for the value at night.
    pub values: Vec<Given>,
    /// The same for parameters of the engine.
    pub engine: Vec<Given>,
    /// More values in some scenes, by the name of the scene.
    pub scenes: Vec<(String, Vec<Given>)>,
}

impl Preset {
    pub(crate) fn read(folder: &Path, path: &str, line: u32) -> Answer<Self> {
        let source = read(folder, path, line, ".lua")?;
        let id = path.rsplit('/').next().unwrap_or(path).trim_end_matches(".lua");
        Self::parse(id, &source).map_err(|problem| problem.in_file(path))
    }

    /// Reads the text of a preset. Whether a pack has these values is another question.
    pub fn parse(id: &str, source: &str) -> Answer<Self> {
        let table = parse(source)?;
        let known = ["name", "about", "values", "engine", "scenes"];
        let fields = Fields::whole(&table, 1, say!("a preset", "预设"), &known)?;
        let mut scenes = vec![];
        if let Some(value) = fields.get("scenes") {
            for (name, value) in entries(value, MOST_SCENES)? {
                scenes.push((name.clone(), given(value)?));
            }
        }
        let list = |name| fields.get(name).map_or(Ok(vec![]), given);
        Ok(Self {
            id: id.to_owned(),
            name: fields.words("name")?.unwrap_or_else(|| Words::same(id)),
            about: fields.words("about")?.unwrap_or_default(),
            values: list("values")?,
            engine: list("engine")?,
            scenes,
        })
    }

    /// Whether the pack has all of these values.
    pub(crate) fn check(&self, pack: &Pack) -> Answer<()> {
        let all = self.scenes.iter().flat_map(|(_, values)| values).chain(&self.values);
        for (name, _) in all {
            let plain = name.split('@').next().unwrap_or(name);
            if !pack.names().any(|known| known == plain) {
                let names: Vec<String> = pack.names().collect();
                let hint = meant(plain, names.iter().map(String::as_str));
                let what =
                    say!("the pack has no value `{plain}`", "画面包里没有叫 `{plain}` 的数值");
                let file = format!("{PRESETS}/{}.lua", self.id);
                return Err(Problem::new(0, what).hint(hint).in_file(file));
            }
        }
        Ok(())
    }
}

impl Pack {
    /// Names of all values, with the switch of each effect.
    pub fn names(&self) -> impl Iterator<Item = String> {
        self.effects.iter().flat_map(|effect| {
            let own = effect.values.iter().map(|value| value.name.as_str());
            ["on"].into_iter().chain(own).map(|name| format!("{}.{name}", effect.name))
        })
    }
}

fn entries(value: &Value, most: usize) -> Answer<&[(String, Value)]> {
    match &value.kind {
        Kind::Table(Table { named, listed }) if listed.is_empty() && named.len() <= most => {
            Ok(named)
        }
        _ => {
            let what = say!(
                "expected a table with at most {most} names",
                "这里要写一个表，最多 {most} 项，每项都要有名称"
            );
            Err(Problem::new(value.line, what))
        }
    }
}

fn given(value: &Value) -> Answer<Vec<Given>> {
    let mut out = vec![];
    for (name, value) in entries(value, MOST_VALUES)? {
        let wrong = || {
            let (name, found) = (short(name), value.what());
            Problem::new(value.line, say!("`{name}` cannot be {found}", "`{name}` 不能是{found}")).hint(say!(
                "Write a number, true or false, or {{ 1, night = 2 }} for another value at night.",
                "写数字、true 或 false，或者 {{ 1, night = 2 }}，表示夜里用另一个值。"
            ))
        };
        let plain = |value: &Value| match &value.kind {
            Kind::Number(number) => Some(vec![*number]),
            Kind::Truth(truth) => Some(vec![f64::from(u8::from(*truth))]),
            Kind::Table(Table { named, listed }) if named.is_empty() => numbers(listed),
            _ => None,
        };
        let Kind::Table(table) = &value.kind else {
            out.push((name.clone(), plain(value).ok_or_else(wrong)?));
            continue;
        };
        if !table.listed.is_empty() {
            out.push((name.clone(), numbers(&table.listed).ok_or_else(wrong)?));
        }
        for (moment, value) in &table.named {
            if !MOMENTS.contains(&&**moment) {
                let moment = short(moment);
                let what =
                    say!("nothing is called `{moment}` here", "这里没有叫 `{moment}` 的时候");
                return Err(Problem::new(value.line, what).hint(meant(&moment, MOMENTS)));
            }
            out.push((format!("{name}@{moment}"), plain(value).ok_or_else(wrong)?));
        }
    }
    Ok(out)
}

fn numbers(listed: &[Value]) -> Option<Vec<f64>> {
    let number = |value: &Value| match value.kind {
        Kind::Number(number) => Some(number),
        _ => None,
    };
    listed.iter().map(number).collect::<Option<Vec<_>>>().filter(|all| (1..=4).contains(&all.len()))
}
