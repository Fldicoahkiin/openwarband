//! The loop: input goes in, steps run, and pictures are made ready.

use crate::{
    Changed, Choice, Clock, Due, Event, Host, Input, Recording, Result, Ticks, input::merged,
};
use std::collections::VecDeque;

/// Everything that goes on from step to step.
///
/// It reads no clock. [`Self::frame`] takes the length of a frame, whoever measured or invented it.
pub struct Play {
    pub plugins: Host,
    pub input: Input,
    clock: Clock,
    /// What the steps have received, if somebody wants to play it again.
    recording: Option<Recording>,
    /// Settings that a recording changes later.
    coming: VecDeque<Changed>,
}

impl Play {
    pub fn new(plugins: Host) -> Self {
        Self {
            plugins,
            input: Input::default(),
            clock: Clock::default(),
            recording: None,
            coming: VecDeque::new(),
        }
    }

    pub fn clock(&self) -> &Clock {
        &self.clock
    }

    /// Starts to keep all input from here on. Only what is kept from the first step on can be
    /// played again.
    pub fn record(&mut self) {
        let settings = self.plugins.settings().clone();
        self.recording = Some(Recording { settings, ..Recording::default() });
    }

    /// Plays this instead of what comes from the keyboard. The plugins have to have been loaded with
    /// its [`Recording::settings`].
    pub fn replay(&mut self, recording: &Recording) {
        self.input = recording.input();
        self.coming = recording.changed.iter().cloned().collect();
    }

    /// Changes a setting before the next step, and keeps that in the recording. The answer is the
    /// value that the setting has now.
    pub fn set(&mut self, plugin: &str, setting: &str, value: Choice) -> Result<Choice> {
        self.set_before(self.clock.steps() + 1, plugin, setting, value)
    }

    fn set_before(
        &mut self,
        step: u64,
        plugin: &str,
        setting: &str,
        value: Choice,
    ) -> Result<Choice> {
        let value = self.plugins.change(plugin, setting, value)?;
        if let Some(recording) = &mut self.recording {
            let (plugin, setting) = (plugin.to_owned(), setting.to_owned());
            recording.changed.push(Changed { step, plugin, setting, value: value.clone() });
        }
        Ok(value)
    }

    /// Everything up to now, with what waits for the next step.
    pub fn recording(&self) -> Option<Recording> {
        let mut recording = self.recording.clone()?;
        recording.events.extend(self.input.waiting_for(self.clock.steps() + 1));
        Some(recording)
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
            self.change_before(number);
            let events: Vec<Event> = self.input.take(number);
            self.plugins.step(number, &merged(&events));
            if let Some(recording) = &mut self.recording {
                recording.events.extend(events);
                recording.results.push(self.plugins.world_mut().result());
            }
        }
        if let Some(recording) = &mut self.recording {
            recording.frames.push(length);
        }
        self.plugins.frame(self.shown(due.part), due.played(length), due.part, mouse);
    }

    /// Changes the settings that a recording changes before this step.
    fn change_before(&mut self, step: u64) {
        while let Some(Changed { plugin, setting, value, .. }) =
            self.coming.pop_front_if(|changed| changed.step <= step)
        {
            if let Err(error) = self.set_before(step, &plugin, &setting, value) {
                self.plugins.complain(&plugin, &format!("cannot be played again: {error}"));
            }
        }
    }

    /// Brings a game that has played all steps of a recording to its very end: settings may have
    /// been changed after the last step. Whatever was held down then is let go.
    pub fn end_replay(&mut self) {
        self.change_before(self.clock.steps() + 1);
        self.input.let_go(self.clock.now());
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
