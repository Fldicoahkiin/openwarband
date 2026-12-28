//! Motions, with the curves as they are in the file.

use crate::{Constraint, LossKind, Losses, Model, Pose, names};
use glam::{Quat, Vec3};
use std::collections::HashMap;

/// One motion. Times are in seconds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Clip {
    pub name: String,
    pub start: f32,
    pub end: f32,
    /// Frames per second that the file counts in, if it does.
    pub rate: Option<f32>,
    /// Translations and rotations are changes to the rest pose of whatever model plays the clip,
    /// instead of taking its place.
    pub relative: bool,
    pub tracks: Vec<Track>,
    pub weights: Vec<WeightTrack>,
    /// When constraints are on. The ones that are not listed always are.
    pub switches: Vec<Switch>,
    /// When the model is shown.
    pub shown: Option<Curve<bool>>,
    pub camera: Option<CameraMotion>,
    pub light: Option<LightMotion>,
}

/// The motion of a node of the model that the clip came with.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    pub node: usize,
    pub translation: Option<Vector>,
    pub rotation: Option<Turn>,
    pub scale: Option<Vector>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WeightTrack {
    pub morph: usize,
    pub curve: Curve<f32>,
}

/// Turns the constraints of a goal node on and off.
#[derive(Clone, Debug, PartialEq)]
pub struct Switch {
    pub node: usize,
    pub curve: Curve<bool>,
}

/// A camera that looks at a point from a distance.
#[derive(Clone, Debug, PartialEq)]
pub struct CameraMotion {
    /// The point it looks at, or its place where the distance is 0.
    pub target: Vector,
    /// Applied to a camera that looks along +Y with Z up.
    pub rotation: Turn,
    /// Metres behind the target.
    pub distance: Curve<f32>,
    /// Vertical field of view in radians.
    pub view: Curve<f32>,
    pub perspective: Curve<bool>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LightMotion {
    /// Linear.
    pub color: Curve<Vec3>,
    /// Where the light goes. Not normalised.
    pub direction: Curve<Vec3>,
}

/// A vector over time, whole or with a curve for each axis.
#[derive(Clone, Debug, PartialEq)]
pub enum Vector {
    Whole(Curve<Vec3>),
    Axes([Curve<f32>; 3]),
}

/// A rotation over time.
#[derive(Clone, Debug, PartialEq)]
pub enum Turn {
    Whole(Curve<Quat>),
    Angles(Box<Angles>),
}

/// A rotation given as an angle around each axis.
#[derive(Clone, Debug, PartialEq)]
pub struct Angles {
    /// The axis that turns first, then the second and the third, all in the space of the parent.
    pub order: [usize; 3],
    /// Radians around X, Y and Z.
    pub axes: [Curve<f32>; 3],
    /// Fixed rotations on the parent's side and on the node's own.
    pub outer: Quat,
    pub inner: Quat,
}

/// Values at ascending times. Before the first and after the last, the value stays.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Curve<T> {
    pub times: Vec<f32>,
    pub values: Vec<T>,
    pub shape: Shape<T>,
}

/// How to get from one key to the next.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Shape<T> {
    /// Stay, then jump.
    Step,
    #[default]
    Linear,
    /// Cubic Hermite curves, with the change per second on arriving at each key and on leaving it.
    Hermite { arrive: Vec<T>, leave: Vec<T> },
    /// Linear in space, with a pace of its own towards each key.
    Ease(Vec<Ease>),
    /// Cubic Bézier curves in time and value, or something else for each span.
    Handles(Vec<Handles<T>>),
}

/// The pace of the way to a key: a Bézier curve from (0, 0) to (1, 1) with these two points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ease {
    pub first: [f32; 2],
    pub second: [f32; 2],
}

impl Ease {
    pub const LINEAR: Self = Self { first: [0.25, 0.25], second: [0.75, 0.75] };

    pub fn is_linear(&self) -> bool {
        self.first[0] == self.first[1] && self.second[0] == self.second[1]
    }

    /// The share of the way that is done after this share of the time.
    pub fn at(&self, share: f32) -> f32 {
        if self.is_linear() {
            return share;
        }
        bezier(solve(share, self.first[0], self.second[0]), self.first[1], self.second[1])
    }
}

/// The control points around a key, relative to it, in seconds and in the curve's value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Handles<T> {
    pub before: (f32, T),
    pub after: (f32, T),
    /// The way to the next key.
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Span {
    Step,
    /// Jump at the start, to the next key's value.
    Early,
    Linear,
    Cubic,
}

/// From 0 to 1 on a Bézier curve whose ends are 0 and 1.
fn bezier(t: f32, a: f32, b: f32) -> f32 {
    let s = 1.0 - t;
    t * (3.0 * s * (s * a + t * b) + t * t)
}

/// The parameter where [`bezier`] is `x`. Its control points are clamped to where it only rises.
fn solve(x: f32, a: f32, b: f32) -> f32 {
    let (a, b) = (a.clamp(0.0, 1.0), b.clamp(0.0, 1.0));
    let (mut low, mut high) = (0.0f32, 1.0f32);
    let mut t = x;
    for _ in 0..32 {
        let error = bezier(t, a, b) - x;
        if error.abs() < 1e-7 {
            break;
        }
        if error > 0.0 {
            high = t;
        } else {
            low = t;
        }
        let s = 1.0 - t;
        let slope = 3.0 * (s * s * a + 2.0 * s * t * (b - a) + t * t * (1.0 - b));
        let next = t - error / slope;
        t = if next > low && next < high { next } else { (low + high) * 0.5 };
    }
    t
}

/// Something that a curve can go through.
pub trait Value: Copy {
    /// No change.
    const NONE: Self;

    /// Neither infinite nor undefined.
    fn is_number(self) -> bool;

    fn mix(self, other: Self, share: f32) -> Self;
    /// The sum of the values, each multiplied with its factor.
    fn sum(values: [(Self, f32); 4]) -> Self;
}

impl Value for f32 {
    const NONE: Self = 0.0;

    fn is_number(self) -> bool {
        self.is_finite()
    }

    fn mix(self, other: Self, share: f32) -> Self {
        self + (other - self) * share
    }

    fn sum(values: [(Self, f32); 4]) -> Self {
        values.iter().map(|(v, f)| v * f).sum()
    }
}

impl Value for Vec3 {
    const NONE: Self = Vec3::ZERO;

    fn is_number(self) -> bool {
        self.is_finite()
    }

    fn mix(self, other: Self, share: f32) -> Self {
        self + (other - self) * share
    }

    fn sum(values: [(Self, f32); 4]) -> Self {
        values.iter().map(|(v, f)| *v * *f).sum()
    }
}

/// Mixes along the shorter arc.
impl Value for Quat {
    /// Of a tangent, which is no rotation.
    const NONE: Self = Quat::from_xyzw(0.0, 0.0, 0.0, 0.0);

    fn is_number(self) -> bool {
        self.is_finite()
    }

    fn mix(self, other: Self, share: f32) -> Self {
        self.slerp(other, share)
    }

    fn sum(values: [(Self, f32); 4]) -> Self {
        let sum =
            values.into_iter().fold(glam::Vec4::ZERO, |sum, (q, f)| sum + glam::Vec4::from(q) * f);
        Quat::from_vec4(sum.try_normalize().unwrap_or(glam::Vec4::W))
    }
}

impl Value for bool {
    const NONE: Self = false;

    fn is_number(self) -> bool {
        true
    }

    fn mix(self, _: Self, _: f32) -> Self {
        self
    }

    fn sum(values: [(Self, f32); 4]) -> Self {
        values[0].0
    }
}

impl<T: Value> Curve<T> {
    pub fn constant(value: T) -> Self {
        Self { times: vec![0.0], values: vec![value], shape: Shape::Step }
    }

    /// Nothing if there are no keys.
    pub fn at(&self, time: f32) -> Option<T> {
        let next = self.times.partition_point(|t| *t <= time);
        let last = *self.values.last()?;
        if next == 0 {
            return self.values.first().copied();
        }
        if next >= self.times.len() {
            return Some(last);
        }
        let (a, b) = (next - 1, next);
        let (from, to) = (self.values[a], self.values[b]);
        let length = self.times[b] - self.times[a];
        let share = ((time - self.times[a]) / length).clamp(0.0, 1.0);
        Some(match &self.shape {
            Shape::Step => from,
            Shape::Linear => from.mix(to, share),
            Shape::Ease(ease) => from.mix(to, ease[b].at(share)),
            Shape::Hermite { arrive, leave } => {
                let (t, t2) = (share, share * share);
                let t3 = t2 * t;
                T::sum([
                    (from, 2.0 * t3 - 3.0 * t2 + 1.0),
                    (leave[a], (t3 - 2.0 * t2 + t) * length),
                    (to, 3.0 * t2 - 2.0 * t3),
                    (arrive[b], (t3 - t2) * length),
                ])
            }
            Shape::Handles(handles) => match handles[a].span {
                Span::Step => from,
                Span::Early => to,
                Span::Linear => from.mix(to, share),
                Span::Cubic => {
                    let (out, into) = (handles[a].after, handles[b].before);
                    let t = solve(share, out.0 / length, 1.0 + into.0 / length);
                    let s = 1.0 - t;
                    let [f0, f1, f2, f3] = [s * s * s, 3.0 * s * s * t, 3.0 * s * t * t, t * t * t];
                    T::sum([(from, f0 + f1), (out.1, f1), (into.1, f2), (to, f2 + f3)])
                }
            },
        })
    }

    pub fn map<U>(self, f: impl Fn(T) -> U) -> Curve<U> {
        let all = |values: Vec<T>| values.into_iter().map(&f).collect();
        Curve {
            times: self.times,
            values: all(self.values),
            shape: match self.shape {
                Shape::Step => Shape::Step,
                Shape::Linear => Shape::Linear,
                Shape::Ease(ease) => Shape::Ease(ease),
                Shape::Hermite { arrive, leave } => {
                    Shape::Hermite { arrive: all(arrive), leave: all(leave) }
                }
                Shape::Handles(handles) => Shape::Handles(
                    handles
                        .into_iter()
                        .map(|h| Handles {
                            before: (h.before.0, f(h.before.1)),
                            after: (h.after.0, f(h.after.1)),
                            span: h.span,
                        })
                        .collect(),
                ),
            },
        }
    }
}

impl Vector {
    pub fn at(&self, time: f32) -> Option<Vec3> {
        match self {
            Self::Whole(curve) => curve.at(time),
            Self::Axes([x, y, z]) => Some(Vec3::new(x.at(time)?, y.at(time)?, z.at(time)?)),
        }
    }
}

impl Turn {
    pub fn at(&self, time: f32) -> Option<Quat> {
        match self {
            Self::Whole(curve) => curve.at(time),
            Self::Angles(angles) => angles.at(time),
        }
    }
}

impl Angles {
    pub fn at(&self, time: f32) -> Option<Quat> {
        let mut turn = self.inner;
        for axis in self.order {
            turn = Quat::from_axis_angle(Vec3::AXES[axis], self.axes[axis].at(time)?) * turn;
        }
        Some(self.outer * turn)
    }
}

/// The rotation by angles around fixed axes, the first one first.
pub(crate) fn turn(order: [usize; 3], angles: [f32; 3]) -> Quat {
    order
        .into_iter()
        .fold(Quat::IDENTITY, |q, axis| Quat::from_axis_angle(Vec3::AXES[axis], angles[axis]) * q)
}

/// What [`Clip::bind`] could not match.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Binding {
    pub nodes: usize,
    pub morphs: usize,
    pub losses: Losses,
}

impl Clip {
    /// Changes a pose to what it is at a time. Whatever the clip does not mention stays.
    pub fn apply(&self, model: &Model, time: f32, pose: &mut Pose) {
        for track in &self.tracks {
            let rest = model.nodes[track.node].rest;
            let local = &mut pose.nodes[track.node];
            if let Some(translation) = track.translation.as_ref().and_then(|t| t.at(time)) {
                local.translation =
                    if self.relative { rest.translation + translation } else { translation };
            }
            if let Some(rotation) = track.rotation.as_ref().and_then(|t| t.at(time)) {
                local.rotation = if self.relative { rest.rotation * rotation } else { rotation };
            }
            if let Some(scale) = track.scale.as_ref().and_then(|t| t.at(time)) {
                local.scale = scale;
            }
        }
        for track in &self.weights {
            if let Some(weight) = track.curve.at(time) {
                pose.morphs[track.morph] = weight;
            }
        }
        for switch in &self.switches {
            if let Some(on) = switch.curve.at(time) {
                pose.constrained[switch.node] = on;
            }
        }
        if let Some(shown) = self.shown.as_ref().and_then(|c| c.at(time)) {
            pose.shown = shown;
        }
    }

    /// The clip for another model, matched by the names of nodes and morphs. Names that MMD cut to
    /// 15 bytes match their beginning. As when MMD loads a motion, a node that is fixed to an axis
    /// turns by the same angle around that axis.
    pub fn bind(&self, from: &Model, to: &Model) -> (Self, Binding) {
        let nodes = names::Index::new(to.nodes.iter().map(|n| n.name.as_str()));
        let morphs = names::Index::new(to.morphs.iter().map(|m| m.name.as_str()));
        let mut binding = Binding::default();
        let mut node_of = HashMap::new();
        let mut node = |n: usize, losses: &mut Losses| {
            *node_of.entry(n).or_insert_with(|| {
                let node = &from.nodes[n];
                let found = nodes.find(&node.name).or_else(|| nodes.find(&node.other_name));
                if found.is_none() {
                    losses.add(
                        LossKind::Unread,
                        format_args!("motion of `{}`", node.name),
                        "The model has no node of this name.",
                        "Rename the bone in the model or in the motion.",
                    );
                }
                found
            })
        };
        let mut losses = Losses::default();
        let mut tracks: Vec<Track> = self
            .tracks
            .iter()
            .filter_map(|t| Some(Track { node: node(t.node, &mut losses)?, ..t.clone() }))
            .collect();
        let switches = self
            .switches
            .iter()
            .filter_map(|s| Some(Switch { node: node(s.node, &mut losses)?, ..s.clone() }))
            .collect();
        let mut weights = Vec::new();
        for track in &self.weights {
            let morph = &from.morphs[track.morph];
            match morphs.find(&morph.name).or_else(|| morphs.find(&morph.other_name)) {
                Some(found) => weights.push(WeightTrack { morph: found, ..track.clone() }),
                None => losses.add(
                    LossKind::Unread,
                    format_args!("motion of the morph `{}`", morph.name),
                    "The model has no morph of this name.",
                    "Rename the morph in the model or in the motion.",
                ),
            }
        }
        let mut axes = vec![None; to.nodes.len()];
        for constraint in &to.constraints {
            if let Constraint::Axis { node, axis } = constraint {
                axes[*node] = axis.try_normalize();
            }
        }
        for track in &mut tracks {
            let (Some(axis), Some(Turn::Whole(curve))) = (axes[track.node], &mut track.rotation)
            else {
                continue;
            };
            for q in &mut curve.values {
                let around = axis * q.xyz().length().copysign(q.xyz().dot(axis));
                *q = Quat::from_vec4(around.extend(q.w));
            }
        }
        (binding.nodes, binding.morphs, binding.losses) = (tracks.len(), weights.len(), losses);
        (Self { tracks, switches, weights, ..self.clone() }, binding)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angles_turn_around_the_axes_of_the_parent_in_order() {
        let q = turn([0, 1, 2], [0.3, -0.5, 0.9]);
        assert!(q.abs_diff_eq(Quat::from_euler(glam::EulerRot::ZYX, 0.9, -0.5, 0.3), 1e-6));
    }

    #[test]
    fn a_step_changes_at_its_key() {
        let curve = Curve { times: vec![0.0, 1.0], values: vec![1.0, 2.0], shape: Shape::Step };
        assert_eq!((curve.at(0.999), curve.at(1.0)), (Some(1.0), Some(2.0)));
    }

    #[test]
    fn values_stay_outside_the_keys() {
        let curve = Curve { times: vec![1.0, 2.0], values: vec![3.0, 4.0], shape: Shape::Linear };
        assert_eq!((curve.at(0.0), curve.at(9.0)), (Some(3.0), Some(4.0)));
    }

    #[test]
    fn an_eased_curve_meets_a_bezier_curve() {
        let ease = Ease { first: [0.4, 0.0], second: [0.2, 1.0] };
        for n in 0..=20 {
            let t = n as f32 / 20.0;
            let (x, y) = (bezier(t, 0.4, 0.2), bezier(t, 0.0, 1.0));
            assert!((ease.at(x) - y).abs() < 2e-5, "{t}");
        }
    }

    #[test]
    fn handles_a_third_of_the_way_give_a_hermite_curve() {
        let handles =
            |slope: f32| Handles { before: (-1.0, -slope), after: (1.0, slope), span: Span::Cubic };
        let bezier = Curve {
            times: vec![0.0, 3.0],
            values: vec![1.0, 5.0],
            shape: Shape::Handles(vec![handles(2.0), handles(-1.0)]),
        };
        let hermite = Curve {
            times: vec![0.0, 3.0],
            values: vec![1.0, 5.0],
            shape: Shape::Hermite { arrive: vec![0.0, -1.0], leave: vec![2.0, 0.0] },
        };
        for n in 0..=12 {
            let time = n as f32 * 0.25;
            let (a, b) = (bezier.at(time).unwrap(), hermite.at(time).unwrap());
            assert!((a - b).abs() < 1e-5, "{time}: {a} {b}");
        }
    }
}
