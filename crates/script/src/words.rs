//! Operations with texts, and what is told to whoever looks at the game.

use crate::machine::{Does, Event, Given, Handed, Machine};

fn tell(machine: &mut Machine, given: Given, logged: bool) -> bool {
    let color = (given.count > 1).then(|| machine.get(given, 1) as u32);
    let text = machine.text(given, 0);
    machine.events.push(Event::Message { text, color, logged });
    true
}

pub(crate) const OPERATIONS: &[(u32, Does)] = &[
    (1105, |m, v| tell(m, v, true)),
    (1106, |m, v| tell(m, v, false)),
    (2318, |m, v| {
        let register = usize::try_from(m.get(v, 0)).unwrap_or(usize::MAX);
        m.state.strings.get(register).is_none_or(String::is_empty)
    }),
    (2319, |m, v| {
        m.put_text(v, 0, String::new());
        true
    }),
    (2320, |m, v| {
        let text = m.text(v, 1);
        m.put_text(v, 0, text);
        true
    }),
    (2321, |m, v| {
        // From the register whose number is given.
        let register = usize::try_from(m.get(v, 1)).unwrap_or(usize::MAX);
        let text = m.state.strings.get(register).cloned().unwrap_or_default();
        m.put_text(v, 0, text);
        true
    }),
    (5108, |m, v| {
        let number = m.get(v, 0);
        m.handed.push(Handed::Number(number));
        true
    }),
    (5109, |m, v| {
        let text = m.text(v, 0);
        m.handed.push(Handed::Text(text));
        true
    }),
    (5112, |m, v| {
        let count = usize::try_from(m.get(v, 1)).unwrap_or(0).min(m.handed.len());
        let values = m.handed.split_off(m.handed.len() - count);
        let function = m.text(v, 0);
        m.events.push(Event::Lua { function, values });
        true
    }),
];
