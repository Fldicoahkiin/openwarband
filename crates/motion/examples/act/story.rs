//! What happens in a film: what somebody writes down, or a crowd that walks up to one man.

use crate::{Result, block, blow, usage};
use glam::{Quat, Vec3};
use std::{f32::consts::PI, sync::Arc};
use wse3_motion::{Figure, Graph, Person, PersonId, STEP, Told, World};
use wse3_words::say;

/// Metres from the middle of one man to that of another at which a blow arrives, and how far to the side
/// of where he looks, in radians.
const REACH: f32 = 2.1;
const ASIDE: f32 = 0.45;
/// How many metres the blows of the one man push, one after the other. Up to 1 the other one takes a
/// step, up to 5 he slides, and beyond that he flies.
const PUSHES: [f32; 6] = [0.7, 8.0, 3.0, 0.8, 9.0, 7.0];
/// Seconds for which both stand still when a blow arrives.
const STOPS: [f32; 2] = [0.05, 0.10];

/// Something that happens to the only man, and when.
struct Entry {
    at: f32,
    what: What,
}

enum What {
    Set(String, f32),
    Send(String, Told),
}

/// Where somebody goes to whom happens what a text says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ground {
    /// Up to a wall.
    #[default]
    Level,
    /// Up ten stairs, over a landing and down a slope.
    Stairs,
    /// The other way round.
    Slope,
}

enum Plot {
    Script(Vec<Entry>),
    /// The first man stands, and the others come.
    Crowd {
        strikes: usize,
        last: f32,
        struck: Vec<(u64, PersonId)>,
    },
}

pub struct Story {
    pub world: World,
    pub people: Vec<PersonId>,
    /// What stands there, with its colour.
    pub still: Vec<(Vec<Vec3>, [f32; 3])>,
    /// Seconds.
    pub lasts: f32,
    time: f32,
    look: Vec3,
    plot: Plot,
}

impl Story {
    /// `solid` stands on the ground, each piece with its colour.
    fn new(plot: Plot, solid: Vec<(Vec<Vec3>, [f32; 3])>, lasts: f32) -> Self {
        let ground = block(Vec3::new(-30.0, -30.0, -0.5), Vec3::new(30.0, 30.0, 0.0));
        let mut world = World::new();
        let mut still = vec![(ground, [0.33, 0.33, 0.31])];
        still.extend(solid);
        for (corners, _) in &still {
            world.add_solid(corners).expect("it has triangles");
        }
        // Lines across the way, one metre apart, show whether feet slide.
        for n in -4..12 {
            let y = n as f32;
            let line = block(Vec3::new(-6.0, y - 0.01, 0.0), Vec3::new(6.0, y + 0.01, 0.002));
            still.push((line, [0.48, 0.47, 0.42]));
        }
        Self { world, people: vec![], still, lasts, time: 0.0, look: Vec3::Z * 0.9, plot }
    }

    /// One man to whom happens what a text says: `0.5 speed 1.4, 3 attack, 5 struck back 0.8`.
    pub fn told(
        figure: &Arc<Figure>,
        graph: &Arc<Graph>,
        script: &str,
        ground: Ground,
    ) -> Result<Self> {
        let mut entries = vec![];
        for part in script.split(',').map(str::trim).filter(|part| !part.is_empty()) {
            let wrong = || say!("cannot read `{part}` in --do", "--do 里的 `{part}` 读不懂");
            let words: Vec<&str> = part.split_whitespace().collect();
            let [at, name, rest @ ..] = &words[..] else { return Err(wrong().into()) };
            let at = at.parse::<f32>().map_err(|_| wrong())?;
            let number = |text: &str| text.parse::<f32>().map_err(|_| wrong());
            let what = match (graph.take(name), rest) {
                (Some(_), [value]) => What::Set((*name).into(), number(value)?),
                (None, []) => What::Send((*name).into(), Told::default()),
                (None, [way, push]) => {
                    let way = match *way {
                        "ahead" => Vec3::Y,
                        "back" => Vec3::NEG_Y,
                        "left" => Vec3::NEG_X,
                        "right" => Vec3::X,
                        _ => return Err(usage().into()),
                    };
                    What::Send((*name).into(), blow(way, number(push)?, entries.len() as u64))
                }
                _ => return Err(wrong().into()),
            };
            entries.push(Entry { at, what });
        }
        let last = entries.iter().map(|entry| entry.at).fold(0.0, f32::max);
        let (solid, at, yaw) = match ground {
            Ground::Level => (wall(9.5), Vec3::ZERO, 0.0),
            Ground::Stairs => (stairs(), Vec3::ZERO, 0.0),
            Ground::Slope => (stairs(), Vec3::Y * 12.4, PI),
        };
        let mut story = Self::new(Plot::Script(entries), solid, last + 5.0);
        let person = Person::new(figure.clone(), graph.clone(), at, yaw);
        story.look = at + Vec3::Z * 0.9;
        story.people.push(story.world.add(person));
        Ok(story)
    }

    pub fn crowd(figure: &Arc<Figure>, graph: &Arc<Graph>, count: usize) -> Self {
        let plot = Plot::Crowd { strikes: 0, last: 0.0, struck: vec![] };
        let mut story = Self::new(plot, wall(8.0), 14.0);
        let mut add = |at: Vec3, yaw: f32| {
            let person = Person::new(figure.clone(), graph.clone(), at, yaw);
            story.people.push(story.world.add(person));
        };
        add(Vec3::ZERO, 0.0);
        for n in 0..count {
            let (row, place) = (n / 3, n % 3);
            let aside = (place as f32 - 1.0) * 1.4 + if row % 2 == 0 { 0.0 } else { 0.4 };
            add(Vec3::new(aside, 4.4 + 1.6 * row as f32 + 0.3 * place as f32, 0.0), PI);
        }
        story
    }

    pub fn color(n: usize) -> [f32; 3] {
        const CROWD: [[f32; 3]; 4] =
            [[1.0, 0.86, 0.72], [0.80, 0.95, 0.78], [0.95, 0.80, 0.80], [0.84, 0.84, 1.0]];
        if n == 0 { [1.0; 3] } else { CROWD[n % CROWD.len()] }
    }

    /// Where the camera is and what it looks at. `aside` is from the side, close to the legs.
    pub fn camera(&self, aside: bool) -> (Vec3, Vec3) {
        match self.plot {
            Plot::Script(_) if aside => {
                let look = self.look - Vec3::Z * 0.35;
                (look + Vec3::new(3.6, 0.0, 0.25), look)
            }
            Plot::Script(_) => (self.look + Vec3::new(5.2, -1.4, 1.1), self.look),
            Plot::Crowd { .. } => (Vec3::new(6.6, -2.4, 2.5), Vec3::new(0.0, 3.0, 0.8)),
        }
    }

    pub fn step(&mut self) {
        match &mut self.plot {
            Plot::Script(entries) => {
                let now = |entry: &&Entry| (self.time - entry.at).abs() < STEP * 0.5;
                for entry in entries.iter().filter(now) {
                    let Some(person) = self.world.person_mut(self.people[0]) else { continue };
                    match &entry.what {
                        What::Set(name, value) => _ = person.set(name, *value),
                        What::Send(event, told) => person.send(event, *told),
                    }
                }
            }
            Plot::Crowd { strikes, last, struck } => {
                come(&mut self.world, &self.people);
                fight(&mut self.world, &self.people, self.time, strikes, last, struck);
            }
        }
        self.world.step();
        self.time += STEP;
        if let Some(person) = self.world.person(self.people[0]) {
            let hips = person.bones()[person.figure.hips].at;
            let up = person.root.at.z + 0.85;
            self.look += (Vec3::new(hips.x * 0.6, hips.y, up) - self.look) * 0.12;
        }
    }
}

fn wall(at: f32) -> Vec<(Vec<Vec3>, [f32; 3])> {
    let (low, high) = (Vec3::new(-7.0, at, 0.0), Vec3::new(7.0, at + 0.4, 2.6));
    vec![(block(low, high), [0.42, 0.38, 0.33])]
}

fn stairs() -> Vec<(Vec<Vec3>, [f32; 3])> {
    const STAIRS: usize = 10;
    let (rise, run, from, wide) = (0.18, 0.30, 1.5, 1.6);
    let top = from + run * STAIRS as f32 + 1.5;
    let mut out: Vec<_> = (0..STAIRS)
        .map(|n| {
            let (at, up) = (from + run * n as f32, rise * n as f32);
            let ends = [Vec3::new(-wide, at, up), Vec3::new(wide, top, up + rise)];
            (
                block(ends[0], ends[1]),
                if n % 2 == 0 { [0.44, 0.41, 0.36] } else { [0.38, 0.35, 0.31] },
            )
        })
        .collect();
    // Twenty degrees down to the ground.
    let (high, end) = (rise * STAIRS as f32, top + rise * STAIRS as f32 / 20f32.to_radians().tan());
    let [a, b, c, d] = [(-wide, top, high), (wide, top, high), (wide, end, 0.0), (-wide, end, 0.0)]
        .map(|(x, y, z)| Vec3::new(x, y, z));
    let (left, right) = (Vec3::new(-wide, top, 0.0), Vec3::new(wide, top, 0.0));
    out.push((vec![a, b, c, a, c, d, a, d, left, b, right, c], [0.40, 0.42, 0.36]));
    out
}

/// Everybody but the first walks up to him in rows of three, whoever is closest in the first one, and
/// looks at him.
fn come(world: &mut World, people: &[PersonId]) {
    let middle = Vec3::ZERO;
    let mut order: Vec<(f32, usize)> = people
        .iter()
        .enumerate()
        .skip(1)
        .filter_map(|(n, id)| Some((n, world.person(*id)?)))
        // Whoever lies on the ground has no place, and small differences change nothing.
        .filter(|(_, person)| person.base_state() != "thrown")
        .map(|(n, person)| ((person.root.at.length() * 1.5).round() + n as f32 * 0.01, n))
        .collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0));
    // In each row, whoever is farther to one side stays there.
    for (row, places) in order.chunks_mut(3).enumerate() {
        let x = |n: usize| world.person(people[n]).map_or(0.0, |person| person.root.at.x);
        places.sort_by(|a, b| x(a.1).total_cmp(&x(b.1)));
        let far = 1.65 + 1.5 * row as f32;
        for (place, (_, n)) in places.iter().enumerate() {
            let aside = (place as f32 - 1.0) * 1.35 / far;
            let goal = middle + Quat::from_rotation_z(-aside) * Vec3::Y * far;
            let Some(person) = world.person_mut(people[*n]) else { continue };
            let (way, look) = (goal - person.root.at, middle - person.root.at);
            let away = Vec3::new(way.x, way.y, 0.0).length();
            // Close to it he looks at the man, on the way he looks where he goes.
            let toward = if away > 0.6 { way } else { look };
            person.facing = Some((-toward.x).atan2(toward.y));
            let turned = person.facing.map_or(0.0, |f| wse3_motion::wrap(f - person.root.yaw()));
            let goes = away > 0.25 && turned.abs() < 1.2;
            person.set("speed", if goes { away.clamp(0.7, 1.6) } else { 0.0 });
        }
    }
}

/// The first man turns to whoever is closest and strikes. A blow counts while his movement says so, and
/// for each of the others once.
fn fight(
    world: &mut World,
    people: &[PersonId],
    time: f32,
    strikes: &mut usize,
    last: &mut f32,
    struck: &mut Vec<(u64, PersonId)>,
) {
    let up = |person: &Person| matches!(person.base_state(), "stand" | "walk");
    let Some(man) = world.person(people[0]) else { return };
    let (at, yaw, blows, ready) = (man.root.at, man.root.yaw(), man.blow(), man.can("attack"));
    let mut near: Option<(f32, f32)> = None;
    let mut hit = None;
    for id in &people[1..] {
        let Some(other) = world.person(*id).filter(|person| up(person)) else { continue };
        let way = other.root.at - at;
        let (far, angle) = (way.length(), (-way.x).atan2(way.y));
        if near.is_none_or(|(least, _)| far < least) {
            near = Some((far, angle));
        }
        let aside = wse3_motion::wrap(angle - yaw).abs();
        if let Some(blow) = blows
            && far < REACH
            && aside < ASIDE
            && struck.iter().all(|(number, _)| *number != blow.number)
        {
            hit = Some((blow.number, *id, way / far));
        }
    }
    if let Some((number, id, way)) = hit {
        let push = PUSHES[strikes.saturating_sub(1) % PUSHES.len()];
        let stop = STOPS[usize::from(push > 5.0)];
        struck.push((number, id));
        if let Some(other) = world.person_mut(id) {
            other.send("struck", blow(way, push, number));
            other.hold(stop);
        }
        if let Some(man) = world.person_mut(people[0]) {
            man.hold(stop);
        }
    }
    let Some(man) = world.person_mut(people[0]) else { return };
    if let Some((far, angle)) = near {
        man.facing = Some(angle);
        let aside = wse3_motion::wrap(angle - man.root.yaw()).abs();
        if ready && far < REACH - 0.1 && aside < 0.3 && time - *last > 1.15 {
            man.send("attack", Told::default());
            (*strikes, *last) = (*strikes + 1, time);
        }
    }
}
