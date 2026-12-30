//! Values that plugins let the player change.

use crate::{Desk, Done, Failure, list, object, words};
use openwarband_play::{Choice, Host, Play, Setting, Settings};
use openwarband_words::{Language, Words, say};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// Every value by its name, such as `blockman.speed`.
fn all(host: &Host) -> BTreeMap<String, (String, Setting)> {
    let mut found = BTreeMap::new();
    for plugin in host.plugins() {
        for setting in plugin.manifest.iter().flat_map(|manifest| &manifest.settings) {
            let name = format!("{}.{}", plugin.id, setting.key);
            found.insert(name, (plugin.id.to_owned(), setting.clone()));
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
        let known = all(&play.plugins);
        let unknown = |name: &str| {
            let names: Vec<&str> = known.keys().map(String::as_str).collect();
            let names = names.join(", ");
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
            wanted.extend(of.map(|(key, (_, setting))| (key.as_str(), setting.default.clone())));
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
            known[*name].1.fit(value.clone()).map_err(|why| {
                let help =
                    say!("list the values to see what they can be", "列出数值，看看它们可以是什么");
                Failure::new("bad_argument", Words::same(why), help)
            })?;
        }
        let mut changed = BTreeSet::new();
        for (name, value) in wanted {
            let (id, setting) = &known[name];
            let before = play.plugins.value(id, setting);
            let now = play.set(id, &setting.key, value).map_err(|error| {
                let help = say!("look at the events of the plugin", "看看这个插件的事件");
                Failure::new("not_changed", Words::same(error), help)
            })?;
            if now != before {
                let step = play.clock().steps() + 1;
                self.log.add(step, "setting", id, &format!("{} = {}", setting.key, json!(now)));
            }
            changed.insert(name);
        }
        if let Some(name) = words(arguments, "save") {
            let mut values = Settings::new();
            for (id, setting) in known.values() {
                let value = play.plugins.value(id, setting);
                values.entry(id.clone()).or_default().insert(setting.key.clone(), value);
            }
            let text = serde_json::to_string_pretty(&values).expect("names and values");
            self.values.save(name, &(text + "\n"))?;
        }
        let only = words(arguments, "name").unwrap_or_default();
        let shown = known.iter().filter(|(name, _)| match changed.is_empty() {
            true => name.contains(only),
            false => changed.contains(name.as_str()),
        });
        let values = shown.map(|(name, (id, setting))| {
            let told = told(&play.plugins, id, setting, self.language);
            // Whoever has just changed it knows the rest.
            let told = if changed.is_empty() { told } else { told["value"].clone() };
            (name.clone(), told)
        });
        Ok(object(json!({ "values": values.collect::<Map<String, Value>>() })))
    }
}
