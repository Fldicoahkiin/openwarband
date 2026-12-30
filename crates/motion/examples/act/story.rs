//! What happens in a film: one man does what somebody has written down.

use crate::{Result, block, blow, usage};
use glam::Vec3;
use openwarband_motion::{Figure, Graph, Person, PersonId, STEP, Told, World};
use openwarband_words::say;
use std::{f32::consts::PI, sync::Arc};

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

pub struct Story {
    pub world: World,
    pub people: Vec<PersonId>,
    /// What stands there, with its colour.
    pub still: Vec<(Vec<Vec3>, [f32; 3])>,
    /// Seconds.
    pub lasts: f32,
    time: f32,
    look: Vec3,
    entries: Vec<Entry>,
}

impl Story {
    /// `solid` stands on the ground, each piece with its colour.
    fn new(entries: Vec<Entry>, solid: Vec<(Vec<Vec3>, [f32; 3])>, lasts: f32) -> Self {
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
        Self { world, people: vec![], still, lasts, time: 0.0, look: Vec3::Z * 0.9, entries }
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
        let mut story = Self::new(entries, solid, last + 5.0);
        let person = Person::new(figure.clone(), graph.clone(), at, yaw);
        story.look = at + Vec3::Z * 0.9;
        story.people.push(story.world.add(person));
        Ok(story)
    }

    /// Where the camera is and what it looks at. `aside` is from the side, close to the legs.
    pub fn camera(&self, aside: bool) -> (Vec3, Vec3) {
        if aside {
            let look = self.look - Vec3::Z * 0.35;
            return (look + Vec3::new(3.6, 0.0, 0.25), look);
        }
        (self.look + Vec3::new(5.2, -1.4, 1.1), self.look)
    }

    pub fn step(&mut self) {
        let now = |entry: &&Entry| (self.time - entry.at).abs() < STEP * 0.5;
        for entry in self.entries.iter().filter(now) {
            let Some(person) = self.world.person_mut(self.people[0]) else { continue };
            match &entry.what {
                What::Set(name, value) => _ = person.set(name, *value),
                What::Send(event, told) => _ = person.send(event, *told),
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
