//! Turns what the two channels of somebody do into the places of his bones.

use crate::{
    actions::{Actions, Flags, Part},
    channel::Channel,
};
use glam::{Affine3A, Mat3, Quat, Vec2, Vec3};
use openwarband_assets as assets;
use rustc_hash::FxHashMap;
use smallvec::{SmallVec, smallvec};

/// Which half of the body a bone belongs to. `skeleton_model_set_bone_body_section` of WSE2 sets it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Section {
    /// Only an action that enforces all bones has it for itself.
    #[default]
    None,
    Lower,
    Right,
}

/// The section of each bone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sections(pub Vec<Section>);

impl Sections {
    /// The files do not say it. For people, the lower body is the abdomen and the legs, and the right side
    /// is the arm with the weapon. Horses are all of one piece.
    pub fn of(bones: usize) -> Self {
        let section = |bone| match (bones, bone) {
            (20, 0..=6) => Section::Lower,
            (20, 15..=19) => Section::Right,
            (20, _) => Section::None,
            _ => Section::Lower,
        };
        Self((0..bones).map(section).collect())
    }

    /// Whether an action of the lower channel keeps this bone, whatever the upper one does.
    fn enforced(&self, flags: Flags, bone: usize) -> bool {
        let section = self.0.get(bone).copied().unwrap_or_default();
        flags.has(Flags::ENFORCE_ALL)
            || flags.has(Flags::ENFORCE_RIGHT) && section != Section::None
            || flags.has(Flags::ENFORCE_LOWER) && section == Section::Lower
    }
}

/// Key frames, laid out for being looked up by many people in every step.
#[derive(Clone, Debug)]
struct Keys<T> {
    times: Vec<f32>,
    values: Vec<T>,
    /// For each frame from the first key to the last one, how many keys there are up to it. Empty if they are too far
    /// apart for that.
    before: Vec<u16>,
}

/// Frames between the first and the last key of a clip whose keys are looked up in a list of all frames.
const MOST_FRAMES: i32 = 8192;

impl<T: Copy> Keys<T> {
    fn new(keys: &[(i32, T)]) -> Self {
        let (first, last) =
            (keys.first().map_or(0, |key| key.0), keys.last().map_or(0, |key| key.0));
        let is_short = last.checked_sub(first).is_some_and(|long| (0..MOST_FRAMES).contains(&long))
            // Each of these frames is a number of its own.
            && first > -(1 << 23)
            && last < 1 << 23
            && keys.len() <= usize::from(u16::MAX);
        let before = |frame: i32| keys.partition_point(|key| key.0 <= frame) as u16;
        Self {
            times: keys.iter().map(|key| key.0 as f32).collect(),
            values: keys.iter().map(|key| key.1).collect(),
            before: if is_short { (first..=last).map(before).collect() } else { vec![] },
        }
    }

    /// The keys around a time, and how far it is from the first to the second.
    fn around(&self, time: f32) -> Option<(T, T, f32)> {
        let first = *self.times.first()?;
        let after = match self.before.last() {
            Some(all) if time >= first => {
                let frame = (time - first) as usize;
                usize::from(*self.before.get(frame).unwrap_or(all))
            }
            Some(_) => 0,
            None => self.times.partition_point(|key| *key <= time),
        };
        let at = after.saturating_sub(1);
        match self.times.get(after) {
            Some(&end) if after > 0 => {
                let start = self.times[at];
                Some((self.values[at], self.values[after], (time - start) / (end - start)))
            }
            _ => Some((self.values[at], self.values[at], 0.0)),
        }
    }
}

/// A clip with its keys laid out.
#[derive(Clone, Debug)]
pub(crate) struct Film {
    turns: Vec<Keys<Quat>>,
    shift: Keys<Vec3>,
}

impl Film {
    fn new(clip: &assets::Clip) -> Self {
        let turn = |key: &(i32, [f32; 4])| (key.0, Quat::from_array(key.1).normalize());
        let turns = clip.rotations.iter().map(|keys| keys.iter().map(turn).collect::<Vec<_>>());
        let shift: Vec<_> = clip.translation.iter().map(|key| (key.0, key.1.into())).collect();
        Self { turns: turns.map(|keys| Keys::new(&keys)).collect(), shift: Keys::new(&shift) }
    }

    /// The same as [`assets::Clip::rotation`].
    pub fn turn(&self, bone: usize, time: f32) -> Option<Quat> {
        let (a, b, t) = self.turns.get(bone)?.around(time)?;
        Some(a.slerp(b, t))
    }

    /// The same as [`assets::Clip::shift`].
    pub fn shift(&self, time: f32) -> Vec3 {
        self.shift.around(time).map_or(Vec3::ZERO, |(a, b, t)| a.lerp(b, t))
    }
}

/// The clips that the actions of a module name, by their names in small letters.
#[derive(Clone, Debug, Default)]
pub struct Clips(FxHashMap<String, Film>);

impl Clips {
    /// Those that `find` finds. The answer has the names of the others as well.
    pub fn new(
        actions: &Actions,
        mut find: impl FnMut(&str) -> Option<assets::Clip>,
    ) -> (Self, Vec<String>) {
        let (mut out, mut missing) = (Self::default(), vec![]);
        for part in actions.iter().flat_map(|action| &action.parts) {
            let name = part.clip.to_ascii_lowercase();
            if out.0.contains_key(&name) || missing.contains(&name) {
                continue;
            }
            match find(&part.clip) {
                Some(clip) => _ = out.0.insert(name, Film::new(&clip)),
                None => missing.push(name),
            }
        }
        (out, missing)
    }

    pub(crate) fn get(&self, name: &str) -> Option<&Film> {
        // Nearly all names are in small letters.
        self.0.get(name).or_else(|| self.0.get(&name.to_ascii_lowercase()))
    }
}

/// How the bones are turned in their parents, and where the whole skeleton is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pose {
    pub turns: Vec<Quat>,
    pub shift: Vec3,
    /// How far each channel had come in.
    came: [f32; 2],
}

/// Something for each bone. There is room for those of people and of horses without asking the system for memory.
type Each<T> = SmallVec<[T; 32]>;

/// The bones of people or of horses.
#[derive(Clone, Debug)]
pub struct Skeleton {
    pub sections: Sections,
    /// Bones that turn up and down with the look, and the share of it that each one takes, as long as an
    /// action has `acf_rot_vertical_bow` or `acf_rot_vertical_sword`. That it is the spine and the thorax,
    /// by half each, is inferred.
    pub bends: Vec<(usize, f32)>,
    parents: Vec<Option<usize>>,
    order: Vec<usize>,
    /// Where each bone is in its parent.
    places: Vec<Vec3>,
    rest: Vec<Quat>,
}

impl Skeleton {
    pub fn new(skeleton: &assets::Skeleton) -> Self {
        let bones = &skeleton.bones;
        let turn = |axes: &[f32; 9]| Quat::from_mat3(&Mat3::from_cols_array(axes)).normalize();
        Self {
            sections: Sections::of(bones.len()),
            bends: if bones.len() == 20 { vec![(7, 0.5), (8, 0.5)] } else { vec![] },
            parents: bones.iter().map(|bone| bone.parent).collect(),
            order: skeleton.order().to_vec(),
            places: bones.iter().map(|bone| bone.position.into()).collect(),
            rest: bones.iter().map(|bone| turn(&bone.axes)).collect(),
        }
    }

    pub fn bones(&self) -> usize {
        self.parents.len()
    }

    /// The pose at rest, in which the skins are made.
    pub fn rest(&self) -> Pose {
        Pose { turns: self.rest.clone(), ..Pose::default() }
    }

    /// How a clip turns the bones, and where it puts the whole skeleton.
    fn sample(&self, clips: &Clips, part: &Part, frame: f32) -> (Each<Quat>, Vec3) {
        let mut turns = Each::from_slice(&self.rest);
        let Some(clip) = clips.get(&part.clip) else { return (turns, Vec3::ZERO) };
        for (bone, turn) in turns.iter_mut().enumerate() {
            // A key takes the place of the turn at rest.
            *turn = clip.turn(bone, frame).filter(|turn| turn.is_finite()).unwrap_or(*turn);
        }
        let shift = Some(clip.shift(frame)).filter(|shift| shift.is_finite()).unwrap_or_default();
        (turns, shift)
    }

    /// What both channels make of the body, for somebody who has turned his upper body so many radians to the
    /// left and looks so many upwards. `was` is the
    /// pose before, and takes the new one. As long as one of the channels has not come in completely, its
    /// bones are on their way from there.
    pub fn pose(
        &self,
        actions: &Actions,
        clips: &Clips,
        channels: &[Channel; 2],
        look: Vec2,
        was: &mut Pose,
    ) {
        if was.turns.len() != self.bones() {
            *was = self.rest();
        }
        let running = [0, 1].map(|n| channels[n].running(actions).map(|now| (channels[n], now)));
        let own = [0, 1].map(|n| match &running[n] {
            Some((channel, (_, part))) => self.sample(clips, part, channel.frame(part)),
            None => (Each::new(), Vec3::ZERO),
        });
        // The pose before has a part of the new action in it already. This is how much of the rest comes
        // now, so that in sum it comes in evenly.
        let shares = [0, 1].map(|n| {
            let share = channels[n].share();
            // One that has just begun has nothing in it.
            let came = if share < was.came[n] { 0.0 } else { was.came[n] };
            was.came[n] = share;
            if share >= 1.0 { 1.0 } else { (share - came) / (1.0 - came) }
        });
        // How a bone is turned in the space of the body, in the pose of each channel and in the one that
        // both make together.
        let nowhere: Each<Quat> = smallvec![Quat::IDENTITY; self.bones()];
        let mut world = [nowhere.clone(), nowhere.clone()];
        for (world, (turns, _)) in
            world.iter_mut().zip(&own).filter(|(_, (own, _))| !own.is_empty())
        {
            for &bone in &self.order {
                let above = self.parents[bone].map_or(Quat::IDENTITY, |parent| world[parent]);
                world[bone] = above * turns[bone];
            }
        }
        let leads: Each<_> = (0..self.bones()).map(|bone| self.leads(&running, bone)).collect();
        let mut both = nowhere;
        let mut turned = 0.0;
        for &bone in &self.order {
            let above = self.parents[bone].map_or(Quat::IDENTITY, |parent| both[parent]);
            let Some(which) = leads[bone] else {
                both[bone] = above * was.turns[bone];
                continue;
            };
            // Where the other channel begins, a bone keeps its direction, whatever the one below it does.
            let changes = self.parents[bone].is_some_and(|parent| leads[parent] != leads[bone]);
            let to = match changes {
                true => above.conjugate() * world[which][bone],
                false => own[which].0[bone],
            };
            let bends = self.bends.iter().find(|(bends, _)| *bends == bone);
            let flags = running[which].map_or(Flags::default(), |(_, (action, _))| action.flags);
            let with_look = flags.has(Flags::VERTICAL_BOW) || flags.has(Flags::VERTICAL_SWORD);
            let to = match bends {
                Some((_, share)) if with_look || look.x != 0.0 => {
                    turned += look.x * share;
                    let up = if with_look { look.y * share } else { 0.0 };
                    // Up around the axis that points to the right of what is turned already.
                    let right = Quat::from_rotation_z(turned) * Vec3::X;
                    let more =
                        Quat::from_axis_angle(right, up) * Quat::from_rotation_z(look.x * share);
                    above.conjugate() * more * above * to
                }
                _ => to,
            };
            both[bone] = above * to;
            was.turns[bone] = was.turns[bone].slerp(to, shares[which]).normalize();
        }
        if let Some(which) = self.leads(&running, 0) {
            was.shift = was.shift.lerp(own[which].1, shares[which]);
        }
    }

    /// Which of the channels has a bone: the lower one if it enforces it, even if the other one enforces
    /// all of them. Otherwise the upper one, if it does anything.
    ///
    /// No source says so. It follows from people who fought in the original while their actions, progress and
    /// bones were written down, see `tests/bones.rs`.
    fn leads(
        &self,
        running: &[Option<(Channel, (&crate::Action, &Part))>; 2],
        bone: usize,
    ) -> Option<usize> {
        let enforces = |now: &Option<(Channel, (&crate::Action, &Part))>| {
            now.is_some_and(|(_, (action, _))| self.sections.enforced(action.flags, bone))
        };
        match [&running[0], &running[1]] {
            [Some(_), Some(_)] if enforces(&running[0]) => Some(0),
            [_, Some(_)] => Some(1),
            [Some(_), None] => Some(0),
            [None, None] => None,
        }
    }

    /// Turns a bone where it is, by a turn in the space of the body, and all that hangs from it.
    pub fn turn(&self, places: &mut [Affine3A], bone: usize, turn: Quat) {
        let Some(at) = places.get(bone).map(|place| place.translation) else { return };
        let turns = Affine3A::from_translation(at.into())
            * Affine3A::from_quat(turn)
            * Affine3A::from_translation((-at).into());
        let mut hangs = vec![false; self.bones()];
        for &own in &self.order {
            hangs[own] = own == bone || self.parents[own].is_some_and(|parent| hangs[parent]);
            if hangs[own] {
                places[own] = turns * places[own];
            }
        }
    }

    /// Where every bone is in the space of the body.
    pub fn places(&self, pose: &Pose) -> Vec<Affine3A> {
        let mut out = vec![];
        self.places_into(pose, &mut out);
        out
    }

    /// The same in a list that somebody has already.
    pub fn places_into(&self, pose: &Pose, out: &mut Vec<Affine3A>) {
        out.clear();
        out.resize(self.bones(), Affine3A::IDENTITY);
        for &bone in &self.order {
            let own = Affine3A::from_rotation_translation(pose.turns[bone], self.places[bone]);
            out[bone] = match self.parents[bone] {
                Some(parent) => out[parent] * own,
                None => Affine3A::from_translation(pose.shift) * own,
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn same(keys: &[(i32, [f32; 4])]) {
        let clip = assets::Clip {
            rotations: vec![keys.to_vec()],
            translation: keys.iter().map(|(at, [x, y, z, _])| (*at, [*x, *y, *z])).collect(),
        };
        let film = Film::new(&clip);
        let ends = [f32::NEG_INFINITY, f32::INFINITY, f32::NAN, -1e9, 1e9];
        let near = (-40..4000).map(|n| n as f32 * 0.25 - 10.0);
        let keys =
            keys.iter().flat_map(|(at, _)| [-0.001, 0.0, 0.001].map(|more| *at as f32 + more));
        for time in near.chain(keys).chain(ends) {
            let bits = |turn: Option<Quat>| turn.map(|turn| turn.to_array().map(f32::to_bits));
            assert_eq!(bits(film.turn(0, time)), bits(clip.rotation(0, time)), "at {time}");
            let bits = |shift: Vec3| shift.to_array().map(f32::to_bits);
            assert_eq!(bits(film.shift(time)), bits(clip.shift(time)), "at {time}");
        }
        assert_eq!(film.turn(1, 0.0), None);
    }

    #[test]
    fn keys_that_are_laid_out_say_what_the_clip_says() {
        let key = |at: i32| (at, [at as f32 * 0.01, 0.3, (at as f32 * 0.1).sin(), 1.0]);
        same(&[]);
        same(&[key(7)]);
        same(&[0, 1, 2, 5, 9, 40, 41, 200].map(key));
        same(&[-9, -3, 4].map(key));
        // Two at the same time, and some that are farther apart than any list is long.
        same(&[3, 3, 8].map(key));
        same(&[0, 10, 1_000_000].map(key));
    }
}
