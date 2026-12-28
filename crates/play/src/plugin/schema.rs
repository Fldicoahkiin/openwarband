//! The list of functions for somebody who speaks JSON: what a function takes as JSON Schema, the
//! check of what was passed, and the way of values into Lua and back.

use super::registry::{Field, Function, Gives, Kind};
use mlua::{Lua, Table, Value as LuaValue};
use serde_json::{Map, Value, json};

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
        Kind::OneOf(words) => json!({ "type": "string", "enum": words }),
        Kind::SomeOf(words) => {
            json!({ "type": "array", "items": { "type": "string", "enum": words } })
        }
        _ => return None,
    })
}

/// What is wrong with a value, as the end of a sentence that begins with its name.
fn wrong(kind: Kind, value: &Value) -> Option<String> {
    let words = |words: &[&str]| words.join(", ");
    let one_of = |list: &[&str], value: &Value| value.as_str().is_some_and(|v| list.contains(&v));
    let all = |f: &dyn Fn(&Value) -> bool| value.as_array().is_some_and(|list| list.iter().all(f));
    let (fine, wanted) = match kind {
        Kind::Number => (value.is_number(), "a number".to_owned()),
        Kind::Size => (value.as_f64().is_some_and(|v| v > 0.0), "a number above 0".to_owned()),
        Kind::Flag => (value.is_boolean(), "true or false".to_owned()),
        Kind::Text => (value.is_string(), "a text".to_owned()),
        Kind::Table => (value.is_object(), "an object".to_owned()),
        Kind::Place => {
            let three = value.as_array().is_some_and(|list| list.len() == 3);
            (three && all(&Value::is_number), "a list of three numbers, x, y and z".to_owned())
        }
        Kind::Texts => (all(&Value::is_string), "a list of texts".to_owned()),
        Kind::OneOf(list) => (one_of(list, value), format!("one of {}", words(list))),
        Kind::SomeOf(list) => {
            (all(&|value| one_of(list, value)), format!("a list with some of {}", words(list)))
        }
        _ => return Some("cannot be passed as JSON".to_owned()),
    };
    let shown: String = value.to_string().chars().take(60).collect();
    (!fine).then(|| format!("has to be {wanted}, and is {shown}"))
}

impl Function {
    /// Whether it only looks at the game, and takes and gives nothing but numbers, texts and flags.
    /// Then somebody who is no plugin can call it as well.
    pub fn is_question(&self) -> bool {
        let simple = |kind| matches!(kind, Kind::Number | Kind::Size | Kind::Flag | Kind::Text);
        let gives = match self.gives {
            Gives::Nothing => true,
            Gives::One(kind, _) => simple(kind),
            Gives::Fields(fields, _) => fields
                .iter()
                .all(|f| simple(f.kind) || matches!(f.kind, Kind::Material | Kind::Out)),
        };
        !self.changes
            && !self.is_method()
            && gives
            && self.takes.iter().all(|field| simple(field.kind))
    }

    /// JSON Schema of the arguments, by their names.
    pub fn schema(&self) -> Value {
        let mut properties = Map::new();
        for Field { name, kind, text, .. } in self.takes {
            let mut property = schema(*kind).unwrap_or_else(|| json!({}));
            if !text.en.is_empty() {
                property["description"] = text.en.into();
            }
            properties.insert((*name).to_owned(), property);
        }
        let needed = self.takes.iter().filter(|field| !field.optional);
        let needed: Vec<&str> = needed.map(|field| field.name).collect();
        json!({
            "type": "object",
            "properties": properties,
            "required": needed,
            "additionalProperties": false,
        })
    }

    /// Whether these are arguments that it takes. The error is a sentence.
    pub fn check(&self, arguments: &Map<String, Value>) -> Result<(), String> {
        let known: Vec<&str> = self.takes.iter().map(|field| field.name).collect();
        if let Some(name) = arguments.keys().find(|name| !known.contains(&name.as_str())) {
            return Err(match known.as_slice() {
                [] => format!("{} takes no arguments, and got {name}", self.path),
                _ => format!("{} takes {}, and not {name}", self.path, known.join(", ")),
            });
        }
        for Field { name, kind, optional, .. } in self.takes {
            match arguments.get(*name) {
                None | Some(Value::Null) if *optional => {}
                None => return Err(format!("{} needs {name}", self.path)),
                Some(value) => {
                    if let Some(wrong) = wrong(*kind, value) {
                        return Err(format!("{name} {wrong}"));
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
    for (i, field) in function.takes.iter().enumerate() {
        let value = match arguments.get(field.name) {
            Some(Value::Bool(flag)) => LuaValue::Boolean(*flag),
            Some(Value::Number(number)) => LuaValue::Number(number.as_f64().unwrap_or(f64::NAN)),
            Some(Value::String(text)) => LuaValue::String(lua.create_string(text)?),
            _ => LuaValue::Nil,
        };
        list.raw_set(i + 1, value)?;
    }
    list.raw_set("count", function.takes.len())?;
    Ok(list)
}

/// What a plain function gives. The error is a sentence.
pub fn to_json(value: LuaValue) -> Result<Value, String> {
    Ok(match value {
        LuaValue::Nil => Value::Null,
        LuaValue::Boolean(flag) => flag.into(),
        LuaValue::Integer(number) => number.into(),
        LuaValue::Number(number) => number.into(),
        LuaValue::String(text) => text.to_string_lossy().into(),
        LuaValue::Table(table) => {
            let mut map = Map::new();
            for pair in table.pairs::<String, LuaValue>() {
                let (key, value) = pair.map_err(|error| error.to_string())?;
                map.insert(key, to_json(value)?);
            }
            Value::Object(map)
        }
        other => return Err(format!("the answer is a {}", other.type_name())),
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
        named(path).check(arguments.as_object().unwrap())
    }

    #[test]
    fn every_question_has_a_complete_schema() {
        let questions: Vec<&Function> = FUNCTIONS.iter().filter(|f| f.is_question()).collect();
        assert!(questions.len() > 5, "{questions:?}");
        for function in questions {
            assert!(!function.changes, "{}", function.path);
            let schema = function.schema();
            for field in function.takes {
                let property = &schema["properties"][field.name];
                assert!(property["type"].is_string(), "{}: {}", function.path, field.name);
            }
        }
        assert!(!named("plugin.on_step").is_question() && !named("body:pose").is_question());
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
