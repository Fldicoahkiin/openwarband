//! What `game` does in plugins: operations and scripts of the module, its registers and variables.

use super::functions::Shared;
use crate::world::Phase;
use mlua::{Lua, LuaString, MultiValue, Result, Table, Value};
use openwarband_script::{Handed, Machine, named};
use openwarband_table::meant;
use openwarband_words::{Words, say};
use std::{cell::RefCell, rc::Rc};

type Answer<T> = std::result::Result<T, Words>;

/// Does something with the machine of the module. It is taken out of the world meanwhile, so that whatever
/// it calls can look at the world.
fn with<T>(
    shared: &RefCell<Shared>,
    changes: bool,
    what: impl FnOnce(&mut Machine) -> Answer<T>,
) -> Answer<T> {
    let mut world = shared.borrow_mut();
    if changes && world.world.phase == Phase::Frame {
        return Err(say!(
            "a picture only shows what is there; change the game in plugin.on_step",
            "画面只负责显示；要改游戏，请写在 plugin.on_step 里"
        ));
    }
    let Some(mut module) = world.world.module.take() else {
        return Err(say!(
            "no module is being played; start the game with --campaign",
            "现在没有载入模组；启动时加上 --campaign"
        ));
    };
    drop(world);
    let answer = what(&mut module.machine);
    shared.borrow_mut().world.module = Some(module);
    answer
}

fn whole(value: &Value) -> Answer<i64> {
    match value {
        Value::Integer(number) => Ok(*number),
        Value::Number(number) if number.fract() == 0.0 && number.abs() < 2f64.powi(63) => {
            Ok(*number as i64)
        }
        Value::Number(number) => Err(say!(
            "scripts only know whole numbers, not {number}; multiply it by the fixed point multiplier",
            "脚本只认整数，不认 {number}；请先乘上 fixed point multiplier"
        )),
        Value::Boolean(on) => Ok((*on).into()),
        other => {
            let kind = other.type_name();
            Err(say!("this has to be a number, not a {kind}", "这里要一个数，不能是 {kind}"))
        }
    }
}

fn handed(value: &Value) -> Answer<Handed> {
    match value {
        Value::String(text) => Ok(Handed::Text(text.to_string_lossy())),
        other => whole(other).map(Handed::Number),
    }
}

/// `true` and the results, or nothing and why not.
fn answer(lua: &Lua, answer: Answer<Vec<Value>>) -> Result<MultiValue> {
    match answer {
        Ok(values) => Ok([Value::Boolean(true)].into_iter().chain(values).collect()),
        Err(why) => {
            let why = lua.create_string(why.to_string())?;
            Ok([Value::Nil, Value::String(why)].into_iter().collect())
        }
    }
}

/// Carries out an operation, with results as WSE2 gives them: whether it holds if it can fail, what it
/// stores if it does, and 0 at the end. With `omits`, the first value that is stored is not given.
fn operate(machine: &mut Machine, name: &str, omits: bool, values: &[Value]) -> Answer<Vec<Value>> {
    let operation = named(name);
    let mut given = values.iter().map(handed).collect::<Answer<Vec<_>>>()?;
    let stores = operation.is_some_and(|known| known.takes.first().is_some_and(|v| v.written));
    if omits && stores && !name.starts_with("val_") {
        given.insert(0, Handed::Number(0));
    }
    let called = machine.call(name, &given)?;
    let holds = operation.filter(|known| known.fails).map(|_| Value::Boolean(called.holds));
    let stored = called.values.first().map(|value| Value::Number(*value as f64));
    Ok(holds.into_iter().chain(stored).chain([Value::Integer(0)]).collect())
}

fn register<T>(list: &mut [T], number: i64) -> Answer<&mut T> {
    let count = list.len();
    let place = usize::try_from(number).ok().and_then(|at| list.get_mut(at));
    place.ok_or_else(|| {
        let last = count.saturating_sub(1);
        say!(
            "there is no register {number}; the last one is {last}",
            "没有 {number} 号寄存器，最后一个是 {last}"
        )
    })
}

/// The place of a global variable.
fn variable(machine: &Machine, name: &str) -> Answer<usize> {
    let names = &machine.data().names.globals;
    names.iter().position(|known| known == name).ok_or_else(|| {
        let hint = meant(name, names.iter().map(String::as_str));
        say!(
            "the module has no global variable `{name}`. {hint}",
            "模组没有叫 `{name}` 的全局变量。{hint}"
        )
    })
}

pub(super) fn add(lua: &Lua, raw: &Table, shared: &Rc<RefCell<Shared>>) -> Result<()> {
    let game = shared.clone();
    let f = move |lua: &Lua, (name, omits, values): (LuaString, bool, MultiValue)| {
        let values: Vec<_> = values.into_iter().collect();
        let name = name.to_string_lossy();
        answer(lua, with(&game, true, |machine| operate(machine, &name, omits, &values)))
    };
    raw.raw_set("game.operate", lua.create_function(f)?)?;

    let game = shared.clone();
    let f = move |lua: &Lua, (what, which): (LuaString, Value)| {
        let what = what.to_string_lossy();
        let found = with(&game, false, |machine| match &*what {
            "reg" => register(&mut machine.state.registers, whole(&which)?)
                .map(|number| Handed::Number(*number)),
            "s" => register(&mut machine.state.strings, whole(&which)?)
                .map(|text| Handed::Text(text.clone())),
            "gvar" => {
                let at = variable(machine, &name_of(&which)?)?;
                Ok(Handed::Number(machine.state.globals.get(at).copied().unwrap_or(0)))
            }
            _ => {
                let name = name_of(&which)?;
                let found = machine.program().number(name.strip_prefix("script_").unwrap_or(&name));
                found.map(|number| Handed::Number(number as i64)).ok_or_else(|| {
                    let hint = meant(&name, machine.program().scripts());
                    say!(
                        "the module has no script `{name}`. {hint}",
                        "模组没有叫 `{name}` 的脚本。{hint}"
                    )
                })
            }
        });
        let found = found.map(|value| match value {
            Handed::Number(number) => Ok(Value::Number(number as f64)),
            Handed::Text(text) => lua.create_string(text).map(Value::String),
        });
        match found {
            Ok(value) => answer(lua, Ok(vec![value?])),
            Err(why) => answer(lua, Err(why)),
        }
    };
    raw.raw_set("game.get", lua.create_function(f)?)?;

    let game = shared.clone();
    let f = move |lua: &Lua, (what, which, value): (LuaString, Value, Value)| {
        let what = what.to_string_lossy();
        let done = with(&game, true, |machine| {
            match &*what {
                "reg" => *register(&mut machine.state.registers, whole(&which)?)? = whole(&value)?,
                "s" => {
                    let text = match &value {
                        Value::String(text) => text.to_string_lossy(),
                        other => whole(other)?.to_string(),
                    };
                    let text = Handed::Text(text);
                    machine.call("str_store_string", &[Handed::Number(whole(&which)?), text])?;
                }
                _ => {
                    let (at, value) = (variable(machine, &name_of(&which)?)?, whole(&value)?);
                    let globals = &mut machine.state.globals;
                    globals.resize(globals.len().max(at + 1), 0);
                    globals[at] = value;
                }
            }
            Ok(vec![])
        });
        answer(lua, done)
    };
    raw.raw_set("game.set", lua.create_function(f)?)
}

fn name_of(value: &Value) -> Answer<String> {
    match value {
        Value::String(name) => Ok(name.to_string_lossy()),
        other => {
            let kind = other.type_name();
            Err(say!("this has to be a name, not a {kind}", "这里要一个名称，不能是 {kind}"))
        }
    }
}
