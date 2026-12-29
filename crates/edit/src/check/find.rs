//! Finds things by what they are called, how large they are and where they stand.

use super::{Bounds, Checker, Shape, Source, placement, round};
use crate::{Draft, Names, ObjectId, Result};
use glam::Vec2;
use wse3_assets::{Object, ObjectKind};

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
    pub at: Option<[f32; 3]>,
    /// Metres from the place that was asked for.
    pub far: Option<f32>,
}

impl<S: Source> Checker<S> {
    /// How large something is as it lies there, without what it is turned by.
    fn size(&mut self, object: &Object) -> Result<[f32; 3]> {
        let seen = self.looks(object)?.seen;
        let bounds = Bounds::of(seen.iter().flatten().copied());
        let size = if seen.is_empty() { glam::Vec3::ZERO } else { bounds.size() };
        Ok((size * glam::Vec3::from(object.scale).abs()).to_array().map(round))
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
            let size = self.size(object)?;
            if within && near && query.sized(size) {
                let (kind, at, far) = (object.kind, Some(object.position), far.map(round));
                found.push(Found { id: Some(id), name, kind, size, at, far });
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
            let size = self.size(&object)?;
            if query.sized(size) {
                let (name, kind) = (known.name.to_owned(), known.kind);
                found.push(Found { id: None, name, kind, size, at: None, far: None });
            }
        }
        found.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(found)
    }
}
