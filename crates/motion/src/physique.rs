//! What a figure is made of when physics takes it over: a few solid parts and the joints between
//! them, worked out from its mesh and its movements.

use crate::{
    Figure, Rigid,
    figure::{plain, side},
    rigid::{spin_of, turn_of, wrap},
};
use glam::{Mat3, Quat, Vec3};

/// Kilograms of a figure that is 1.8 m high. Others weigh as their volume says.
pub(crate) const MASS: f32 = 85.0;
/// Kilograms that a part of such a figure has at least, so that no joint has to hold something that is
/// thousands of times as heavy as what it hangs on.
const LEAST_MASS: f32 = 0.05;
/// Radians that a joint bends beyond what the movements show, and the least that it gives way.
const MARGIN: f32 = 0.15;
const LEAST_BEND: f32 = 0.1;
const MOST_BEND: f32 = 2.8;
/// Solid parts of one figure, looks at its movements, and vertices that are looked at for a part.
const MOST_PARTS: usize = 64;
const MOST_LOOKS: usize = 2000;
const MOST_LOOKED: usize = 4_000_000;
const MOST_POINTS: usize = 4000;

/// Metres that a limb of such a figure has at least. A shorter one is a stump, and lies where its
/// vertices are.
const SHORT: f32 = 0.05;
/// Metres from the middle of the figure up to which vertices count.
const FARTHEST: f32 = 1e4;

/// A solid part: a ball that is drawn out into a capsule.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub bone: usize,
    pub parent: Option<usize>,
    /// Whether it is no part of the body, but sticks out far from it, as a weapon does.
    pub sticks_out: bool,
    /// The ends of the line in the middle of the capsule. Seen from the part, whose place is halfway
    /// between them and whose turn is none while the figure is in the pose of its file.
    pub ends: [Vec3; 2],
    pub radius: f32,
    /// Kilograms.
    pub mass: f32,
    /// The bone, seen from the part.
    pub offset: Rigid,
    /// How far the joint with the parent bends.
    pub joint: Joint,
}

/// The turns of a part against its parent that a joint allows. A limb swings away from a direction in
/// the middle of all that it can take, more to some sides than to others, and twists about itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Joint {
    /// The turn in the middle, seen from the parent.
    pub middle: Quat,
    /// Along the limb, and two directions across it. Seen from the part.
    pub axes: [Vec3; 3],
    /// The middle of the swing about the second and the third axis, and how far it goes to each side.
    pub swing: [f32; 2],
    pub reach: [f32; 2],
    /// From where to where it twists about the first axis.
    pub twist: [f32; 2],
}

impl Joint {
    fn new(along: Vec3) -> Self {
        let along = along.normalize_or(Vec3::Z);
        let across = along.any_orthonormal_vector();
        Self {
            middle: Quat::IDENTITY,
            axes: [along, across, along.cross(across)],
            swing: [0.0; 2],
            reach: [LEAST_BEND; 2],
            twist: [-LEAST_BEND, LEAST_BEND],
        }
    }

    /// The swing about the two axes across the limb, and the twist, of a turn against the parent.
    fn apart(&self, turn: Quat) -> [f32; 3] {
        let q = self.middle.conjugate() * turn;
        let q = if q.w < 0.0 { -q } else { q };
        let along = self.axes[0] * q.xyz().dot(self.axes[0]);
        let twist = Quat::from_vec4(along.extend(q.w).try_normalize().unwrap_or(glam::Vec4::W));
        let swing = spin_of(q * twist.conjugate());
        let angle = 2.0 * twist.xyz().dot(self.axes[0]).atan2(twist.w);
        [swing.dot(self.axes[1]), swing.dot(self.axes[2]), wrap(angle)]
    }

    fn together(&self, [u, v, twist]: [f32; 3]) -> Quat {
        let swing = turn_of(self.axes[1] * u + self.axes[2] * v);
        self.middle * swing * Quat::from_axis_angle(self.axes[0], twist)
    }

    /// The nearest turn that the joint allows, if a turn goes too far.
    pub fn allowed(&self, turn: Quat) -> Option<Quat> {
        let [u, v, twist] = self.apart(turn);
        let (a, b) = ((u - self.swing[0]) / self.reach[0], (v - self.swing[1]) / self.reach[1]);
        let far = (a * a + b * b).sqrt();
        let turned = twist.clamp(self.twist[0], self.twist[1]);
        if far <= 1.0 && turned == twist {
            return None;
        }
        let share = 1.0 / far.max(1.0);
        let swing = [
            self.swing[0] + (u - self.swing[0]) * share,
            self.swing[1] + (v - self.swing[1]) * share,
        ];
        Some(self.together([swing[0], swing[1], turned]))
    }

    /// Allows all of these turns and a little more.
    fn fit(&mut self, turns: &[Quat]) {
        // Only as many as are numbers. Nothing comes of a limb that is nowhere.
        let turns: Vec<Quat> = turns.iter().copied().filter(|turn| turn.is_finite()).collect();
        let Some(first) = turns.first().copied() else { return };
        let sum = turns.iter().fold(glam::Vec4::ZERO, |sum, turn| {
            let turn = glam::Vec4::from(*turn);
            sum + if turn.dot(first.into()) < 0.0 { -turn } else { turn }
        });
        self.middle = Quat::from_vec4(sum.try_normalize().unwrap_or(first.into()));
        let all: Vec<[f32; 3]> = turns.iter().map(|turn| self.apart(*turn)).collect();
        let range = |n: usize| {
            let ends = (f32::MAX, f32::MIN);
            all.iter().map(|a| a[n]).fold(ends, |(low, high), a| (low.min(a), high.max(a)))
        };
        for n in 0..2 {
            let (low, high) = range(n);
            self.swing[n] = (low + high) * 0.5;
            self.reach[n] = ((high - low) * 0.5 + MARGIN).clamp(LEAST_BEND, MOST_BEND);
        }
        let (low, high) = range(2);
        let low = (low - MARGIN).clamp(-MOST_BEND, MOST_BEND - LEAST_BEND);
        self.twist = [low, (high + MARGIN).clamp(low + LEAST_BEND, MOST_BEND)];
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Physique {
    /// Parents come first.
    pub parts: Vec<Part>,
    /// For each bone, the part that carries it, and whether it is the bone of that part.
    pub of_bone: Vec<(usize, bool)>,
    /// Bones that lie between one part and the next.
    leads: Vec<bool>,
}

/// What the names of bones have in common that make a part of their own, in the order in which they
/// are looked for on each side.
const LIMBS: [&[&str]; 3] = [
    &["upperarm", "arm", "腕"],
    &["forearm", "lowerarm", "elbow", "ひじ"],
    &["hand", "palm", "wrist", "手首"],
];

impl Physique {
    pub fn new(figure: &Figure) -> Self {
        let bones = &figure.bones;
        let points = points(figure);
        let mut chosen = vec![false; bones.len()];
        chosen[figure.hips] = true;
        for leg in &figure.legs {
            [leg.thigh, leg.shin, leg.foot].iter().for_each(|bone| chosen[*bone] = true);
        }
        let arms = arms(figure);
        arms.iter().for_each(|bone| chosen[*bone] = true);
        trunk(figure, &arms, &mut chosen);
        // Whatever sticks out far: a weapon, a wing, a tail that is one piece.
        let mut sticks = vec![false; bones.len()];
        for (bone, points) in points.iter().enumerate() {
            let far = points.iter().map(|p| p.distance(figure.stands[bone].at)).fold(0.0, f32::max);
            sticks[bone] = !chosen[bone] && !figure.carries[bone] && far > figure.height * 0.3;
        }
        let mut parts: Vec<Part> = vec![];
        let mut of_bone: Vec<(usize, bool)> = Vec::with_capacity(bones.len());
        let mut inside: Vec<Vec<Vec3>> = vec![];
        for (n, bone) in bones.iter().enumerate() {
            let above = bone.parent.map(|parent| of_bone[parent].0);
            // Bones above the hips have no part above them and go with the hips.
            let own = (chosen[n] || sticks[n])
                && parts.len() < MOST_PARTS
                && (parts.is_empty() || above.is_some());
            if own && n >= figure.hips {
                of_bone.push((parts.len(), true));
                parts.push(Part {
                    bone: n,
                    parent: above.filter(|_| !parts.is_empty()),
                    sticks_out: sticks[n],
                    ends: [Vec3::ZERO; 2],
                    radius: 0.0,
                    mass: 0.0,
                    offset: Rigid::IDENTITY,
                    joint: Joint::new(Vec3::Z),
                });
                inside.push(vec![]);
            } else {
                of_bone.push((above.unwrap_or(0), false));
            }
            if let Some(part) = inside.get_mut(of_bone[n].0) {
                part.extend(&points[n]);
            }
        }
        let mut leads = vec![false; bones.len()];
        for part in &parts {
            let mut above = bones[part.bone].parent;
            while let Some(bone) = above.filter(|bone| !leads[*bone]) {
                leads[bone] = true;
                above = bones[bone].parent;
            }
        }
        let mut out = Self { parts, of_bone, leads };
        for (n, inside) in inside.iter().enumerate() {
            out.shape(figure, n, inside);
        }
        let whole: f32 = out.parts.iter().map(volume).sum();
        let scale = (figure.height / 1.8).powi(3);
        let share = |part: &Part| if whole > 0.0 { volume(part) / whole } else { 0.0 };
        for part in &mut out.parts {
            part.mass = scale * (MASS * share(part)).max(LEAST_MASS);
        }
        out.joints(figure);
        out
    }

    /// Fits a capsule into the vertices of a part.
    fn shape(&mut self, figure: &Figure, n: usize, points: &[Vec3]) {
        let (ends, radius) = self.fit(figure, n, points);
        let centre = (ends[0] + ends[1]) * 0.5;
        let bone = figure.stands[self.parts[n].bone];
        let part = &mut self.parts[n];
        part.radius = radius;
        part.ends = ends.map(|end| end - centre);
        part.offset = Rigid::new(bone.turn, bone.at - centre);
    }

    /// The ends of the line in the middle of a capsule and its radius, in the pose of the file.
    pub(crate) fn fit(&self, figure: &Figure, n: usize, points: &[Vec3]) -> ([Vec3; 2], f32) {
        let bone = self.parts[n].bone;
        let start = figure.stands[bone].at;
        let scale = figure.height / 1.8;
        let children: Vec<Vec3> = self
            .parts
            .iter()
            .filter(|part| part.parent == Some(n) && !part.sticks_out)
            .map(|part| figure.stands[part.bone].at)
            .collect();
        let trunk = figure.is_below(figure.top, bone);
        let foot = figure.legs.iter().any(|leg| leg.foot == bone);
        let limb = match children[..] {
            // A limb goes from its joint to the next one.
            [next] if !trunk && next.distance(start) > SHORT * scale => Some(next),
            _ => None,
        };
        let axis = match limb {
            Some(next) => (next - start).normalize_or(Vec3::Z),
            None => longest(points).unwrap_or(Vec3::Z),
        };
        let middle = match limb {
            Some(next) => (start + next) * 0.5,
            None if points.is_empty() => start,
            None => {
                let sum: Vec3 = points.iter().sum();
                sum / points.len() as f32
            }
        };
        // How far the vertices are from the line, and how far they go along it.
        let mut around: Vec<f32> =
            points.iter().map(|p| (*p - middle).reject_from_normalized(axis).length()).collect();
        let mut along: Vec<f32> = points.iter().map(|p| (*p - middle).dot(axis)).collect();
        around.sort_by(f32::total_cmp);
        along.sort_by(f32::total_cmp);
        let part = |of: &[f32], share: f32| {
            let last = of.len().saturating_sub(1) as f32;
            of.get((last * share).round() as usize).copied()
        };
        let half = limb.map(|next| next.distance(start) * 0.5);
        // A stump is as thick as it is long.
        let least = 0.02 * scale;
        let most = half.map_or(0.15 * scale, |half| (half * 0.7).min(0.12 * scale)).max(least);
        // Loose clothes hang around limbs.
        let share = if limb.is_some() { 0.4 } else { 0.7 };
        let mut radius = part(&around, share).unwrap_or(0.04 * scale).clamp(least, most);
        let (mut low, mut high) = match half {
            Some(half) => (-half, half),
            None => (part(&along, 0.03).unwrap_or(-radius), part(&along, 0.97).unwrap_or(radius)),
        };
        if foot {
            // A foot stands on what it is made of, not in it.
            let sole = points.iter().map(|p| p.z).fold(f32::MAX, f32::min);
            if sole.is_finite() && !points.is_empty() {
                radius = radius.min((middle.z - sole).max(least));
            }
        }
        low = (low + radius).min((low + high) * 0.5);
        high = (high - radius).max((low + high) * 0.5);
        ([middle + axis * low, middle + axis * high], radius)
    }

    /// Whether another part hangs on a bone.
    pub(crate) fn leads(&self, bone: usize) -> bool {
        self.leads[bone]
    }

    /// Where the parts are when the bones are somewhere.
    pub fn places<'a>(&'a self, world: &'a [Rigid]) -> impl Iterator<Item = Rigid> + 'a {
        self.parts.iter().map(|part| world[part.bone] * part.offset.inverse())
    }

    /// How deep the parts are in the ground when the bones are somewhere. It grows from nothing as the
    /// first part comes near the ground, without a corner. `floor` gives the height of the ground.
    pub(crate) fn depth(&self, world: &[Rigid], floor: impl Fn(Vec3) -> Option<f32>) -> f32 {
        const SOFT: f32 = 0.025;
        let mut sum = 0.0f64;
        let parts = self.parts.iter().zip(self.places(world));
        for (part, place) in parts.filter(|(part, _)| !part.sticks_out) {
            for end in part.ends {
                let at = place.point(end);
                if let Some(floor) = floor(at) {
                    let deep = (floor - at.z + part.radius) / SOFT;
                    sum += f64::from(deep.min(300.0)).exp();
                }
            }
        }
        SOFT * sum.ln_1p() as f32
    }

    /// Finds out how far the joints bend, by looking at what the movements do.
    fn joints(&mut self, figure: &Figure) {
        let mut turns: Vec<Vec<Quat>> = vec![vec![]; self.parts.len()];
        let whole: f32 = figure.movements.iter().map(|m| m.length).sum();
        let looks = (whole / 0.05).min(MOST_LOOKS as f32);
        // Every movement is looked at once, as long as there are not too many bones in all of them.
        let most = (MOST_LOOKED / figure.bones.len()).max(1);
        let mut left = most.min(2 * MOST_LOOKS);
        let (mut local, mut world) = (vec![], vec![]);
        for movement in figure.movements.iter().take(MOST_LOOKS) {
            let share = if whole > 0.0 { movement.length / whole } else { 0.0 };
            let count = ((looks * share).ceil() as usize).clamp(1, MOST_LOOKS).min(left);
            left -= count;
            for look in 0..count {
                movement.sample(figure, movement.length * look as f32 / count as f32, &mut local);
                figure.solve(Rigid::IDENTITY, &local, &mut world);
                let places: Vec<Rigid> = self.places(&world).collect();
                for (n, part) in self.parts.iter().enumerate() {
                    if let Some(parent) = part.parent {
                        turns[n].push(places[parent].turn.conjugate() * places[n].turn);
                    }
                }
            }
        }
        for (part, turns) in self.parts.iter_mut().zip(turns) {
            part.joint = Joint::new(part.ends[1] - part.ends[0]);
            part.joint.fit(&turns);
        }
    }
}

fn volume(part: &Part) -> f32 {
    use std::f32::consts::PI;
    let (r, length) = (part.radius, part.ends[0].distance(part.ends[1]));
    // What is long and thin is not made of flesh, but of wood and air.
    PI * r * r * (length.min(12.0 * r) + 4.0 / 3.0 * r)
}

/// Where the vertices are that each bone carries, in the pose of the file.
pub(crate) fn points(figure: &Figure) -> Vec<Vec<Vec3>> {
    let model = &figure.model;
    let mut out = vec![vec![]; figure.bones.len()];
    for placement in &model.placements {
        let mesh = &model.meshes[placement.mesh];
        let every = mesh.positions.len() / (MOST_POINTS * 8) + 1;
        let skin = placement.skin.filter(|_| !mesh.influences.is_empty());
        for (v, p) in mesh.positions.iter().enumerate().step_by(every) {
            let p = Vec3::from(*p);
            let (bone, at) = match (skin, placement.node) {
                (Some(skin), _) => {
                    let skin = &model.skins[skin];
                    let Some((joint, _)) = mesh.influences.of(v).next() else { continue };
                    let joint = usize::from(joint);
                    let bone = figure.of_node[skin.joints[joint]];
                    let place = figure.sized(bone, figure.stands[bone]) * skin.inverse_bind[joint];
                    (bone, place.transform_point3(p))
                }
                (None, Some(node)) => {
                    let bone = figure.of_node[node];
                    (bone, figure.sized(bone, figure.stands[bone]).transform_point3(p))
                }
                (None, None) => continue,
            };
            if at.length() <= FARTHEST && out[bone].len() < MOST_POINTS {
                out[bone].push(at);
            }
        }
    }
    out
}

/// The direction in which points reach the farthest from their middle.
pub(crate) fn longest(points: &[Vec3]) -> Option<Vec3> {
    if points.len() < 2 {
        return None;
    }
    let middle = points.iter().sum::<Vec3>() / points.len() as f32;
    let mut spread = Mat3::ZERO;
    for p in points {
        let d = *p - middle;
        spread += Mat3::from_cols(d * d.x, d * d.y, d * d.z);
    }
    // Multiplying again and again turns any direction into the longest one.
    let mut axis = Vec3::new(0.6, 0.5, 0.7).normalize();
    for _ in 0..50 {
        axis = (spread * axis).try_normalize()?;
    }
    Some(axis)
}

/// The bones of the arms by their names: the first of each kind on each side, each below the last.
fn arms(figure: &Figure) -> Vec<usize> {
    let mut out = vec![];
    for left in [false, true] {
        let mut above = figure.hips;
        for words in LIMBS {
            let found = words.iter().find_map(|word| {
                (above + 1..figure.bones.len()).find(|bone| {
                    let name = &figure.bones[*bone].name;
                    let short = plain(name);
                    side(name) == Some(left)
                        && short.contains(word)
                        && !(short.contains("fore") && *word == "arm")
                        && figure.is_below(*bone, above)
                })
            });
            if let Some(bone) = found {
                out.push(bone);
                above = bone;
            }
        }
    }
    out
}

/// The trunk: a waist halfway up to where the arms begin, a chest there, and a head.
fn trunk(figure: &Figure, arms: &[usize], chosen: &mut [bool]) {
    let line = |bone: usize| std::iter::successors(Some(bone), |b| figure.bones[*b].parent);
    let mut spine: Vec<usize> = line(figure.top).take_while(|bone| *bone != figure.hips).collect();
    spine.reverse();
    if figure.top == figure.hips || spine.is_empty() {
        return;
    }
    let at = |bone: usize| figure.stands[bone].at;
    let head = spine.iter().rev().copied().find(|bone| {
        let name = plain(&figure.bones[*bone].name);
        name.contains("head") && !name.contains("end") && !name.contains("top")
    });
    let head = head.or(spine.last().copied()).unwrap_or(figure.top);
    chosen[head] = true;
    let shoulders = arms.first().and_then(|arm| line(*arm).find(|bone| spine.contains(bone)));
    let Some(chest) = shoulders.filter(|chest| *chest != head) else { return };
    chosen[chest] = true;
    let far = at(chest).distance(at(figure.hips));
    let halfway = spine.iter().copied().take_while(|bone| *bone != chest).min_by(|a, b| {
        let off = |bone: usize| (at(bone).distance(at(figure.hips)) - far * 0.5).abs();
        off(*a).total_cmp(&off(*b))
    });
    if let Some(waist) = halfway.filter(|_| far > figure.height * 0.12) {
        chosen[waist] = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn elbow() -> Joint {
        let mut joint = Joint::new(Vec3::Z);
        let turns: Vec<Quat> = (0..20).map(|n| Quat::from_rotation_x(n as f32 * 0.1)).collect();
        joint.fit(&turns);
        joint
    }

    #[test]
    fn a_joint_allows_what_it_was_made_from() {
        let joint = elbow();
        for n in 0..20 {
            assert_eq!(joint.allowed(Quat::from_rotation_x(n as f32 * 0.1)), None);
        }
    }

    #[test]
    fn a_joint_that_goes_too_far_goes_back_to_the_nearest_turn() {
        let joint = elbow();
        let back = joint.allowed(Quat::from_rotation_x(2.6)).unwrap();
        assert!(back.angle_between(Quat::from_rotation_x(1.9 + MARGIN)) < 0.03, "{back}");
        let across =
            joint.allowed(Quat::from_rotation_x(1.0) * Quat::from_rotation_y(0.8)).unwrap();
        assert!(joint.allowed(joint.middle.lerp(across, 0.98)).is_none());
        let twisted = Quat::from_rotation_x(1.0) * Quat::from_rotation_z(1.0);
        assert!(joint.allowed(twisted).unwrap().angle_between(twisted) > 0.7);
    }
}
