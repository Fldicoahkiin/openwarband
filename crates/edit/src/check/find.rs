//! Finds things by what they are called, how large they are and where they stand.

use super::{Bounds, Checker, Shape, Source, placement, round};
use crate::{Draft, Names, ObjectId, Result};
use glam::{Vec2, Vec3};
use openwarband_assets::{Object, ObjectKind};

/// Metres that somebody can point at things from.
const FAR: f32 = 600.0;

/// What somebody looks for. Everything that is said has to be so.
#[derive(Clone, Debug, PartialEq)]
pub struct Query {
    /// Parts of the name, with spaces between them. All of them are in it.
    pub name: String,
    pub kind: Option<ObjectKind>,
    /// Metres of its longest side, at least and at most.
    pub size: [f32; 2],
    /// A place and how far from it at most.
    pub near: Option<([f32; 2], f32)>,
    /// Between these two corners.
    pub within: Option<[[f32; 2]; 2]>,
}

impl Default for Query {
    fn default() -> Self {
        let size = [0.0, f32::INFINITY];
        Self { name: String::new(), kind: None, size, near: None, within: None }
    }
}

impl Query {
    fn names(&self, name: &str) -> bool {
        let name = name.to_ascii_lowercase();
        self.name.to_ascii_lowercase().split_whitespace().all(|part| name.contains(part))
    }

    fn sized(&self, size: [f32; 3]) -> bool {
        let [low, high] = self.size;
        let longest = size.into_iter().fold(0.0, f32::max);
        longest >= low && longest <= high
    }
}

/// Something that was found: an object of the scene, or one that the module has.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub id: Option<ObjectId>,
    pub name: String,
    pub kind: ObjectKind,
    /// Its three sides in metres. All 0 if it cannot be seen.
    pub size: [f32; 3],
    /// Where its middle is, from its own origin.
    pub middle: [f32; 3],
    pub at: Option<[f32; 3]>,
    /// Metres from the place that was asked for.
    pub far: Option<f32>,
}

/// An object as it stands there: its number and the box around it.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub id: ObjectId,
    pub name: String,
    pub kind: ObjectKind,
    pub low: [f32; 3],
    pub high: [f32; 3],
}

impl<S: Source> Checker<S> {
    /// The boxes of all objects. With an eye, only of those whose middle or upper end is seen from there.
    pub fn marks(&mut self, draft: &Draft, eye: Option<[f32; 3]>) -> Result<Vec<Mark>> {
        let things = self.things(draft)?;
        let room = Shape::new(self.source.room()?.seen.to_vec());
        let hides = |from: Vec3, to: Vec3, own: usize| {
            let (way, far) = ((to - from).normalize_or(Vec3::X), from.distance(to));
            // What is in front of the thing itself, but for what it leans on.
            let most = (far - 0.3).max(0.0);
            let others = things.iter().enumerate().filter(|(i, _)| *i != own);
            let ground = draft.heights().is_some_and(|heights| {
                let steps = (most / 1.5) as usize;
                (1..steps)
                    .map(|i| from + way * (i as f32 * 1.5))
                    .any(|at| heights.has(at.truncate()) && heights.at(at.truncate()) > at.z + 0.1)
            });
            ground
                || room.ray(from, way, most).is_some()
                || others.into_iter().any(|(_, other)| other.shape.ray(from, way, most).is_some())
        };
        let marks = things.iter().enumerate().filter_map(|(i, thing)| {
            let at = Vec3::from(thing.object.position);
            let around = thing.shape.bounds().unwrap_or(Bounds { low: at, high: at });
            let (middle, top) = (around.middle(), around.middle().with_z(around.high.z));
            let seen = eye.is_none_or(|eye| {
                let eye = Vec3::from(eye);
                !hides(eye, middle, i) || !hides(eye, top, i)
            });
            let (low, high) = (around.low.into(), around.high.into());
            let (id, name, kind) = (thing.id, thing.name.clone(), thing.object.kind);
            seen.then_some(Mark { id, name, kind, low, high })
        });
        Ok(marks.collect())
    }

    /// The object that a ray meets first, and how far away. `way` has the length 1.
    pub fn pick(
        &mut self,
        draft: &Draft,
        eye: [f32; 3],
        way: [f32; 3],
    ) -> Result<Option<(ObjectId, f32)>> {
        let (eye, way) = (Vec3::from(eye), Vec3::from(way));
        let most = self.surface(draft, eye.into(), way.into())?.map_or(FAR, |at| {
            // What lies flat on the ground is still to be had.
            Vec3::from(at).distance(eye) + 0.3
        });
        let things = self.things(draft)?;
        let hits = things.iter().filter_map(|thing| {
            // What cannot be seen, such as an entry point, is a ball of half a metre.
            let at = Vec3::from(thing.object.position) + Vec3::Z * 0.5;
            let far = match thing.shape.is_empty() {
                true => {
                    let along = (at - eye).dot(way);
                    (along > 0.0 && (eye + way * along).distance(at) < 0.5).then_some(along)
                }
                false => thing.shape.ray(eye, way, most),
            };
            far.filter(|far| *far <= most).map(|far| (thing.id, far))
        });
        Ok(hits.min_by(|a, b| a.1.total_cmp(&b.1)))
    }

    /// Where a ray meets the ground, or in a room its floor and walls.
    pub fn surface(
        &mut self,
        draft: &Draft,
        eye: [f32; 3],
        way: [f32; 3],
    ) -> Result<Option<[f32; 3]>> {
        const STEP: f32 = 0.5;
        let (eye, way) = (Vec3::from(eye), Vec3::from(way));
        let room = Shape::new(self.source.room()?.seen.to_vec());
        if !room.is_empty() {
            return Ok(room.ray(eye, way, FAR).map(|far| (eye + way * far).into()));
        }
        let Some(heights) = draft.heights() else { return Ok(None) };
        let below = |far: f32| {
            let at = eye + way * far;
            heights.has(at.truncate()) && at.z < heights.at(at.truncate())
        };
        let first = (1..(FAR / STEP) as usize).map(|i| i as f32 * STEP).find(|far| below(*far));
        Ok(first.map(|far| {
            let (mut above, mut under) = (far - STEP, far);
            for _ in 0..12 {
                let middle = (above + under) / 2.0;
                if below(middle) { under = middle } else { above = middle }
            }
            (eye + way * under).into()
        }))
    }

    /// How large something is as it lies there, without what it is turned by.
    /// Where its middle is comes with it.
    fn size(&mut self, object: &Object) -> Result<[[f32; 3]; 2]> {
        let seen = self.looks(object)?.seen;
        if seen.is_empty() {
            return Ok([[0.0; 3]; 2]);
        }
        let (bounds, scale) =
            (Bounds::of(seen.iter().flatten().copied()), Vec3::from(object.scale));
        Ok([bounds.size() * scale.abs(), bounds.middle() * scale].map(|v| v.to_array().map(round)))
    }

    /// Objects of a scene, the nearest first if a place is asked for, and else in the order of the file.
    pub fn objects(&mut self, draft: &Draft, query: &Query) -> Result<Vec<Found>> {
        let mut found = vec![];
        for (id, object) in draft.objects() {
            let name = draft.names().what(object).to_string();
            if !query.names(&name) || query.kind.is_some_and(|kind| kind != object.kind) {
                continue;
            }
            // Its middle, or the point where it is if it cannot be seen.
            let looks = self.looks(object)?;
            let shape = Shape::new(super::placed(&looks.seen, placement(object)));
            let place = Vec2::from([object.position[0], object.position[1]]);
            let far = query.near.map(|(near, _)| match shape.bounds() {
                Some(b) => {
                    let near = Vec2::from(near);
                    near.distance(near.clamp(b.low.truncate(), b.high.truncate()))
                }
                None => place.distance(near.into()),
            });
            let within = query.within.is_none_or(|[a, b]| {
                let (low, high) = (Vec2::from(a).min(b.into()), Vec2::from(a).max(b.into()));
                place.cmpge(low).all() && place.cmple(high).all()
            });
            let near = far.zip(query.near).is_none_or(|(far, (_, most))| far <= most);
            let [size, middle] = self.size(object)?;
            if within && near && query.sized(size) {
                let (kind, at, far) = (object.kind, Some(object.position), far.map(round));
                found.push(Found { id: Some(id), name, kind, size, middle, at, far });
            }
        }
        found.sort_by(|a, b| a.far.unwrap_or(0.0).total_cmp(&b.far.unwrap_or(0.0)));
        Ok(found)
    }

    /// Props, items and plants that the module has, in the order of their names. What has no mesh, such as
    /// a barrier, has no size.
    pub fn known(&mut self, names: &Names, query: &Query) -> Result<Vec<Found>> {
        let mut found = vec![];
        for known in names.all() {
            if !query.names(known.name) || query.kind.is_some_and(|kind| kind != known.kind) {
                continue;
            }
            let object = Object {
                kind: known.kind,
                name: known.name.to_owned(),
                number: known.number,
                axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                position: [0.0; 3],
                scale: [1.0; 3],
                entry: 0,
                variation: 0,
            };
            let [size, middle] = self.size(&object)?;
            if query.sized(size) {
                let (name, kind) = (known.name.to_owned(), known.kind);
                found.push(Found { id: None, name, kind, size, middle, at: None, far: None });
            }
        }
        found.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(found)
    }
}
