//! The values that scripts hand to functions in Lua and get back from them, `lua_…` of WSE2. They lie on a stack.
//! Places on it are counted from 1, and from the top with numbers below 0.

use crate::{
    machine::{Does, Event, Given, Machine},
    state::Position,
};
use openwarband_words::say;
use std::rc::Rc;

/// A value on the stack.
#[derive(Clone, Debug, PartialEq)]
pub enum LuaValue {
    /// `nil`.
    Nothing,
    Flag(bool),
    Number(i64),
    Text(String),
    /// Apart from the others, which are small.
    Position(Box<Position>),
}

impl LuaValue {
    /// What it takes of the memory.
    pub(crate) fn bytes(&self) -> usize {
        let more = match self {
            Self::Text(text) => text.len(),
            Self::Position(_) => size_of::<Position>(),
            _ => 0,
        };
        size_of::<Self>() + more
    }
}

/// Runs a function of Lua by its name with these values. Nothing if there is none of this name.
pub type Functions = dyn Fn(&mut Machine, &str, Vec<LuaValue>) -> Option<Vec<LuaValue>>;

/// What the module has in Lua. Without it, calls are only told, see [`Event::Lua`].
#[derive(Clone, Default)]
pub struct Lua(pub Option<Rc<Functions>>);

impl Machine {
    /// Where a script means on the stack.
    fn on_stack(&self, index: i64) -> Option<usize> {
        let top = self.handed.len() as i64;
        let at = if index < 0 { top + index } else { index - 1 };
        usize::try_from(at).ok().filter(|at| *at < self.handed.len())
    }

    /// The same for the place that a value names. If there is nothing, that is written down.
    fn known_on_stack(&mut self, given: Given, at: usize) -> Option<usize> {
        let index = self.get(given, at);
        let found = self.on_stack(index);
        if found.is_none() {
            let count = self.handed.len();
            self.wrong(say!(
                "the stack of Lua has {count} values, and none at {index}",
                "Lua 的栈上有 {count} 个值，没有第 {index} 个"
            ));
        }
        found
    }

    /// Leaves so many values.
    fn cut_stack(&mut self, count: usize) {
        let gone = self.handed.split_off(count.min(self.handed.len()));
        self.waiting -= gone.iter().map(LuaValue::bytes).sum::<usize>();
    }
}

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    ("lua_push_int", |m, v| {
        let number = m.get(v, 0);
        m.hand(LuaValue::Number(number))
    }),
    ("lua_push_str", |m, v| m.known_text(v, 0).is_none_or(|text| m.hand(LuaValue::Text(text)))),
    ("lua_push_pos", |m, v| {
        let found = m.known_positions(v, [0]);
        found.is_none_or(|[place]| m.hand(LuaValue::Position(Box::new(place))))
    }),
    ("lua_get_top", |m, v| {
        m.put(v, 0, m.handed.len() as i64);
        true
    }),
    ("lua_set_top", |m, v| {
        let index = m.get(v, 0);
        // From the top, -1 changes nothing and -2 takes one away.
        let count = if index < 0 { m.handed.len() as i64 + index + 1 } else { index };
        let count = usize::try_from(count).unwrap_or(0);
        while m.handed.len() < count {
            if !m.hand(LuaValue::Nothing) {
                return false;
            }
        }
        m.cut_stack(count);
        true
    }),
    ("lua_pop", |m, v| {
        let count = usize::try_from(m.get(v, 0)).unwrap_or(0);
        m.cut_stack(m.handed.len().saturating_sub(count));
        true
    }),
    ("lua_insert", |m, v| {
        if let Some(at) = m.known_on_stack(v, 0) {
            m.look(m.handed.len() - at);
            m.handed[at..].rotate_right(1);
        }
        true
    }),
    ("lua_remove", |m, v| {
        if let Some(at) = m.known_on_stack(v, 0) {
            m.look(m.handed.len() - at);
            m.waiting -= m.handed.remove(at).bytes();
        }
        true
    }),
    ("lua_to_int", |m, v| {
        let Some(at) = m.known_on_stack(v, 1) else { return true };
        let number = match &m.handed[at] {
            LuaValue::Number(number) => *number,
            LuaValue::Text(text) => {
                // What is behind the point is cut off.
                let text = text.trim();
                text.parse().unwrap_or_else(|_| text.parse::<f64>().map_or(0, |own| own as i64))
            }
            _ => 0,
        };
        m.put(v, 0, number);
        true
    }),
    ("lua_to_str", |m, v| {
        let Some(at) = m.known_on_stack(v, 1) else { return true };
        let text = match &m.handed[at] {
            LuaValue::Number(number) => number.to_string(),
            LuaValue::Text(text) => text.clone(),
            _ => {
                m.wrong(say!("this value of Lua is no text", "Lua 的这个值不是文字"));
                return true;
            }
        };
        m.spend(text.len());
        m.put_text(v, 0, text);
        true
    }),
    ("lua_to_pos", |m, v| {
        let Some(at) = m.known_on_stack(v, 1) else { return true };
        let LuaValue::Position(position) = &m.handed[at] else {
            m.wrong(say!("this value of Lua is no position", "Lua 的这个值不是位置"));
            return true;
        };
        let position = **position;
        m.put_position(v, 0, position)
    }),
    // The numbers are those of Lua, `LUA_T…` in `header_common_addon.py`.
    ("lua_get_type", |m, v| {
        let Some(at) = m.known_on_stack(v, 1) else { return true };
        let kind = match &m.handed[at] {
            LuaValue::Nothing => 0,
            LuaValue::Flag(_) => 1,
            LuaValue::Number(_) => 3,
            LuaValue::Text(_) => 4,
            LuaValue::Position(_) => 5,
        };
        m.put(v, 0, kind);
        true
    }),
    ("lua_test", |m, v| {
        let value = m.known_on_stack(v, 0).map(|at| &m.handed[at]);
        !matches!(value, None | Some(LuaValue::Nothing | LuaValue::Flag(false)))
    }),
    ("lua_call", |m, v| {
        let (Some(function), count) = (m.known_text(v, 0), m.get(v, 1)) else { return true };
        let function = function.replace(' ', "_");
        let there = m.handed.len();
        if usize::try_from(count).map_or(true, |count| count > there) {
            m.wrong(say!(
                "`{function}` is to get {count} values, and there are {there} on the stack",
                "要给 `{function}` {count} 个值，栈上有 {there} 个"
            ));
            return true;
        }
        let values = m.take_handed(count);
        let Some(run) = m.lua.0.clone() else {
            // The values wait already.
            let bytes = function.len();
            return m.tell(Event::Lua { function, values }, bytes);
        };
        let bytes: usize = values.iter().map(LuaValue::bytes).sum();
        m.waiting -= bytes;
        let outside = std::mem::take(&mut m.lua_fails);
        let found = run(m, &function, values.clone());
        let fails = std::mem::replace(&mut m.lua_fails, outside);
        if found.is_none() {
            m.wrong(say!(
                "there is no function `{function}` in Lua",
                "Lua 里没有函数 `{function}`"
            ));
        }
        // Without the function, the values stay where they were.
        found.unwrap_or(values).into_iter().all(|value| m.hand(value)) && !fails
    }),
    // WSE2 has it for itself. Triggers of plugins run by themselves here.
    ("lua_triggerCallback", |_, _| true),
];
