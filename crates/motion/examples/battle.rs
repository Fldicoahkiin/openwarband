//! Lets two armies fight, and says how long a step takes.
//!
//! ```text
//! battle <graph.lua> [people] [seconds] [throws]
//! ```
//!
//! Everybody walks up to the nearest enemy and strikes. Blows make people stagger or slide, and one in
//! `throws` of them throws somebody, one in 10 if it is left out. Whoever has been thrown twice stays on
//! the ground, and comes back six seconds later.

use glam::{Vec3, Vec3Swizzles};
use openwarband_motion::{Figure, Graph, Person, PersonId, STEP, Times, Told, Whom, World};
use std::{f32::consts::PI, path::Path, sync::Arc, time::Instant};

/// Metres between two people in a row and between two rows, and how many stand in one.
const FILES: f32 = 1.1;
const ROWS: f32 = 1.4;
const WIDE: usize = 50;
/// Metres to an enemy at which somebody strikes, and seconds from one strike to the next.
const REACH: f32 = 1.9;
const PAUSE: f32 = 1.6;
/// How many metres the blows push, one after the other: those that throw people, and the others.
const THROWS: [f32; 3] = [8.0, 7.0, 9.0];
const PUSHES: [f32; 4] = [0.7, 3.0, 0.8, 0.9];
const LIVES: u32 = 2;
const AWAY: f32 = 6.0;
/// Everybody looks for the nearest enemy every so many steps.
const LOOKS: usize = 20;

struct Fighter {
    id: PersonId,
    start: (Vec3, f32),
    enemy: Option<usize>,
    lives: u32,
    ready: f32,
    fell: Option<f32>,
}

/// What there was in one step, and how many milliseconds it took.
struct Step {
    whole: f32,
    times: Times,
    /// People who follow movements, those whom physics moves, and those of them who lie still.
    walk: usize,
    loose: usize,
    lie: usize,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let usage = "battle <graph.lua> [people] [seconds] [throws]";
    let path = Path::new(words.first().ok_or(usage)?);
    let number = |n: usize, other| words.get(n).map_or(Ok(other), |word| word.parse::<usize>());
    let (count, seconds) = (number(1, 500)?.clamp(2, 2000), number(2, 60)?.clamp(1, 3600));
    let throws = number(3, 10)?.max(1);

    let text = std::fs::read_to_string(path)?;
    let model = Graph::model(&text).map_err(|problem| problem.to_string())?;
    let model = path.with_file_name(model.ok_or("the graph names no model")?);
    let figure = Arc::new(Figure::open(&model)?);
    let graph = Graph::read(&text, &path.display().to_string(), &figure);
    let graph = Arc::new(graph.map_err(|problems| problems[0].to_string())?);

    let mut world = World::new();
    world.watch_times(true);
    let c = |x: f32, y: f32| Vec3::new(x, y, 0.0) * 200.0;
    let ground = [c(-1., -1.), c(1., -1.), c(1., 1.), c(-1., -1.), c(1., 1.), c(-1., 1.)];
    world.add_solid(&ground).ok_or("there is no ground")?;
    let add = |n: usize| {
        let (side, n) = (n % 2, n / 2);
        let (file, row) = ((n % WIDE) as f32 - WIDE as f32 / 2.0, (n / WIDE) as f32);
        let at = Vec3::new(file * FILES, -4.0 - row * ROWS, 0.0);
        let start = if side == 0 { (at, 0.0) } else { (-at, PI) };
        let id = world.add(Person::new(figure.clone(), graph.clone(), start.0, start.1));
        let ready = (n * 7 % 16) as f32 * 0.1;
        Fighter { id, start, enemy: None, lives: LIVES, ready, fell: None }
    };
    let mut army: Vec<Fighter> = (0..count).map(add).collect();

    let (mut steps, mut blows) = (vec![], 0);
    for step in 0..seconds * 60 {
        let now = step as f32 * STEP;
        command(&mut world, &mut army, step, now);
        let start = Instant::now();
        world.step();
        let whole = start.elapsed().as_secs_f32() * 1e3;
        strike(&mut world, &mut army, now, throws, &mut blows);
        let people = || army.iter().filter_map(|one| world.person(one.id));
        let loose = people().filter(|person| person.base_state() == "thrown");
        let lie = loose.clone().filter(|person| person.rests() > 0.5).count();
        let loose = loose.count();
        steps.push(Step { whole, times: world.times(), walk: count - loose, loose, lie });
    }

    println!(
        "{count} people, {seconds} s, {blows} blows that hit an enemy, one in {throws} throws him"
    );
    // The first ten seconds are the way to each other.
    let steps = &steps[(600).min(steps.len() / 2)..];
    let row = |name: &str, of: &dyn Fn(&Step) -> f32, digits: usize| {
        let mut all: Vec<f32> = steps.iter().map(of).collect();
        all.sort_by(f32::total_cmp);
        let part = |share: f32| all[((all.len() - 1) as f32 * share) as usize];
        let [half, most, all] = [0.5, 0.99, 1.0].map(|share| format!("{:.digits$}", part(share)));
        println!("{name:44} {half:>8} {most:>8} {all:>8}");
    };
    let ms = |time: std::time::Duration| time.as_secs_f32() * 1e3;
    println!("{:44} {:>8} {:>8} {:>8}", "", "half", "99 %", "most");
    row("people who follow the graph", &|step| step.walk as f32, 0);
    row("people whom physics moves", &|step| step.loose as f32, 0);
    row("  of those, lying still for half a second", &|step| step.lie as f32, 0);
    row("a whole step, ms", &|step| step.whole, 2);
    row("  graphs, movements, feet and room, ms", &|step| ms(step.times.people), 2);
    row("    room alone, on all threads, ms", &|step| ms(step.times.room), 2);
    row("  bodies that hit people, ms", &|step| ms(step.times.bumps), 2);
    row("  physics, ms", &|step| ms(step.times.physics), 2);
    row("  who hits whom, ms", &|step| ms(step.times.hits), 2);
    Ok(())
}

/// Everybody goes to the nearest enemy who stands, and strikes when he is there.
fn command(world: &mut World, army: &mut [Fighter], step: usize, now: f32) {
    let stands = |one: &Fighter| {
        world.person(one.id).filter(|p| p.base_state() != "thrown").map(|p| p.root.at)
    };
    let stands: Vec<Option<Vec3>> = army.iter().map(stands).collect();
    for (n, fighter) in army.iter_mut().enumerate() {
        let person = world.person_mut(fighter.id).expect("he is there");
        let Some(at) = stands[n] else {
            if fighter.lives == 0 && now - *fighter.fell.get_or_insert(now) > AWAY {
                person.begin_anew(fighter.start.0, fighter.start.1);
                person.alive = true;
                (fighter.lives, fighter.fell) = (LIVES, None);
            }
            continue;
        };
        let gone = fighter.enemy.is_none_or(|enemy| stands[enemy].is_none());
        if gone || (step + n).is_multiple_of(LOOKS) {
            let others = (0..stands.len()).filter(|other| other % 2 != n % 2);
            let near = others.filter_map(|other| Some((stands[other]?.distance(at), other)));
            fighter.enemy = near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, other)| other);
        }
        let Some(enemy) = fighter.enemy.and_then(|enemy| stands[enemy]) else {
            person.set("speed", 0.0);
            continue;
        };
        let way = (enemy - at).xy();
        person.facing = Some((-way.x).atan2(way.y));
        person.set("speed", if way.length() > REACH - 0.3 { 1.8 } else { 0.0 });
        if way.length() < REACH && now >= fighter.ready && person.can("attack") {
            person.send("attack", Told::default());
            fighter.ready = now + PAUSE + (n % 9) as f32 * 0.1;
        }
    }
}

/// What the blows of the last step do.
fn strike(world: &mut World, army: &mut [Fighter], now: f32, throws: usize, blows: &mut usize) {
    for hit in world.take_hits() {
        let Whom::Person(whom) = hit.whom else { continue };
        let place = |id: PersonId| army.iter().position(|one| one.id == id);
        let (Some(who), Some(other)) = (place(hit.who), place(whom)) else { continue };
        if who % 2 == other % 2 {
            continue;
        }
        let struck = world.person_mut(whom).expect("he was hit");
        if struck.base_state() == "thrown" {
            continue;
        }
        *blows += 1;
        let flies = blows.is_multiple_of(throws);
        let push = if flies {
            THROWS[*blows / throws % THROWS.len()]
        } else {
            PUSHES[*blows % PUSHES.len()]
        };
        let (dx, dy) = (hit.way.x, hit.way.y);
        let told = Told { dx, dy, push, height: 1.2, blow: Some(hit.blow), ..Told::default() };
        struck.send("struck", told);
        struck.hold(0.05);
        if flies {
            army[other].lives = army[other].lives.saturating_sub(1);
            if army[other].lives == 0 {
                struck.alive = false;
                army[other].fell.get_or_insert(now);
            }
        }
    }
}
