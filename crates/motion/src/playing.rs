//! A state while it plays: which movements, how far into them, and where they carry the figure.

use crate::{
    Figure, Rigid, Whom,
    graph::{At, Graph, Play, State},
    movement::Movement,
    rigid::{between, wrap},
};
use glam::Vec3;
use std::f32::consts::TAU;

/// Metres a second below which a movement stays on the spot.
const GOES: f32 = 0.2;

/// What the game tells along with an event.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Told {
    /// Where a push goes, over the ground.
    pub dx: f32,
    pub dy: f32,
    /// How many metres it pushes.
    pub push: f32,
    /// How many metres higher it lifts a loose body than that is. With none, the push decides it.
    pub lift: f32,
    /// How high above the feet it arrives.
    pub height: f32,
    /// Which blow it is. The same one is only felt once.
    pub blow: Option<u64>,
    /// What this comes from, if that is something else than this blow.
    pub cause: Cause,
}

/// What has set a body loose.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cause {
    /// The number of the blow, as it was told.
    pub blow: Option<u64>,
    /// Who has struck it.
    pub by: Option<Whom>,
}

/// Metres that a push may go. What is thrown farther would leave every place.
const MOST_PUSH: f32 = 1000.0;
const MOST_LIFT: f32 = 1000.0;

impl Told {
    /// The same with nothing in the place of what is no number.
    pub(crate) fn sound(self) -> Self {
        let number = |v: f32| if v.is_finite() { v } else { 0.0 };
        Self {
            dx: number(self.dx),
            dy: number(self.dy),
            push: number(self.push).clamp(-MOST_PUSH, MOST_PUSH),
            lift: number(self.lift).clamp(0.0, MOST_LIFT),
            height: number(self.height),
            blow: self.blow,
            cause: Cause { blow: self.cause.blow.or(self.blow), ..self.cause },
        }
    }

    /// The direction over the ground, if there is one.
    pub fn way(&self) -> Option<Vec3> {
        Vec3::new(self.dx, self.dy, 0.0).try_normalize()
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Playing {
    pub state: usize,
    /// Seconds since it began, at the pace of the state.
    pub time: f32,
    /// Rounds that a walk has gone. A whole one starts when the right foot comes down.
    pub rounds: f32,
    /// How long the steps of a walk are, compared with those of the movement.
    pub stride: f32,
    /// How fast that changes.
    pub striding: f32,
    /// Whether the body lay on its front when the state began.
    pub on_front: bool,
    pub told: Told,
    /// Counts the states that a person has begun, so that a blow can be told from the next one.
    pub number: u64,
}

/// One movement of a mix and the moment it is at.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Part {
    pub movement: usize,
    pub weight: f32,
    pub time: f32,
}

/// What a walk does in one round.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Round {
    /// Seconds, and the way seen from the figure.
    pub length: f32,
    pub way: Vec3,
}

impl Round {
    pub fn speed(&self) -> f32 {
        self.way.length() / self.length
    }
}

impl Playing {
    pub fn new(state: usize, told: Told, on_front: bool, number: u64) -> Self {
        Self { state, time: 0.0, rounds: 0.0, stride: 1.0, striding: 0.0, on_front, told, number }
    }

    /// The movements that are played, and how much of each. Together they are 1.
    fn weights(&self, play: &Play, takes: &[f32]) -> [(usize, f32); 2] {
        let mix = |a: usize, b: usize, share: f32| [(a, 1.0 - share), (b, share)];
        match play {
            Play::Nothing => [(usize::MAX, 0.0); 2],
            Play::One(one) => mix(*one, *one, 0.0),
            Play::Lying { front, back } => {
                let one = if self.on_front { *front } else { *back };
                mix(one, one, 0.0)
            }
            Play::Along { take, points } => {
                let x = takes[*take];
                let next = points.partition_point(|(at, _)| *at <= x);
                match (next.checked_sub(1).map(|n| points[n]), points.get(next)) {
                    (Some(a), Some(b)) => mix(a.1, b.1, (x - a.0) / (b.0 - a.0)),
                    (Some(a), None) => mix(a.1, a.1, 0.0),
                    (None, Some(b)) => mix(b.1, b.1, 0.0),
                    (None, None) => [(usize::MAX, 0.0); 2],
                }
            }
            Play::Around { take, points } => {
                let x = wrap(takes[*take]);
                let next = points.partition_point(|(at, _)| *at <= x);
                let (a, b) =
                    (points[(next + points.len() - 1) % points.len()], points[next % points.len()]);
                let (gone, whole) = ((x - a.0).rem_euclid(TAU), (b.0 - a.0).rem_euclid(TAU));
                mix(a.1, b.1, if whole > 0.0 { gone / whole } else { 0.0 })
            }
        }
    }

    /// The movements with a share, at the moment that lies `ahead` seconds from now.
    pub fn parts(&self, graph: &Graph, figure: &Figure, takes: &[f32], ahead: f32) -> Vec<Part> {
        let state = &graph.states[self.state];
        let used = self.used(&state.play, takes);
        let walks = self.walks(state, &used, figure);
        self.timed(&used, walks, state.rate.at(takes), figure, ahead)
    }

    /// The same for something that is no state, at its own pace.
    pub fn parts_of(&self, play: &Play, figure: &Figure, takes: &[f32]) -> Vec<Part> {
        self.timed(&self.used(play, takes), false, 1.0, figure, 0.0)
    }

    /// How many seconds that lasts.
    pub fn length_of(&self, play: &Play, figure: &Figure, takes: &[f32]) -> f32 {
        let used = self.used(play, takes);
        let total: f32 = used.iter().map(|(_, weight)| weight).sum();
        let sum: f32 = used.iter().map(|(n, weight)| figure.movements[*n].length * weight).sum();
        if total > 0.0 { sum / total } else { 0.0 }
    }

    fn used(&self, play: &Play, takes: &[f32]) -> Vec<(usize, f32)> {
        let weights = self.weights(play, takes);
        weights.into_iter().filter(|(_, weight)| *weight > 1e-4).collect()
    }

    fn timed(
        &self,
        used: &[(usize, f32)],
        walks: bool,
        rate: f32,
        figure: &Figure,
        ahead: f32,
    ) -> Vec<Part> {
        let total: f32 = used.iter().map(|(_, weight)| weight).sum();
        let of = |n: usize| &figure.movements[n];
        let once = used.iter().all(|(n, _)| !of(*n).loops);
        let length: f32 = used.iter().map(|(n, w)| of(*n).length * w / total).sum();
        let time = self.time + ahead * rate;
        let part = |&(movement, weight): &(usize, f32)| Part {
            movement,
            weight: weight / total,
            time: if walks {
                of(movement).beat(self.rounds + ahead / length)
            } else if once && length > 0.0 {
                // Movements that end do so together.
                time / length * of(movement).length
            } else {
                time
            },
        };
        used.iter().map(part).collect()
    }

    fn walks(&self, state: &State, used: &[(usize, f32)], figure: &Figure) -> bool {
        let goes = |n: usize| {
            let movement = &figure.movements[n];
            movement.loops && movement.length > 0.0 && movement.speed > GOES
        };
        !used.is_empty() && (state.in_step || used.len() == 1) && used.iter().all(|(n, _)| goes(*n))
    }

    /// How long and how far one round is, if the state walks.
    pub fn round(&self, graph: &Graph, figure: &Figure, takes: &[f32]) -> Option<Round> {
        let state = &graph.states[self.state];
        let weights = self.weights(&state.play, takes);
        let used: Vec<_> = weights.into_iter().filter(|(_, weight)| *weight > 1e-4).collect();
        if !self.walks(state, &used, figure) {
            return None;
        }
        let mut round = Round { length: 0.0, way: Vec3::ZERO };
        for (n, weight) in used {
            round.length += figure.movements[n].length * weight;
            round.way += figure.movements[n].whole.at * weight;
        }
        (round.way.length() > 1e-3).then_some(round)
    }

    /// Seconds until the state has played once. A state that goes on for ever has none.
    pub fn length(&self, graph: &Graph, figure: &Figure, takes: &[f32]) -> Option<f32> {
        let parts = self.parts(graph, figure, takes, 0.0);
        let of = |part: &Part| &figure.movements[part.movement];
        if parts.is_empty() || parts.iter().any(|part| of(part).loops) {
            return None;
        }
        Some(parts.iter().map(|part| of(part).length * part.weight).sum())
    }

    /// Whether a blow counts at this moment.
    pub fn counts(&self, graph: &Graph, figure: &Figure, takes: &[f32]) -> bool {
        let parts = || self.parts(graph, figure, takes, 0.0);
        match &graph.states[self.state].at {
            None => false,
            Some(At::Times(times)) => times.iter().any(|[a, b]| (*a..=*b).contains(&self.time)),
            Some(At::File) => parts().iter().any(|part| {
                let movement = &figure.movements[part.movement];
                let time = movement.moment(part.time);
                part.weight >= 0.5 && movement.at.iter().any(|[a, b]| (*a..=*b).contains(&time))
            }),
        }
    }
}

/// Every bone relative to its parent for a mix of movements, without the way they go.
pub(crate) fn pose(figure: &Figure, parts: &[Part], out: &mut Vec<Rigid>, spare: &mut Vec<Rigid>) {
    let Some(first) = parts.first() else {
        out.clear();
        out.extend(figure.bones.iter().map(|bone| bone.rest));
        return;
    };
    figure.movements[first.movement].sample(figure, first.time, out);
    let mut total = first.weight;
    for part in &parts[1..] {
        figure.movements[part.movement].sample(figure, part.time, spare);
        total += part.weight;
        let share = part.weight / total;
        for (a, b) in out.iter_mut().zip(spare.iter()) {
            a.turn = between(a.turn, b.turn, share);
            a.at = a.at.lerp(b.at, share);
        }
    }
}

/// The way from one moment of a mix to another, seen from where the first one is.
pub(crate) fn way(figure: &Figure, from: &[Part], to: &[Part]) -> Rigid {
    let (mut at, mut yaw) = (Vec3::ZERO, 0.0);
    for (a, b) in from.iter().zip(to) {
        let movement: &Movement = &figure.movements[a.movement];
        let step = movement.way(figure, a.time).inverse() * movement.way(figure, b.time);
        at += step.at * a.weight;
        yaw += step.yaw() * a.weight;
    }
    Rigid::standing(at, yaw)
}
