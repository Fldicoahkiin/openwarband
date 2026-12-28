//! What holds for every model, whichever reader it came from. Everything after this can use the
//! indices without a check.

use crate::{
    Clip, Constraint, Curve, CurveShape, Error, Finish, GroupEntry, LossKind, Losses, Material,
    Mesh, Model, MorphEffect, Ramp, Result, Source, TextureRef, Transform, Turn, Value, Vector,
    rig::{MOST_STEPS, Paths},
};
use glam::{Quat, Vec3};

const REMEDY: &str = "Export the file again.";

struct Check<'a> {
    name: &'a str,
    losses: Losses,
}

impl Check<'_> {
    /// For what would give a wrong picture without anyone noticing.
    fn damaged(&self, what: String) -> Error {
        Error::Damaged { format: "model", what: format!("{}: {what}", self.name), at: None }
    }

    fn repaired(&mut self, what: impl std::fmt::Display, effect: &str) {
        self.losses.add(LossKind::Repaired, what, effect, REMEDY);
    }

    /// Whether an index is within a list.
    fn index(&mut self, index: usize, length: usize, what: &str) -> bool {
        if index >= length {
            self.repaired(
                format_args!("{what} that does not exist"),
                "The reference to it is left out.",
            );
        }
        index < length
    }

    fn optional(&mut self, index: &mut Option<usize>, length: usize, what: &str) {
        if index.is_some_and(|index| !self.index(index, length, what)) {
            *index = None;
        }
    }

    fn vectors<const N: usize>(&mut self, values: &mut [[f32; N]], what: &str) {
        let mut broken = 0;
        for value in values.iter_mut().filter(|value| value.iter().any(|v| !v.is_finite())) {
            *value = [0.0; N];
            broken += 1;
        }
        if broken > 0 {
            self.repaired(
                format_args!("{broken} {what} that are not numbers"),
                "They are zero now.",
            );
        }
    }

    fn numbers(&mut self, values: &mut [f32], what: &str) {
        for value in values.iter_mut().filter(|value| !value.is_finite()) {
            *value = 0.0;
            self.repaired(format_args!("a {what} that is not a number"), "It is zero now.");
        }
    }

    fn rotation(&mut self, q: &mut Quat) {
        match q.length_squared() {
            l if l.is_finite() && l > 1e-12 => {
                if (l - 1.0).abs() > 1e-6 {
                    *q = q.normalize();
                }
            }
            _ => {
                *q = Quat::IDENTITY;
                self.repaired("a rotation that is not one", "It is no rotation now.");
            }
        }
    }

    fn point(&mut self, v: &mut Vec3, what: &str) {
        if !v.is_finite() {
            *v = Vec3::ZERO;
            self.repaired(format_args!("a {what} that is not a number"), "It is zero now.");
        }
    }

    fn transform(&mut self, t: &mut Transform) {
        self.point(&mut t.translation, "translation");
        self.point(&mut t.scale, "scale");
        self.rotation(&mut t.rotation);
    }

    fn mesh(&mut self, mesh: &mut Mesh, materials: usize) -> Result<()> {
        let count = mesh.positions.len();
        let fits = |length: usize| length == 0 || length == count;
        let whole = fits(mesh.normals.len())
            && fits(mesh.tangents.len())
            && mesh.uvs.iter().all(|set| fits(set.len()))
            && fits(mesh.colors.len())
            && mesh.extras.iter().all(|set| fits(set.len()))
            && fits(mesh.outline.len())
            && (mesh.influences.is_empty() || mesh.influences.ends.len() == count + 1);
        if !whole {
            return Err(
                self.damaged(format!("the mesh `{}` has lists of different lengths", mesh.name))
            );
        }
        let influences = &mesh.influences;
        let ends = influences.ends.last().copied().unwrap_or(0) as usize;
        if influences.joints.len() != ends
            || influences.weights.len() != ends
            || influences.ends.windows(2).any(|w| w[0] > w[1])
        {
            return Err(
                self.damaged(format!("the joints of the mesh `{}` do not add up", mesh.name))
            );
        }
        if !mesh.indices.len().is_multiple_of(3)
            || mesh.indices.iter().any(|i| *i as usize >= count)
        {
            return Err(self.damaged(format!(
                "a triangle of the mesh `{}` has a corner that does not exist",
                mesh.name
            )));
        }
        for surface in &mut mesh.surfaces {
            let end = u64::from(surface.first) + u64::from(surface.count);
            if end > mesh.indices.len() as u64 || surface.first % 3 != 0 || surface.count % 3 != 0 {
                return Err(self.damaged(format!(
                    "a surface of the mesh `{}` has triangles that do not exist",
                    mesh.name
                )));
            }
            self.optional(&mut surface.material, materials, "a material");
        }
        self.vectors(&mut mesh.positions, "positions");
        self.vectors(&mut mesh.normals, "normals");
        self.vectors(&mut mesh.tangents, "tangents");
        mesh.uvs.iter_mut().for_each(|set| self.vectors(set, "texture coordinates"));
        self.vectors(&mut mesh.colors, "colours");
        mesh.extras.iter_mut().for_each(|set| self.vectors(set, "extra vectors"));
        self.numbers(&mut mesh.outline, "outline");
        for shape in &mut mesh.shapes {
            let length = shape.vertices.len();
            let fits = |other: usize| other == 0 || other == length;
            let uvs = shape.uvs.as_ref().map_or(0, |(_, uvs)| uvs.len());
            if shape.vertices.iter().any(|v| *v as usize >= count)
                || !(fits(shape.positions.len()) && fits(shape.normals.len()) && fits(uvs))
            {
                return Err(self.damaged(format!(
                    "the shape `{}` of the mesh `{}` moves vertices that do not exist",
                    shape.name, mesh.name
                )));
            }
            self.vectors(&mut shape.positions, "positions of a shape");
            self.vectors(&mut shape.normals, "normals of a shape");
            if let Some((_, uvs)) = &mut shape.uvs {
                self.vectors(uvs, "texture coordinates of a shape");
            }
        }
        let pair = |s: &crate::Sphere| (s.vertex as usize) < count && s.center.is_finite();
        mesh.spheres
            .retain(|s| pair(s) && s.ends.iter().all(|e| e.is_finite()) && s.weight.is_finite());
        mesh.dual.retain(|vertex| (*vertex as usize) < count);
        Ok(())
    }

    fn material(&mut self, material: &mut Material, textures: usize) {
        let mut check = |texture: &mut Option<TextureRef>| {
            if texture.is_some_and(|t| !self.index(t.texture, textures, "a texture")) {
                *texture = None;
            }
        };
        check(&mut material.texture);
        check(&mut material.emission_texture);
        match &mut material.finish {
            Finish::Metal { texture, .. }
            | Finish::Gloss { texture, .. }
            | Finish::Highlight { texture, .. } => check(texture),
        }
        if material.normal.is_some_and(|n| !self.index(n.texture.texture, textures, "a texture")) {
            material.normal = None;
        }
        if material.occlusion.is_some_and(|(t, _)| !self.index(t.texture, textures, "a texture")) {
            material.occlusion = None;
        }
        if let Some(toon) = &mut material.toon {
            if matches!(toon.ramp, Ramp::Texture(t) if !self.index(t, textures, "a texture")) {
                toon.ramp = Ramp::None;
            }
            if toon.sphere.is_some_and(|s| !self.index(s.texture, textures, "a texture")) {
                toon.sphere = None;
            }
        }
    }

    fn curve<T: Value>(&mut self, curve: &mut Curve<T>, name: &str) -> Result<()> {
        let count = curve.times.len();
        let shape = match &curve.shape {
            CurveShape::Step | CurveShape::Linear => count,
            CurveShape::Hermite { arrive, leave } if arrive.len() == count => leave.len(),
            CurveShape::Hermite { arrive, .. } => arrive.len(),
            CurveShape::Ease(ease) => ease.len(),
            CurveShape::Handles(handles) => handles.len(),
        };
        if count == 0 || curve.values.len() != count || shape != count {
            return Err(
                self.damaged(format!("a curve of the motion `{name}` has keys without a value"))
            );
        }
        let rises = curve.times.windows(2).all(|w| w[0] <= w[1]);
        if !rises || curve.times.iter().any(|t| !t.is_finite()) {
            return Err(
                self.damaged(format!("the keys of the motion `{name}` are not in order of time"))
            );
        }
        let mut broken = 0;
        let mut whole = |v: &mut T| {
            if !v.is_number() {
                *v = T::NONE;
                broken += 1;
            }
        };
        match &mut curve.shape {
            CurveShape::Step | CurveShape::Linear | CurveShape::Ease(_) => {}
            CurveShape::Hermite { arrive, leave } => {
                arrive.iter_mut().chain(leave).for_each(whole);
            }
            CurveShape::Handles(handles) => handles.iter_mut().for_each(|h| {
                whole(&mut h.before.1);
                whole(&mut h.after.1);
                for time in [&mut h.before.0, &mut h.after.0] {
                    *time = if time.is_finite() { *time } else { 0.0 };
                }
            }),
        }
        if broken > 0 {
            self.repaired("tangents that are not numbers", "The curve is flat at those keys.");
        }
        Ok(())
    }

    fn vector(&mut self, vector: &mut Vector, name: &str) -> Result<()> {
        match vector {
            Vector::Whole(curve) => {
                self.curve(curve, name)?;
                curve.values.iter_mut().for_each(|v| self.point(v, "key"));
            }
            Vector::Axes(axes) => {
                for curve in axes {
                    self.curve(curve, name)?;
                    self.numbers(&mut curve.values, "key");
                }
            }
        }
        Ok(())
    }

    fn turn(&mut self, turn: &mut Turn, name: &str) -> Result<()> {
        match turn {
            Turn::Whole(curve) => {
                self.curve(curve, name)?;
                curve.values.iter_mut().for_each(|q| self.rotation(q));
            }
            Turn::Angles(angles) => {
                let mut order = angles.order;
                order.sort_unstable();
                if order != [0, 1, 2] {
                    return Err(
                        self.damaged(format!("the motion `{name}` turns twice around one axis"))
                    );
                }
                for curve in &mut angles.axes {
                    self.curve(curve, name)?;
                    self.numbers(&mut curve.values, "key");
                }
                self.rotation(&mut angles.outer);
                self.rotation(&mut angles.inner);
            }
        }
        Ok(())
    }

    fn clip(&mut self, clip: &mut Clip, nodes: usize, morphs: usize) -> Result<()> {
        let name = clip.name.clone();
        clip.tracks.retain(|track| self.index(track.node, nodes, "a node in a motion"));
        clip.weights.retain(|track| self.index(track.morph, morphs, "a morph in a motion"));
        clip.switches.retain(|switch| self.index(switch.node, nodes, "a node in a motion"));
        for track in &mut clip.tracks {
            for vector in [&mut track.translation, &mut track.scale].into_iter().flatten() {
                self.vector(vector, &name)?;
            }
            if let Some(turn) = &mut track.rotation {
                self.turn(turn, &name)?;
            }
        }
        for track in &mut clip.weights {
            self.curve(&mut track.curve, &name)?;
            self.numbers(&mut track.curve.values, "key");
        }
        for switch in &mut clip.switches {
            self.curve(&mut switch.curve, &name)?;
        }
        if let Some(shown) = &mut clip.shown {
            self.curve(shown, &name)?;
        }
        if let Some(camera) = &mut clip.camera {
            self.vector(&mut camera.target, &name)?;
            self.turn(&mut camera.rotation, &name)?;
            for curve in [&mut camera.distance, &mut camera.view] {
                self.curve(curve, &name)?;
                self.numbers(&mut curve.values, "key");
            }
            self.curve(&mut camera.perspective, &name)?;
        }
        if let Some(light) = &mut clip.light {
            for curve in [&mut light.color, &mut light.direction] {
                self.curve(curve, &name)?;
                curve.values.iter_mut().for_each(|v| self.point(v, "key"));
            }
        }
        if !(clip.start.is_finite() && clip.end.is_finite() && clip.start <= clip.end) {
            return Err(self.damaged(format!("the motion `{name}` ends before it starts")));
        }
        Ok(())
    }
}

impl Model {
    /// Leaves out references to things that do not exist, and refuses a model whose geometry or
    /// motion cannot be right.
    pub(crate) fn checked(mut self, format: &str, source: &Source) -> Result<Self> {
        let mut check = Check { name: source.name, losses: std::mem::take(&mut self.losses) };
        self.format = format.to_owned();
        let count = self.nodes.len();
        if count > source.limits.nodes {
            return Err(Error::TooLarge(format!(
                "{}: {count} nodes, and a model may have {}",
                source.name, source.limits.nodes
            )));
        }
        for node in &mut self.nodes {
            check.optional(&mut node.parent, count, "a parent");
            check.transform(&mut node.rest);
        }
        // Every walk up ends at a root, at a node of an earlier walk, or where it has been itself.
        let mut walks = vec![0; count];
        for start in 0..count {
            let mut node = start;
            loop {
                if walks[node] == start + 1 {
                    self.nodes[node].parent = None;
                    check.repaired("a node that is its own ancestor", "It has no parent now.");
                }
                if std::mem::replace(&mut walks[node], start + 1) != 0 {
                    break;
                }
                let Some(parent) = self.nodes[node].parent else { break };
                node = parent;
            }
        }
        self.constraints.retain_mut(|constraint| match constraint {
            Constraint::Ik(ik) => {
                ik.links.retain(|link| {
                    let limits = link.limits.is_none_or(|l| l.iter().all(|v| v.is_finite()));
                    check.index(link.node, count, "a node in an IK chain") && limits
                });
                ik.step = if ik.step.is_finite() { ik.step } else { 0.0 };
                check.index(ik.goal, count, "the goal of an IK chain")
                    && check.index(ik.effector, count, "the end of an IK chain")
            }
            Constraint::Grant(grant) => {
                check.index(grant.node, count, "a node with a grant")
                    && check.index(grant.source, count, "the source of a grant")
                    && grant.share.is_finite()
            }
            Constraint::Axis { node, axis } => {
                check.index(*node, count, "a node with an axis") && axis.is_finite()
            }
            Constraint::Outside { node, .. } => check.index(*node, count, "a node"),
        });
        self.chains(&mut check);
        for skin in &mut self.skins {
            if skin.joints.len() != skin.inverse_bind.len()
                || skin.joints.iter().any(|n| *n >= count)
            {
                return Err(check.damaged("a skin has joints that do not exist".into()));
            }
            for bind in skin.inverse_bind.iter_mut().filter(|bind| !bind.is_finite()) {
                *bind = glam::Affine3A::IDENTITY;
                check.repaired(
                    "a bind matrix that is not a number",
                    "The joint does not move its skin.",
                );
            }
        }
        let (images, textures, materials) =
            (self.images.len(), self.textures.len(), self.materials.len());
        if self.textures.iter().any(|texture| texture.image >= images) {
            return Err(check.damaged("a texture has an image that does not exist".into()));
        }
        for material in &mut self.materials {
            check.material(material, textures);
        }
        for mesh in &mut self.meshes {
            check.mesh(mesh, materials)?;
        }
        // How many joints a skin needs for each mesh, which any number of nodes may show.
        let needed: Vec<usize> = self
            .meshes
            .iter()
            .map(|mesh| {
                let spheres = mesh.spheres.iter().flat_map(|sphere| sphere.joints);
                let all = mesh.influences.joints.iter().copied().chain(spheres);
                all.max().map_or(0, |joint| usize::from(joint) + 1)
            })
            .collect();
        for placement in &mut self.placements {
            let Some(mesh) = self.meshes.get(placement.mesh) else {
                return Err(check.damaged("a placement has a mesh that does not exist".into()));
            };
            check.optional(&mut placement.node, count, "a node with a mesh");
            check.optional(&mut placement.skin, self.skins.len(), "a skin");
            let joints = placement.skin.map_or(usize::MAX, |skin| self.skins[skin].joints.len());
            if needed[placement.mesh] > joints {
                return Err(check.damaged(format!(
                    "the mesh `{}` follows a joint that does not exist",
                    mesh.name
                )));
            }
        }
        self.morphs(&mut check);
        let bodies = self.bodies.len();
        for body in &mut self.bodies {
            check.optional(&mut body.node, count, "a node with a body");
            check.point(&mut body.translation, "place of a body");
            check.rotation(&mut body.rotation);
        }
        for joint in &mut self.joints {
            let [a, b] = &mut joint.bodies;
            check.optional(a, bodies, "a body in a joint");
            check.optional(b, bodies, "a body in a joint");
            check.point(&mut joint.translation, "place of a joint");
            check.rotation(&mut joint.rotation);
        }
        let morphs = self.morphs.len();
        for group in &mut self.groups {
            group.entries.retain(|entry| match entry {
                GroupEntry::Node(node) => check.index(*node, count, "a node in a group"),
                GroupEntry::Morph(morph) => check.index(*morph, morphs, "a morph in a group"),
            });
        }
        for clip in &mut self.clips {
            check.clip(clip, count, morphs)?;
        }
        self.losses = check.losses;
        Ok(self)
    }

    /// Leaves out IK chains that would take too long, whether to prepare or for every pose.
    fn chains(&mut self, check: &mut Check) {
        let count = self.nodes.len();
        let chains = self.constraints.iter().filter(|c| matches!(c, Constraint::Ik(_))).count();
        let allowance = MOST_STEPS / chains.max(1);
        let mut paths = Paths::new(count);
        self.constraints.retain_mut(|constraint| {
            let Constraint::Ik(ik) = constraint else { return true };
            let links = ik.links.len();
            // A rig looks at every node once more for each chain.
            let found = paths.find(ik, |node| self.nodes[node].parent);
            let Some((path, places)) = found.filter(|_| paths.walk(count)) else {
                check.repaired("too many IK chains, or too long ones", "The others do not reach.");
                return false;
            };
            if places.len() < links {
                let what = "links of an IK chain that are named twice or are not above its end";
                check.repaired(what, "They are left out.");
            }
            if path.len() * places.len() > allowance {
                let what = format!("an IK chain with {} links", places.len());
                check.repaired(what, "It would take too long and does not reach.");
                return false;
            }
            true
        });
    }

    fn morphs(&mut self, check: &mut Check) {
        let (count, nodes, bodies) = (self.morphs.len(), self.nodes.len(), self.bodies.len());
        let materials = self.materials.len();
        for morph in &mut self.morphs {
            if !morph.rest.is_finite() {
                morph.rest = 0.0;
            }
            match &mut morph.effect {
                MorphEffect::Shapes(shapes) => shapes.retain(|(placement, shape)| {
                    let shapes = self
                        .placements
                        .get(*placement)
                        .map_or(0, |p| self.meshes[p.mesh].shapes.len());
                    check.index(*shape, shapes, "a shape of a morph")
                }),
                MorphEffect::Bones(offsets) => offsets.retain_mut(|offset| {
                    check.point(&mut offset.translation, "move of a morph");
                    check.rotation(&mut offset.rotation);
                    check.index(offset.node, nodes, "a node of a morph")
                }),
                MorphEffect::Materials(offsets) => {
                    offsets.retain(|o| {
                        o.material
                            .is_none_or(|m| check.index(m, materials, "a material of a morph"))
                    });
                }
                MorphEffect::Group(members) | MorphEffect::Flip(members) => {
                    members.retain(|(morph, factor)| {
                        check.index(*morph, count, "a morph of a group") && factor.is_finite()
                    })
                }
                MorphEffect::Impulses(impulses) => {
                    impulses
                        .retain(|impulse| check.index(impulse.body, bodies, "a body of a morph"));
                }
            }
        }
        // Groups that contain themselves: walk down, and drop what leads back up.
        #[derive(Clone, Copy, PartialEq)]
        enum Seen {
            Not,
            Above,
            Done,
        }
        let mut seen = vec![Seen::Not; count];
        for start in 0..count {
            let mut path = vec![(start, 0)];
            while let Some((morph, at)) = path.pop() {
                let (MorphEffect::Group(members) | MorphEffect::Flip(members)) =
                    &mut self.morphs[morph].effect
                else {
                    seen[morph] = Seen::Done;
                    continue;
                };
                seen[morph] = Seen::Above;
                match members.get(at).map(|(member, _)| *member) {
                    Some(member) if seen[member] == Seen::Above => {
                        // Not a morph. All of them are taken out at the end.
                        members[at].0 = count;
                        path.push((morph, at + 1));
                        check.repaired(
                            "a group morph that contains itself",
                            "That member is left out.",
                        );
                    }
                    Some(member) => {
                        path.push((morph, at + 1));
                        if seen[member] == Seen::Not {
                            path.push((member, 0));
                        }
                    }
                    None => seen[morph] = Seen::Done,
                }
            }
        }
        for morph in &mut self.morphs {
            if let MorphEffect::Group(members) | MorphEffect::Flip(members) = &mut morph.effect {
                members.retain(|(member, _)| *member < count);
            }
        }
    }
}
