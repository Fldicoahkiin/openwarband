//! `plugin.lua` and `plugins.txt`: what a plugin says about itself, and the order of all of them.

use crate::path::path_names;
use openwarband_table::{Kind, Problem, Table, Value};
use openwarband_words::{Language, Words, say};
use serde::{Deserialize, Serialize};
use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet},
    fmt,
};

/// Entries of a list in a manifest, and choices of a setting.
const MOST_ENTRIES: usize = 1000;
const MOST_CHOICES: usize = 100;
/// Bytes of a name or a choice, and of any other text.
const LONGEST_NAME: usize = 200;
const LONGEST_TEXT: usize = 10_000;

/// The file with settings has those of the engine under these names, and those of each plugin under its own.
const TAKEN: [&str; 2] = ["engine", "options"];

/// Numbers with dots. What is left out is 0.
#[derive(Clone, Debug)]
pub struct Version(Vec<u32>);

impl PartialEq for Version {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for Version {}

impl Version {
    pub fn parse(text: &str) -> Option<Self> {
        text.trim().split('.').map(|part| part.parse().ok()).collect::<Option<_>>().map(Self)
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        let part = |v: &Self, i: usize| v.0.get(i).copied().unwrap_or(0);
        (0..self.0.len().max(other.0.len()))
            .map(|i| part(self, i).cmp(&part(other, i)))
            .find(|o| o.is_ne())
            .unwrap_or(Ordering::Equal)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let parts: Vec<String> = self.0.iter().map(u32::to_string).collect();
        f.write_str(&parts.join("."))
    }
}

/// Conditions such as `>=1.1.5 <2`. All of them have to hold.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wanted(Vec<(String, Version)>);

impl Wanted {
    pub fn parse(text: &str) -> Option<Self> {
        let one = |word: &str| {
            let digits = word.find(|c: char| c.is_ascii_digit())?;
            let (sign, version) = word.split_at(digits);
            matches!(sign, "" | "=" | "==" | ">" | ">=" | "<" | "<=")
                .then(|| Some((sign.to_owned(), Version::parse(version)?)))?
        };
        text.split_whitespace().map(one).collect::<Option<_>>().map(Self)
    }

    pub fn allows(&self, version: &Version) -> bool {
        self.0.iter().all(|(sign, wanted)| match sign.as_str() {
            ">" => version > wanted,
            ">=" => version >= wanted,
            "<" => version < wanted,
            "<=" => version <= wanted,
            _ => version == wanted,
        })
    }
}

impl fmt::Display for Wanted {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let parts: Vec<String> = self.0.iter().map(|(sign, v)| format!("{sign}{v}")).collect();
        f.write_str(&parts.join(" "))
    }
}

/// A text, or one in each language.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Said {
    pub en: String,
    pub zh: String,
}

/// A text of at most so many bytes.
fn text(value: &Value, what: &str, longest: usize) -> Result<Option<String>, Problem> {
    let text = match &value.kind {
        Kind::Text(text) => text.clone(),
        Kind::Number(number) => number.to_string(),
        _ => return Ok(None),
    };
    let bytes = text.len();
    if bytes > longest {
        let why = say!(
            "{what} has {bytes} bytes; {longest} are the most",
            "{what} 有 {bytes} 字节，最多 {longest} 字节"
        );
        return Err(Problem::new(value.line, why));
    }
    Ok(Some(text))
}

fn has_to_be(value: &Value, what: Words) -> Problem {
    Problem::new(value.line, what)
}

/// The entries of a list without names.
fn list<'a>(value: &'a Value, what: &str, most: usize) -> Result<&'a [Value], Problem> {
    let Kind::Table(table) = &value.kind else { return Ok(&[]) };
    let count = table.listed.len();
    if count > most {
        let why = say!(
            "{what} has {count} entries; {most} are the most",
            "{what} 有 {count} 项，最多 {most} 项"
        );
        return Err(Problem::new(value.line, why));
    }
    Ok(&table.listed)
}

impl fmt::Display for Said {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match Language::spoken() {
            Language::English => &self.en,
            Language::Chinese => &self.zh,
        })
    }
}

impl Said {
    fn plain(text: impl Into<String>) -> Self {
        let en: String = text.into();
        Self { zh: en.clone(), en }
    }

    /// Nothing if it is no text.
    fn read(value: &Value, what: &str, longest: usize) -> Result<Option<Self>, Problem> {
        let Kind::Table(table) = &value.kind else {
            return Ok(text(value, what, longest)?.map(Self::plain));
        };
        let get = |key: &str| match table.get(key) {
            Some(value) => text(value, what, longest),
            None => Ok(None),
        };
        let (en, zh) = (get("en")?, get("zh")?);
        let any = en.clone().or_else(|| zh.clone());
        Ok(any.map(|any| Self { en: en.unwrap_or_else(|| any.clone()), zh: zh.unwrap_or(any) }))
    }
}

/// The value of a setting.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Choice {
    Flag(bool),
    Number(f64),
    Text(String),
}

impl Choice {
    /// Nothing if it is none.
    fn read(value: &Value, what: &str, longest: usize) -> Result<Option<Self>, Problem> {
        Ok(match &value.kind {
            Kind::Truth(truth) => Some(Self::Flag(*truth)),
            Kind::Number(number) if number.is_finite() => Some(Self::Number(*number)),
            Kind::Text(_) => text(value, what, longest)?.map(Self::Text),
            _ => None,
        })
    }
}

/// Something that the player can change.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Setting {
    pub key: String,
    pub name: Said,
    pub order: f64,
    pub default: Choice,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub step: Option<f64>,
    /// With their names, for a setting that is one of a few.
    pub choices: Vec<(Choice, Said)>,
}

impl Setting {
    /// The nearest value that the setting can have.
    pub fn fit(&self, value: Choice) -> Result<Choice, String> {
        let key = &self.key;
        if !self.choices.is_empty() {
            return if self.choices.iter().any(|(choice, _)| *choice == value) {
                Ok(value)
            } else {
                let known: Vec<String> = self
                    .choices
                    .iter()
                    .map(|(c, _)| serde_json::to_string(c).unwrap_or_default())
                    .collect();
                let known = known.join(", ");
                Err(say!("{key} is one of {known}", "{key} 是这些里的一个：{known}").to_string())
            };
        }
        match (&self.default, value) {
            (Choice::Number(_), Choice::Number(v)) => {
                let low = self.min.unwrap_or(f64::NEG_INFINITY);
                let stepped = match self.step {
                    Some(step) if step > 0.0 => {
                        let from = self.min.unwrap_or(0.0);
                        let stepped = from + ((v - from) / step).round() * step;
                        // 3.4 and not 3.4000000000000004, which is what steps of 0.1 add up to.
                        format!("{stepped:.13e}").parse().unwrap_or(stepped)
                    }
                    _ => v,
                };
                Ok(Choice::Number(stepped.min(self.max.unwrap_or(f64::INFINITY)).max(low)))
            }
            (Choice::Flag(_), Choice::Flag(v)) => Ok(Choice::Flag(v)),
            (Choice::Text(_), Choice::Text(v)) => Ok(Choice::Text(v)),
            (Choice::Number(_), _) => Err(say!("{key} is a number", "{key} 是数字").to_string()),
            (Choice::Flag(_), _) => {
                Err(say!("{key} is true or false", "{key} 是 true 或 false").to_string())
            }
            (Choice::Text(_), _) => Err(say!("{key} is a text", "{key} 是文字").to_string()),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Manifest {
    pub id: String,
    pub name: Said,
    pub description: Said,
    pub version: Option<Version>,
    /// Engines that it is made for, if it says so.
    pub wse2: Option<Wanted>,
    pub openwarband: Option<Wanted>,
    /// Empty for every module.
    pub modules: Vec<String>,
    pub requires: Vec<(String, Wanted)>,
    pub conflicts: Vec<String>,
    pub before: Vec<String>,
    pub after: Vec<String>,
    pub settings: Vec<Setting>,
    pub native: bool,
    pub main: String,
    pub vital: bool,
}

fn names(table: &Table, key: &str) -> Result<Vec<String>, Problem> {
    let Some(value) = table.get(key) else { return Ok(vec![]) };
    let name = |value: &Value| match &value.kind {
        Kind::Text(_) => Ok(text(value, key, LONGEST_NAME)?.unwrap_or_default()),
        _ => {
            let what = say!("{key} has to be a list of names", "{key} 要是一串名称");
            Err(has_to_be(value, what))
        }
    };
    match &value.kind {
        Kind::Nothing => Ok(vec![]),
        Kind::Table(_) => list(value, key, MOST_ENTRIES)?.iter().map(name).collect(),
        _ => Ok(vec![name(value)?]),
    }
}

fn too_many(value: &Value, list: &str) -> Problem {
    let what = say!("{list} has more than {MOST_ENTRIES} entries", "{list} 超过 {MOST_ENTRIES} 项");
    Problem::new(value.line, what)
}

fn wanted(value: &Value, text: &str, key: &str) -> Result<Wanted, Problem> {
    let wrong = || {
        say!(
            "{key}: {text:?} is not a condition such as \">=1.0 <2\"",
            "{key}：{text:?} 不是条件，条件写成 \">=1.0 <2\" 这样"
        )
    };
    Wanted::parse(text).ok_or_else(|| Problem::new(value.line, wrong()))
}

impl Manifest {
    /// For a plugin without `plugin.lua`.
    pub fn bare(id: &str) -> Self {
        Self {
            id: id.to_owned(),
            name: Said::plain(id),
            main: "main.lua".into(),
            ..Self::default()
        }
    }

    /// Whether a folder of this name can hold a plugin.
    pub fn check_id(id: &str) -> Result<(), Words> {
        let good = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-';
        if id.is_empty() || !id.chars().all(good) {
            return Err(say!(
                "the name of its folder may only have the letters a to z, digits, _ and -",
                "文件夹的名称只能用小写字母 a 到 z、数字、_ 和 -"
            ));
        }
        if TAKEN.contains(&id) {
            return Err(say!(
                "the settings of the engine have this name. Give its folder another one",
                "引擎自己的设置用了这个名称。给它的文件夹换一个名称"
            ));
        }
        Ok(())
    }

    /// What `plugin.lua` says. The problem names no file.
    pub fn read(id: &str, table: &Table) -> Result<Self, Problem> {
        let mut manifest = Self::bare(id);
        let word = |key: &str| {
            let Some(value) = table.get(key).filter(|value| value.kind != Kind::Nothing) else {
                return Ok(None);
            };
            match text(value, key, LONGEST_TEXT)? {
                Some(text) => Ok(Some((value, text))),
                None => {
                    let what = say!("{key} has to be a text", "{key} 要是一段文字");
                    Err(has_to_be(value, what))
                }
            }
        };
        if let Some((value, own)) = word("id")?
            && own != id
        {
            let why = say!(
                "id is {own:?}, but the folder is named {id:?}; use the same name",
                "id 是 {own:?}，文件夹却叫 {id:?}，两处要用同一个名称"
            );
            return Err(Problem::new(value.line, why));
        }
        let said = |key: &str| match table.get(key) {
            Some(value) => Said::read(value, key, LONGEST_TEXT),
            None => Ok(None),
        };
        manifest.name = said("name")?.unwrap_or(manifest.name);
        manifest.description = said("description")?.unwrap_or_default();
        if let Some((value, version)) = word("version")? {
            manifest.version = Some(Version::parse(&version).ok_or_else(|| {
                let why = say!(
                    "version {version:?} has to be numbers with dots, such as \"1.2\"",
                    "version {version:?} 要是用点隔开的数字，例如 \"1.2\""
                );
                Problem::new(value.line, why)
            })?);
        }
        let engine = |key: &str| match word(key)? {
            Some((value, text)) => wanted(value, &text, key).map(Some),
            None => Ok(None),
        };
        manifest.wse2 = engine("wse2")?;
        manifest.openwarband = engine("openwarband")?;
        manifest.modules = names(table, "modules")?;
        manifest.conflicts = names(table, "conflicts")?;
        manifest.before = names(table, "before")?;
        manifest.after = names(table, "after")?;
        if let Some(value) = table.get("requires")
            && let Kind::Table(requires) = &value.kind
        {
            if requires.listed.len() + requires.named.len() > MOST_ENTRIES {
                return Err(too_many(value, "requires"));
            }
            let name = |value: &Value| match &value.kind {
                Kind::Text(_) => Ok(text(value, "requires", LONGEST_NAME)?.unwrap_or_default()),
                _ => {
                    let what = say!("requires has to list plugins", "requires 要列出插件");
                    Err(has_to_be(value, what))
                }
            };
            for value in &requires.listed {
                manifest.requires.push((name(value)?, Wanted::default()));
            }
            for (id, value) in &requires.named {
                manifest.requires.push((id.clone(), wanted(value, &name(value)?, "requires")?));
            }
            manifest.requires.sort_by(|a, b| a.0.cmp(&b.0));
        }
        let truth = |key: &str| table.get(key).is_some_and(|v| v.kind == Kind::Truth(true));
        manifest.native = truth("native");
        manifest.vital = truth("vital");
        if let Some((value, main)) = word("main")? {
            path_names(&main).map_err(|why| Problem::new(value.line, why))?;
            manifest.main = main;
        }
        if let Some(value) = table.get("settings")
            && let Kind::Table(settings) = &value.kind
        {
            if settings.named.len() > MOST_ENTRIES {
                return Err(too_many(value, "settings"));
            }
            for (key, value) in &settings.named {
                let Kind::Table(about) = &value.kind else {
                    let what = say!(
                        "settings: each has a name and a table with a default",
                        "settings：每一项有一个名称，和一张写着 default 的表"
                    );
                    return Err(has_to_be(value, what));
                };
                manifest.settings.push(setting(key, value.line, about)?);
            }
            manifest
                .settings
                .sort_by(|a, b| a.order.total_cmp(&b.order).then_with(|| a.key.cmp(&b.key)));
        }
        Ok(manifest)
    }
}

fn setting(key: &str, line: u32, about: &Table) -> Result<Setting, Problem> {
    let number = |name: &str| match about.get(name)?.kind {
        Kind::Number(number) => Some(number),
        _ => None,
    };
    let of = |name: &str| format!("settings.{key}.{name}");
    let entries = |name: &str| match about.get(name) {
        Some(value) => list(value, &of(name), MOST_CHOICES),
        None => Ok(&[][..]),
    };
    let choice = |name: &str| match about.get(name) {
        Some(value) => Choice::read(value, &of(name), LONGEST_TEXT),
        None => Ok(None),
    };
    let default = choice("default")?;
    let (labels, values) = (entries("labels")?, entries("choices")?);
    let mut choices = vec![];
    for (i, value) in values.iter().enumerate() {
        let Some(choice) = Choice::read(value, &of("choices"), LONGEST_NAME)? else { continue };
        let label = labels.get(i).unwrap_or(value);
        let label = Said::read(label, &of("labels"), LONGEST_NAME)?;
        choices.push((choice, label.unwrap_or_default()));
    }
    let name = match about.get("name") {
        Some(name) => Said::read(name, &of("name"), LONGEST_NAME)?,
        None => None,
    };
    let default =
        default.or_else(|| choices.first().map(|(choice, _)| choice.clone())).ok_or_else(|| {
            let why = say!(
                "settings.{key} needs a default: a number, a text or true/false",
                "settings.{key} 要有 default：数字、文字，或者 true/false"
            );
            Problem::new(line, why)
        })?;
    Ok(Setting {
        name: name.unwrap_or_else(|| Said::plain(key)),
        order: number("order").unwrap_or(f64::MAX),
        default,
        min: number("min"),
        max: number("max"),
        step: number("step"),
        choices,
        key: key.to_owned(),
    })
}

/// `plugins.txt`: which plugins the player wants, and in which order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Order {
    /// With whether it is on.
    pub listed: Vec<(String, bool)>,
}

impl Order {
    pub fn parse(text: &str) -> Self {
        let line = |line: &str| {
            let line = line.trim();
            let on = match line.chars().next()? {
                '+' => true,
                '-' => false,
                // A comment, or the key of the menu.
                _ => return None,
            };
            Some((line[1..].trim().to_owned(), on))
        };
        Self { listed: text.trim_start_matches('\u{feff}').lines().filter_map(line).collect() }
    }

    /// The same as text, for [`Self::parse`].
    pub fn text(&self) -> String {
        let line = |(id, on): &(String, bool)| format!("{} {id}\n", if *on { '+' } else { '-' });
        self.listed.iter().map(line).collect()
    }

    fn place(&self, id: &str) -> usize {
        self.listed.iter().position(|(name, _)| name == id).unwrap_or(usize::MAX)
    }

    pub fn wants(&self, id: &str) -> bool {
        self.listed.iter().find(|(name, _)| name == id).is_none_or(|(_, on)| *on)
    }
}

/// Where the plugins are going to run.
#[derive(Clone, Debug)]
pub struct Place {
    pub engine: Version,
    pub module: Option<String>,
}

/// The plugins that can be loaded, in order, and why the others cannot.
pub fn sort(
    manifests: &BTreeMap<String, Manifest>,
    order: &Order,
    place: &Place,
) -> (Vec<String>, BTreeMap<String, String>) {
    let mut refused = BTreeMap::new();
    // As the player listed them, then by name.
    let mut wished: Vec<&Manifest> = manifests.values().filter(|m| order.wants(&m.id)).collect();
    wished.sort_by_key(|m| (order.place(&m.id), m.id.clone()));
    let mut kept: Vec<&Manifest> = vec![];
    for manifest in wished {
        let reason = if manifest.openwarband.as_ref().is_some_and(|w| !w.allows(&place.engine)) {
            let wanted = manifest.openwarband.as_ref().expect("just looked at");
            let engine = &place.engine;
            Some(say!(
                "it needs OpenWarband {wanted}; this is {engine}",
                "它要 OpenWarband {wanted}，这里是 {engine}"
            ))
        } else if manifest.wse2.is_some() && manifest.openwarband.is_none() {
            Some(say!(
                "it is made for WSE2; if it also works here, add openwarband = \">=0.1\"",
                "它是给 WSE2 做的。如果在这里也能用，加上 openwarband = \">=0.1\""
            ))
        } else if manifest.native {
            Some(say!(
                "it brings a library of its own, which this engine cannot load",
                "它带有自己的动态库，这个引擎不能加载"
            ))
        } else if let Some(module) = &place.module
            && !manifest.modules.is_empty()
            && !manifest.modules.contains(module)
        {
            let modules = manifest.modules.join(", ");
            Some(say!("it is only for {modules}", "它只给这些模组用：{modules}"))
        } else {
            let clash = |m: &&&Manifest| {
                manifest.conflicts.contains(&m.id) || m.conflicts.contains(&manifest.id)
            };
            kept.iter().find(clash).map(|Manifest { id, .. }| {
                say!("it does not go together with {id}", "它不能和 {id} 一起用")
            })
        };
        match reason {
            Some(reason) => _ = refused.insert(manifest.id.clone(), reason.to_string()),
            None => kept.push(manifest),
        }
    }
    // Whoever needs something that is not there goes too, and so on.
    loop {
        let missing = kept.iter().find_map(|m| {
            m.requires.iter().find_map(|(id, wanted)| {
                let reason = match kept.iter().find(|k| k.id == *id) {
                    Some(other) => {
                        let version = other.version.clone().unwrap_or(Version(vec![0]));
                        (!wanted.allows(&version)).then(|| {
                            say!(
                                "it needs {id} {wanted}; version {version} is there",
                                "它要 {id} {wanted}，装的是 {version} 版"
                            )
                        })
                    }
                    None if !manifests.contains_key(id) => Some(say!(
                        "it needs the plugin {id}, which is not installed",
                        "它要插件 {id}，还没有安装"
                    )),
                    None if !order.wants(id) => Some(say!(
                        "it needs the plugin {id}, which is switched off",
                        "它要插件 {id}，但那个插件关着"
                    )),
                    None => Some(say!(
                        "it needs the plugin {id}, which cannot be loaded",
                        "它要插件 {id}，但那个插件加载不了"
                    )),
                }?;
                Some((m.id.clone(), reason.to_string()))
            })
        });
        let Some((id, reason)) = missing else { break };
        kept.retain(|m| m.id != id);
        refused.insert(id, reason);
    }
    // Always the first one that waits for nobody.
    let mut sorted: Vec<String> = vec![];
    while !kept.is_empty() {
        let there: BTreeSet<&str> = kept.iter().map(|m| m.id.as_str()).collect();
        let waits = |m: &Manifest| {
            let needs = m.requires.iter().map(|(id, _)| id).chain(&m.after);
            needs.clone().any(|id| *id != m.id && there.contains(id.as_str()))
                || kept.iter().any(|other| other.id != m.id && other.before.contains(&m.id))
        };
        let Some(at) = kept.iter().position(|m| !waits(m)) else {
            let circle: Vec<&str> = kept.iter().map(|m| m.id.as_str()).collect();
            let circle = circle.join(", ");
            let reason = say!("{circle} wait for each other", "{circle} 互相等着对方").to_string();
            refused.extend(kept.iter().map(|m| (m.id.clone(), reason.clone())));
            break;
        };
        sorted.push(kept.remove(at).id.clone());
    }
    (sorted, refused)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(id: &str, change: impl FnOnce(&mut Manifest)) -> Manifest {
        let mut manifest = Manifest::bare(id);
        change(&mut manifest);
        manifest
    }

    fn sorted(list: &[Manifest], order: &str) -> (Vec<String>, BTreeMap<String, String>) {
        let place = Place { engine: Version::parse("0.1").unwrap(), module: Some("Native".into()) };
        let manifests = list.iter().map(|m| (m.id.clone(), m.clone())).collect();
        sort(&manifests, &Order::parse(order), &place)
    }

    fn needs(list: &[(&str, &str)]) -> Vec<(String, Wanted)> {
        list.iter().map(|(id, v)| ((*id).to_owned(), Wanted::parse(v).unwrap())).collect()
    }

    #[test]
    fn versions_compare_by_number() {
        let allows = |wanted: &str, version: &str| {
            Wanted::parse(wanted).unwrap().allows(&Version::parse(version).unwrap())
        };
        assert!(allows(">=1.1.5.7 <2", "1.1.10"));
        assert!(!allows(">=1.1.5.7 <2", "1.1.5.6"));
        assert!(!allows(">=1.1.5.7 <2", "2.0"));
        assert!(allows("1.0", "1"));
        assert_eq!(Wanted::parse("about 2"), None);
    }

    #[test]
    fn plugins_load_after_what_they_need_and_else_as_listed() {
        let list = [
            manifest("a", |m| m.requires = needs(&[("z", ">=1")])),
            manifest("b", |_| {}),
            manifest("c", |m| m.before = vec!["b".into()]),
            manifest("z", |m| m.version = Version::parse("1.5")),
        ];
        assert_eq!(sorted(&list, "+ b\n+ a\n").0, ["c", "b", "z", "a"]);
        assert_eq!(sorted(&list, "+ b\n- c\nkey F9\n").0, ["b", "z", "a"]);
    }

    #[test]
    fn a_plugin_that_cannot_be_loaded_says_why() {
        let list = [
            manifest("needs_missing", |m| m.requires = needs(&[("gone", "")])),
            manifest("needs_that", |m| m.requires = needs(&[("needs_missing", "")])),
            manifest("needs_newer", |m| m.requires = needs(&[("old", ">=2")])),
            manifest("old", |m| m.version = Version::parse("1.9")),
            manifest("other_engine", |m| m.wse2 = Wanted::parse(">=1.1")),
            manifest("other_module", |m| m.modules = vec!["Pendor".into()]),
            manifest("rival", |m| m.conflicts = vec!["old".into()]),
            manifest("x", |m| m.after = vec!["y".into()]),
            manifest("y", |m| m.after = vec!["x".into()]),
        ];
        let (order, refused) = sorted(&list, "");
        assert_eq!(order, ["old"]);
        for (id, part) in [
            ("needs_missing", "gone, which is not installed"),
            ("needs_that", "cannot be loaded"),
            ("needs_newer", "version 1.9 is there"),
            ("other_engine", "WSE2"),
            ("other_module", "only for Pendor"),
            ("rival", "together with old"),
            ("x", "wait for each other"),
        ] {
            assert!(refused[id].contains(part), "{id}: {}", refused[id]);
        }
    }

    #[test]
    fn settings_keep_to_what_they_allow() {
        let mut speed = Setting {
            key: "speed".into(),
            name: Said::plain("Speed"),
            order: 1.0,
            default: Choice::Number(1.5),
            min: Some(0.5),
            max: Some(3.0),
            step: Some(0.25),
            choices: vec![],
        };
        assert_eq!(speed.fit(Choice::Number(1.3)), Ok(Choice::Number(1.25)));
        assert_eq!(speed.fit(Choice::Number(9.0)), Ok(Choice::Number(3.0)));
        (speed.min, speed.max, speed.step) = (Some(1.0), Some(15.0), Some(0.1));
        assert_eq!(speed.fit(Choice::Number(3.4)), Ok(Choice::Number(3.4)));
        assert!(speed.fit(Choice::Flag(true)).unwrap_err().contains("number"));
        speed.choices = vec![(Choice::Text("slow".into()), Said::plain("Slow"))];
        assert!(speed.fit(Choice::Text("fast".into())).unwrap_err().contains("\"slow\""));
    }
}
