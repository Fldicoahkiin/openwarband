//! Messages that scripts put together from parts, `multiplayer_message_…` and `multiplayer_cur_message_…` of WSE.
//!
//! WSE writes bits one behind the other, so whoever reads other kinds of parts than were written gets nonsense.
//! Here each part knows what it is, and reading something else is a mistake that is told.

use crate::{
    machine::{Does, Given, Machine},
    state::Position,
    text::{REGISTERS, within},
};
use openwarband_words::say;
use std::collections::VecDeque;

/// Parts of one message.
pub(crate) const MOST_PARTS: usize = 4095;
/// Bits of a whole message, and of them those of its head.
const MOST_BITS: usize = 4095;
const HEAD: usize = 24;
/// Bytes of one text in it.
const LONGEST_PART: usize = 299;
/// Bits of a turn, which has four parts.
const TURN: usize = 4 * 12;
/// Metres from one step of a coordinate to the next, and its bits: for a place in the scene and for one that is near
/// another.
const STEPS: [(f32, usize); 2] = [(0.01, 17), (0.02, 10)];

/// Something in a message.
#[derive(Clone, Debug, PartialEq)]
pub enum MailPart {
    /// So many bits of a number, 32 at most.
    Number(i64, u8),
    Text(String),
    /// Whether it is near another one, which takes fewer bits.
    Position(Position, bool),
    /// Only the place of a position.
    Place([f32; 3], bool),
}

/// How many bits the coordinates of a place have.
fn bits_of(is_near: bool) -> usize {
    3 * STEPS[usize::from(is_near)].1
}

/// A place as it arrives: cut down to the step below.
fn in_steps(place: [f32; 3], is_near: bool) -> [f32; 3] {
    let step = f64::from(STEPS[usize::from(is_near)].0);
    // What lies on a step stays there, although it has no exact number.
    place.map(|at| ((f64::from(at) / step + 1e-4).floor() * step) as f32)
}

impl MailPart {
    /// What it takes of a message of WSE2, which modules have been made for.
    fn bits(&self) -> usize {
        match self {
            Self::Number(_, bits) => (*bits).into(),
            Self::Text(text) => 16 + 8 * text.len(),
            Self::Position(_, is_near) => bits_of(*is_near) + TURN,
            Self::Place(_, is_near) => bits_of(*is_near),
        }
    }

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
            Self::Text(text) => Self::Text(within(&text, LONGEST_PART).to_owned()),
            part => part,
        }
    }
}

/// A message that a script puts together.
#[derive(Clone, Debug, Default)]
pub(crate) struct Letter {
    pub parts: Vec<MailPart>,
    /// Bits of all parts together.
    bits: usize,
}

/// The registers for messages, and what is left of the one that has just arrived.
#[derive(Clone, Debug)]
pub(crate) struct Letters {
    written: Vec<Letter>,
    /// Nothing while no message is handled.
    pub(crate) read: Option<VecDeque<MailPart>>,
}

impl Default for Letters {
    fn default() -> Self {
        Self { written: vec![Letter::default(); REGISTERS], read: None }
    }
}

/// With all 32 bits, a number may be below 0. With fewer it is not.
fn low_bits(number: i64, bits: u8) -> i64 {
    if bits >= 32 { i64::from(number as i32) } else { number & ((1 << bits) - 1) }
}

/// How many bits a value says, or nothing if a number cannot have so many.
fn bits(m: &Machine, v: Given, at: usize) -> Option<u8> {
    let bits = if at < v.count { m.get(v, at) } else { 32 };
    u8::try_from(bits).ok().filter(|bits| (1..=32).contains(bits))
}

impl Machine {
    /// The message in the register that a value names. If there is none, that is written down.
    pub(crate) fn letter(&mut self, given: Given, at: usize) -> Option<&mut Letter> {
        let register = self.get(given, at);
        let place = usize::try_from(register).ok().filter(|at| *at < self.letters.written.len());
        if place.is_none() {
            self.wrong(say!(
                "there is no message register {register}",
                "没有编号是 {register} 的消息寄存器"
            ));
        }
        self.letters.written.get_mut(place?)
    }

    fn write_part(&mut self, given: Given, part: MailPart) -> bool {
        self.spend(part.bytes());
        let Some(letter) = self.letter(given, 0) else { return true };
        let bits = letter.bits + part.bits();
        if HEAD + bits <= MOST_BITS {
            letter.bits = bits;
            letter.parts.push(part);
        } else {
            self.wrong(say!(
                "a message has {MOST_BITS} bits at most, and {HEAD} of them are its head",
                "一条消息最多 {MOST_BITS} 位，其中 {HEAD} 位是开头"
            ));
        }
        true
    }

    /// Hands a message to the script of the module that reads what others have put together.
    pub(crate) fn read_letter(&mut self, from: i64, kind: i64, parts: Vec<MailPart>) {
        let Some(script) = self.program().named("wse_multiplayer_message_received") else { return };
        let outer = self.letters.read.replace(parts.into());
        self.run(script, &[from, kind]);
        self.letters.read = outer;
    }

    /// The next part of the message that has arrived, if it is what the script takes it for.
    fn read_part<T>(&mut self, is: impl FnOnce(MailPart) -> Option<T>) -> Option<T> {
        let Some(parts) = &mut self.letters.read else {
            self.wrong(say!("no message is being read", "现在没有在读的消息"));
            return None;
        };
        // At its end there is nothing more.
        let part = parts.pop_front()?;
        let found = is(part);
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
        m.letter(v, 0).into_iter().for_each(|letter| *letter = Letter::default());
        true
    }),
    ("multiplayer_message_put_string", |m, v| {
        let Some(text) = m.known_text(v, 1) else { return true };
        m.write_part(v, MailPart::Text(within(&text, LONGEST_PART).to_owned()))
    }),
    ("multiplayer_message_put_int", |m, v| {
        let Some(bits) = bits(m, v, 2) else { return true };
        m.write_part(v, MailPart::Number(low_bits(m.get(v, 1), bits), bits))
    }),
    ("multiplayer_message_put_position", |m, v| {
        let (Some([position]), is_near) = (m.known_positions(v, [1]), m.get(v, 2) != 0) else {
            return true;
        };
        let place = in_steps(position.place, is_near);
        m.write_part(v, MailPart::Position(Position { place, ..position }, is_near))
    }),
    ("multiplayer_message_put_coordinate", |m, v| {
        let (Some([position]), is_near) = (m.known_positions(v, [1]), m.get(v, 2) != 0) else {
            return true;
        };
        m.write_part(v, MailPart::Place(in_steps(position.place, is_near), is_near))
    }),
    ("multiplayer_cur_message_get_string", |m, v| {
        let is_read = m.letters.read.is_some();
        if m.known_register(v, 0).is_none() {
            return true;
        }
        let text =
            m.read_part(|part| if let MailPart::Text(text) = part { Some(text) } else { None });
        if is_read {
            m.put_text(v, 0, text.unwrap_or_default());
        }
        true
    }),
    ("multiplayer_cur_message_get_int", |m, v| {
        // None at all stand for all of them.
        let wanted = if m.get(v, 1) == 0 { Some(32) } else { bits(m, v, 1) };
        let number = wanted.and_then(|wanted| {
            m.read_part(|part| match part {
                MailPart::Number(number, bits) if bits == wanted => Some(number),
                _ => None,
            })
        });
        m.put(v, 0, number.unwrap_or(0));
        true
    }),
    ("multiplayer_cur_message_get_position", |m, v| {
        let (known, is_near) = (m.known_positions(v, [0]), m.get(v, 1) != 0);
        let position = known.and_then(|_| {
            m.read_part(|part| match part {
                MailPart::Position(position, near) if near == is_near => Some(position),
                _ => None,
            })
        });
        position.is_none_or(|position| m.put_position(v, 0, position))
    }),
    ("multiplayer_cur_message_get_coordinate", |m, v| {
        let is_near = m.get(v, 1) != 0;
        let Some([position]) = m.known_positions(v, [0]) else { return true };
        let place = m.read_part(|part| match part {
            MailPart::Place(place, near) if near == is_near => Some(place),
            _ => None,
        });
        place.is_none_or(|place| m.put_position(v, 0, Position { place, ..position }))
    }),
];
