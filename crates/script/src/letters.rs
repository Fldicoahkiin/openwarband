//! Messages that scripts put together from parts, `multiplayer_message_…` and `multiplayer_cur_message_…` of WSE.
//!
//! WSE writes bits one behind the other, so whoever reads other kinds of parts than were written gets nonsense.
//! Here each part knows what it is, and reading something else is a mistake that is told.

use crate::{
    machine::{Does, Given, Machine},
    shown::or,
    state::Position,
    text::{MOST_TEXT, REGISTERS, within},
};
use openwarband_words::say;
use std::collections::VecDeque;

/// Parts of one message.
pub(crate) const MOST_PARTS: usize = 512;

/// Something in a message.
#[derive(Clone, Debug, PartialEq)]
pub enum MailPart {
    /// So many bits of a number, 32 at most.
    Number(i64, u8),
    Text(String),
    Position(Position),
    /// Only the place of a position.
    Place([f32; 3]),
}

impl MailPart {
    pub(crate) fn bytes(&self) -> usize {
        size_of::<Self>() + if let Self::Text(text) = self { text.len() } else { 0 }
    }

    /// Something that somebody else has sent, within the limits.
    pub(crate) fn cut(self) -> Self {
        match self {
            Self::Number(number, bits) => {
                let bits = bits.clamp(1, 32);
                Self::Number(low_bits(number, bits), bits)
            }
            Self::Text(text) => Self::Text(within(&text, MOST_TEXT).to_owned()),
            part => part,
        }
    }
}

/// The registers for messages, and what is left of the one that has just arrived.
#[derive(Clone, Debug)]
pub(crate) struct Letters {
    written: Vec<Vec<MailPart>>,
    pub(crate) read: VecDeque<MailPart>,
}

impl Default for Letters {
    fn default() -> Self {
        Self { written: vec![vec![]; REGISTERS], read: VecDeque::new() }
    }
}

/// With all 32 bits, a number may be below 0. With fewer it is not.
fn low_bits(number: i64, bits: u8) -> i64 {
    if bits >= 32 { i64::from(number as i32) } else { number & ((1 << bits) - 1) }
}

fn bits(m: &Machine, v: Given, at: usize) -> u8 {
    or(m, v, at, 32).clamp(1, 32) as u8
}

impl Machine {
    /// The parts in a message register.
    pub(crate) fn letter(&self, register: i64) -> Vec<MailPart> {
        let register = usize::try_from(register).ok();
        register.and_then(|at| self.letters.written.get(at)).cloned().unwrap_or_default()
    }

    fn write_part(&mut self, register: i64, part: MailPart) -> bool {
        self.spend(part.bytes());
        let letter = usize::try_from(register).ok().and_then(|at| self.letters.written.get_mut(at));
        match letter {
            None => self.wrong(say!(
                "there is no message register {register}",
                "没有编号是 {register} 的消息寄存器"
            )),
            Some(letter) if letter.len() >= MOST_PARTS => {
                self.wrong(say!(
                    "a message has {MOST_PARTS} parts at most",
                    "一条消息最多 {MOST_PARTS} 段"
                ));
            }
            Some(letter) => letter.push(part),
        }
        true
    }

    /// The next part of the message that has arrived, if it is what the script takes it for.
    fn read_part<T>(&mut self, is: impl FnOnce(MailPart) -> Option<T>) -> Option<T> {
        let part = self.letters.read.pop_front();
        let found = part.and_then(is);
        if found.is_none() {
            self.wrong(say!(
                "the message has nothing of this kind here; read its parts in the order in which they were put in, with the same number of bits",
                "消息的这个位置没有这种内容；按放进去的次序读，位数也要一样"
            ));
        }
        found
    }
}

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    ("multiplayer_message_init", |m, v| {
        let register = usize::try_from(m.get(v, 0)).ok();
        if let Some(letter) = register.and_then(|at| m.letters.written.get_mut(at)) {
            letter.clear();
        }
        true
    }),
    ("multiplayer_message_put_string", |m, v| {
        let text = m.text(v, 1);
        m.write_part(m.get(v, 0), MailPart::Text(text))
    }),
    ("multiplayer_message_put_int", |m, v| {
        let bits = bits(m, v, 2);
        m.write_part(m.get(v, 0), MailPart::Number(low_bits(m.get(v, 1), bits), bits))
    }),
    ("multiplayer_message_put_position", |m, v| {
        let position = m.position(v, 1);
        m.write_part(m.get(v, 0), MailPart::Position(position))
    }),
    ("multiplayer_message_put_coordinate", |m, v| {
        let place = m.position(v, 1).place;
        m.write_part(m.get(v, 0), MailPart::Place(place))
    }),
    ("multiplayer_cur_message_get_string", |m, v| {
        let text =
            m.read_part(|part| if let MailPart::Text(text) = part { Some(text) } else { None });
        m.put_text(v, 0, text.unwrap_or_default());
        true
    }),
    ("multiplayer_cur_message_get_int", |m, v| {
        let wanted = bits(m, v, 1);
        let number = m.read_part(|part| match part {
            MailPart::Number(number, bits) if bits == wanted => Some(number),
            _ => None,
        });
        m.put(v, 0, number.unwrap_or(0));
        true
    }),
    ("multiplayer_cur_message_get_position", |m, v| {
        let position = m.read_part(|part| match part {
            MailPart::Position(position) => Some(position),
            _ => None,
        });
        m.put_position(v, 0, position.unwrap_or_default())
    }),
    ("multiplayer_cur_message_get_coordinate", |m, v| {
        let place =
            m.read_part(|part| if let MailPart::Place(place) = part { Some(place) } else { None });
        let position = m.position(v, 0);
        m.put_position(v, 0, Position { place: place.unwrap_or_default(), ..position })
    }),
];
