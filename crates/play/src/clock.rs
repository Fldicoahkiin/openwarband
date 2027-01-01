//! Fixed steps out of frames of any length.

use std::time::Duration;

/// Time in the simulation. Whole numbers, so that adding up frames never loses anything.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Ticks(pub u64);

impl Ticks {
    pub const PER_SECOND: u64 = 705_600_000;
    /// One of the 60 steps in a second.
    pub const STEP: Self = Self(Self::PER_SECOND / 60);

    pub fn seconds(self) -> f64 {
        self.0 as f64 / Self::PER_SECOND as f64
    }

    /// The nearest tick. Zero for anything below it, and for no number at all.
    pub fn from_seconds(seconds: f64) -> Self {
        Self((seconds * Self::PER_SECOND as f64).round() as u64)
    }

    /// When a step begins. The first one has number 1 and begins at 0.
    pub fn of_step(number: u64) -> Self {
        Self((number.max(1) - 1) * Self::STEP.0)
    }
}

impl From<Duration> for Ticks {
    fn from(time: Duration) -> Self {
        Self((time.as_nanos() * u128::from(Self::PER_SECOND) / 1_000_000_000) as u64)
    }
}

/// Steps that a single frame makes up for at most. Four are due in every frame at 15 frames a second.
pub const MOST_STEPS: u64 = 6;

/// What a frame has to do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Due {
    pub steps: u64,
    /// From 0 to 1: how far the picture is on the way from the step before the last to the last.
    pub part: f64,
    /// Time that is skipped because too many steps were due. The simulation is this much slower
    /// than the clock on the wall.
    pub lost: Ticks,
}

impl Due {
    /// The part of a frame of this length that the simulation has gone through. However long the program
    /// or the computer has slept, it is a moment.
    pub fn played(&self, length: Ticks) -> Ticks {
        Ticks(length.0.saturating_sub(self.lost.0))
    }
}

/// Turns the length of frames into steps.
#[derive(Clone, Debug, Default)]
pub struct Clock {
    /// Steps that have been handed out.
    steps: u64,
    /// Time since the end of the last of them.
    spare: u64,
}

impl Clock {
    pub fn advance(&mut self, elapsed: Ticks) -> Due {
        self.advance_by_at_most(elapsed, MOST_STEPS)
    }

    /// The same for a computer that does not get done with more than so many steps in time.
    pub fn advance_by_at_most(&mut self, elapsed: Ticks, most: u64) -> Due {
        self.spare += elapsed.0;
        let due = self.spare / Ticks::STEP.0;
        let steps = due.min(most.clamp(1, MOST_STEPS));
        let lost = Ticks((due - steps) * Ticks::STEP.0);
        self.spare -= due * Ticks::STEP.0;
        self.steps += steps;
        Due { steps, part: self.spare as f64 / Ticks::STEP.0 as f64, lost }
    }

    /// Steps so far.
    pub fn steps(&self) -> u64 {
        self.steps
    }

    /// The moment that the picture is for.
    pub fn now(&self) -> Ticks {
        Ticks(self.steps * Ticks::STEP.0 + self.spare)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_of_any_length_add_up_to_sixty_steps_a_second() {
        for frames in [15, 50, 60, 75, 144, 240] {
            let mut clock = Clock::default();
            let frame = Ticks(Ticks::PER_SECOND / frames);
            let steps: u64 = (0..frames * 10).map(|_| clock.advance(frame).steps).sum();
            assert_eq!(steps, 600, "at {frames} frames a second");
        }
    }

    #[test]
    fn a_long_pause_slows_time_down_instead_of_piling_up_steps() {
        let mut clock = Clock::default();
        let due = clock.advance(Ticks::from_seconds(2.0));
        assert_eq!((due.steps, due.lost), (MOST_STEPS, Ticks((120 - MOST_STEPS) * Ticks::STEP.0)));
        assert_eq!(clock.advance(Ticks::STEP).steps, 1);
    }

    #[test]
    fn a_slow_computer_makes_up_for_fewer_steps_and_loses_the_rest() {
        let mut clock = Clock::default();
        let due = clock.advance_by_at_most(Ticks(Ticks::STEP.0 * 4), 1);
        assert_eq!((due.steps, due.lost), (1, Ticks(Ticks::STEP.0 * 3)));
        // What has been played of that time leads to the same step and the same picture.
        let mut again = Clock::default();
        let length = Ticks(Ticks::STEP.0 * 4);
        assert_eq!(again.advance(due.played(length)), Due { lost: Ticks(0), ..due });
    }

    #[test]
    fn the_part_says_where_a_picture_lies_between_two_steps() {
        let mut clock = Clock::default();
        assert_eq!(clock.advance(Ticks(Ticks::STEP.0 * 5 / 4)).part, 0.25);
        assert_eq!(clock.advance(Ticks(Ticks::STEP.0 / 2)).part, 0.75);
    }
}
