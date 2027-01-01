//! The question whether a page may be opened in the browser of the player. The script that wants it may come from anybody,
//! so only the player himself can agree: with his own keyboard or mouse, and after he has had time to see what he is asked.

use super::{Then, data, flag, text};
use crate::{Module, input::Hand, wishes::Address};
use openwarband_screens::{Data, Press};

/// Seconds that he has had the question before his eyes until he can agree. Whoever was about to press something else, or
/// still holds a button, has not meant this.
const TIME_TO_SEE: f64 = 1.0;

/// A window of fewer points does not show every sign of a name, such as a hyphen.
const LEAST_WINDOW: [f32; 2] = [800.0, 600.0];

/// Who does something, and when he has begun with it, in seconds of the module.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Touch {
    pub hand: Hand,
    pub since: f64,
}

#[derive(Debug)]
pub(super) struct Question {
    address: Address,
    /// Since when he sees it.
    seen: Option<f64>,
}

/// Whether the player can read a server in a window of this size.
pub(super) fn can_be_read(window: [f32; 2]) -> bool {
    window.iter().zip(LEAST_WINDOW).all(|(edge, least)| *edge >= least)
}

impl Question {
    pub fn new(address: Address) -> Self {
        Self { address, seen: None }
    }

    /// A picture begins, so the one before it has been seen. `is_last` says whether nothing lay over this window there.
    pub fn begin_picture(&mut self, now: f64, is_last: bool) {
        self.seen = is_last.then(|| self.seen.unwrap_or(now));
    }

    fn is_ready(&self, since: f64) -> bool {
        self.seen.is_some_and(|seen| since >= seen + TIME_TO_SEE)
    }

    pub fn data(&self, now: f64, window: [f32; 2]) -> Data {
        data([
            ("site", text(self.address.site())),
            ("path", text(self.address.path())),
            ("is_ready", flag(self.is_ready(now) && can_be_read(window))),
        ])
    }

    pub fn press(&self, module: &mut Module, press: &Press, touch: Touch) -> Option<Then> {
        let may_agree = touch.hand != Hand::Tool && self.is_ready(touch.since);
        match press.name.as_str() {
            "say_yes" if !may_agree || !can_be_read(module.window()) => return Some(Then::Stays),
            // What a recording does again goes on as it did then, but nobody is there who agrees now.
            "say_yes" if touch.hand == Hand::Recording => {}
            "say_yes" => module.wishes.open(&self.address),
            // Whoever closes it has not agreed to anything.
            "say_no" | "close" => module.wishes.refuse(&self.address),
            _ => return None,
        }
        Some(Then::Closes)
    }
}
