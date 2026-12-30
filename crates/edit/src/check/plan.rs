//! Works out where the things of an [`Arrange`] go.

use super::{Bounds, Checker, Shape, Source, Thing, placed, placement, round, shape::Triangle};
use crate::{
    Angles, Command, Draft, Height, Problem, Result, Spot, Turn, What,
    arrange::{Arrange, Count, Facing, How},
};
use glam::{Mat3, Quat, Vec2, Vec3, Vec3Swizzles};
use openwarband_assets::{Object, ObjectKind};
use openwarband_words::{Words, say};
use std::f32::consts::TAU;

/// Things that one line can stand for.
const MOST: usize = 2000;
/// Metres around somebody who starts somewhere that stay free.
const ROOM: f32 = 0.5;
/// Metres to walls that something can be put against.
const REACH: f32 = 50.0;

/// What a line stands for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub commands: Vec<Command>,
    /// Where something would have gone, and why it does not.
    pub left_out: Vec<([f32; 2], Words)>,
}

/// A place for one thing, before the ground and its size are known.
struct Place {
    middle: Vec2,
    /// Where its front points, as a direction of length 1.
    front: Vec2,
}

/// One of the things to choose from.
struct Kind {
    what: What,
    object: Object,
    /// What can be seen of it for each way it looks, and the box around that.
    looks: Vec<(super::Triangles, Bounds)>,
}

/// The same number from 0 to 1 for the same seed, thing and purpose, whatever else happens.
fn chance(seed: u32, thing: usize, purpose: u32) -> f32 {
    // SplitMix64 by Steele, Lea and Flood.
    let mut z = u64::from(seed) << 32 ^ (thing as u64) << 8 ^ u64::from(purpose);
    for _ in 0..2 {
        z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
        z = (z ^ z >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ z >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
    }
    (z >> 40) as f32 / (1u64 << 24) as f32
}

fn wrong(what: Words, help: Words) -> Problem {
    Problem::new("bad_arrangement", what, help)
}

/// Points at even distances along a line, with the way it goes there.
struct Line<'a> {
    points: &'a [[f32; 2]],
    length: f32,
}

impl<'a> Line<'a> {
    fn new(points: &'a [[f32; 2]]) -> Self {
        let length = points.windows(2).map(|p| Vec2::from(p[0]).distance(p[1].into())).sum();
        Self { points, length }
    }

    fn at(&self, metres: f32) -> Vec2 {
        let mut left = metres.clamp(0.0, self.length);
        for pair in self.points.windows(2) {
            let (from, to) = (Vec2::from(pair[0]), Vec2::from(pair[1]));
            let far = from.distance(to);
            if left <= far && far > 0.0 {
                return from.lerp(to, left / far);
            }
            left -= far;
        }
        self.points.last().copied().unwrap_or_default().into()
    }

    /// The part from here to there, as its middle and its direction.
    fn part(&self, from: f32, to: f32) -> (Vec2, Vec2) {
        let (a, b) = (self.at(from), self.at(to));
        ((a + b) * 0.5, (b - a).normalize_or(Vec2::X))
    }
}

fn is_inside(points: &[[f32; 2]], place: Vec2) -> bool {
    let mut inside = false;
    for (i, a) in points.iter().enumerate() {
        let (a, b) = (Vec2::from(*a), Vec2::from(points[(i + 1) % points.len()]));
        if (a.y > place.y) != (b.y > place.y)
            && place.x < (b.x - a.x) * (place.y - a.y) / (b.y - a.y) + a.x
        {
            inside = !inside;
        }
    }
    inside
}

/// How wide something is across a direction, when its front points somewhere.
fn width(size: Vec3, front: Vec2, along: Vec2) -> f32 {
    size.x * front.perp_dot(along).abs() + size.y * front.dot(along).abs()
}

impl<S: Source> Checker<S> {
    /// Where the things of a line go in a draft as it is now.
    pub fn plan(&mut self, draft: &Draft, line: &Arrange) -> Result<Plan> {
        let kinds =
            line.what.iter().map(|what| self.kind(draft, what)).collect::<Result<Vec<_>>>()?;
        if kinds.is_empty() {
            return Err(wrong(
                say!("nothing is named that could be put there", "没有写要放什么"),
                say!("name one or more, with commas between them", "写一个或几个名称，用逗号隔开"),
            ));
        }
        let things = self.things(draft)?;
        let room = self.source.room()?;
        let floor = if room.stops.is_empty() { &room.seen } else { &room.stops };
        let planner = Planner {
            line,
            draft,
            limits: self.limits(draft),
            floor: Shape::new(floor.to_vec()),
            walls: Shape::new(room.seen.to_vec()),
            things,
            kinds,
        };
        planner.plan()
    }

    fn kind(&mut self, draft: &Draft, what: &What) -> Result<Kind> {
        let (kind, name, number) = draft.names().resolve(what)?;
        if matches!(kind, ObjectKind::Entry | ObjectKind::Passage | ObjectKind::Unused) {
            return Err(wrong(
                say!("{what} cannot be put there many times", "{what} 不能这样一次放很多个"),
                say!("use place for each of them", "请用 place 一个一个放"),
            ));
        }
        let mut object = Object {
            kind,
            name,
            number,
            axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            position: [0.0; 3],
            scale: [1.0; 3],
            entry: 0,
            variation: 0,
        };
        let mut looks = vec![];
        for entry in 0..self.source.variants(&object).max(1) {
            object.entry = entry;
            let found = self.looks(&object)?;
            if found.missing {
                let name = &object.name;
                return Err(wrong(
                    say!("the module has no mesh for {name}", "模组里没有 {name} 的网格"),
                    say!("take another one", "换一个"),
                ));
            }
            let seen = if found.seen.is_empty() { found.stops } else { found.seen };
            let bounds = Shape::new(seen.to_vec()).bounds();
            let none = Bounds { low: Vec3::ZERO, high: Vec3::ZERO };
            looks.push((seen, bounds.unwrap_or(none)));
        }
        object.entry = 0;
        Ok(Kind { what: what.clone(), object, looks })
    }
}

struct Planner<'a> {
    line: &'a Arrange,
    draft: &'a Draft,
    limits: [Vec2; 2],
    /// What people stand on in a room, and what is seen of it.
    floor: Shape,
    walls: Shape,
    things: Vec<Thing>,
    kinds: Vec<Kind>,
}

impl Planner<'_> {
    fn chance(&self, thing: usize, purpose: u32) -> f32 {
        chance(self.line.seed, thing, purpose)
    }

    /// The largest size of the things that are named.
    fn size(&self) -> Vec3 {
        let sizes = self.kinds.iter().flat_map(|kind| &kind.looks).map(|(_, bounds)| bounds.size());
        sizes.fold(Vec3::splat(0.05), Vec3::max) * self.line.scale
    }

    fn plan(&self) -> Result<Plan> {
        let mut plan = Plan::default();
        let places = self.places(&mut plan)?;
        // Those that this line has put there already. In a ring or a row they stand side by side, and
        // in an area they are apart.
        let mut own: Vec<(Shape, Vec2)> = vec![];
        let area = matches!(self.line.how, How::Disc { .. } | How::Inside { .. });
        for (i, place) in places.iter().enumerate() {
            if self.is_open(place) {
                continue;
            }
            let (command, object, seen) = match self.put(i, place) {
                Ok(put) => put,
                Err(why) => {
                    plan.left_out.push((place.middle.into(), why));
                    continue;
                }
            };
            let shape = Shape::new(placed(seen, placement(&object)));
            if !self.line.crowded {
                let own = own.iter().map(|(shape, _)| shape).filter(|_| area);
                if let Some(why) = self.taken(&shape, object.kind, own) {
                    plan.left_out.push((place.middle.into(), why));
                    continue;
                }
            }
            own.push((shape, place.middle));
            plan.commands.push(command);
        }
        Ok(plan)
    }

    /// Whether this part is to stay free.
    fn is_open(&self, place: &Place) -> bool {
        let middle = match &self.line.how {
            How::Ring { middle, .. } | How::Disc { middle, .. } => Some(Vec2::from(*middle)),
            _ => None,
        };
        let size = self.size();
        self.line.open.iter().any(|&(to, wide)| {
            let to = Vec2::from(to);
            let Some(middle) = middle else {
                let half =
                    width(size, place.front, (place.middle - to).normalize_or(Vec2::X)) / 2.0;
                return place.middle.distance(to) < wide / 2.0 + half;
            };
            // A way from the middle to there.
            let along = (to - middle).normalize_or(Vec2::X);
            let from = place.middle - middle;
            let half = width(size, place.front, along.perp()) / 2.0;
            from.dot(along) > 0.0 && from.perp_dot(along).abs() < wide / 2.0 + half
        })
    }

    fn count(&self, length: f32, each: f32) -> Result<usize> {
        let count = match self.line.count {
            Count::Close => (length / each).round().max(1.0),
            Count::Every(metres) => (length / metres).round().max(1.0),
            Count::Of(count) => count as f32,
        };
        if count <= MOST as f32 && count.is_finite() {
            return Ok(count as usize);
        }
        Err(too_many(count))
    }

    fn places(&self, plan: &mut Plan) -> Result<Vec<Place>> {
        let turned = Vec2::from_angle(self.line.turned.to_radians() as f32);
        let size = self.size();
        match &self.line.how {
            How::Ring { middle, radius } => {
                let middle = Vec2::from(*middle);
                let each = width(size, turned, Vec2::X);
                let count = self.count(TAU * radius, each)?;
                Ok((0..count)
                    .map(|i| {
                        let out = Vec2::from_angle(i as f32 / count as f32 * TAU);
                        let place = middle + out * radius;
                        let front = self.front(place, middle, -out, -out.perp());
                        Place { middle: place, front: turned.rotate(front) }
                    })
                    .collect())
            }
            How::Row { points, beside } => {
                let line = Line::new(points);
                // The longer side goes along the line.
                let long = size.x >= size.y;
                let front = |along: Vec2| if long { along.perp() } else { along };
                let each = width(size, turned.rotate(front(Vec2::X)), Vec2::X);
                let count = self.count(line.length, each)?;
                let mut places = vec![];
                for beside in if beside.is_empty() { &[0.0][..] } else { beside } {
                    for i in 0..count {
                        let (middle, along) = match self.line.count {
                            // As parts that meet at their ends.
                            Count::Close => {
                                let part = line.length / count as f32;
                                line.part(i as f32 * part, (i + 1) as f32 * part)
                            }
                            _ => {
                                let share = match count {
                                    1 => 0.5,
                                    _ => i as f32 / (count - 1) as f32,
                                };
                                let at = share * line.length;
                                (line.at(at), line.part(at - 0.5, at + 0.5).1)
                            }
                        };
                        let place = middle + along.perp() * *beside;
                        let side = if *beside < 0.0 { along.perp() } else { -along.perp() };
                        let front = match self.line.facing {
                            None => front(along),
                            Some(_) => self.front(place, middle, side, along),
                        };
                        places.push(Place { middle: place, front: turned.rotate(front) });
                    }
                }
                Ok(places)
            }
            How::Disc { middle, radius } => {
                let low = Vec2::from(*middle) - *radius;
                let within = |place: Vec2| place.distance(Vec2::from(*middle)) <= *radius;
                let area = radius * radius * TAU / 2.0;
                self.scatter([low, low + *radius * 2.0], area, turned, middle, within, plan)
            }
            How::Inside { points } => {
                let corners = points.iter().copied().map(Vec2::from);
                let low = corners.clone().fold(Vec2::INFINITY, Vec2::min);
                let high = corners.clone().fold(Vec2::NEG_INFINITY, Vec2::max);
                let middle = corners.sum::<Vec2>() / points.len() as f32;
                let twice = (0..points.len()).map(|i| {
                    let next = points[(i + 1) % points.len()];
                    Vec2::from(points[i]).perp_dot(next.into())
                });
                let area = twice.sum::<f32>().abs() / 2.0;
                let within = |place: Vec2| is_inside(points, place);
                self.scatter([low, high], area, turned, &middle.into(), within, plan)
            }
            How::Against { what, from } => self.against(what.as_ref(), (*from).into(), turned),
        }
    }

    /// The front of something at a place, which belongs to a middle.
    fn front(&self, place: Vec2, middle: Vec2, inwards: Vec2, along: Vec2) -> Vec2 {
        match self.line.facing {
            None | Some(Facing::In) => inwards,
            Some(Facing::Out) => -inwards,
            Some(Facing::Along) => along,
            Some(Facing::To(to)) => (Vec2::from(to) - place).normalize_or(middle - place),
        }
    }

    /// Places by chance that keep a distance from each other.
    fn scatter(
        &self,
        [low, high]: [Vec2; 2],
        area: f32,
        turned: Vec2,
        middle: &[f32; 2],
        within: impl Fn(Vec2) -> bool,
        plan: &mut Plan,
    ) -> Result<Vec<Place>> {
        /// Tries for each one that is wanted.
        const TRIES: usize = 60;
        let size = self.size();
        let (apart, wanted) = match self.line.count {
            Count::Close => {
                let apart = size.xy().length();
                (apart, area / (apart * apart) * 1.2)
            }
            Count::Every(metres) => (metres, area / (metres * metres) * 1.2),
            // Not all the same, and not two in one place.
            Count::Of(count) => ((area / count.max(1) as f32).sqrt() * 0.6, count as f32),
        };
        if !(wanted <= MOST as f32 && wanted.is_finite()) {
            return Err(too_many(wanted));
        }
        let wanted = wanted.ceil() as usize;
        let mut places: Vec<Place> = vec![];
        for i in 0..wanted * TRIES {
            let share = Vec2::new(self.chance(i, 10), self.chance(i, 11));
            let place = low + (high - low) * share;
            if !within(place) || places.iter().any(|other| other.middle.distance(place) < apart) {
                continue;
            }
            let by_chance = Vec2::from_angle(self.chance(i, 12) * TAU);
            let middle = Vec2::from(*middle);
            let front = match self.line.facing {
                None | Some(Facing::Along) => by_chance,
                Some(_) => {
                    let inwards = (middle - place).normalize_or(Vec2::Y);
                    self.front(place, middle, inwards, by_chance)
                }
            };
            places.push(Place { middle: place, front: turned.rotate(front) });
            if places.len() == wanted {
                break;
            }
        }
        if let Count::Of(count) = self.line.count
            && places.len() < count as usize
        {
            let room = places.len();
            let why = say!(
                "there is only room for {room} of {count} at this distance",
                "按这样的间隔，{count} 个里只放得下 {room} 个"
            );
            plan.left_out.push((*middle, why));
        }
        Ok(places)
    }

    /// Beside the wall that is nearest to a place, or beside one object.
    fn against(
        &self,
        what: Option<&crate::command::Target>,
        from: Vec2,
        turned: Vec2,
    ) -> Result<Vec<Place>> {
        const WAYS: usize = 72;
        let wanted = what.map(|target| target.id);
        if let Some(target) = what
            && self.draft.object(target.id).is_none()
        {
            let id = target.id;
            return Err(wrong(
                say!("there is no object {id}", "没有物件 {id}"),
                say!("list the objects", "列出物件看看"),
            ));
        }
        let foot = self.ground(from).ok_or_else(|| {
            let [x, y] = from.to_array();
            wrong(
                say!("there is no ground at {x} {y}", "{x} {y} 那里没有地面"),
                say!("give a place where somebody can stand", "写一个能站人的位置"),
            )
        })?;
        // How far, where, and the way that the wall looks.
        let mut best: Option<(f32, Vec2, Vec2)> = None;
        for height in [0.4, 1.0, 1.6] {
            let eye = from.extend(foot + height);
            for i in 0..WAYS {
                let way = Vec2::from_angle(i as f32 / WAYS as f32 * TAU).extend(0.0);
                let nothing = (REACH, Vec3::ZERO, None);
                let room = self.walls.hit(eye, way, REACH).map(|(far, normal)| (far, normal, None));
                let things = self.things.iter().filter_map(|thing| {
                    let (far, normal) = thing.shape.hit(eye, way, REACH)?;
                    Some((far, normal, Some(thing.id)))
                });
                let first = things.chain(room).fold(nothing, |a, b| if b.0 < a.0 { b } else { a });
                let (far, normal, id) = first;
                let upright = normal.z.abs() < 0.5 && normal != Vec3::ZERO;
                if upright && (wanted.is_none() || wanted == id) && best.is_none_or(|b| far < b.0) {
                    let away = normal.xy().normalize_or(-way.xy());
                    let away = if away.dot(way.xy()) > 0.0 { -away } else { away };
                    best = Some((far, (eye + way * far).xy(), away));
                }
            }
        }
        let Some((_, hit, away)) = best else {
            return Err(wrong(
                say!("no wall is seen from there", "从那里看不到墙"),
                say!("give a place in front of it", "写一个在它前面的位置"),
            ));
        };
        let front = turned.rotate(self.front(hit, hit + away, away, away.perp()));
        let deep = width(self.size(), front, away);
        Ok(vec![Place { middle: hit + away * (deep / 2.0 + 0.02), front }])
    }

    /// How high somebody stands at a place.
    fn ground(&self, place: Vec2) -> Option<f32> {
        if self.floor.is_empty() {
            let heights = self.draft.heights()?;
            return heights.has(place).then(|| heights.at(place));
        }
        let level = self.line.level.unwrap_or_else(|| self.level());
        self.floor.ray(place.extend(level), Vec3::NEG_Z, REACH).map(|far| level - far)
    }

    /// In a room, floors are looked for from a metre above where the player starts.
    fn level(&self) -> f32 {
        let entries = self.things.iter().filter(|thing| thing.object.kind == ObjectKind::Entry);
        let first = entries.min_by_key(|thing| thing.object.entry);
        first.map_or(1.0, |thing| thing.object.position[2] + 1.0)
    }

    /// The command for one thing at its place, and what will stand there. The error is why it cannot.
    fn put(
        &self,
        i: usize,
        place: &Place,
    ) -> std::result::Result<(Command, Object, &[Triangle]), Words> {
        let line = self.line;
        let kind = match line.how {
            How::Disc { .. } | How::Inside { .. } => {
                (self.chance(i, 1) * self.kinds.len() as f32) as usize
            }
            _ => i % self.kinds.len(),
        };
        let kind = &self.kinds[kind];
        let variant = (self.chance(i, 2) * kind.looks.len() as f32) as usize;
        let (seen, bounds) = &kind.looks[variant];
        let around = |purpose| self.chance(i, purpose) * 2.0 - 1.0;
        let [low, high] = line.vary.scale;
        let scale = round(line.scale * (low + (high - low) * self.chance(i, 3)));
        let shift = Vec2::new(around(4), around(5)) * line.vary.shift;
        let turn = f64::from(around(6)) * line.vary.turn;
        // The front is the Y axis, so it points to 90 degrees when nothing is turned.
        let yaw = f64::from(place.front.to_angle()).to_degrees() - 90.0 + turn;
        let yaw = tenth((yaw + 180.0).rem_euclid(360.0) - 180.0);
        let middle = place.middle + shift;
        let below = |place: Vec2| {
            self.ground(place).ok_or_else(|| say!("there is no ground", "那里没有地面"))
        };
        let foot = Vec3::new(bounds.middle().x, bounds.middle().y, 0.0) * scale;
        let half = bounds.size().xy() * scale / 2.0;
        let flat = Angles { yaw, ..Angles::default() };
        let corners = |turn: &Mat3, middle: Vec2| {
            [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (0.0, 0.0)]
                .map(|(x, y)| middle + (*turn * Vec3::new(half.x * x, half.y * y, 0.0)).xy())
        };
        let axes = |angles: Angles| Mat3::from_cols_array_2d(&angles.axes());
        let level = axes(flat);
        let heights = corners(&level, middle)
            .iter()
            .map(|corner| below(*corner))
            .collect::<std::result::Result<Vec<f32>, Words>>()?;
        let angles = if line.tilted {
            let [a, b, c, d] = [0, 1, 2, 3].map(|i| heights[i]);
            // How much the ground rises along its right and its front.
            let right = Vec3::new(half.x * 2.0, 0.0, (b + c - a - d) / 2.0).normalize_or(Vec3::X);
            let front = Vec3::new(0.0, half.y * 2.0, (c + d - a - b) / 2.0).normalize_or(Vec3::Y);
            let up = level * right.cross(front).normalize();
            let lean = Quat::from_rotation_arc(Vec3::Z, up);
            let leaning = Angles::of(&(Mat3::from_quat(lean) * level).to_cols_array_2d());
            Angles {
                yaw: tenth(leaning.yaw),
                pitch: tenth(leaning.pitch),
                roll: tenth(leaning.roll),
            }
        } else {
            flat
        };
        let highest = heights.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let lowest = heights.iter().copied().fold(f32::INFINITY, f32::min);
        let (drop, high) = (highest - lowest, bounds.size().z * scale);
        if !line.tilted && !line.crowded && drop > (high * 0.4).max(0.4) {
            return Err(say!(
                "the ground falls by {drop:.1} m under it; write tilted, or take a place that is more level",
                "它下面的地面高低差 {drop:.1} 米；加上 tilted，或者换个平一些的地方"
            ));
        }
        let turn = axes(angles);
        // Its middle stands there, wherever its own origin is.
        let origin = middle.extend(0.0) - turn * foot;
        let [x, y] = [origin.x, origin.y].map(|v| (v * 100.0).round() / 100.0);
        let z = if line.tilted { heights[4] - (turn * foot).z } else { lowest };
        // Its lowest point may lie above or below its origin. What hangs over it stays so.
        let z = z + line.above - bounds.low.z.max(0.0) * scale;
        let here = below(Vec2::new(x, y))?;
        let spot = if self.floor.is_empty() {
            let above = round(z - here);
            Height::Ground(if above.abs() < 0.005 { 0.0 } else { above })
        } else {
            Height::At(round(z))
        };
        let height = match spot {
            Height::Ground(above) => here + above,
            Height::At(z) => z,
        };
        let entry = variant as u32;
        let position = [x, y, height];
        let object = Object {
            axes: angles.axes(),
            position,
            scale: [scale; 3],
            entry,
            ..kind.object.clone()
        };
        let command = Command::Place {
            what: kind.what.clone(),
            at: Spot { x, y, z: spot },
            turn: Turn::To(angles),
            scale: [scale; 3],
            vars: [entry, 0],
            id: None,
            before: None,
        };
        Ok((command, object, seen))
    }

    /// Who is there already, or why else nothing can stand there.
    fn taken<'s>(
        &self,
        shape: &Shape,
        kind: ObjectKind,
        own: impl Iterator<Item = &'s Shape>,
    ) -> Option<Words> {
        let bounds = shape.bounds()?;
        let [low, high] = self.limits;
        if bounds.low.xy().cmplt(low).any() || bounds.high.xy().cmpgt(high).any() {
            return Some(say!("it is beyond where people get to", "超出了人能到的范围"));
        }
        let inside = |a: &Shape, b: &Shape| b.bounds().is_some_and(|b| a.has_inside(b.middle()));
        let meets = |other: &Shape| {
            other.bounds().is_some_and(|b| b.near(&bounds, 0.0))
                && (shape.cuts(other, Vec3::ZERO) || inside(shape, other) || inside(other, shape))
        };
        for thing in &self.things {
            let (id, name) = (thing.id, &thing.name);
            if matches!(thing.object.kind, ObjectKind::Entry | ObjectKind::Passage) {
                let at = Vec3::from(thing.object.position);
                let around = Bounds { low: at - ROOM, high: at + ROOM + Vec3::Z };
                if bounds.near(&around, 0.0) {
                    return Some(say!("{id} {name} is there", "{id} {name} 在那里"));
                }
                continue;
            }
            // Grass and bushes give way.
            let soft = thing.object.kind == ObjectKind::Plant && thing.looks.stops.is_empty();
            if !soft && meets(&thing.shape) {
                return Some(say!("{id} {name} is there", "{id} {name} 在那里"));
            }
        }
        if meets(&self.walls) {
            return Some(say!("a wall is there", "那里是墙"));
        }
        let mut own = own;
        let crowd = kind != ObjectKind::Plant && own.any(meets);
        crowd.then(|| say!("another one of this line is there", "这一行放的另一个在那里"))
    }
}

fn too_many(count: f32) -> Problem {
    wrong(
        say!(
            "that would be {count:.0} things; {MOST} are the most",
            "那会是 {count:.0} 个，最多 {MOST} 个"
        ),
        say!("take a smaller area or a larger distance", "范围小一些，或者间隔大一些"),
    )
}

fn tenth(value: f64) -> f64 {
    (value * 10.0).round() / 10.0 + 0.0
}
