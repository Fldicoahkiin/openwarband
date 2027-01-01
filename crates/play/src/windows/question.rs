//! A question of a script with two answers, over whatever the player sees.

use super::{Then, data, text};
use crate::Module;
use openwarband_screens::{Data, Press};

pub(super) fn data_of(module: &Module) -> Data {
    let own = module.machine.question().cloned().unwrap_or_default();
    let or = |own: String, name: &str, usual: &str| match own.is_empty() {
        true => module.word(name, usual),
        false => own,
    };
    data([
        ("question", text(own.text)),
        ("yes", text(or(own.yes, "ui_yes", "Yes"))),
        ("no", text(or(own.no, "ui_no", "No"))),
    ])
}

pub(super) fn press(module: &mut Module, press: &Press) -> Option<Then> {
    let says = match press.name.as_str() {
        "say_yes" => true,
        "say_no" | "close" => false,
        _ => return None,
    };
    module.machine.answer_question(says);
    Some(Then::Closes)
}
