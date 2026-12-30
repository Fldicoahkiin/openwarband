//! The values that scripts hand to functions in Lua and get back from them, `lua_…` of WSE2. They lie on a stack.
//! Places on it are counted from 1, and from the top with numbers below 0.

use crate::{
    machine::{Does, Event, Machine},
    state::Position,
};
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
    ("lua_push_str", |m, v| {
        let text = m.text(v, 0);
        m.hand(LuaValue::Text(text))
    }),
    ("lua_push_pos", |m, v| {
        let position = m.position(v, 0);
        m.hand(LuaValue::Position(Box::new(position)))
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
        if let Some(at) = m.on_stack(m.get(v, 0)) {
            m.look(m.handed.len() - at);
            m.handed[at..].rotate_right(1);
        }
        true
    }),
    ("lua_remove", |m, v| {
        if let Some(at) = m.on_stack(m.get(v, 0)) {
            m.look(m.handed.len() - at);
            m.waiting -= m.handed.remove(at).bytes();
        }
        true
    }),
    ("lua_to_int", |m, v| {
        let number = match m.on_stack(m.get(v, 1)).map(|at| &m.handed[at]) {
            Some(LuaValue::Number(number)) => *number,
            Some(LuaValue::Flag(flag)) => i64::from(*flag),
            Some(LuaValue::Text(text)) => text.trim().parse().unwrap_or(0),
            _ => 0,
        };
        m.put(v, 0, number);
        true
    }),
    ("lua_to_str", |m, v| {
        let text = match m.on_stack(m.get(v, 1)).map(|at| &m.handed[at]) {
            Some(LuaValue::Number(number)) => number.to_string(),
            Some(LuaValue::Text(text)) => text.clone(),
            _ => String::new(),
        };
        m.spend(text.len());
        m.put_text(v, 0, text);
        true
    }),
    ("lua_to_pos", |m, v| match m.on_stack(m.get(v, 1)).map(|at| &m.handed[at]) {
        Some(LuaValue::Position(position)) => {
            let position = **position;
            m.put_position(v, 0, position)
        }
        _ => true,
    }),
    // The numbers are those of Lua, `LUA_T…` in `header_common_addon.py`.
    ("lua_get_type", |m, v| {
        let kind = match m.on_stack(m.get(v, 1)).map(|at| &m.handed[at]) {
            None => -1,
            Some(LuaValue::Nothing) => 0,
            Some(LuaValue::Flag(_)) => 1,
            Some(LuaValue::Number(_)) => 3,
            Some(LuaValue::Text(_)) => 4,
            Some(LuaValue::Position(_)) => 5,
        };
        m.put(v, 0, kind);
        true
    }),
    ("lua_test", |m, v| {
        let value = m.on_stack(m.get(v, 0)).map(|at| &m.handed[at]);
        !matches!(value, None | Some(LuaValue::Nothing | LuaValue::Flag(false)))
    }),
    ("lua_call", |m, v| {
        let values = m.take_handed(m.get(v, 1));
        let function = m.text(v, 0);
        let Some(run) = m.lua.0.clone() else {
            // The values wait already.
            let bytes = function.len();
            return m.tell(Event::Lua { function, values }, bytes);
        };
        m.waiting -= values.iter().map(LuaValue::bytes).sum::<usize>();
        let found = run(m, &function, values);
        if found.is_none() {
            m.wrong(openwarband_words::say!(
                "there is no function `{function}` in Lua",
                "Lua 里没有函数 `{function}`"
            ));
        }
        found.unwrap_or_default().into_iter().all(|value| m.hand(value))
    }),
    // WSE2 has it for itself. Triggers of plugins run by themselves here.
    ("lua_triggerCallback", |_, _| true),
];
