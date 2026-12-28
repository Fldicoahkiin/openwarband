//! The loop: input goes in, steps run, and pictures are made ready.

use crate::{Clock, Due, Event, Host, Input, Recording, Ticks, input::merged};

/// Everything that goes on from step to step.
///
/// It reads no clock. [`Self::frame`] takes the length of a frame, whoever measured or invented it.
pub struct Play {
    pub plugins: Host,
    pub input: Input,
    clock: Clock,
    /// What the steps have received, if somebody wants to play it again.
    recording: Option<Recording>,
}

impl Play {
    pub fn new(plugins: Host) -> Self {
        Self { plugins, input: Input::default(), clock: Clock::default(), recording: None }
    }

    pub fn clock(&self) -> &Clock {
        &self.clock
    }

    /// Starts to keep all input from here on.
    pub fn record(&mut self) {
        self.recording = Some(Recording::default());
    }

    pub fn recording(&self) -> Option<&Recording> {
        self.recording.as_ref()
    }

    /// Runs the steps that a frame of this length makes due, then what comes before a picture.
    pub fn frame(&mut self, length: Ticks) -> Due {
        let due = self.clock.advance(length);
        self.run(due, length);
        due
    }

    /// The second half of [`Self::frame`], for a caller that puts input in between: only once it is
    /// known how much time a frame skips is it known when in the simulation a key was pressed.
    pub fn run(&mut self, due: Due, length: Ticks) {
        self.plugins.world_mut().begin_picture();
        let mouse = self.input.mouse(self.clock.now());
        let last = self.clock.steps();
        for number in last - due.steps + 1..=last {
            let events: Vec<Event> = self.input.take(number);
            self.plugins.step(number, &merged(&events));
            if let Some(recording) = &mut self.recording {
                recording.events.extend(events);
            }
        }
        if let Some(recording) = &mut self.recording {
            recording.frames.push(length);
        }
        self.plugins.frame(self.shown(due.part), length, due.part, mouse);
    }

    /// The half of [`Self::frame`] that comes before [`Self::run`].
    pub fn advance(&mut self, length: Ticks) -> Due {
        self.clock.advance(length)
    }

    /// The moment that a picture shows. It is up to one step behind the last step, because what
    /// comes after that is not known yet.
    fn shown(&self, part: f64) -> Ticks {
        let before = Ticks(self.clock.steps().saturating_sub(1) * Ticks::STEP.0);
        Ticks(before.0 + (part * Ticks::STEP.0 as f64).round() as u64)
    }
}
