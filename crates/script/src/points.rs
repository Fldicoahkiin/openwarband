//! The entry points of a scene: where they are if its file has none, and where the next one stands who comes in at each
//! of them. The numbers are those of the original.

use crate::{
    armies::NO_AUTO_RESET,
    battle::{Record, Stage},
    machine::Machine,
    online::Role,
};
use glam::{Vec2, Vec3, Vec3Swizzles};
use openwarband_mission::{Entry, Frame, Ground};
use std::f32::consts::{FRAC_PI_2, PI};

/// So many entry points every scene has.
pub(crate) const POINTS: usize = 128;

/// `sf_generate` and `sf_auto_entry_points` in `header_scenes.py`.
const GENERATED: i64 = 0x100;
const AUTO_ENTRY_POINTS: i64 = 0x400;

/// Metres between those who come in beside each other, and between their rows, and how many are in a row. Every other row
/// begins so much farther to the left.
const APART: f32 = 1.2;
const ROWS_APART: f32 = 1.8;
const ROW: i64 = 11;
const ASIDE: f32 = 0.6;
/// Nobody stands so much higher or lower than the one before him, or on something that is as steep as this. Nothing is
/// between them so high above their feet. The bare ground may be as steep as it likes.
const STEP: f32 = 2.0;
const STEEP: f32 = 0.35;
const FREE: f32 = 0.7;
/// What is no farther than this from the bare ground belongs to it.
const SAME: f32 = 0.01;
/// If somebody cannot stand there, he tries so many places so close to the one before him, and then so many other rows.
const TRIES: usize = 100;
const NEAR: f32 = 0.6;
const ROWS: i64 = 9;
/// Steps from which on the first place of a point is taken again.
const ANEW: u64 = 16;

/// Metres above the ground at which somebody comes in.
const HOVERS: f32 = 0.3;

/// Metres above a point from which its ground is looked for, and how far down.
const ABOVE: f32 = 1.0;
const FAR: f32 = 10_000.0;
/// A point without any ground gets to one so close to it, or to one that is not so far from the middle of the scene.
const CRACK: f32 = 0.005;
const AROUND: f32 = 50.0;
const MOST_TRIES: usize = 2000;
/// Metres between two points where people come in who play with others.
const LONELY: f32 = 3.0;

/// Where the next one stands who comes in at an entry point.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Point {
    /// The place of the first one.
    first: Frame,
    pub next: Frame,
    /// Where the present row begins, how many stand in it, and how many rows there were before.
    row: Vec3,
    column: i64,
    rows: i64,
}

impl Point {
    fn new(first: Frame) -> Self {
        Self { first, next: first, row: first.at, column: 0, rows: 0 }
    }

    /// Where the row begins that is so many rows behind the present one.
    fn behind(&self, rows: i64) -> Vec3 {
        let step = |row: i64| if row % 2 == 1 { -ASIDE } else { ASIDE };
        let aside: f32 = (1..=rows).map(|row| step(self.rows + row)).sum();
        self.row + self.first.axes * Vec3::new(aside, -ROWS_APART * rows as f32, 0.0)
    }
}

/// Where the ground is at a point.
fn lowered(ground: &dyn Ground, at: Vec3) -> Option<Vec3> {
    let found = ground.touches(at + Vec3::Z * ABOVE, at - Vec3::Z * FAR);
    let height = found.map(|found| found.at.z).or_else(|| ground.terrain(at.xy()))?;
    Some(at.with_z(height))
}

impl Machine {
    /// Where the next one comes in at an entry point.
    pub(crate) fn place_at_point(&self, number: usize) -> Frame {
        let next = self.scene.points.get(number).map_or_else(Frame::default, |own| own.next);
        Frame { at: next.at + Vec3::Z * HOVERS, ..next }
    }

    /// Gives the mission all entry points of its scene: those of its file, and others for all that it lacks. That belongs to
    /// the beginning of the mission, so that no script pays for what the ground is asked here.
    pub(crate) fn place_points(&mut self, stage: &Stage, scene: i64) {
        let flags = self.scene_flags(scene).unwrap_or(0);
        let [low, high] = stage.bounds;
        let middle = if flags & GENERATED != 0 { (low + high) / 2.0 } else { Vec2::ZERO };
        let usual = |n: usize| middle + Vec2::new((n % 8 + 1) as f32, (n / 8 + 1) as f32);
        let mut points: Vec<Frame> =
            (0..POINTS).map(|n| Frame::upright(usual(n).extend(0.0), 0.0)).collect();
        if flags & AUTO_ENTRY_POINTS != 0 {
            self.make_points(&mut points, stage.bounds);
        }
        let ground = self.ground.clone();
        // A scene without any ground is not searched again and again.
        let mut is_bare = false;
        let points = points.into_iter().zip(0..).map(|(made, number)| {
            let own = stage.entries.get(&number);
            let mut frame = own.copied().unwrap_or(made);
            let Some(ground) = ground.as_deref().filter(|_| !is_bare) else {
                return Entry { frame, generated: own.is_none() };
            };
            // One that is made begins on the bare ground, wherever that is.
            let height = ground.terrain(frame.at.xy()).filter(|_| own.is_none());
            frame.at.z = height.unwrap_or(frame.at.z);
            let found = lowered(ground, frame.at).or_else(|| self.find_ground(ground, frame.at));
            is_bare = found.is_none();
            Entry {
                frame: Frame { at: found.unwrap_or(frame.at), ..frame },
                generated: own.is_none(),
            }
        });
        let points: Vec<Entry> = points.collect();
        self.scene.points = points.iter().map(|own| Point::new(own.frame)).collect();
        if let Some(mission) = &mut self.mission {
            for (number, entry) in (0..).zip(points) {
                mission.set_entry(number, entry);
            }
        }
    }

    /// Looks for some ground, close to a point at first and then all around the middle of the scene.
    fn find_ground(&mut self, ground: &dyn Ground, at: Vec3) -> Option<Vec3> {
        (0..TRIES + MOST_TRIES).find_map(|n| {
            let (middle, far) = if n < TRIES { (at.xy(), CRACK) } else { (Vec2::ZERO, AROUND) };
            let place = middle + self.scatter(far);
            lowered(ground, place.extend(at.z))
        })
    }

    /// As far from the middle as this along both axes, at most.
    fn scatter(&mut self, far: f32) -> Vec2 {
        let mut draw = || (self.state.dice() as f32 * 2.0 - 1.0) * far;
        Vec2::new(draw(), draw())
    }

    /// Lets both sides look at each other from the two ends of a scene that has no entry points of its own.
    fn make_points(&mut self, points: &mut [Frame], [low, high]: [Vec2; 2]) {
        let is_along_x = self.state.dice() < 0.5;
        let mut draw = || self.state.dice() as f32;
        // Where a point is along the way from one side to the other, and beside it.
        let place = |along: f32, beside: f32| {
            let share =
                if is_along_x { Vec2::new(along, beside) } else { Vec2::new(beside, along) };
            (low + (high - low) * share).extend(0.0)
        };
        let ahead = if is_along_x { -FRAC_PI_2 } else { 0.0 };
        for (n, point) in points.iter_mut().enumerate().take(5) {
            let along = ((draw() - 0.5) * 0.1 + n as f32) * 0.15 + 0.2;
            let along = match n {
                0 | 1 => along * 0.75,
                3 | 4 => 1.0 - 0.75 * (1.0 - along),
                _ => along,
            };
            let yaw = if n < 2 { ahead } else { ahead + PI };
            *point = Frame::upright(place(along, 0.3 + 0.4 * draw()), yaw);
        }
        if self.online.role == Role::Alone {
            return;
        }
        // Where several people play, each side has one more, and the others are all over the field.
        let before = |own: Frame| Frame { at: own.at + own.axes * Vec3::Y * 10.0, ..own };
        points[1] = before(points[0]);
        points[32] = points[4];
        points[33] = before(points[32]);
        let middle = ((low + high) / 2.0).extend(0.0);
        // Those that have no place yet count as if they were at 0.
        let mut known = [Vec3::ZERO; 64];
        for n in (0..5).chain(32..34) {
            known[n] = points[n].at;
        }
        for n in (2..32).chain(34..70) {
            let mut at = middle;
            for _ in 0..TRIES {
                let [along, beside] = [(); 2].map(|()| 0.1 + 0.8 * self.state.dice() as f32);
                at = (low + (high - low) * Vec2::new(along, beside)).extend(0.0);
                let mut others = (0..).zip(&known).filter(|(other, _)| *other != n);
                if others.all(|(_, other)| other.distance(at) >= LONELY) {
                    break;
                }
            }
            let way = middle - at;
            points[n] = Frame::upright(at, (-way.x).atan2(way.y));
            known.get_mut(n).into_iter().for_each(|own| *own = at);
        }
    }

    /// Where somebody can stand beside or behind another one.
    fn stands(&mut self, before: Vec3, at: Vec2) -> Option<Vec3> {
        if self.ground.is_none() {
            return Some(at.extend(before.z));
        }
        let [top, bottom] = [STEP, -STEP].map(|up| at.extend(before.z + up));
        let found = self.touches(top, bottom)?;
        if found.normal.z <= STEEP {
            self.terrain(found.at).filter(|height| (height - found.at.z).abs() < SAME)?;
        }
        let [from, to] = [before, found.at].map(|foot| foot + Vec3::Z * FREE);
        self.touches(from, to).is_none().then_some(at.extend(found.at.z))
    }

    /// Moves an entry point on for the next one: to the right, and behind the row once that is full. What the ground is
    /// asked for this counts as operations. Once these are more than `most`, he gets no other try, and begins the row
    /// again.
    pub(crate) fn move_point(&mut self, number: usize, most: u64) {
        let Some(&point) = self.scene.points.get(number) else { return };
        let end = self.count().saturating_add(most);
        let before = point.next.at;
        let is_full = point.column + 1 >= ROW;
        let wanted = match is_full {
            true => point.behind(1),
            false => before + point.first.axes * Vec3::X * APART,
        };
        let mut close = self.stands(before, wanted.xy());
        for _ in 0..TRIES {
            if close.is_some() || self.count() >= end {
                break;
            }
            let near = before.xy() + self.scatter(NEAR);
            close = self.stands(before, near);
        }
        let begins = |at: Vec3, rows: i64| Point {
            next: Frame { at, ..point.next },
            row: at,
            column: 0,
            rows: point.rows + rows,
            ..point
        };
        let mut moved = match close {
            Some(at) if is_full => Some(begins(at, 1)),
            Some(at) => {
                let next = Frame { at, ..point.next };
                Some(Point { next, column: point.column + 1, ..point })
            }
            None => None,
        };
        for rows in 1..=ROWS {
            if moved.is_some() || self.count() >= end {
                break;
            }
            let at = self.stands(before, point.behind(rows).xy());
            moved = at.map(|at| begins(at, rows));
        }
        self.scene.points[number] = moved.unwrap_or_else(|| begins(point.row, 0));
    }

    /// Every few steps, people come in at the first places again. The number of a record counts as that of a point here,
    /// as in the original.
    pub(crate) fn reset_points(&mut self, records: &[Record]) {
        self.scene.steps += 1;
        if !self.scene.steps.is_multiple_of(ANEW) {
            return;
        }
        for (point, record) in self.scene.points.iter_mut().zip(records) {
            if record.flags & NO_AUTO_RESET == 0 {
                *point = Point::new(point.first);
            }
        }
    }

    /// Lets the next one come in at the first place again. The row behind him still begins where it would have.
    pub(crate) fn return_point(&mut self, number: usize) {
        if let Some(point) = self.scene.points.get_mut(number) {
            (point.next, point.column) = (point.first, 0);
        }
    }
}
