//! What a module does as time goes on.

use crate::{machine::Machine, triggers::Place};

/// Kinds of events of presentations, by the numbers of `header_triggers.py`.
const LOAD: i64 = -60;
const RUN: i64 = -61;

/// Hours that may pass on the map between two looks at its triggers.
const LOOK: f64 = 1.0 / 16.0;

/// So many times faster time may go while the player rests.
pub(crate) const FASTEST_REST: i64 = 100;
/// The same if a script does not say it.
pub(crate) const USUAL_REST: i64 = 10;

/// The clock of the map only knows whole parts of an hour, so many of them. What is left of a step is lost.
const TICKS: f64 = 100_000.0;

/// Hours that pass on the map in one step of the game, at most.
const MOST_HOURS: f64 = 24.0;

impl Machine {
    /// Lets hours pass on the map, with everything that the triggers of the module do in them. As soon as the
    /// player has to decide something, or is where he wanted to go, time stands still. The answer is how many
    /// hours have passed.
    pub fn travel(&mut self, hours: f64) -> f64 {
        let goes = self.main_goes();
        let looks = (hours / LOOK).ceil();
        for look in 0..looks as u64 {
            self.settle();
            if self.waits_for_player() || goes && !self.main_goes() {
                return hours / looks * look as f64;
            }
            let before = self.state.campaign.hours;
            // A little more, for what is lost in the numbers.
            let passed = (hours / looks * TICKS + 1e-3).floor();
            let now = ((before * TICKS).round() + passed) / TICKS;
            self.state.campaign.hours = now;
            self.state.campaign.rest = self.state.campaign.rest.filter(|rest| rest.until > now);
            self.pass(Place::Map, hours / looks);
            if before.floor() < now.floor() {
                self.begin_hour();
            }
            self.move_parties(hours / looks);
        }
        self.settle();
        hours
    }

    /// Opens what scripts have asked for: menus, talks and presentations. Lets some milliseconds pass for those that are
    /// open.
    pub fn step(&mut self, milliseconds: f64) {
        if self.sleeps[0] > 0.0 {
            self.sleeps[0] -= milliseconds;
            return;
        }
        self.read_mail();
        self.go_on_by_itself();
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
        let was_covered = self.has_full_screen();
        self.screens.advance(milliseconds);
        if was_covered && !self.has_full_screen() {
            // The menu that lay below is made anew.
            self.open_anew();
        }
        self.state.milliseconds += milliseconds;
        self.state.campaign.rate(milliseconds, &self.options);
        // Time only goes on while the player is on his way somewhere, or waits. If he waits in a hurry, he still goes on.
        if self.waits && self.hurry <= 1.0 && self.mission.is_none() && !self.waits_for_player() {
            self.halt();
        }
        let speed = match self.state.campaign.rest {
            Some(rest) => rest.speed.clamp(1, FASTEST_REST) as f64,
            None if self.waits => self.hurry.max(1.0),
            None => f64::from(u8::from(self.main_goes())),
        };
        let campaign = &self.state.campaign;
        if speed > 0.0 && self.mission.is_none() {
            let hours = milliseconds / 1000.0 * f64::from(self.rules.map.hours_by_second);
            let left = campaign.rest.map_or(f64::MAX, |rest| rest.until - campaign.hours);
            let hours = hours * speed;
            self.travel(hours.min(left).clamp(0.0, MOST_HOURS));
        }
        // The windows of the engine have numbers below zero, and no triggers.
        let open: Vec<_> = (self.screens.screens().iter())
            .filter(|screen| screen.presentation >= 0)
            .map(|screen| (screen.presentation, screen.time as i64))
            .collect();
        for (presentation, time) in open {
            // One of them may close the others.
            if self.screens.activate(presentation) {
                self.event(Place::Presentation(presentation as u32), RUN, &[time]);
            }
        }
        self.settle();
        self.show();
        self.look_on(milliseconds / 1000.0);
        self.keys.clicked.clear();
        self.keys.released.clear();
    }
}
