//! What stands in the way in a place: the ground, and the collision bodies that the tables of the
//! module name for the room, for props and for plants.
//!
//! A prop or a plant without a body stops nobody. In the game's own tables these are carpets, food,
//! flags, smoke, houses far away, and plants that have no trunk.

use crate::{
    ground::Soils,
    place::{Placed, placement},
};
use anyhow::{Context, Result};
use glam::{Affine3A, Quat, Vec2, Vec3};
use openwarband_assets::{BodyShape, Error, Library, ObjectKind};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    f32::consts::{FRAC_PI_4, PI, TAU},
};

/// Kind of a prop, the last byte of its flags, that only stops soldiers who are led by the game. In
/// the table of Native it has the four props that are called `spr_ai_limiter`.
const FOR_SOLDIERS: u64 = 8;
/// Those that only stop people: `barrier`, `barrier_leave`, `barrier3d`, `player_limiter` and `ai_limiter3d`.
const UNSEEN: [u64; 5] = [9, 10, 12, 13, 14];

/// One thing that stands in a place, with the corners of the box around what stops people.
#[derive(Clone, Debug)]
pub struct Object {
    pub name: String,
    pub low: Vec3,
    pub high: Vec3,
}

#[derive(Debug, Default)]
pub struct Solid {
    /// Three corners make a triangle.
    pub corners: Vec<Vec3>,
    /// What each triangle belongs to, as an index into `things`.
    pub owners: Vec<u32>,
    /// Kinds of ground, and names of props, plants and rooms. `edge` is where the player's way ends.
    pub things: Vec<String>,
    /// Those of them that only stop people and are nothing to see, by their places in the list.
    pub unseen: BTreeSet<u32>,
    /// What of the scene each triangle belongs to: nothing in particular, the bare ground, or a thing of its
    /// file, counted from 2 on.
    pub parts: Vec<u32>,
    part: u32,
    /// Props and plants, in the order of the file.
    pub objects: Vec<Object>,
    /// What was put up and what was left out, with how often.
    pub counts: BTreeMap<&'static str, u32>,
}

/// Sides of a round body. Its corners lie as far outside of the true surface as the middles of the
/// sides lie inside, which is 1.7 % of the radius.
const SIDES: usize = 12;

/// A tube around Z with round ends, from `low` to `high`. Both at the same height make a ball.
fn tube(radius: f32, low: f32, high: f32) -> Vec<Vec3> {
    let radius = radius * 2.0 / (1.0 + (PI / SIDES as f32).cos());
    let ring = |z: f32, bend: f32, side: usize| {
        let (y, x) = (side as f32 * TAU / SIDES as f32).sin_cos();
        Vec3::new(x, y, 0.0) * radius * bend.cos() + Vec3::Z * (z + radius * bend.sin())
    };
    let rings = [(low, -2.0), (low, -1.0), (low, 0.0), (high, 0.0), (high, 1.0), (high, 2.0)];
    let mut corners = vec![];
    for pair in rings.windows(2) {
        let [(z0, bend0), (z1, bend1)] = [pair[0], pair[1]].map(|(z, b)| (z, b * FRAC_PI_4));
        for side in 0..SIDES {
            let (a, b) = (ring(z0, bend0, side), ring(z0, bend0, side + 1));
            let (c, d) = (ring(z1, bend1, side + 1), ring(z1, bend1, side));
            corners.extend([a, b, c, a, c, d]);
        }
    }
    corners
}

/// Corners of a shape's triangles, in the space of the body.
fn triangles(shape: &BodyShape) -> Vec<Vec3> {
    match shape {
        BodyShape::Surface { points, triangles } => {
            triangles.iter().flatten().map(|&corner| points[corner as usize].into()).collect()
        }
        BodyShape::Sphere { center, radius } => {
            tube(*radius, 0.0, 0.0).iter().map(|corner| *corner + Vec3::from(*center)).collect()
        }
        BodyShape::Capsule { ends, radius } => {
            let [low, high] = ends.map(Vec3::from);
            let way = high - low;
            let turn = Quat::from_rotation_arc(Vec3::Z, way.normalize_or(Vec3::Z));
            tube(*radius, 0.0, way.length()).iter().map(|corner| low + turn * *corner).collect()
        }
    }
}

impl Solid {
    fn thing(&mut self, name: &str) -> u32 {
        let known = self.things.iter().position(|thing| thing == name);
        known.unwrap_or_else(|| {
            self.things.push(name.to_owned());
            self.things.len() - 1
        }) as u32
    }

    fn add(&mut self, owner: u32, corners: impl IntoIterator<Item = Vec3>) {
        self.corners.extend(corners);
        self.owners.resize(self.corners.len() / 3, owner);
        self.parts.resize(self.corners.len() / 3, self.part);
    }

    /// Walls without a thickness between which the player stays.
    fn limits(&mut self, low: Vec2, high: Vec2, bottom: f32) {
        let owner = self.thing("edge");
        self.unseen.insert(owner);
        let (bottom, top) = (bottom - 100.0, bottom + 1000.0);
        let around = [low, Vec2::new(high.x, low.y), high, Vec2::new(low.x, high.y)];
        for i in 0..4 {
            let (a, b) = (around[i], around[(i + 1) % 4]);
            let [a, b, c, d] = [a.extend(bottom), b.extend(bottom), b.extend(top), a.extend(top)];
            self.add(owner, [a, b, c, a, c, d]);
        }
    }

    /// The ground with what is painted on it: each square has the name of the kind that covers most
    /// of it.
    fn ground(&mut self, placed: &Placed) {
        let Some(heights) = &placed.heights else { return };
        let Soils { names, squares, .. } = &placed.soils;
        let columns = heights.columns - 1;
        self.part = 1;
        for (i, &(kind, painted)) in squares.iter().enumerate() {
            let owner = self.thing(if painted { &names[usize::from(kind)] } else { "ground" });
            self.add(owner, heights.square(i % columns, i / columns).into_iter().flatten());
        }
        self.part = 0;
        let [low, high] = heights.limits;
        self.limits(low, high, heights.lowest());
    }

    /// Collects everything that stops people in a place that has been put up. What the module names
    /// and does not have goes on the list of what is missing.
    pub fn new(
        library: &Library,
        placed: &Placed,
        missing: &mut BTreeMap<String, u32>,
    ) -> Result<Self> {
        let mut solid = Self::default();
        let mut known: HashMap<String, Option<Vec<Vec3>>> = HashMap::new();
        let mut body = |solid: &mut Self, name: &str, owner: &str, place: Affine3A| {
            if !known.contains_key(name) {
                let corners = match library.body(name) {
                    Ok(shapes) => Some(shapes.iter().flat_map(triangles).collect()),
                    Err(Error::Missing { .. }) => None,
                    Err(error) => return Err(error).with_context(|| format!("body {name}")),
                };
                known.insert(name.to_owned(), corners);
            }
            let Some(corners) = &known[name] else {
                *missing.entry(format!("collision body {name}")).or_default() += 1;
                return Ok(());
            };
            let owner = solid.thing(owner);
            // A place that mirrors turns triangles inside out.
            let turned = place.matrix3.determinant() < 0.0;
            solid.add(
                owner,
                corners.as_chunks::<3>().0.iter().flat_map(|&[a, b, c]| {
                    let [b, c] = if turned { [c, b] } else { [b, c] };
                    [a, b, c].map(|corner| place.transform_point3(corner))
                }),
            );
            Ok(())
        };
        let scene = &placed.site;
        solid.ground(placed);
        if let Some(name) = &scene.body {
            body(&mut solid, name, &scene.name, Affine3A::IDENTITY)?;
            if placed.heights.is_none() {
                let [low, high] = scene.limits.map(Vec2::from);
                solid.limits(low, high, 0.0);
            }
        }
        // Some scenes have no file: nothing was put into them.
        let objects = library.scene_file(&scene.name).map(|file| file.objects).unwrap_or_default();
        for (n, object) in objects.iter().enumerate() {
            solid.part = n as u32 + 2;
            let (name, kind) = match object.kind {
                ObjectKind::Prop => {
                    // What has no kind in the module is on the list of what is missing already.
                    let Ok(prop) = library.prop(&object.name) else { continue };
                    if prop.flags & 0xff == FOR_SOLDIERS {
                        *solid.counts.entry("limits for soldiers, left out").or_default() += 1;
                        continue;
                    }
                    if UNSEEN.contains(&(prop.flags & 0xff)) {
                        let owner = solid.thing(&object.name);
                        solid.unseen.insert(owner);
                    }
                    (&prop.body, "props")
                }
                ObjectKind::Plant => {
                    let Ok(plant) = library.plant(&object.name) else { continue };
                    let Some(last) = plant.bodies.len().checked_sub(1) else { continue };
                    (&plant.bodies[(object.entry as usize).min(last)], "plants")
                }
                _ => continue,
            };
            let Some(name) = name else {
                *solid.counts.entry("without a body").or_default() += 1;
                continue;
            };
            let before = solid.corners.len();
            body(&mut solid, name, &object.name, placement(object))?;
            let corners = solid.corners[before..].iter();
            if let Some(low) = corners.clone().copied().reduce(Vec3::min) {
                let high = corners.fold(low, |high, corner| high.max(*corner));
                solid.objects.push(Object { name: object.name.clone(), low, high });
            }
            *solid.counts.entry(kind).or_default() += 1;
        }
        Ok(solid)
    }
}

/// The triangles that stop people at each prop of the module, by its number. Three corners make one.
pub fn bodies(library: &Library) -> Vec<Vec<Vec3>> {
    let body = |name: &String| library.body(name).ok();
    let corners = |shapes: Vec<BodyShape>| shapes.iter().flat_map(triangles).collect();
    let props = library.props.iter().map(|prop| prop.body.as_ref().and_then(body));
    props.map(|shapes| shapes.map(corners).unwrap_or_default()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_capsule_of_triangles_is_as_thick_as_the_true_one() {
        let ends = [[1.0, 2.0, 3.0], [4.0, 2.0, 7.0]];
        let corners = triangles(&BodyShape::Capsule { ends, radius: 0.5 });
        let [low, high] = ends.map(Vec3::from);
        let along = (high - low).normalize();
        let away = |point: Vec3| {
            let at = (point - low).dot(along).clamp(0.0, 5.0);
            point.distance(low + along * at)
        };
        let far = corners.iter().map(|&corner| away(corner)).fold(0.0, f32::max);
        let middles = corners.as_chunks::<3>().0.iter().map(|[a, b, c]| (a + b + c) / 3.0);
        let near = middles.map(away).fold(f32::INFINITY, f32::min);
        assert!((0.505..0.51).contains(&far) && near > 0.45, "{near} to {far}");
    }
}
