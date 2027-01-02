//! What half of a body is doing: which action, how far it is, and what comes after it.

use crate::actions::{Action, Actions, Master, Part, PartFlags};
use openwarband_table::{Origin, Parameter, say};

/// Those of this part of the engine.
pub static PARAMETERS: [Parameter; 1] = [Parameter::number(
    "action.blend",
    0.1,
    [0.0, 1.0],
    Origin::Program,
    || {
        say!(
            "The seconds that each step of `arf_blend_in_` takes, at the usual speed. A new action is mixed with the pose before it for that long.",
            "`arf_blend_in_` 每一级是多少秒，按平常的速度算。新动作和换之前的姿势混合这么久。"
        )
    },
)];

/// Steps of `arf_blend_in_` for an action that does not say any, and seconds that come to all of them.
const NOT_SAID: f32 = 15.0;
const AT_LEAST: f32 = 0.01;

/// What somebody holds, as far as it decides which part of an action he runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Held {
    pub two_handed_blade: bool,
    pub lance: bool,
}

/// How to begin an action.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Start {
    pub held: Held,
    /// Decides between parts that are equally good, and is the same for one person all the time.
    pub choice: u32,
    /// How many times as fast as the list says. For attacks and defences it comes from the weapon.
    pub speed: f32,
    /// [`PARAMETERS`] `action.blend`.
    pub blend: f32,
    /// Whatever its priority is. That is how scripts do it.
    pub forced: bool,
}

impl Default for Start {
    fn default() -> Self {
        Self {
            held: Held::default(),
            choice: 0,
            speed: 1.0,
            blend: PARAMETERS[0].start as f32,
            forced: false,
        }
    }
}

/// How far the legs of somebody are in their round, and that of those who stand: shares from 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Paces {
    /// It runs backwards when he goes backwards. Movements for that way have `arf_use_inv_walk_progress`.
    pub walk: f32,
    pub stand: f32,
    /// Seconds that a round of the legs takes at his speed, if he goes.
    pub period: Option<f32>,
}

/// What has come about in a step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Happens {
    /// What was being done then. If that has ended, the channel has something else by now.
    pub action: Option<u16>,
    /// Which of its up to four moments with a sound have come: a bit for each, the first one lowest. The two feet
    /// of a man have the first two.
    pub moments: u8,
    /// A foot has come down.
    pub steps: bool,
    /// A sound of its own is due.
    pub sounds: bool,
    /// It has run to its end. If it has no next one, the channel is empty now.
    pub ends: bool,
}

/// One of the two of a person.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Channel {
    action: Option<u16>,
    part: u8,
    /// Whether it is at its end and stays there.
    stays: bool,
    /// From 0 to 1.
    pub progress: f32,
    /// Seconds from 0 to 1.
    pub duration: f32,
    /// Seconds since it has begun.
    pub time: f32,
    /// Seconds for which it is mixed with what was there before.
    blend: f32,
    /// The movement that is seen in its place, and which part of it.
    shows: Option<(u16, u8)>,
}

/// The end of an action, see [`Channel::rests`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rest {
    action: Option<u16>,
    part: u8,
    shows: Option<(u16, u8)>,
}

impl Channel {
    pub fn action(&self) -> Option<u16> {
        self.action
    }

    pub fn part(&self) -> usize {
        usize::from(self.part)
    }

    /// The part of the action that runs.
    pub fn running<'a>(&self, actions: &'a Actions) -> Option<(&'a Action, &'a Part)> {
        let (action, part) = self.shows.unwrap_or((self.action?, self.part));
        let action = actions.get(action)?;
        Some((action, action.parts.get(usize::from(part))?))
    }

    /// Shows another movement instead, at the speed that this one has. What comes of it stays the same.
    pub(crate) fn show(&mut self, actions: &Actions, number: u16, choice: u32) {
        if self.shows.is_some() || self.action.is_none() {
            return;
        }
        let Some((_, before)) = self.running(actions) else { return };
        let Some(action) = actions.get(number).filter(|action| !action.parts.is_empty()) else {
            return;
        };
        let part = choose(&action.parts, Held::default(), choice);
        self.duration *= action.parts[part].seconds.max(1e-3) / before.seconds.max(1e-3);
        self.shows = Some((number, part as u8));
    }

    /// How much of the pose is its own by now, and not that from before: from 0 to 1.
    pub fn share(&self) -> f32 {
        if self.time < self.blend { self.time / self.blend } else { 1.0 }
    }

    /// What is seen of an action that has come to its end and stays there, or of none. Nothing as long as anything moves.
    pub fn rests(&self) -> Option<Rest> {
        let is_still = self.action.is_none() || self.stays && self.share() >= 1.0;
        is_still.then_some(Rest { action: self.action, part: self.part, shows: self.shows })
    }

    /// The same, as if it had come in completely.
    pub(crate) fn settled(self) -> Self {
        Self { blend: 0.0, ..self }
    }

    /// Whether somebody who wants to do this may begin with it now.
    fn gives_way(&self, actions: &Actions, number: u16, to: &Action, forced: bool) -> bool {
        let Some(from) = self.action.and_then(|own| actions.get(own)) else { return true };
        if self.action == Some(number) {
            return to.master.has(Master::RESTART) || forced && self.stays;
        }
        // What neither runs once nor stays goes on for as long as he wants nothing else.
        let busy = from.master.has(Master::PLAY) || from.master.has(Master::KEEP);
        forced || !busy || to.master.priority() >= from.master.priority()
    }

    /// Begins with an action, unless a more important one runs. True if he does it from now on and has
    /// not done it before.
    pub fn start(&mut self, actions: &Actions, number: u16, start: &Start) -> bool {
        let Some(action) = actions.get(number) else { return false };
        if action.parts.is_empty() || !self.gives_way(actions, number, action, start.forced) {
            return false;
        }
        let part = choose(&action.parts, start.held, start.choice);
        let runs = &action.parts[part];
        // The number is one more than the name of the flag says.
        let steps = runs.flags.blend().checked_sub(1).map_or(NOT_SAID, |steps| steps as f32);
        let blend = steps * start.blend / start.speed.max(1e-3) + AT_LEAST;
        *self = Self {
            action: Some(number),
            part: part as u8,
            stays: false,
            progress: 0.0,
            duration: runs.seconds / start.speed.max(1e-3),
            time: 0.0,
            blend: if action.master.has(Master::START_INSTANTLY) { 0.0 } else { blend },
            shows: None,
        };
        true
    }

    /// Whether it would begin with an action that is not forced on it.
    pub(crate) fn would_start(&self, actions: &Actions, number: Option<u16>) -> bool {
        let action = number.and_then(|number| Some((number, actions.get(number)?)));
        action.is_some_and(|(number, action)| {
            !action.parts.is_empty() && self.gives_way(actions, number, action, false)
        })
    }

    /// Leaves it empty.
    pub fn stop(&mut self) {
        *self = Self::default();
    }

    /// Goes on by some seconds.
    pub fn advance(&mut self, actions: &Actions, paces: &Paces, seconds: f32) -> Happens {
        let mut happens = Happens { action: self.action, ..Happens::default() };
        let own = self.action.and_then(|own| actions.get(own));
        let Some((action, (_, part))) = own.zip(self.running(actions)) else {
            self.stop();
            return happens;
        };
        self.time += seconds;
        if self.stays {
            return happens;
        }
        let before = self.progress;
        let follows = follows(part, paces);
        self.progress = follows.unwrap_or_else(|| {
            let own = paces.period.filter(|_| action.master.has(Master::USE_CYCLE_PERIOD));
            before + seconds / own.unwrap_or(self.duration).max(1e-3)
        });
        let reached = |moment: &f32| {
            let moment = *moment;
            // A moment at 0 is none.
            moment > 0.0
                && match self.progress >= before {
                    true => before < moment && moment <= self.progress,
                    false => before < moment || moment <= self.progress,
                }
        };
        for (place, moment) in part.sounds.iter().enumerate() {
            happens.moments |= u8::from(reached(moment)) << place;
        }
        if happens.moments != 0 {
            happens.steps = part.flags.has(PartFlags::MAKE_WALK_SOUND);
            happens.sounds = part.flags.has(PartFlags::MAKE_CUSTOM_SOUND);
        }
        if self.progress < 1.0 || follows.is_some() {
            return happens;
        }
        if part.flags.has(PartFlags::CYCLIC) {
            self.progress = self.progress.fract();
            return happens;
        }
        // It has come to its end.
        if action.master.has(Master::CONTINUE_TO_NEXT) {
            happens.ends = true;
            let after = (self.progress - 1.0) * self.duration;
            let next = self.action.and_then(|number| number.checked_add(1));
            self.stop();
            if let Some(next) = next {
                self.begin(actions, next, after);
            }
        } else if action.master.has(Master::KEEP) {
            happens.ends = true;
            (self.progress, self.stays) = (1.0, true);
        } else {
            happens.ends = true;
            self.stop();
        }
        happens
    }

    /// The next one of the list goes on from where the one before it has ended, so nothing is mixed.
    fn begin(&mut self, actions: &Actions, number: u16, after: f32) {
        let start = Start { forced: true, ..Start::default() };
        if self.start(actions, number, &start) {
            (self.time, self.blend) = (after, 0.0);
            self.progress = (after / self.duration.max(1e-3)).min(1.0);
        }
    }

    /// Goes to a place in the action at once: `agent_set_animation_progress`.
    pub fn jump(&mut self, progress: f32) {
        self.progress = progress.clamp(0.0, 1.0);
        self.stays = false;
    }

    /// The frame of the clip that is shown.
    pub fn frame(&self, part: &Part) -> f32 {
        let [first, last] = part.frames.map(|frame| frame as f32);
        first + (last - first) * self.progress
    }
}

/// Where a part is that goes with others, whoever began it and when.
fn follows(part: &Part, paces: &Paces) -> Option<f32> {
    let flags = part.flags;
    let round = if flags.has(PartFlags::USE_WALK_PROGRESS) {
        paces.walk
    } else if flags.has(PartFlags::USE_INV_WALK_PROGRESS) {
        1.0 - paces.walk
    } else if flags.has(PartFlags::USE_STAND_PROGRESS) {
        paces.stand
    } else {
        return None;
    };
    Some((round + part.offset).fract())
}

/// One of those that are made for what he holds.
fn choose(parts: &[Part], held: Held, choice: u32) -> usize {
    let wants = |part: &Part| {
        let [blade, lance] =
            [PartFlags::TWO_HANDED_BLADE, PartFlags::LANCER].map(|flag| part.flags.has(flag));
        blade == held.two_handed_blade && lance == held.lance
    };
    let plain = |part: &Part| {
        !part.flags.has(PartFlags::TWO_HANDED_BLADE) && !part.flags.has(PartFlags::LANCER)
    };
    let pick = |fits: &dyn Fn(&Part) -> bool| {
        let good: Vec<usize> = (0..parts.len()).filter(|n| fits(&parts[*n])).collect();
        good.get(choice as usize % good.len().max(1)).copied()
    };
    pick(&wants).or_else(|| pick(&plain)).unwrap_or(choice as usize % parts.len())
}
