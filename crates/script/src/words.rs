//! Operations with texts, and what is told to whoever looks at the game.

use crate::{
    campaign::Line,
    machine::{Does, Event, Given, Handed, Machine},
};

fn tell(machine: &mut Machine, given: Given, logged: bool) -> bool {
    let color = (given.count > 1).then(|| machine.get(given, 1) as u32);
    if !logged && !machine.state.show_messages {
        return true;
    }
    // Without a text, it is the one in the first register.
    let text = match given.count {
        0 => {
            let text = machine.state.strings[0].clone();
            machine.spend(text.len());
            text
        }
        _ => machine.text(given, 0),
    };
    if logged {
        let (hours, date) = (machine.state.campaign.hours, machine.date_text());
        if !machine.state.show_messages {
            machine.state.campaign.log.add(Line { hours, text, color, date });
            return true;
        }
        machine.spend(text.len());
        machine.state.campaign.log.add(Line { hours, text: text.clone(), color, date });
    }
    let bytes = text.len();
    machine.tell(Event::Message { text, color, logged }, bytes)
}

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    ("display_log_message", |m, v| tell(m, v, true)),
    ("display_message", |m, v| tell(m, v, false)),
    ("str_is_empty", |m, v| {
        let register = usize::try_from(m.get(v, 0)).unwrap_or(usize::MAX);
        m.state.strings.get(register).is_none_or(String::is_empty)
    }),
    // Only for whoever changes the module.
    ("display_debug_message", |m, v| m.options.edit_mode == 0 || tell(m, v, true)),
    ("str_clear", |m, v| {
        m.put_text(v, 0, String::new());
        true
    }),
    ("str_store_string", |m, v| {
        let text = m.text(v, 1);
        m.put_text(v, 0, text);
        true
    }),
    ("str_store_string_reg", |m, v| {
        // From the register whose number is given.
        let register = usize::try_from(m.get(v, 1)).unwrap_or(usize::MAX);
        let text = m.state.strings.get(register).cloned().unwrap_or_default();
        m.spend(text.len());
        m.put_text(v, 0, text);
        true
    }),
    ("lua_push_int", |m, v| {
        let number = m.get(v, 0);
        m.hand(Handed::Number(number))
    }),
    ("lua_push_str", |m, v| {
        let text = m.text(v, 0);
        m.hand(Handed::Text(text))
    }),
    ("lua_call", |m, v| {
        let values = m.take_handed(m.get(v, 1));
        let function = m.text(v, 0);
        let bytes = function.len();
        m.tell(Event::Lua { function, values }, bytes)
    }),
];
