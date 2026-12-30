//! What a module does as time goes on.

use crate::{machine::Machine, triggers::Place};

/// Kinds of events of presentations, by the numbers of `header_triggers.py`.
const LOAD: i64 = -60;
const RUN: i64 = -61;

/// Hours that may pass on the map between two looks at its triggers.
const LOOK: f64 = 1.0 / 16.0;

impl Machine {
    /// Lets hours pass on the map, with everything that the triggers of the module do in them. As soon as the
    /// player has to decide something, time stands still. The answer is how many hours have passed.
    pub fn travel(&mut self, hours: f64) -> f64 {
        let looks = (hours / LOOK).ceil();
        for look in 0..looks as u64 {
            self.settle();
            if self.waits_for_player() {
                return hours / looks * look as f64;
            }
            self.state.campaign.hours += hours / looks;
            self.pass(Place::Map, hours / looks);
        }
        self.settle();
        hours
    }

    /// Opens what scripts have asked for: menus, talks and presentations. Lets some milliseconds pass for those that are
    /// open.
    pub fn step(&mut self, milliseconds: f64) {
        for number in self.screens.take_asked() {
            let presentation = usize::try_from(number).ok();
            let presentation = presentation.and_then(|at| self.data.presentations.get(at).copied());
            let Some(presentation) = presentation else { continue };
            if let Err(why) = self.screens.open(presentation) {
                self.wrong(why);
                continue;
            }
            let place = Place::Presentation(number as u32);
            self.rearm(place);
            self.event(place, LOAD, &[]);
        }
        self.screens.advance(milliseconds);
        let open: Vec<_> = (self.screens.screens().iter())
            .map(|screen| (screen.presentation, screen.time as i64))
            .collect();
        for (presentation, time) in open {
            // One of them may close the others.
            if self.screens.activate(presentation) {
                self.event(Place::Presentation(presentation as u32), RUN, &[time]);
            }
        }
        self.settle();
        self.keys.clicked.clear();
        self.keys.released.clear();
    }
}
