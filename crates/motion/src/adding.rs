//! Small movements on top of what a figure does: a jolt, a recoil, breath.
//!
//! They come last, when the feet have their places, and move only bones above the hips. So what they do
//! changes neither the way that somebody goes nor what the next movement starts from.

use crate::{
    Figure, Rigid, STEP,
    footing::smooth,
    graph::{Added, Graph},
    playing::{Playing, Told, pose},
    rigid::turn_of,
};
use glam::{Quat, Vec3};

/// Additions of one person at the same time.
const MOST: usize = 32;
/// Seconds in which a movement that is added comes and goes.
const COMES: f32 = 0.06;
/// The highest that `s (1 - s)³ (1 + 3 s)` gets between 0 and 1: a bend starts at full speed and ends at
/// rest.
const PEAK: f32 = 0.197;

#[derive(Clone, Copy, Debug)]
struct One {
    /// Which of the graph's additions.
    add: usize,
    told: Told,
    since: f32,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Adding {
    all: Vec<One>,
    /// Seconds for which those have gone on that go on all the time.
    clock: f32,
}

/// How a bone is turned and shifted.
#[derive(Clone, Copy)]
struct Moved {
    /// In the world, as an axis times an angle.
    bend: Vec3,
    /// Beside its parent.
    turn: Quat,
    at: Vec3,
}

const STILL: Moved = Moved { bend: Vec3::ZERO, turn: Quat::IDENTITY, at: Vec3::ZERO };

impl Adding {
    pub fn begin(&mut self, add: usize, told: Told) {
        if self.all.len() < MOST {
            self.all.push(One { add, told, since: 0.0 });
        }
    }

    /// Forgets those that have begun, for a body that has come loose.
    pub fn clear(&mut self) {
        self.all.clear();
    }

    /// Goes over to another version of the graph.
    pub fn follow(&mut self, old: &Graph, new: &Graph) {
        self.all.retain_mut(|one| {
            let add = new.adds.iter().position(|add| add.name == old.adds[one.add].name);
            one.add = add.unwrap_or(0);
            add.is_some()
        });
    }

    /// Goes on by a step, and moves the bones in the world. Gives where they were without that, if there
    /// is anything to add. `root` is where the figure stands.
    pub fn apply(
        &mut self,
        graph: &Graph,
        figure: &Figure,
        takes: &[f32],
        root: Rigid,
        world: &mut [Rigid],
    ) -> Option<Vec<Rigid>> {
        self.clock += STEP;
        self.all.iter_mut().for_each(|one| one.since += STEP);
        let lasts = |one: &One| match (&graph.adds[one.add].what, graph.adds[one.add].over) {
            (_, Some(over)) => over,
            (Added::Play { play, .. }, None) => playing(one.since).length_of(play, figure, takes),
            (Added::Bend { .. }, None) => 0.0,
        };
        self.all.retain(|one| one.since < lasts(one));
        if self.all.is_empty() && !graph.adds.iter().any(|add| add.always) {
            return None;
        }
        let mut moved = vec![STILL; figure.bones.len()];
        for (n, add) in graph.adds.iter().enumerate() {
            let share = add.share.at(takes);
            let mine = || self.all.iter().filter(|one| one.add == n);
            match &add.what {
                Added::Bend { bones, most } => {
                    let mut whole = Vec3::ZERO;
                    for one in mine() {
                        let over = lasts(one);
                        let s = one.since / over;
                        let now = s * (1.0 - s).powi(3) * (1.0 + 3.0 * s) / PEAK;
                        // An event without a direction bends him back, and one without a push counts as a metre.
                        let way = one.told.way().unwrap_or(root.turn * Vec3::NEG_Y);
                        let push = if one.told.push > 0.0 { one.told.push } else { 1.0 };
                        whole += Vec3::Z.cross(way) * (push * now * share);
                    }
                    for (bone, bend) in bones {
                        // The closer it gets to the most, the less another one adds.
                        let far = whole.length() * bend;
                        let far = if *most > 0.0 { most * (far / most).tanh() } else { 0.0 };
                        moved[*bone].bend += whole.normalize_or_zero() * far;
                    }
                }
                Added::Play { play, moves } => {
                    let mut parts: Vec<(f32, f32)> = mine()
                        .map(|one| {
                            let left = lasts(one) - one.since;
                            (one.since, smooth(one.since / COMES) * smooth(left / COMES))
                        })
                        .collect();
                    if add.always {
                        parts.push((self.clock, 1.0));
                    }
                    // Several at once are no more than one.
                    let whole = parts.iter().map(|(_, weight)| weight).sum::<f32>().max(1.0);
                    for (time, weight) in parts {
                        let share = share * weight / whole;
                        if share <= 0.0 {
                            continue;
                        }
                        let (mut now, mut first, mut spare) = (vec![], vec![], vec![]);
                        let [then, start] =
                            [time, 0.0].map(|t| playing(t).parts_of(play, figure, takes));
                        pose(figure, &then, &mut now, &mut spare);
                        pose(figure, &start, &mut first, &mut spare);
                        for bone in (0..moves.len()).filter(|bone| moves[*bone]) {
                            let turn = now[bone].turn * first[bone].turn.conjugate();
                            let of = &mut moved[bone];
                            of.turn = Quat::IDENTITY.slerp(turn, share) * of.turn;
                            of.at += (now[bone].at - first[bone].at) * share;
                        }
                    }
                }
            }
        }
        let was = world.to_vec();
        for (n, bone) in figure.bones.iter().enumerate() {
            let Some(parent) = bone.parent else { continue };
            let Moved { bend, turn, at } = moved[n];
            let still = bend == Vec3::ZERO && turn == Quat::IDENTITY && at == Vec3::ZERO;
            if still && world[parent] == was[parent] {
                continue;
            }
            let own = was[parent].inverse() * was[n];
            let place = world[parent].point(own.at + at);
            let turned = turn_of(bend) * (world[parent].turn * turn * own.turn);
            world[n] = Rigid::new(turned.normalize(), place);
        }
        Some(was)
    }
}

/// Something that is played for a while, for its movements only.
fn playing(time: f32) -> Playing {
    Playing { time, ..Playing::new(0, Told::default(), false, 0) }
}
