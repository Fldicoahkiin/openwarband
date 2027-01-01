//! A question with two answers over whatever the player sees.

use super::{Then, data, flag, text};
use crate::Module;
use openwarband_screens::{Data, Press};

/// Who wants to know.
#[derive(Debug)]
pub(super) enum Question {
    /// A script, with `question_box`.
    Script,
    /// The game, before it opens an address for a script.
    Address(String),
}

/// Letters of an address that are shown.
const SHOWN: usize = 160;

/// The beginning of an address, which says whose page it is, and that there is more of it.
fn shortened(address: &str) -> String {
    match address.char_indices().nth(SHOWN) {
        Some((end, _)) => format!("{}…", &address[..end]),
        None => address.to_owned(),
    }
}

impl Question {
    /// What there is to ask now. Scripts go first.
    pub fn next(module: &mut Module) -> Option<Self> {
        if module.machine.question().is_some() {
            return Some(Self::Script);
        }
        module.wishes.next().map(Self::Address)
    }

    pub fn data(&self, module: &Module) -> Data {
        let (own, address) = match self {
            Self::Script => (module.machine.question().cloned().unwrap_or_default(), None),
            Self::Address(address) => (Default::default(), Some(shortened(address))),
        };
        let or = |own: String, name: &str, usual: &str| match own.is_empty() {
            true => module.word(name, usual),
            false => own,
        };
        data([
            ("question", text(own.text)),
            ("is_address", flag(address.is_some())),
            ("address", text(address.unwrap_or_default())),
            ("yes", text(or(own.yes, "ui_yes", "Yes"))),
            ("no", text(or(own.no, "ui_no", "No"))),
        ])
    }

    pub fn press(&mut self, module: &mut Module, press: &Press) -> Option<Then> {
        let says = match press.name.as_str() {
            "say_yes" => true,
            // Whoever closes it has not agreed to anything.
            "say_no" | "close" => false,
            _ => return None,
        };
        match self {
            Self::Script => module.machine.answer_question(says),
            Self::Address(address) => module.wishes.answer(std::mem::take(address), says),
        }
        Some(Then::Closes)
    }
}
