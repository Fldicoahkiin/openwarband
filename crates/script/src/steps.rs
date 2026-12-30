//! What a module does as time goes on.

use crate::{machine::Machine, triggers::Place};

/// Kinds of events of presentations, by the numbers of `header_triggers.py`.
const LOAD: i64 = -60;
const RUN: i64 = -61;

/// Hours that may pass on the map between two looks at its triggers.
const LOOK: f64 = 1.0 / 16.0;

impl Machine {
    /// Begins a new campaign with the script `game_start`, if the module has it.
    pub fn begin(&mut self) {
        if let Some(script) = self.program().named("game_start") {
            self.run(script, &[]);
        }
    }

    /// Lets hours pass on the map, with everything that the triggers of the module do in them.
    pub fn travel(&mut self, hours: f64) {
        let looks = (hours / LOOK).ceil();
        for _ in 0..looks as u64 {
            self.state.campaign.hours += hours / looks;
            self.pass(Place::Map, hours / looks);
        }
    }

    /// Opens the presentations that scripts have asked for, and lets some milliseconds pass for those that are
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
        self.keys.clicked.clear();
        self.keys.released.clear();
    }
}
