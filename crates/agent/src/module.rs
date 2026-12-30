//! The module that is played: its operations, scripts, registers and variables.

use crate::{Done, Failure, list, number, object, words};
use openwarband_play::Play;
use openwarband_script::{Handed, Machine, operations};
use openwarband_table::meant;
use openwarband_words::{Language, Words, say};
use serde_json::{Map, Value, json};

/// Operations and scripts that are listed at once.
const MOST_FOUND: usize = 60;

const MOST_HOURS: f64 = 72.0;

fn bad(why: Words, help: Words) -> Failure {
    Failure::new("bad_argument", why, help)
}

/// The numbers and texts of a list.
fn values(arguments: &Map<String, Value>) -> Result<Vec<Handed>, Failure> {
    let values = arguments.get("values").and_then(Value::as_array).into_iter().flatten();
    let handed = values.map(|value| match value {
        Value::String(text) => Ok(Handed::Text(text.clone())),
        value => value.as_i64().map(Handed::Number).ok_or_else(|| {
            bad(
                say!("scripts only know whole numbers, not {value}", "脚本只认整数，不认 {value}"),
                say!(
                    "multiply it by the fixed point multiplier, which is mostly 100",
                    "先乘上 fixed point multiplier，通常是 100"
                ),
            )
        }),
    });
    handed.collect()
}

/// A register or a global variable by its name.
fn shown(machine: &Machine, name: &str) -> Result<Value, Failure> {
    let state = &machine.state;
    let register = |start: &str| name.strip_prefix(start)?.parse::<usize>().ok();
    let found = if let Some(at) = register("reg") {
        state.registers.get(at).map(|number| json!(number))
    } else if let Some(at) = register("s") {
        state.strings.get(at).map(|text| json!(text))
    } else {
        let names = &machine.data().names.globals;
        let wanted = name.strip_prefix('$').unwrap_or(name);
        let place = names.iter().position(|known| known == wanted);
        place.map(|at| json!(state.globals.get(at).copied().unwrap_or(0)))
    };
    found.ok_or_else(|| {
        let names = machine.data().names.globals.iter().map(String::as_str);
        let hint = meant(name.trim_start_matches('$'), names);
        bad(
            say!(
                "there is no register or global variable {name}. {hint}",
                "没有叫 {name} 的寄存器或全局变量。{hint}"
            ),
            say!(
                "write it like `reg0`, `s1` or `$g_talk_troop`",
                "写成 `reg0`、`s1` 或 `$g_talk_troop` 这样"
            ),
        )
    })
}

/// Operations and scripts with this in their name.
fn find(machine: &Machine, part: &str) -> Map<String, Value> {
    let wanted = part.strip_prefix("script_").unwrap_or(part);
    let found = operations().iter().filter(|operation| operation.name.contains(part));
    let found: Map<_, _> = found
        .take(MOST_FOUND)
        .map(|operation| {
            let takes: Vec<_> = (operation.takes.iter())
                .map(|taken| {
                    let (stored, optional) = (taken.written, taken.optional);
                    let mark = |on, mark| if on { mark } else { "" };
                    format!("{}{}{}", mark(stored, "="), taken.name, mark(optional, "?"))
                })
                .collect();
            let missing =
                if machine.can(operation.code) { "" } else { " (the engine does not have it yet)" };
            (operation.name.to_owned(), format!("{}{missing}", takes.join(", ")).into())
        })
        .collect();
    let scripts = machine.program().scripts().filter(|name| name.contains(wanted));
    let scripts: Vec<_> = scripts.take(MOST_FOUND).map(|name| format!("script_{name}")).collect();
    object(json!({ "operations": found, "scripts": scripts }))
}

pub fn ask(play: &mut Play, arguments: &Map<String, Value>, language: Language) -> Done {
    let mut world = play.plugins.world_mut();
    let Some(module) = &mut world.module else {
        return Err(Failure::new(
            "no_module",
            say!("no module is being played", "现在没有载入模组"),
            say!("start the game with --campaign and --game", "启动时加上 --campaign 和 --game"),
        ));
    };
    let mut told = object(json!({ "module": module.name }));
    if let Some(part) = words(arguments, "find") {
        told.extend(find(&module.machine, part));
    }
    // What was said before belongs to the log.
    module.told();
    if let Some(name) = words(arguments, "call") {
        let mut given = values(arguments)?;
        let name = if name.starts_with("script_") {
            given.insert(0, Handed::Text(name.to_owned()));
            "call_script"
        } else {
            name
        };
        let called = module.machine.call(name, &given).map_err(|why| {
            bad(
                why,
                say!(
                    "`find` lists operations and what they take",
                    "用 `find` 可以查操作和它的参数"
                ),
            )
        })?;
        told.insert("holds".into(), called.holds.into());
        if !called.values.is_empty() {
            told.insert("stored".into(), json!(called.values));
        }
    }
    if let Some(hours) = number(arguments, "hours") {
        module.machine.travel(hours.min(MOST_HOURS));
    }
    let mistakes = module.machine.new_mistakes();
    let said = module.told();
    if !said.is_empty() {
        told.insert("said".into(), json!(said));
    }
    if !mistakes.is_empty() {
        let mistakes: Vec<_> =
            mistakes.iter().map(|mistake| mistake.said().pick(language).to_owned()).collect();
        told.insert("mistakes".into(), json!(mistakes));
    }
    if let Some(names) = list(arguments, "show") {
        let shown =
            names.iter().map(|name| Ok(((*name).to_owned(), shown(&module.machine, name)?)));
        told.insert("shown".into(), Value::Object(shown.collect::<Result<_, Failure>>()?));
    }
    Ok(told)
}
