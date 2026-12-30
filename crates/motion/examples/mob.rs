//! Lets many people fight one who stands there, and writes down where everybody is.
//!
//! ```text
//! mob <graph.lua> <front or around> [people] [seconds]
//! ```
//!
//! Each line is one moment, twenty times a second: the time, the place of the one, and for each of the
//! others his place, where he looks, whether he strikes, 0, and 100. The original was measured in the same
//! way, see `docs/measurements.md`.

use glam::{Vec3, Vec3Swizzles};
use openwarband_motion::{Figure, Graph, Person, STEP, Told, World};
use std::{f32::consts::TAU, path::Path, sync::Arc};

/// Metres to him at which they stop, and at which they strike.
const STOPS: f32 = 0.7;
const REACH: f32 = 1.7;
/// Metres a second at which they come.
const RUNS: f32 = 3.4;

/// Where everybody is at one moment.
pub struct Moment {
    pub time: f32,
    pub middle: Vec3,
    pub men: Vec<Man>,
}

pub struct Man {
    pub at: Vec3,
    /// Which way he looks.
    pub look: Vec3,
    pub strikes: bool,
}

/// Lets them come from all sides, or from the front in rows of five, and gives twenty moments a second.
pub fn fight(
    figure: &Arc<Figure>,
    graph: &Arc<Graph>,
    around: bool,
    count: usize,
    seconds: usize,
) -> Vec<Moment> {
    let mut world = World::new();
    let c = |x: f32, y: f32| Vec3::new(x, y, 0.0) * 200.0;
    let ground = [c(-1., -1.), c(1., -1.), c(1., 1.), c(-1., -1.), c(1., 1.), c(-1., 1.)];
    world.add_solid(&ground).expect("two triangles");
    let mut add = |at: Vec3| world.add(Person::new(figure.clone(), graph.clone(), at, 0.0));
    let one = add(Vec3::ZERO);
    let start = |n: usize| match around {
        true => {
            let angle = (n + 1) as f32 / count as f32 * TAU;
            Vec3::new(angle.sin(), angle.cos(), 0.0) * 14.0
        }
        // 1.5 m apart, the first row 14 m away.
        false => Vec3::new((n % 5) as f32 * 1.5 - 3.0, 14.0 + (n / 5) as f32 * 1.5, 0.0),
    };
    let men: Vec<_> = (0..count).map(|n| add(start(n))).collect();
    let mut ready = vec![0.0f32; count];
    let mut moments = vec![];
    for step in 0..seconds * 60 {
        let time = step as f32 * STEP;
        let middle = world.person(one).expect("he stands there").root.at;
        let mut places = Vec::with_capacity(count);
        for (n, id) in men.iter().enumerate() {
            let man = world.person_mut(*id).expect("he is there");
            let way = (middle - man.root.at).xy();
            let look = man.root.turn * Vec3::Y;
            places.push(Man { at: man.root.at, look, strikes: man.state() == "strike" });
            man.facing = Some((-way.x).atan2(way.y));
            man.set("speed", ((way.length() - STOPS) * 3.0).clamp(0.0, RUNS));
            if way.length() < REACH && time > ready[n] && man.can("attack") {
                man.send("attack", Told::default());
                // The next one after one to three seconds, for each at another time.
                ready[n] = time + 1.0 + ((n * 7 + step) % 97) as f32 / 48.0;
            }
        }
        if step % 3 == 0 {
            moments.push(Moment { time, middle, men: places });
        }
        world.step();
    }
    moments
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let usage = "mob <graph.lua> <front or around> [people] [seconds]";
    let path = Path::new(words.first().ok_or(usage)?);
    let around = match words.get(1).map(String::as_str) {
        Some("front") => false,
        Some("around") => true,
        _ => return Err(usage.into()),
    };
    let number = |n: usize, other| words.get(n).map_or(Ok(other), |word| word.parse::<usize>());
    let (count, seconds) = (number(2, 15)?.clamp(1, 1000), number(3, 38)?.clamp(1, 600));

    let text = std::fs::read_to_string(path)?;
    let model = Graph::model(&text).map_err(|problem| problem.to_string())?;
    let figure = Figure::open(&path.with_file_name(model.ok_or("the graph names no model")?))?;
    let graph = Graph::read(&text, &path.display().to_string(), &figure);
    let graph = graph.map_err(|problems| problems[0].to_string())?;

    for Moment { time, middle, men } in
        fight(&Arc::new(figure), &Arc::new(graph), around, count, seconds)
    {
        print!("{time:.3} {:.3} {:.3}", middle.x, middle.y);
        for Man { at, look, strikes } in men {
            let strikes = u8::from(strikes);
            print!(" {:.3},{:.3},{:.3},{:.3},{strikes},0,100", at.x, at.y, look.x, look.y);
        }
        println!();
    }
    Ok(())
}
