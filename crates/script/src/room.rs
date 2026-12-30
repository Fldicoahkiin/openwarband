//! Memory whose size a script or a module decides. Everything of that kind asks here before it takes any: for
//! many things at once by [`Machine::claim`], and for a text that grows by [`Growing`].

use crate::{
    machine::Machine,
    text::{MOST_TEXT, within},
};
use openwarband_words::say;

/// Bytes that a script may take at once.
pub(crate) const MOST_AT_ONCE: usize = 1 << 28;

/// How many things there are in so many rows, columns and so on, if all of them have room.
pub(crate) fn count(sizes: &[usize], each: usize) -> Option<usize> {
    let count = sizes.iter().try_fold(1usize, |all, size| all.checked_mul(*size))?;
    let bytes = count.checked_mul(each.max(1))?;
    (bytes <= MOST_AT_ONCE).then_some(count)
}

impl Machine {
    /// Asks for room for so many rows, columns and so on of things that have so many bytes each. Making them
    /// counts as time. If there is too much of them, the script is stopped, and the operation has to end.
    pub(crate) fn claim(&mut self, sizes: &[usize], each: usize) -> Option<usize> {
        let count = count(sizes, each);
        match count {
            Some(count) => self.spend(count * each),
            None => {
                let mb = MOST_AT_ONCE >> 20;
                self.stop_for(say!(
                    "one operation asks for more than {mb} MB",
                    "一个操作要的内存超过 {mb} MB"
                ));
            }
        }
        count
    }
}

/// A text that is put together from parts. What goes beyond the length of a text is left out.
#[derive(Default)]
pub(crate) struct Growing(String);

impl Growing {
    /// Adds a part. False once there is no more room, so that nobody goes on for nothing.
    pub(crate) fn push(&mut self, part: &str) -> bool {
        let room = MOST_TEXT - self.0.len();
        self.0.push_str(within(part, room));
        part.len() < room
    }

    pub(crate) fn text(&self) -> &str {
        &self.0
    }
}
