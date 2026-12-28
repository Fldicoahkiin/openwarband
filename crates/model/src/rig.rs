//! From a pose to the place of every node.
//!
//! Nodes are worked out layer by layer: first grants and places, then the IK chains whose goals are
//! in the layer. The rules of grants and IK are those of MikuMikuDance as public implementations
//! describe them, foremost mmd-anim (MIT), whose tests hold values measured in MMD itself. See
//! `docs/model.md`.

use crate::{Constraint, Grant, Ik, Model, MorphEffect, Pose, Space};
use glam::{Affine3A, Mat3, Quat, Vec3};
use std::f32::consts::{FRAC_PI_2, PI};

/// The order in which the nodes of a model are worked out, and the rules that hold on the way.
#[derive(Clone, Debug)]
pub struct Rig {
    parents: Vec<Option<usize>>,
    /// Translations at rest: a grant hands on the difference to them.
    rest: Vec<Vec3>,
    grants: Vec<Option<Grant>>,
    layers: Vec<Layer>,
    /// Morphs that set others, before the ones they set.
    groups: Vec<GroupMorph>,
    /// What a morph does to bones, and to the shapes of placements.
    offsets: Vec<(usize, Vec<crate::BoneOffset>)>,
    shapes: Vec<(usize, Vec<(usize, usize)>)>,
    placements: usize,
}

#[derive(Clone, Debug, Default)]
struct Layer {
    /// Parents come before their children.
    nodes: Vec<usize>,
    chains: Vec<Chain>,
}

/// Places that all chains together may work out for one pose. Real models need a few thousand.
pub(crate) const MOST_STEPS: usize = 4_000_000;

/// Nodes that may be looked at to prepare all chains of a model.
const MOST_WALKED: usize = 4_000_000;

/// Finds the nodes between the links of IK chains and their ends.
pub(crate) struct Paths {
    /// For each node, the last chain that it was above the end of, and how far.
    seen: Vec<(u32, u32)>,
    chain: u32,
    /// Nodes that may still be looked at, for this chain and all others.
    left: usize,
}

impl Paths {
    pub(crate) fn new(nodes: usize) -> Self {
        Self { seen: vec![(0, 0); nodes], chain: 0, left: MOST_WALKED }
    }

    /// Has to be called before nodes are looked at, whatever becomes of the chain. False if there
    /// are not so many left.
    pub(crate) fn walk(&mut self, nodes: usize) -> bool {
        let enough = nodes <= self.left;
        self.left = if enough { self.left - nodes } else { 0 };
        enough
    }

    /// The nodes from the topmost link down to the end of a chain. Takes out links that are not
    /// above the end, and those that are named before, and puts the place of each on the path.
    /// Nothing if it is too far.
    pub(crate) fn find(
        &mut self,
        ik: &mut Ik,
        parent: impl Fn(usize) -> Option<usize>,
    ) -> Option<(Vec<usize>, Vec<usize>)> {
        if !self.walk(1 + ik.links.len()) {
            return None;
        }
        self.chain += 1;
        let mut path = vec![ik.effector];
        self.seen[ik.effector] = (self.chain, 0);
        while let Some(parent) = parent(path[path.len() - 1]) {
            if self.seen[parent].0 == self.chain {
                break;
            }
            if !self.walk(1) {
                return None;
            }
            self.seen[parent] = (self.chain, path.len() as u32);
            path.push(parent);
        }
        let mut places = Vec::with_capacity(ik.links.len().min(path.len()));
        ik.links.retain(|link| {
            let (chain, place) = std::mem::take(&mut self.seen[link.node]);
            let above = chain == self.chain && place > 0;
            if above {
                places.push(place as usize);
            }
            above
        });
        let top = places.iter().copied().max().map_or(0, |top| top + 1);
        path.truncate(top);
        path.reverse();
        places.iter_mut().for_each(|place| *place = top - 1 - *place);
        Some((path, places))
    }
}

#[derive(Clone, Debug)]
struct Chain {
    /// With the number of iterations that MMD makes of the one in the file.
    ik: Ik,
    /// For each link, the axis that it is fixed to, in the space of its parent.
    axes: Vec<Option<Vec3>>,
    /// From the topmost link down to the effector.
    path: Vec<usize>,
    /// Where each link is on the path.
    places: Vec<usize>,
    /// Nodes that move with the links and are worked out by the time of this chain.
    followers: Vec<usize>,
}

#[derive(Clone, Debug)]
struct GroupMorph {
    morph: usize,
    members: Vec<(usize, f32)>,
    flip: bool,
}

/// Where everything is after motion, grants and IK.
#[derive(Clone, Debug, PartialEq)]
pub struct Solved {
    /// From each node to the space of the model.
    pub nodes: Vec<Affine3A>,
    /// The weight of each morph, with what groups add to it.
    pub morphs: Vec<f32>,
    /// For each placement, the shapes of its mesh that are not at zero, with their weights.
    pub shapes: Vec<Vec<(usize, f32)>>,
    pub shown: bool,
}

/// Work in progress. The rotations are kept apart from the matrices, which may have scale.
struct State {
    turns: Vec<Quat>,
    shifts: Vec<Vec3>,
    scales: Vec<Vec3>,
    /// The part of `turns` that came from a grant.
    granted: Vec<Quat>,
    places: Vec<Affine3A>,
    facing: Vec<Quat>,
}

impl State {
    fn place(&mut self, node: usize, parent: Option<usize>) {
        let local = Affine3A::from_scale_rotation_translation(
            self.scales[node],
            self.turns[node],
            self.shifts[node],
        );
        (self.places[node], self.facing[node]) = match parent {
            Some(parent) => {
                (self.places[parent] * local, (self.facing[parent] * self.turns[node]).normalize())
            }
            None => (local, self.turns[node]),
        };
    }

    fn point(&self, node: usize) -> Vec3 {
        self.places[node].translation.into()
    }
}

/// A share of a rotation, by the shorter way round. The share may be negative or above 1.
fn share_of(rotation: Quat, share: f32) -> Quat {
    let q = if rotation.w < 0.0 { -rotation } else { rotation };
    let length = q.xyz().length();
    if length < 1e-9 {
        return Quat::IDENTITY;
    }
    let half = length.atan2(q.w) * share;
    Quat::from_vec4((q.xyz() / length * half.sin()).extend(half.cos()))
}

impl Rig {
    /// A model from a reader has no more IK chains than this takes. Of one that was changed since
    /// then, the last chains may be left out.
    pub fn new(model: &Model) -> Self {
        let count = model.nodes.len();
        let parents: Vec<Option<usize>> = model.nodes.iter().map(|node| node.parent).collect();
        let mut grants = vec![None; count];
        let mut axes = vec![None; count];
        for constraint in &model.constraints {
            match constraint {
                Constraint::Grant(grant) => grants[grant.node] = Some(*grant),
                Constraint::Axis { node, axis } => axes[*node] = axis.try_normalize(),
                Constraint::Ik(_) | Constraint::Outside { .. } => {}
            }
        }
        // A child is never worked out before its parent.
        let above = model.parents_first();
        let mut stage: Vec<(bool, i32)> =
            model.nodes.iter().map(|node| (node.after_physics, node.layer)).collect();
        for &node in &above {
            if let Some(parent) = parents[node] {
                stage[node] = stage[node].max(stage[parent]);
            }
        }
        let mut stages = stage.clone();
        stages.sort_unstable();
        stages.dedup();
        let mut layers = vec![Layer::default(); stages.len()];
        let layer_of = |node: usize| stages.partition_point(|s| *s < stage[node]);
        let mut listed = vec![false; count];
        for node in 0..count {
            // Up to the first one that is listed, then down again.
            let mut waiting = vec![node];
            while let Some(parent) = parents[waiting[waiting.len() - 1]] {
                if listed[parent] || waiting.len() > count {
                    break;
                }
                waiting.push(parent);
            }
            for node in waiting.into_iter().rev() {
                if !std::mem::replace(&mut listed[node], true) {
                    layers[layer_of(node)].nodes.push(node);
                }
            }
        }
        // Children, and nodes that have a grant.
        let mut dependents = vec![Vec::new(); count];
        for node in 0..count {
            let source = grants[node].map(|grant: Grant| grant.source);
            for above in [parents[node], source].into_iter().flatten() {
                dependents[above].push(node);
            }
        }
        let mut chains: Vec<&Ik> = model
            .constraints
            .iter()
            .filter_map(|c| if let Constraint::Ik(ik) = c { Some(ik) } else { None })
            .collect();
        chains.sort_by_key(|ik| ik.goal);
        let allowance = MOST_STEPS / chains.len().max(1);
        let mut paths = Paths::new(count);
        for ik in chains {
            let layer = layer_of(ik.goal);
            let mut ik = ik.clone();
            let Some((path, places)) = paths.find(&mut ik, |node| parents[node]) else { break };
            if ik.links.is_empty() {
                continue;
            }
            if !paths.walk(count) {
                break;
            }
            // MMD goes on until the links could have turned twice around.
            let least = if ik.step > 0.0 { (4.0 * PI / ik.step).min(360.0) as u32 } else { 0 };
            let most = allowance / (ik.links.len() * path.len()).max(1);
            ik.iterations = ik.iterations.max(least).clamp(1, (most as u32).max(1));
            let mut moved = vec![false; count];
            ik.links.iter().for_each(|link| moved[link.node] = true);
            let mut waiting: Vec<usize> = ik.links.iter().map(|link| link.node).collect();
            while let Some(node) = waiting.pop() {
                for &follower in &dependents[node] {
                    if !std::mem::replace(&mut moved[follower], true) {
                        waiting.push(follower);
                    }
                }
            }
            let known = layers[..=layer].iter().flat_map(|layer| &layer.nodes);
            let followers = known.copied().filter(|node| moved[*node]).collect();
            let axes = ik.links.iter().map(|link| axes[link.node]).collect();
            layers[layer].chains.push(Chain { ik, axes, path, places, followers });
        }
        let (mut offsets, mut shapes) = (Vec::new(), Vec::new());
        for (n, morph) in model.morphs.iter().enumerate() {
            match &morph.effect {
                MorphEffect::Bones(of) => offsets.push((n, of.clone())),
                MorphEffect::Shapes(of) => shapes.push((n, of.clone())),
                _ => {}
            }
        }
        Self {
            parents,
            rest: model.nodes.iter().map(|node| node.rest.translation).collect(),
            grants,
            layers,
            groups: groups(model),
            offsets,
            shapes,
            placements: model.placements.len(),
        }
    }

    pub fn solve(&self, pose: &Pose) -> Solved {
        let mut morphs = pose.morphs.clone();
        for group in &self.groups {
            let weight = morphs[group.morph];
            if group.flip {
                let picked = (weight.clamp(0.0, 1.0) * (group.members.len() + 1) as f32) as usize;
                if let Some((morph, factor)) =
                    picked.checked_sub(1).and_then(|n| group.members.get(n))
                {
                    morphs[*morph] += factor;
                }
            } else if weight != 0.0 {
                group.members.iter().for_each(|(morph, factor)| morphs[*morph] += weight * factor);
            }
        }
        let count = self.parents.len();
        let mut state = State {
            turns: pose.nodes.iter().map(|node| node.rotation).collect(),
            shifts: pose.nodes.iter().map(|node| node.translation).collect(),
            scales: pose.nodes.iter().map(|node| node.scale).collect(),
            granted: vec![Quat::IDENTITY; count],
            places: vec![Affine3A::IDENTITY; count],
            facing: vec![Quat::IDENTITY; count],
        };
        for (morph, offsets) in &self.offsets {
            let weight = morphs[*morph];
            if weight != 0.0 {
                for offset in offsets {
                    state.shifts[offset.node] += offset.translation * weight;
                    state.turns[offset.node] =
                        (state.turns[offset.node] * share_of(offset.rotation, weight)).normalize();
                }
            }
        }
        // What nodes have before any grant. Grants are worked out from here again after IK.
        let own_shifts = state.shifts.clone();
        for layer in &self.layers {
            for &node in &layer.nodes {
                self.grant(&mut state, node, &own_shifts);
                state.place(node, self.parents[node]);
            }
            for chain in layer.chains.iter().filter(|chain| pose.constrained[chain.ik.goal]) {
                self.reach(&mut state, chain);
                for &node in &chain.followers {
                    self.grant(&mut state, node, &own_shifts);
                    state.place(node, self.parents[node]);
                }
            }
        }
        let mut shapes = vec![Vec::new(); self.placements];
        for (morph, of) in &self.shapes {
            if morphs[*morph] != 0.0 {
                of.iter().for_each(|(at, shape)| shapes[*at].push((*shape, morphs[*morph])));
            }
        }
        Solved { nodes: state.places, morphs, shapes, shown: pose.shown }
    }

    /// Replaces what a node has from its source by what the source has now.
    fn grant(&self, state: &mut State, node: usize, own_shifts: &[Vec3]) {
        let Some(grant) = self.grants[node] else { return };
        let source = grant.source;
        if grant.rotation {
            let mut turn = state.turns[source];
            if grant.own_only {
                turn *= state.granted[source].inverse();
            }
            let granted = share_of(turn, grant.share);
            let own = state.turns[node] * state.granted[node].inverse();
            state.turns[node] = (own * granted).normalize();
            state.granted[node] = granted;
        }
        if grant.translation {
            let from = if grant.own_only { own_shifts[source] } else { state.shifts[source] };
            state.shifts[node] = own_shifts[node] + (from - self.rest[source]) * grant.share;
        }
    }

    /// Turns the links one after the other so that the effector points at the goal, again and
    /// again (cyclic coordinate descent).
    fn reach(&self, state: &mut State, chain: &Chain) {
        let ik = &chain.ik;
        let goal = state.point(ik.goal);
        for iteration in 0..ik.iterations {
            if state.point(ik.effector).distance(goal) <= 1e-4 * Space::MMD.scale {
                return;
            }
            for (number, link) in ik.links.iter().enumerate() {
                let origin = state.point(link.node);
                let (Some(from), Some(to)) = (
                    (state.point(ik.effector) - origin).try_normalize(),
                    (goal - origin).try_normalize(),
                ) else {
                    continue;
                };
                if from.distance_squared(to) < 1e-7 {
                    return;
                }
                let outer = self.parents[link.node].map_or(Quat::IDENTITY, |p| state.facing[p]);
                let turn = LinkTurn {
                    axis: (outer.inverse() * from.cross(to)).normalize_or_zero(),
                    angle: from.dot(to).clamp(-1.0, 1.0).acos(),
                    most: ik.step * (number + 1) as f32,
                    fixed: chain.axes[number],
                    limits: link.limits,
                    early: iteration < ik.iterations / 2,
                };
                state.turns[link.node] = turn.apply(state.turns[link.node]);
                for &node in &chain.path[chain.places[number]..] {
                    state.place(node, self.parents[node]);
                }
            }
        }
    }
}

/// One step of one link, in the space of its parent.
struct LinkTurn {
    axis: Vec3,
    angle: f32,
    /// The largest angle, or 0 for any.
    most: f32,
    fixed: Option<Vec3>,
    limits: Option<[Vec3; 2]>,
    /// In the first half of the iterations, angles bounce off their limits instead of stopping
    /// there, and a link that can only turn around one axis turns around that one.
    early: bool,
}

impl LinkTurn {
    fn apply(&self, current: Quat) -> Quat {
        let (mut axis, mut angle) = (self.axis, self.angle);
        let only = self.limits.and_then(|[low, high]| {
            let mut free = (0..3).filter(|i| low[*i] != 0.0 || high[*i] != 0.0);
            free.next().filter(|_| free.next().is_none())
        });
        match (only, self.fixed) {
            (Some(i), _) if self.early => {
                axis = Vec3::AXES[i] * if self.axis[i] < 0.0 { -1.0 } else { 1.0 };
            }
            (_, Some(fixed)) => {
                angle *= fixed.dot(self.axis);
                axis = fixed;
            }
            _ => {}
        }
        if axis == Vec3::ZERO {
            return current;
        }
        if self.most > 0.0 {
            angle = angle.clamp(-self.most, self.most);
        }
        let turned = (Quat::from_axis_angle(axis, angle) * current).normalize();
        match self.limits {
            Some(limits) => limit(turned, limits, self.early),
            None => turned,
        }
    }
}

/// Keeps the angles of a rotation within limits. MMD picks the order of the axes by the limits, so
/// this is worked out on its axes.
fn limit(turn: Quat, limits: [Vec3; 2], bounce: bool) -> Quat {
    let back = Space::MMD.inverse();
    let [low, high] = back.limits(limits[0], limits[1], true);
    let m = Mat3::from_quat(back.rotation(turn)).to_cols_array_2d();
    // `m[column][row]`
    let within = |i: usize| low[i] > -FRAC_PI_2 && high[i] < FRAC_PI_2;
    let order = if within(0) {
        [2, 0, 1]
    } else if within(1) {
        [0, 1, 2]
    } else {
        [1, 2, 0]
    };
    let mut angles = euler(&m, order);
    for (i, angle) in angles.iter_mut().enumerate() {
        let (low, high) = (low[i], high[i]);
        if *angle < low {
            let bounced = 2.0 * low - *angle;
            *angle = if bounce && bounced <= high { bounced } else { low };
        }
        if *angle > high {
            let bounced = 2.0 * high - *angle;
            *angle = if bounce && bounced >= low { bounced } else { high };
        }
    }
    Space::MMD.rotation(crate::clip::turn(order, angles)).normalize()
}

/// Angles around X, Y and Z that give a rotation when applied in this order around fixed axes. The
/// middle one stays below 88 degrees, where the other two still mean something.
fn euler(m: &[[f32; 3]; 3], [first, middle, last]: [usize; 3]) -> [f32; 3] {
    // 1 if `first, middle, last` goes round as X, Y, Z does.
    let sign = if (first + 1) % 3 == middle { 1.0 } else { -1.0 };
    let steepest = 88.0f32.to_radians();
    let mut angles = [0.0; 3];
    angles[middle] = (-sign * m[first][last]).clamp(-1.0, 1.0).asin().clamp(-steepest, steepest);
    angles[first] = (sign * m[middle][last]).atan2(m[last][last]);
    angles[last] = (sign * m[first][middle]).atan2(m[first][first]);
    angles
}

/// Group and flip morphs, sorted so that each comes before the ones it sets.
fn groups(model: &Model) -> Vec<GroupMorph> {
    let members = |n: usize| match &model.morphs[n].effect {
        MorphEffect::Group(members) | MorphEffect::Flip(members) => members.as_slice(),
        _ => &[],
    };
    let count = model.morphs.len();
    let mut waiting_for = vec![0usize; count];
    for n in 0..count {
        members(n).iter().for_each(|(morph, _)| waiting_for[*morph] += 1);
    }
    let mut ready: Vec<usize> = (0..count).filter(|n| waiting_for[*n] == 0).collect();
    let mut at = 0;
    while at < ready.len() {
        for (morph, _) in members(ready[at]) {
            waiting_for[*morph] -= 1;
            if waiting_for[*morph] == 0 {
                ready.push(*morph);
            }
        }
        at += 1;
    }
    ready
        .into_iter()
        .filter(|n| !members(*n).is_empty())
        .map(|n| GroupMorph {
            morph: n,
            members: members(n).to_vec(),
            flip: matches!(model.morphs[n].effect, MorphEffect::Flip(_)),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::IkLink;
    use std::cell::Cell;

    #[test]
    fn chains_that_are_left_out_are_paid_for_as_well() {
        let depth = 15_000;
        let link = |node| IkLink { node, limits: None };
        let chain = Ik {
            goal: 0,
            effector: depth - 1,
            iterations: 1,
            step: 0.0,
            links: vec![link(0), link(1)],
        };
        let walked = Cell::new(0);
        let mut paths = Paths::new(depth);
        let found = (0..10_000)
            .filter(|_| {
                let parent = |node: usize| {
                    walked.set(walked.get() + 1);
                    node.checked_sub(1)
                };
                paths.find(&mut chain.clone(), parent).is_some()
            })
            .count();
        assert_eq!(found, MOST_WALKED / (depth + 2));
        assert!(walked.get() <= MOST_WALKED + 10_000);
    }
}
