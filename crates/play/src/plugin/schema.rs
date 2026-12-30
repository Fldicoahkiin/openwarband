//! The list of functions for somebody who speaks JSON: what a function takes as JSON Schema, the
//! check of what was passed, and the way of values into Lua and back.

use super::registry::{Field, Function, Gives, Kind, Text};
use mlua::{Lua, Table, Value as LuaValue};
use openwarband_words::{Language, Words, say};
use serde_json::{Map, Value, json};

const PERSON: Field = Field {
    name: "person",
    kind: Kind::Number,
    optional: false,
    text: Text {
        en: "The `id` of somebody, as `plugin.scene.people` gives it.",
        zh: "某个人的 `id`，`plugin.scene.people` 给出的那个。",
    },
};

fn simple(kind: Kind) -> bool {
    matches!(kind, Kind::Number | Kind::Size | Kind::Flag | Kind::Text)
}

/// A bone has a name, and a number for plugins only.
fn is_bone(field: &Field) -> bool {
    field.name == "bone" && field.kind == Kind::Anything
}

/// The schema of a value, or nothing if it cannot be written as JSON.
fn schema(kind: Kind) -> Option<Value> {
    Some(match kind {
        Kind::Number => json!({ "type": "number" }),
        Kind::Size => json!({ "type": "number", "exclusiveMinimum": 0 }),
        Kind::Flag => json!({ "type": "boolean" }),
        Kind::Text => json!({ "type": "string" }),
        Kind::Table => json!({ "type": "object" }),
        Kind::Place => {
            json!({ "type": "array", "items": { "type": "number" }, "minItems": 3, "maxItems": 3 })
        }
        Kind::Texts => json!({ "type": "array", "items": { "type": "string" } }),
        Kind::Values => json!({ "type": "array", "items": { "type": ["number", "string"] } }),
        Kind::OneOf(words) => json!({ "type": "string", "enum": words }),
        Kind::SomeOf(words) => {
            json!({ "type": "array", "items": { "type": "string", "enum": words } })
        }
        _ => return None,
    })
}

/// What is wrong with a value, as the end of a sentence that begins with its name.
fn wrong(kind: Kind, value: &Value) -> Option<Words> {
    let words = |words: &[&str]| words.join(", ");
    let one_of = |list: &[&str], value: &Value| value.as_str().is_some_and(|v| list.contains(&v));
    let all = |f: &dyn Fn(&Value) -> bool| value.as_array().is_some_and(|list| list.iter().all(f));
    let (fine, wanted) = match kind {
        Kind::Number => (value.is_number(), say!("a number", "数字")),
        Kind::Size => {
            (value.as_f64().is_some_and(|v| v > 0.0), say!("a number above 0", "大于 0 的数字"))
        }
        Kind::Flag => (value.is_boolean(), say!("true or false", "true 或 false")),
        Kind::Text => (value.is_string(), say!("a text", "一段文字")),
        Kind::Table => (value.is_object(), say!("an object", "一个对象")),
        Kind::Place => {
            let three = value.as_array().is_some_and(|list| list.len() == 3);
            (
                three && all(&Value::is_number),
                say!("a list of three numbers, x, y and z", "三个数字 x、y、z"),
            )
        }
        Kind::Texts => (all(&Value::is_string), say!("a list of texts", "一串文字")),
        Kind::Values => (
            all(&|value| value.is_number() || value.is_string()),
            say!("a list of numbers and texts", "一串数字和文字"),
        ),
        Kind::OneOf(list) => {
            let known = words(list);
            (one_of(list, value), say!("one of {known}", "这些里的一个：{known}"))
        }
        Kind::SomeOf(list) => {
            let known = words(list);
            let wanted = say!("a list with some of {known}", "一张表，里面是这些里的几个：{known}");
            (all(&|value| one_of(list, value)), wanted)
        }
        _ => return Some(say!("cannot be passed as JSON", "不能用 JSON 传")),
    };
    let shown: String = value.to_string().chars().take(60).collect();
    (!fine).then(|| {
        say!("has to be {wanted}, and is {shown}", "要是{wanted}，现在是 {shown}", wanted = wanted)
    })
}

impl Function {
    /// Whether it only looks at the game, and takes and gives nothing but numbers, texts and flags.
    /// Then somebody who is no plugin can call it as well.
    pub fn is_question(&self) -> bool {
        let gives = match self.gives {
            Gives::Nothing => true,
            Gives::One(kind, _) => simple(kind),
            Gives::Fields(fields, _)
            | Gives::Filled(fields, _)
            | Gives::List(fields, _)
            | Gives::Values(fields, _) => fields.iter().all(|f| {
                simple(f.kind)
                    || matches!(f.kind, Kind::Material | Kind::Out | Kind::Who | Kind::Anything)
            }),
        };
        // A person has a number. Other objects belong to a plugin.
        !self.changes
            && (!self.is_method() || self.is_of_person())
            && gives
            && self.takes.iter().all(|field| simple(field.kind) || field.optional || is_bone(field))
    }

    /// Whether it is asked about a person, whom somebody who is no plugin names by his number.
    fn is_of_person(&self) -> bool {
        self.path.starts_with("person:")
    }

    /// What of it can be passed as JSON. A plugin may pass a table that is filled, or options; for
    /// somebody else there is nothing in them.
    fn plain(&self) -> impl Iterator<Item = &'static Field> {
        let person = self.is_of_person().then_some(&PERSON);
        let for_plugins = self.is_method() || self.path.starts_with("plugin.");
        let takes = self.takes.iter().filter(move |field| {
            let filled = for_plugins && field.optional && field.kind == Kind::Table;
            is_bone(field) || schema(field.kind).is_some() && !filled
        });
        person.into_iter().chain(takes)
    }

    /// JSON Schema of the arguments, by their names.
    pub fn schema(&self, language: Language) -> Value {
        let mut properties = Map::new();
        for field in self.plain() {
            let Field { name, kind, text, .. } = field;
            let kind = if is_bone(field) { &Kind::Text } else { kind };
            let mut property = schema(*kind).unwrap_or_else(|| json!({}));
            let text = text.pick(language);
            if !text.is_empty() {
                property["description"] = text.into();
            }
            properties.insert((*name).to_owned(), property);
        }
        let needed = self.plain().filter(|field| !field.optional);
        let needed: Vec<&str> = needed.map(|field| field.name).collect();
        json!({
            "type": "object",
            "properties": properties,
            "required": needed,
            "additionalProperties": false,
        })
    }

    /// Whether these are arguments that it takes.
    pub fn check(&self, arguments: &Map<String, Value>) -> Result<(), Words> {
        let path = self.path;
        let known: Vec<&str> = self.plain().map(|field| field.name).collect();
        if let Some(name) = arguments.keys().find(|name| !known.contains(&name.as_str())) {
            let known = known.join(", ");
            let why = if known.is_empty() {
                say!("{path} takes no arguments, and got {name}", "{path} 没有参数，却收到 {name}")
            } else {
                say!("{path} takes {known}, and not {name}", "{path} 的参数是 {known}，没有 {name}")
            };
            return Err(why);
        }
        for field in self.plain() {
            let Field { name, kind, optional, .. } = field;
            let kind = if is_bone(field) { &Kind::Text } else { kind };
            match arguments.get(*name) {
                None | Some(Value::Null) if *optional => {}
                None => return Err(say!("{path} needs {name}", "{path} 要有 {name}")),
                Some(value) => {
                    if let Some(wrong) = wrong(*kind, value) {
                        return Err(say!("{name} {wrong}", "{name} {wrong}", wrong = wrong));
                    }
                }
            }
        }
        Ok(())
    }
}

/// Checked arguments in the order in which the function takes them, with their `count`.
pub fn to_lua(
    lua: &Lua,
    function: &Function,
    arguments: &Map<String, Value>,
) -> mlua::Result<Table> {
    let list = lua.create_table()?;
    let person = function.is_of_person().then_some(&PERSON);
    let takes = || person.into_iter().chain(function.takes);
    for (i, field) in takes().enumerate() {
        let value = match arguments.get(field.name) {
            Some(Value::Bool(flag)) => LuaValue::Boolean(*flag),
            Some(Value::Number(number)) => LuaValue::Number(number.as_f64().unwrap_or(f64::NAN)),
            Some(Value::String(text)) => LuaValue::String(lua.create_string(text)?),
            _ => LuaValue::Nil,
        };
        list.raw_set(i + 1, value)?;
    }
    list.raw_set("count", takes().count())?;
    Ok(list)
}

/// What a plain function gives. `list` says that it is a list, which may be empty. The error is a
/// sentence.
pub fn to_json(value: LuaValue, list: bool) -> Result<Value, String> {
    Ok(match value {
        LuaValue::Nil => Value::Null,
        LuaValue::Boolean(flag) => flag.into(),
        LuaValue::Integer(number) => number.into(),
        LuaValue::Number(number) => number.into(),
        LuaValue::String(text) => text.to_string_lossy().into(),
        LuaValue::Table(table) if list || table.raw_len() > 0 => {
            let values = table.sequence_values::<LuaValue>();
            let value = |value: mlua::Result<LuaValue>| {
                to_json(value.map_err(|error| error.to_string())?, false)
            };
            Value::Array(values.map(value).collect::<Result<_, String>>()?)
        }
        LuaValue::Table(table) => {
            let mut map = Map::new();
            for pair in table.pairs::<String, LuaValue>() {
                let (key, value) = pair.map_err(|error| error.to_string())?;
                map.insert(key, to_json(value, false)?);
            }
            Value::Object(map)
        }
        other => {
            let kind = other.type_name();
            return Err(say!("the answer is a {kind}", "得到的是 {kind}").to_string());
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FUNCTIONS;

    fn named(path: &str) -> &'static Function {
        FUNCTIONS.iter().find(|function| function.path == path).unwrap()
    }

    fn check(path: &str, arguments: Value) -> Result<(), String> {
        named(path).check(arguments.as_object().unwrap()).map_err(|why| why.en)
    }

    #[test]
    fn every_question_has_a_complete_schema() {
        let questions: Vec<&Function> = FUNCTIONS.iter().filter(|f| f.is_question()).collect();
        assert!(questions.len() > 5, "{questions:?}");
        for function in questions {
            assert!(!function.changes, "{}", function.path);
            let schema = function.schema(Language::English);
            for field in function.plain() {
                let property = &schema["properties"][field.name];
                assert!(property["type"].is_string(), "{}: {}", function.path, field.name);
            }
        }
        assert!(!named("plugin.on_step").is_question() && !named("body:pose").is_question());
        // Somebody without objects names a person by his number, and has no tables to fill.
        let schema = named("person:state").schema(Language::English);
        assert_eq!(schema["required"], json!(["person"]));
        assert!(
            schema["properties"]["layer"].is_object() && schema["properties"]["into"].is_null()
        );
        assert!(!named("person:send").is_question() && !named("target:move").is_question());
    }

    #[test]
    fn a_wrong_argument_is_named_with_what_is_wanted() {
        let good = json!({ "x": 0, "y": 0, "z": 1, "reach": 5 });
        assert_eq!(check("plugin.scene.ground", good), Ok(()));
        let error = |arguments| check("plugin.scene.ground", arguments).unwrap_err();
        assert!(error(json!({ "x": 0, "y": 0, "z": 1 })).contains("needs reach"));
        let zero = json!({ "x": 0, "y": 0, "z": 1, "reach": 0 });
        assert!(error(zero).contains("reach has to be a number above 0, and is 0"));
        assert!(error(json!({ "x": "a", "y": 0, "z": 1, "reach": 1 })).contains("\"a\""));
        assert!(error(json!({ "X": 0 })).contains("takes x, y, z, reach, and not X"));
    }
}
