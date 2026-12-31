//! Where everybody was a little while ago. A server shows each player the others as they were, and finds out
//! whom his weapon meets by what he has seen.

use crate::{
    Channel, Figure, Mission,
    agents::{AgentId, Frame},
};
use glam::Affine3A;
use std::collections::{BTreeMap, VecDeque};

/// Seconds that can be looked back at most.
const LONGEST: f32 = 1.0;

/// Somebody at one moment, as far as weapons have to do with it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Was {
    frame: Frame,
    channels: [Channel; 2],
    twist: f32,
    /// How far up he looked.
    up: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Past {
    keeps: f32,
    /// The newest one last.
    moments: VecDeque<(f64, Vec<Was>)>,
    /// How many seconds late somebody sees the others.
    late: BTreeMap<AgentId, f32>,
}

impl Mission {
    /// Remembers from here on where everybody was for so many seconds. 0 forgets it all.
    pub fn keep_past(&mut self, seconds: f32) {
        self.past.keeps = if seconds.is_finite() { seconds.clamp(0.0, LONGEST) } else { 0.0 };
        if self.past.keeps == 0.0 {
            self.past = Past::default();
        }
    }

    /// Says how late somebody sees the others, in seconds. His strikes and what he shoots meet them where he saw
    /// them, as far back as [`Self::keep_past`] goes.
    pub fn sees_late(&mut self, id: AgentId, seconds: f32) {
        if seconds > 0.0 && id < self.agents.len() {
            self.past.late.insert(id, seconds.min(LONGEST));
        } else {
            self.past.late.remove(&id);
        }
    }

    pub(crate) fn remember(&mut self) {
        if self.past.keeps == 0.0 {
            return;
        }
        let agents = &self.agents;
        let was = |id: AgentId| Was {
            frame: agents.frame(id),
            channels: agents.doing[id].channels,
            twist: agents.doing[id].twist,
            up: agents.bodies[id].look.y,
        };
        let now = (0..agents.len()).map(was).collect();
        self.past.moments.push_back((self.time, now));
        let first = self.time - f64::from(self.past.keeps);
        while self.past.moments.front().is_some_and(|(time, _)| *time < first) {
            self.past.moments.pop_front();
        }
    }

    /// Whether anybody sees the others late.
    pub(crate) fn has_late(&self) -> bool {
        !self.past.late.is_empty() && !self.past.moments.is_empty()
    }

    /// How somebody was when the other one saw him who is about to meet him. None if that is now.
    fn was(&self, by: AgentId, id: AgentId) -> Option<&Was> {
        let late = self.past.late.get(&by).filter(|_| self.agents.carrier(by) != id)?;
        let seen = self.time - f64::from(*late);
        let moments = &self.past.moments;
        let after = moments.partition_point(|(time, _)| *time < seen);
        let nearest = [after.checked_sub(1), Some(after)].into_iter().flatten();
        let nearest = nearest.filter_map(|n| moments.get(n));
        let off = |(time, _): &(f64, Vec<Was>)| (time - seen).abs();
        nearest.min_by(|a, b| off(a).total_cmp(&off(b)))?.1.get(id)
    }

    /// Where somebody is for the one who is about to meet him.
    pub(crate) fn seen(&self, by: AgentId, id: AgentId) -> Frame {
        self.was(by, id).map_or_else(|| self.agents.frame(id), |was| was.frame)
    }

    /// The bones of somebody for the one who is about to meet him.
    pub(crate) fn bones_seen(&self, figure: &Figure, by: AgentId, id: AgentId) -> Vec<Affine3A> {
        match self.was(by, id) {
            Some(was) => {
                let frame = Frame { axes: was.frame.axes * self.size(id), at: was.frame.at };
                self.bones_of(figure, &was.channels, was.twist, was.up, &frame)
            }
            None => self.bones(figure, id),
        }
    }
}
