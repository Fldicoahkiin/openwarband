//! Skeletons and their animation.

use crate::{Result, format};
use glam::{Affine3A, Mat3, Quat, Vec3};

#[derive(Clone, Debug, PartialEq)]
pub struct Bone {
    pub name: String,
    pub parent: Option<usize>,
    /// X, Y and Z axis of the bone at rest, in its parent.
    pub axes: [f32; 9],
    pub position: [f32; 3],
}

#[derive(Clone, Debug)]
pub struct Skeleton {
    pub name: String,
    pub bones: Vec<Bone>,
    /// Bone indices, parents first.
    order: Vec<usize>,
    /// Model space to bone space at rest.
    inverse_rest: Vec<Affine3A>,
}

/// Key frames as (time, value), sorted by time.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Clip {
    /// Rotation of every bone in its parent, as x, y, z, w.
    pub rotations: Vec<Vec<(i32, [f32; 4])>>,
    /// Movement of the whole skeleton.
    pub translation: Vec<(i32, [f32; 3])>,
}

/// The keys around a time, and how far it is from the first to the second.
fn around<T: Copy>(keys: &[(i32, T)], time: f32) -> Option<(T, T, f32)> {
    let after = keys.partition_point(|key| key.0 as f32 <= time);
    let (start, first) = *keys.get(after.saturating_sub(1))?;
    match keys.get(after) {
        Some(&(end, second)) if after > 0 => {
            Some((first, second, (time - start as f32) / (end - start) as f32))
        }
        _ => Some((first, first, 0.0)),
    }
}

impl Clip {
    /// How a bone is turned in its parent. None if the clip does not move it.
    pub fn rotation(&self, bone: usize, time: f32) -> Option<Quat> {
        let (a, b, t) = around(self.rotations.get(bone)?, time)?;
        let (a, b) = (Quat::from_array(a).normalize(), Quat::from_array(b).normalize());
        Some(a.slerp(b, t))
    }

    /// Where the whole skeleton is.
    pub fn shift(&self, time: f32) -> Vec3 {
        let keys = around(&self.translation, time);
        keys.map_or(Vec3::ZERO, |(a, b, t)| Vec3::from(a).lerp(b.into(), t))
    }
}

impl Skeleton {
    pub fn new(name: String, bones: Vec<Bone>) -> Result<Self> {
        let mut order: Vec<usize> = vec![];
        let mut placed = vec![false; bones.len()];
        while order.len() < bones.len() {
            let before = order.len();
            for (i, bone) in bones.iter().enumerate() {
                let ready = bone.parent.is_none_or(|p| placed.get(p) == Some(&true));
                if !placed[i] && ready {
                    placed[i] = true;
                    order.push(i);
                }
            }
            if order.len() == before {
                return format(format!("bones of {name} have no root"));
            }
        }
        let mut skeleton = Self { name, bones, order, inverse_rest: vec![] };
        skeleton.inverse_rest = skeleton.pose(None, 0.0).iter().map(Affine3A::inverse).collect();
        Ok(skeleton)
    }

    /// Bones by their numbers, each one after its parent.
    pub fn order(&self) -> &[usize] {
        &self.order
    }

    pub fn bone(&self, name: &str) -> Option<usize> {
        self.bones.iter().position(|bone| bone.name.eq_ignore_ascii_case(name))
    }

    /// Bone space to model space for every bone, at rest or in a clip.
    pub fn pose(&self, clip: Option<&Clip>, time: f32) -> Vec<Affine3A> {
        let shift = clip.map_or(Vec3::ZERO, |clip| clip.shift(time));
        let mut world = vec![Affine3A::IDENTITY; self.bones.len()];
        for &i in &self.order {
            let bone = &self.bones[i];
            let position = Vec3::from(bone.position);
            // A key replaces the rotation at rest and keeps the position.
            let local = match clip.and_then(|clip| clip.rotation(i, time)) {
                Some(rotation) => Affine3A::from_rotation_translation(rotation, position),
                None => {
                    Affine3A::from_mat3_translation(Mat3::from_cols_array(&bone.axes), position)
                }
            };
            world[i] = match bone.parent {
                Some(parent) => world[parent] * local,
                None => Affine3A::from_translation(shift) * local,
            };
        }
        world
    }

    /// Joint matrices for a pose: model space at rest to model space in the pose.
    pub fn joints(&self, pose: &[Affine3A]) -> impl Iterator<Item = Affine3A> {
        pose.iter().zip(&self.inverse_rest).map(|(world, inverse)| *world * *inverse)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_outside_the_keys_hold_the_nearest() {
        let keys = [(10, 1), (20, 2)];
        assert_eq!(around(&keys, 5.0), Some((1, 1, 0.0)));
        assert_eq!(around(&keys, 15.0), Some((1, 2, 0.5)));
        assert_eq!(around(&keys, 25.0), Some((2, 2, 0.0)));
        assert_eq!(around::<i32>(&[], 0.0), None);
    }

    #[test]
    fn bones_that_only_have_each_other_as_parents_are_an_error() {
        let bone = |parent| Bone {
            name: String::new(),
            parent: Some(parent),
            axes: Mat3::IDENTITY.to_cols_array(),
            position: [0.0; 3],
        };
        assert!(Skeleton::new("loop".into(), vec![bone(1), bone(0)]).is_err());
        assert!(Skeleton::new("outside".into(), vec![bone(7)]).is_err());
    }
}
