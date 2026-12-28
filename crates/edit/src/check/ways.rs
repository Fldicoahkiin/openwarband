//! Whether people can walk away from where they start, and what keeps them from it.

use super::{Check, Fault};
use glam::{DVec3, Vec2, Vec3};
use wse3_assets::ObjectKind;
use wse3_play::{Scene, ShapeId, Walker};
use wse3_words::say;

/// Entry points of the game hang up to 0.7 m above the floor, and a few lie a little below it.
const ABOVE: f64 = 0.5;
const BELOW: f64 = 3.0;
/// Metres from the edge of a generated ground at which the player is stopped.
const MARGIN: f32 = 24.0;
/// Whoever gets this many metres away is not shut in.
const AWAY: f64 = 15.0;
/// Things that are tried out as what closes a way, and how near they stand to it, in metres.
const SUSPECTS: usize = 12;
const BESIDE: f32 = 1.0;

impl Check<'_> {
    pub(super) fn ways(&mut self, walls: &[[Vec3; 3]]) {
        let Some((mut scene, mut shapes)) = self.people_see(walls) else {
            self.report.unchecked.push(say!(
                "there is no ground to walk on, so nobody has looked for ways",
                "没有能走的地面，所以没有检查路"
            ));
            return;
        };
        let entries = (0..self.things.len())
            .filter(|&i| self.things[i].object.kind == ObjectKind::Entry)
            .filter(|&i| {
                let id = self.things[i].id;
                let known = &self.report.findings;
                !known.iter().any(|f| f.object == id && f.fault == Fault::Outside)
            });
        let mut starts: Vec<(usize, DVec3)> = vec![];
        for i in entries.collect::<Vec<_>>() {
            let place = Vec3::from(self.things[i].object.position).as_dvec3();
            match scene.ground(place + DVec3::Z * ABOVE, ABOVE + BELOW) {
                Some(ground) => starts.push((i, place.with_z(ground.height))),
                None => {
                    let what = say!(
                        "people start here, and there is no floor within {BELOW} m below",
                        "有人从这里开始，而下面 {BELOW} 米内没有地面"
                    );
                    let help = say!("put it onto the ground", "放到地面上");
                    self.find(Fault::Unreachable, i, what, help, None);
                }
            }
        }
        starts.sort_by_key(|(i, _)| self.things[*i].object.entry);
        let walker = Walker::default();
        // Every closed area that was found, with what closes it.
        let mut areas: Vec<(Vec<DVec3>, Option<usize>)> = vec![];
        for at in 0..starts.len() {
            let (thing, foot) = starts[at];
            // To where the player starts, and from there to any other point. In a small room that is
            // all there is.
            let others = starts.iter().map(|(_, other)| *other);
            let goals: Vec<DVec3> = if at == 0 {
                others.filter(|other| other.distance(foot) > 1.0).collect()
            } else {
                others.take(1).collect()
            };
            if goals.is_empty() {
                continue;
            }
            // People who start in the same cell are shut in by the same thing.
            let known = areas.iter().find(|(area, _)| area.iter().any(|p| p.distance(foot) < 0.5));
            let (culprit, first) = match known {
                Some((_, culprit)) => (*culprit, false),
                None => {
                    let Some(area) = scene.shut_in(foot, AWAY, &goals, &walker) else { continue };
                    let culprit = self.culprit(&mut scene, &mut shapes, &area, foot, &goals);
                    areas.push((area, culprit));
                    (culprit, true)
                }
            };
            let what = say!(
                "people who start here cannot get out, and nobody gets in",
                "从这里开始的人走不出去，别处的人也走不进来"
            );
            let help = match culprit {
                Some(thing) => {
                    let (id, name) = (self.things[thing].id, &self.things[thing].name);
                    say!("move {id} {name} out of the way", "把挡路的 {id} {name} 移开")
                }
                None => say!("move it, or open a way", "移到别处，或者开一条路"),
            };
            self.find(Fault::Unreachable, thing, what, help, None);
            if let Some(culprit) = culprit.filter(|_| first) {
                let entry = self.things[thing].name.clone();
                let id = self.things[thing].id;
                let what = say!(
                    "it closes the only way to {id} {entry}",
                    "它堵住了去 {id} {entry} 的唯一一条路"
                );
                let help = say!("move it aside, or delete it", "移到旁边，或者删掉");
                self.find(Fault::Blocks, culprit, what, help, None);
                self.with(thing);
            }
        }
    }

    /// Everything that stops people. Each thing has a shape of its own, by its position in the list.
    fn people_see(&self, walls: &[[Vec3; 3]]) -> Option<(Scene, Vec<Option<ShapeId>>)> {
        let mut scene = Scene::default();
        if self.room.is_empty() && self.draft.heights().is_none() {
            return None;
        }
        scene.add_shape(walls.as_flattened(), "room");
        if let Some(heights) = self.draft.heights().filter(|_| self.scene.mesh.is_none()) {
            let squares = (0..heights.rows - 1)
                .flat_map(|row| (0..heights.columns - 1).map(move |column| (column, row)));
            let corners: Vec<Vec3> =
                squares.flat_map(|(column, row)| heights.square(column, row)).flatten().collect();
            scene.add_shape(&corners, "ground");
            let (low, high) = (Vec2::splat(MARGIN), heights.size() - MARGIN);
            let bottom = heights.lowest() - 100.0;
            let around = [low, Vec2::new(high.x, low.y), high, Vec2::new(low.x, high.y)];
            let edge: Vec<Vec3> = (0..4)
                .flat_map(|i| {
                    let (a, b) = (around[i], around[(i + 1) % 4]);
                    let [a, b, c, d] = [
                        a.extend(bottom),
                        b.extend(bottom),
                        b.extend(bottom + 1000.0),
                        a.extend(bottom + 1000.0),
                    ];
                    [a, b, c, a, c, d]
                })
                .collect();
            scene.add_shape(&edge, "edge");
        }
        let shapes = (0..self.things.len()).map(|i| self.put(&mut scene, i)).collect();
        Some((scene, shapes))
    }

    fn put(&self, scene: &mut Scene, thing: usize) -> Option<ShapeId> {
        let thing = &self.things[thing];
        let stops = super::placed(&thing.looks.stops, thing.place);
        let name = thing.id.to_string();
        (!stops.is_empty()).then(|| scene.add_shape(stops.as_flattened(), &name))
    }

    /// The thing without which people would get out of an area, if a single one closes it.
    fn culprit(
        &self,
        scene: &mut Scene,
        shapes: &mut [Option<ShapeId>],
        area: &[DVec3],
        foot: DVec3,
        goals: &[DVec3],
    ) -> Option<usize> {
        let walker = Walker::default();
        let area: Vec<Vec3> = area.iter().map(|place| place.as_vec3()).collect();
        let mut near: Vec<(usize, usize)> = (0..self.things.len())
            .filter(|&i| shapes[i].is_some())
            .filter_map(|i| {
                let bounds = self.things[i].shape.bounds()?;
                // Something that closes the area stands at its edge.
                let beside = |at: &&Vec3| at.clamp(bounds.low, bounds.high).distance(**at) < BESIDE;
                let places = area.iter().filter(beside).count();
                (places > 0).then_some((places, i))
            })
            .collect();
        // What closes a door touches few places, and a wall all around touches many.
        near.sort_unstable();
        for (_, thing) in near.into_iter().take(SUSPECTS) {
            let Some(shape) = shapes[thing].take() else { continue };
            scene.remove_shape(shape);
            let open = scene.shut_in(foot, AWAY, goals, &walker).is_none();
            shapes[thing] = self.put(scene, thing);
            if open {
                return Some(thing);
            }
        }
        None
    }
}
