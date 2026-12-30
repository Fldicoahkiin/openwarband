//! Values that plugins let the player change, and for those who test, the numbers in their files.

use crate::{Desk, Done, Failure, list, needs_test, object, words};
use openwarband_play::{Choice, Host, Play, Setting, Settings, Tunable};
use openwarband_words::{Language, Words, say};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// Numbers in files that are listed at once.
const MOST_NUMBERS: usize = 100;

enum Known {
    Setting(Setting),
    /// A number in a file.
    Number(Tunable),
}

impl Known {
    /// Its name within the plugin.
    fn key(&self) -> &str {
        match self {
            Self::Setting(setting) => &setting.key,
            Self::Number(number) => &number.name,
        }
    }

    fn value(&self, host: &Host, id: &str) -> Choice {
        match self {
            Self::Setting(setting) => host.value(id, setting),
            Self::Number(number) => Choice::Number(number.value),
        }
    }

    fn start(&self) -> Choice {
        match self {
            Self::Setting(setting) => setting.default.clone(),
            Self::Number(number) => Choice::Number(number.written),
        }
    }

    /// Whether it can be this. The error is a sentence.
    fn check(&self, value: &Choice) -> Result<(), String> {
        match (self, value) {
            (Self::Setting(setting), _) => setting.fit(value.clone()).map(drop),
            (Self::Number(_), Choice::Number(_)) => Ok(()),
            (Self::Number(number), _) => {
                let name = &number.name;
                Err(say!("{name} is a number", "{name} 是数字").to_string())
            }
        }
    }

    fn told(&self, host: &Host, id: &str, language: Language) -> Value {
        let number = match self {
            Self::Setting(setting) => return told(host, id, setting, language),
            Self::Number(number) => number,
        };
        let [least, most] = number.limits;
        let place = format!("{}:{}", number.file, number.line);
        let mut told = object(json!({
            "value": number.value, "default": number.written, "min": least, "max": most, "file": place,
        }));
        let means = number.text.pick(language);
        if !means.is_empty() {
            told.insert("means".into(), means.into());
        }
        Value::Object(told)
    }
}

/// Every value by its name, such as `blockman.speed`, or `landing.effects/landing.dust.life` for a number
/// in a file.
fn all(host: &Host, numbers: bool) -> BTreeMap<String, (String, Known)> {
    let mut found = BTreeMap::new();
    for plugin in host.plugins() {
        let settings = plugin.manifest.iter().flat_map(|manifest| &manifest.settings);
        let settings = settings.map(|setting| Known::Setting(setting.clone()));
        let numbers = if numbers { host.numbers(plugin.id) } else { vec![] };
        for known in settings.chain(numbers.into_iter().map(Known::Number)) {
            found.insert(format!("{}.{}", plugin.id, known.key()), (plugin.id.to_owned(), known));
        }
    }
    found
}

fn told(host: &Host, id: &str, setting: &Setting, language: Language) -> Value {
    let mut told = object(json!({ "value": host.value(id, setting), "default": setting.default }));
    let choices: Vec<&Choice> = setting.choices.iter().map(|(choice, _)| choice).collect();
    if !choices.is_empty() {
        told.insert("choices".into(), json!(choices));
    }
    for (name, limit) in [("min", setting.min), ("max", setting.max), ("step", setting.step)] {
        told.extend(limit.map(|limit| (name.to_owned(), limit.into())));
    }
    let name = match language {
        Language::English => &setting.name.en,
        Language::Chinese => &setting.name.zh,
    };
    if !name.is_empty() {
        told.insert("means".into(), name.clone().into());
    }
    Value::Object(told)
}

impl Desk {
    pub fn change_values(&mut self, play: &mut Play, arguments: &Map<String, Value>) -> Done {
        let known = all(&play.plugins, self.access.sees_all());
        let unknown = |name: &str| {
            // Numbers in files are too many to list. Those that look alike will do.
            let near = |(key, (_, value)): &(&String, &(String, Known))| match value {
                Known::Setting(_) => true,
                Known::Number(_) => name.rsplit(['.', '/']).next().is_some_and(|n| key.contains(n)),
            };
            let names = known.iter().filter(near).take(40).map(|(key, _)| key.as_str());
            let names = names.collect::<Vec<_>>().join(", ");
            let help = match names.is_empty() {
                true => say!("no plugin has any values", "没有插件有数值"),
                false => say!("the names are {names}", "名称有这些：{names}"),
            };
            let why = say!("there is no value named {name}", "没有叫 {name} 的数值");
            Failure::new("unknown_name", why, help)
        };
        // Everything is looked at first, so that a mistake changes nothing.
        let mut wanted: Vec<(&str, Choice)> = vec![];
        for name in list(arguments, "reset").unwrap_or_default() {
            let before = wanted.len();
            let of = known.iter().filter(|(key, (id, _))| *key == name || id == name);
            wanted.extend(of.map(|(key, (_, known))| (key.as_str(), known.start())));
            if wanted.len() == before {
                return Err(unknown(name));
            }
        }
        let kept: Settings;
        if let Some(name) = words(arguments, "load") {
            let text = self.values.load(name)?;
            kept = serde_json::from_str(&text).map_err(|error| {
                let why = say!("{name}: {error}", "{name}：{error}");
                Failure::new("damaged_file", why, say!("take another one", "换一份"))
            })?;
            for (id, values) in &kept {
                for (key, value) in values {
                    // Plugins may have lost a setting since then.
                    let name = known.get_key_value(&format!("{id}.{key}"));
                    wanted.extend(name.map(|(name, _)| (name.as_str(), value.clone())));
                }
            }
        }
        let set = arguments.get("set").and_then(Value::as_object);
        for (name, value) in set.into_iter().flatten() {
            let (name, _) = known.get_key_value(name).ok_or_else(|| unknown(name))?;
            let value = serde_json::from_value(value.clone()).map_err(|_| {
                let why = say!("{name} cannot be {value}", "{name} 不能是 {value}");
                let help =
                    say!("give a number, a text, true or false", "写数字、文字，或者 true、false");
                Failure::new("bad_argument", why, help)
            })?;
            wanted.push((name, value));
        }
        for (name, value) in &wanted {
            known[*name].1.check(value).map_err(|why| {
                let help =
                    say!("list the values to see what they can be", "列出数值，看看它们可以是什么");
                Failure::new("bad_argument", Words::same(why), help)
            })?;
        }
        let changed: BTreeSet<&str> = wanted.iter().map(|(name, _)| *name).collect();
        let value = |play: &Play, name: &str| known[name].1.value(&play.plugins, &known[name].0);
        let before: Vec<_> = changed.iter().map(|name| (*name, value(play, name))).collect();
        // The least and the most of something go together. Whichever has to be first, there is a round for it.
        while !wanted.is_empty() {
            let (mut later, mut trouble) = (vec![], None);
            let count = wanted.len();
            for (name, value) in wanted {
                let (id, one) = &known[name];
                if let Err(error) = play.set(id, one.key(), value.clone()) {
                    later.push((name, value));
                    trouble = Some(error);
                }
            }
            if let Some(error) = trouble.filter(|_| later.len() == count) {
                for (name, value) in before.into_iter().rev() {
                    // What was there a moment ago can be there again.
                    let _ = play.set(&known[name].0, known[name].1.key(), value);
                }
                let help = say!("look at the events of the plugin", "看看这个插件的事件");
                return Err(Failure::new("not_changed", Words::same(error), help));
            }
            wanted = later;
        }
        for (name, before) in before {
            let (id, one) = &known[name];
            let now = play.plugins.settings().get(id).and_then(|values| values.get(one.key()));
            let now = now.cloned().unwrap_or_else(|| one.start());
            if now != before {
                let step = play.clock().steps() + 1;
                self.log.add(step, "setting", id, &format!("{} = {}", one.key(), json!(now)));
            }
        }
        // With what has just been changed.
        let known = all(&play.plugins, self.access.sees_all());
        if let Some(name) = words(arguments, "save") {
            let mut values = Settings::new();
            for (id, one) in known.values() {
                let value = one.value(&play.plugins, id);
                // Of the numbers in files, those that are not as written.
                if matches!(one, Known::Setting(_)) || value != one.start() {
                    values.entry(id.clone()).or_default().insert(one.key().to_owned(), value);
                }
            }
            let text = serde_json::to_string_pretty(&values).expect("names and values");
            self.values.save(name, &(text + "\n"))?;
        }
        let mut out = Map::new();
        if let Some(plugins) = list(arguments, "write") {
            if !self.access.sees_all() {
                return Err(needs_test(say!("writing into files", "写入文件")));
            }
            let mut written = Map::new();
            for id in plugins {
                let files = play.plugins.write_numbers(id).map_err(|error| {
                    let help = say!("look at the file", "看看这个文件");
                    Failure::new("not_written", Words::same(error), help)
                })?;
                written
                    .extend(files.into_iter().map(|(file, n)| (format!("{id}/{file}"), n.into())));
            }
            out.insert("written".into(), written.into());
        }
        let only = words(arguments, "name").unwrap_or_default();
        let shown = known.iter().filter(|(name, (_, one))| match (changed.is_empty(), one) {
            (false, _) => changed.contains(name.as_str()),
            (true, Known::Setting(_)) => name.contains(only),
            (true, Known::Number(_)) => !only.is_empty() && name.contains(only),
        });
        let (settings, mut numbers): (Vec<_>, Vec<_>) =
            shown.partition(|(_, (_, one))| matches!(one, Known::Setting(_)));
        let left_out = numbers.len().saturating_sub(MOST_NUMBERS);
        numbers.truncate(MOST_NUMBERS);
        let values = settings.into_iter().chain(numbers).map(|(name, (id, one))| {
            // Whoever has just changed it knows the rest.
            let told = match changed.is_empty() {
                true => one.told(&play.plugins, id, self.language),
                false => json!(one.value(&play.plugins, id)),
            };
            (name.clone(), told)
        });
        out.insert("values".into(), values.collect::<Map<String, Value>>().into());
        if left_out > 0 {
            out.insert("left_out".into(), left_out.into());
        }
        let count = known.values().filter(|(_, one)| matches!(one, Known::Number(_))).count();
        if only.is_empty() && changed.is_empty() && count > 0 {
            out.insert("numbers_in_files".into(), count.into());
        }
        Ok(out)
    }
}
