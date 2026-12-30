//! Walking and looking around the way a player does: with W and the mouse.

use crate::{
    Character, Desk, Failure, Going, MOST_SECONDS, Task, Thing, key, number, object, place, round,
    seconds, steps, told,
};
use glam::{DVec2, DVec3};
use openwarband_play::{Play, Route, Scene, View, Walker};
use openwarband_words::{Words, say};
use serde_json::{Map, Value, json};
use std::f64::consts::{PI, TAU};

/// Radians that the view turns for one count of the mouse, unless it turns out to be another
/// number. The camera of the engine has this one.
const TURN: f64 = 0.0022;
/// Radians that the view may turn in one step.
const FASTEST: f64 = 0.15;
/// Places that a search for a way tries. A village has some 200,000.
const MOST_PLACES: usize = 250_000;

fn wrap(angle: f64) -> f64 {
    (angle + PI).rem_euclid(TAU) - PI
}

/// Turns the view with the mouse. Some cameras follow the mouse late, so what was asked for and has
/// not come yet is taken into account.
struct Mouse {
    /// Radians for one count.
    gain: f64,
    /// Radians that are still to come, to the right and down.
    coming: DVec2,
    before: Option<View>,
    /// All that was asked for and all that has come, without the signs.
    asked: f64,
    came: f64,
}

impl Mouse {
    fn new() -> Self {
        Self { gain: TURN, coming: DVec2::ZERO, before: None, asked: 0.0, came: 0.0 }
    }

    /// Moves the mouse for one step, by angles to the right and down that are still missing.
    fn turn(&mut self, play: &mut Play, missing: DVec2) {
        let view = play.plugins.world().view_of_step();
        if let Some(before) = self.before {
            let came = DVec2::new(wrap(before.yaw - view.yaw), before.pitch - view.pitch);
            self.coming = (self.coming - came) * 0.9;
            self.came += came.length();
            if self.asked > 0.5 {
                // A camera with another speed is found out while it turns.
                self.gain = (self.gain * self.came / self.asked).clamp(TURN / 20.0, TURN * 20.0);
                (self.asked, self.came) = (0.0, 0.0);
            }
        }
        self.before = Some(view);
        let ask = ((missing - self.coming) * 0.5).clamp_length_max(FASTEST);
        let counts = (ask / self.gain).round();
        if counts != DVec2::ZERO {
            play.input.moved(key("mouse"), counts.into(), play.clock().now());
            self.coming += counts * self.gain;
            self.asked += (counts * self.gain).length();
        }
    }

    /// Angles to the right and down from the view to a direction.
    fn missing(view: &View, way: DVec3) -> DVec2 {
        let way = way.normalize_or(view.forward());
        let yaw = (-way.x).atan2(way.y);
        DVec2::new(wrap(view.yaw - yaw), view.pitch - way.z.clamp(-1.0, 1.0).asin())
    }
}

/// What a view is turned to.
#[derive(Clone, Copy)]
enum Goal {
    Way(DVec3),
    Place(DVec3),
}

pub struct Turn {
    goal: Goal,
    mouse: Mouse,
    first: u64,
    start: View,
    /// Steps in which nothing was missing any more.
    still: u32,
}

/// A turn that has not come to its end after this many steps does not get there.
const LONGEST_TURN: u64 = 150;

impl Turn {
    fn to(play: &Play, goal: Goal) -> Self {
        let start = play.plugins.world().view_of_step();
        Self { goal, mouse: Mouse::new(), first: play.clock().steps(), start, still: 0 }
    }

    pub fn begin(
        desk: &mut Desk,
        play: &mut Play,
        arguments: &Map<String, Value>,
    ) -> Result<Box<dyn Task>, Failure> {
        let goal = match (place(arguments, "at"), number(arguments, "thing")) {
            (Some(at), _) => Goal::Place(at),
            (None, Some(thing)) => Goal::Place(desk.thing(thing)?.middle()),
            (None, None) => {
                let angles = ["right", "up"].map(|name| number(arguments, name));
                if angles == [None; 2] {
                    let why = say!(
                        "turn needs right, up, at or thing",
                        "turn 要有 right、up、at 或 thing"
                    );
                    let help = say!("give one of them", "写上其中一个");
                    return Err(Failure::new("bad_argument", why, help));
                }
                let [right, up] = angles.map(|angle| angle.unwrap_or(0.0).to_radians());
                let mut view = play.plugins.world().view_of_step();
                view.yaw -= right;
                view.pitch = (view.pitch + up).clamp(-1.5, 1.5);
                Goal::Way(view.forward())
            }
        };
        Ok(Box::new(Self::to(play, goal)))
    }

    /// One step of it, or what has come of it in the end.
    fn go_on(&mut self, play: &mut Play) -> Option<Map<String, Value>> {
        let view = play.plugins.world().view_of_step();
        let way = match self.goal {
            Goal::Way(way) => way,
            Goal::Place(at) => at - view.place,
        };
        let missing = Mouse::missing(&view, way);
        self.still = if missing.length() < 0.01 { self.still + 1 } else { 0 };
        if self.still < 5 && play.clock().steps() - self.first < LONGEST_TURN {
            self.mouse.turn(play, missing);
            return None;
        }
        let off = round(missing.length().to_degrees());
        Some(object(json!({ "looks": told(view.forward()), "off": off })))
    }
}

impl Task for Turn {
    fn next(&mut self, _: &mut Desk, engine: &mut dyn crate::Engine) -> Going {
        let play = engine.play();
        let Some(done) = self.go_on(play) else { return Going::Step };
        let now = play.plugins.world().view_of_step().forward();
        let missing = done["off"].as_f64().unwrap_or(0.0);
        if missing > 5.0 && now.distance(self.start.forward()) < 1e-3 {
            let why =
                say!("the mouse was moved and the view stayed as it was", "鼠标动了，视线没有变");
            let help = say!(
                "a plugin may hold the camera; let some time pass and try again",
                "可能有插件占着镜头，过一会儿再试"
            );
            return Going::Over(Err(Failure::new("view_fixed", why, help)));
        }
        Going::Over(Ok(done))
    }
}

impl Desk {
    /// A thing by the number that `look` gave.
    fn thing(&self, number: f64) -> Result<&Thing, Failure> {
        let index = number as usize;
        let known = number.fract() == 0.0
            && number >= 0.0
            && (self.access.sees_all() || self.seen.contains(&index));
        self.things.get(index).filter(|_| known).ok_or_else(|| {
            let why = say!(
                "there is no thing {number} that you have seen",
                "你没有见过编号是 {number} 的东西"
            );
            let help = say!("take a number that look has given", "用 look 给出的编号");
            Failure::new("unknown_thing", why, help)
        })
    }
}

/// The surfaces at this point of the map, the one closest to a height first.
fn floors(scene: &Scene, x: f64, y: f64, near: f64) -> Vec<DVec3> {
    let mut from = near + 200.0;
    let mut found = vec![];
    // From the sky down through every floor.
    while let Some(ground) =
        scene.ground(DVec3::new(x, y, from), 400.0).filter(|_| found.len() < 64)
    {
        found.push(DVec3::new(x, y, ground.height));
        from = ground.height - 0.05;
    }
    found.sort_by(|a, b| (a.z - near).abs().total_cmp(&(b.z - near).abs()));
    found
}

/// The first of these places that is no island, such as a roof, or else the first.
fn open_place(scene: &Scene, foot: DVec3, places: &[DVec3], near: f64) -> Option<DVec3> {
    let open = |place: &&DVec3| !scene.is_cut_off(foot, **place, &Walker::default(), near);
    places.iter().find(open).or(places.first()).copied()
}

/// The way there, or why there is none.
fn find_way(scene: &Scene, foot: DVec3, to: DVec3, near: f64) -> Result<Route, Failure> {
    // Somebody in the air walks on from where they come down.
    let below = scene.ground(foot + DVec3::Z * 0.5, 50.0);
    let foot = below.map_or(foot, |ground| foot.with_z(ground.height));
    scene.route(foot, to, &Walker::default(), near, MOST_PLACES).map_err(|none| {
        let walls: Vec<&str> = none.walls.iter().map(|wall| scene.material(*wall)).collect();
        let left = round(none.nearest.distance(to));
        let what = match (none.given_up, walls.is_empty()) {
            (true, _) => {
                say!("no way was found before the search ended", "搜索结束时还没有找到路")
            }
            (false, true) => say!("there is no way on foot", "走不过去"),
            (false, false) => {
                let walls = walls.join(", ");
                say!("there is no way on foot; {walls} stands there", "走不过去，{walls} 挡在那里")
            }
        };
        let why = say!(
            "{what}. The closest place that can be reached is {left} m away from it",
            "{what}。能走到的最近的地方离它 {left} 米",
            what = what
        );
        let help = say!(
            "go to `nearest` or to another place, or give a larger `near`",
            "改去 `nearest` 或别处，或者把 `near` 写大一些"
        );
        Failure::new("path_blocked", why, help).with("nearest", told(none.nearest))
    })
}

/// Where somebody can stand to have a thing in front of them, the closest first.
fn in_front_of(scene: &Scene, thing: &Thing, foot: DVec3) -> Vec<DVec3> {
    let (middle, half) = (thing.middle(), (thing.high - thing.low) / 2.0 + 1.0);
    let sides = [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)];
    let corners = [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)];
    let mut places: Vec<DVec3> = sides
        .into_iter()
        .chain(corners)
        .filter_map(|(x, y)| {
            let floors = floors(scene, middle.x + x * half.x, middle.y + y * half.y, thing.low.z);
            open_place(scene, foot, &floors, 0.5)
        })
        .collect();
    places.sort_by(|a, b| a.distance(foot).total_cmp(&b.distance(foot)));
    places
}

/// Walks along a route and finds a new one if it gets away from it.
pub struct Go {
    to: DVec3,
    near: f64,
    route: Route,
    /// The point of the route that comes next.
    next: usize,
    mouse: Mouse,
    first: u64,
    last: u64,
    before: DVec3,
    walked: f64,
    /// Metres that were left when there was some progress, and the step.
    best: (f64, u64),
    /// How often a new way was looked for.
    again: u32,
    /// The last step in which the view was more or less towards the next point.
    faced: u64,
    /// Steps since it has arrived.
    arrived: Option<u32>,
    /// What to look at in the end.
    face: Option<DVec3>,
    turn: Option<Turn>,
}

/// Radians within which somebody walks on while they turn.
const FACES: f64 = 0.6;
/// Steps without progress after which something is wrong.
const PATIENCE: u64 = 60;

impl Go {
    pub fn begin(
        desk: &mut Desk,
        play: &mut Play,
        arguments: &Map<String, Value>,
    ) -> Result<Box<dyn Task>, Failure> {
        let world = play.plugins.world();
        let scene = &world.scene;
        let foot = Character::find(&world)?.foot;
        let near = number(arguments, "near").unwrap_or(0.5).max(0.2);
        let numbers = ["x", "y", "z"].map(|name| number(arguments, name));
        let (to, route, face) = match (numbers, number(arguments, "thing")) {
            ([Some(x), Some(y), z], None) => {
                let to = match z {
                    Some(z) => scene
                        .ground(DVec3::new(x, y, z + 1.0), 3.0)
                        .map(|ground| DVec3::new(x, y, ground.height)),
                    None => open_place(scene, foot, &floors(scene, x, y, foot.z), near),
                };
                let to = to.ok_or_else(|| {
                    let help = say!(
                        "take a place inside of the scene, and leave z out if you do not know it",
                        "选场景里面的位置，不知道 z 就不写"
                    );
                    let why = say!("there is no ground at this place", "这个位置没有地面");
                    Failure::new("no_ground", why, help)
                })?;
                (to, find_way(scene, foot, to, near)?, None)
            }
            ([None, None, None], Some(thing)) => {
                let thing = desk.thing(thing)?;
                let mut last = None;
                let mut found = None;
                for to in in_front_of(scene, thing, foot) {
                    match find_way(scene, foot, to, near) {
                        Ok(route) => {
                            found = Some((to, route));
                            break;
                        }
                        Err(failure) => _ = last.get_or_insert(failure),
                    }
                }
                let (to, route) = found.ok_or_else(|| {
                    last.unwrap_or_else(|| {
                        let why =
                            say!("there is no ground around this thing", "这个东西周围没有地面");
                        let help = say!("go to a place instead", "改为走到某个位置");
                        Failure::new("path_blocked", why, help)
                    })
                })?;
                (to, route, Some(thing.middle()))
            }
            _ => {
                let why = say!("go needs either x and y, or thing", "go 要有 x 和 y，或者 thing");
                let help = say!("give one of them", "写上其中一种");
                return Err(Failure::new("bad_argument", why, help));
            }
        };
        let first = play.clock().steps();
        Ok(Box::new(Self {
            to,
            near,
            route,
            next: 1,
            mouse: Mouse::new(),
            first,
            last: first + steps(number(arguments, "seconds").unwrap_or(MOST_SECONDS)),
            before: foot,
            walked: 0.0,
            best: (f64::INFINITY, first),
            again: 0,
            faced: first,
            arrived: None,
            face,
            turn: None,
        }))
    }

    /// Metres along the route from here.
    fn left(&self, foot: DVec3) -> f64 {
        let rest = &self.route.points[self.next.min(self.route.points.len() - 1)..];
        let further: f64 = rest.windows(2).map(|pair| pair[0].distance(pair[1])).sum();
        further + rest.first().map_or(0.0, |point| flat(*point - foot).length())
    }

    fn told(&self, play: &Play, foot: DVec3) -> Map<String, Value> {
        object(json!({
            "place": told(foot),
            "walked": round(self.walked),
            "seconds": seconds(play.clock().steps() - self.first),
        }))
    }

    /// Stops and says why it has not got there.
    fn fail(
        &self,
        play: &mut Play,
        foot: DVec3,
        code: &'static str,
        why: Words,
        help: Words,
    ) -> Going {
        play.input.release(key("w"), play.clock().now());
        let mut failure = Failure::new(code, why, help);
        failure.more = self.told(play, foot);
        failure.more.insert("left".into(), json!(round(self.left(foot))));
        Going::Over(Err(failure))
    }
}

fn flat(way: DVec3) -> DVec2 {
    way.truncate()
}

impl Task for Go {
    fn next(&mut self, _: &mut Desk, engine: &mut dyn crate::Engine) -> Going {
        let play = engine.play();
        if let Some(turn) = &mut self.turn {
            if turn.go_on(play).is_none() {
                return Going::Step;
            }
            let foot = Character::find(&play.plugins.world()).map_or(self.before, |c| c.foot);
            return Going::Over(Ok(self.told(play, foot)));
        }
        let (now, step) = (play.clock().now(), play.clock().steps());
        let character = Character::find(&play.plugins.world());
        let (foot, height) = match character {
            Ok(character) => (character.foot, character.height),
            Err(failure) => {
                play.input.release(key("w"), now);
                return Going::Over(Err(failure));
            }
        };
        let gone = flat(foot - self.before);
        self.walked += gone.length();
        self.before = foot;

        // There, and then until it stands.
        let there = flat(self.to - foot).length() <= self.near && (self.to.z - foot.z).abs() < 1.0;
        if there || self.arrived.is_some() {
            play.input.release(key("w"), now);
            let steps = self.arrived.map_or(0, |steps| steps + 1);
            self.arrived = Some(steps);
            if steps < 3 || (gone.length() > 0.002 && steps < 60) {
                return Going::Step;
            }
            if let Some(face) = self.face {
                self.turn = Some(Turn::to(play, Goal::Place(face)));
                return Going::Again;
            }
            return Going::Over(Ok(self.told(play, foot)));
        }

        // The next point of the way, and those that have been passed already.
        let points = &self.route.points;
        while self.next + 1 < points.len() {
            let (from, to) = (flat(points[self.next - 1]), flat(points[self.next]));
            let along = (to - from).normalize_or_zero();
            let left = to - flat(foot);
            let passed = left.dot(along) < 0.0 && left.length() < 1.0;
            if left.length() > 0.25 && !passed {
                break;
            }
            self.next += 1;
        }
        let point = points[self.next.min(points.len() - 1)];
        let left = self.left(foot);
        if left < self.best.0 - 0.1 {
            self.best = (left, step);
        }
        let stuck = step - self.best.1 > PATIENCE;
        let last = flat(points[self.next.max(1) - 1]);
        let along = flat(point) - last;
        let side = (flat(foot) - last).perp_dot(along.normalize_or_zero()).abs();
        let on_the_ground = height.is_some_and(|height| height < 0.3);
        if step - self.faced > PATIENCE {
            return self.fail(
                play,
                foot,
                "view_fixed",
                say!(
                    "the mouse was moved and the view did not turn towards the way",
                    "鼠标动了，视线没有转向要走的方向"
                ),
                say!(
                    "a plugin may hold the camera; look at the plugins and the events",
                    "可能有插件占着镜头，看看插件和事件"
                ),
            );
        }
        if (stuck || side > 1.5) && on_the_ground {
            if stuck && self.walked < 0.3 {
                return self.fail(
                    play,
                    foot,
                    "does_not_move",
                    say!("w is held and the character stays where it is", "按着 w，角色没有动"),
                    say!(
                        "a plugin may take other keys; try them with press",
                        "插件可能用别的键，用 press 试试"
                    ),
                );
            }
            self.again += 1;
            let route = {
                let world = play.plugins.world();
                find_way(&world.scene, foot, self.to, self.near)
            };
            match route {
                Ok(route) if self.again <= 4 => {
                    (self.route, self.next, self.best) = (route, 1, (f64::INFINITY, step));
                    return Going::Again;
                }
                Ok(_) => {
                    return self.fail(
                        play,
                        foot,
                        "stuck",
                        say!(
                            "the character does not get on, whatever way it takes",
                            "换了几条路，角色还是过不去"
                        ),
                        say!(
                            "look at what is around, press keys, or go somewhere else first",
                            "看看周围，按键试试，或者先去别处"
                        ),
                    );
                }
                Err(failure) => {
                    play.input.release(key("w"), now);
                    return Going::Over(Err(failure));
                }
            }
        }
        if step >= self.last {
            return self.fail(
                play,
                foot,
                "not_there_yet",
                say!("the time was over before it got there", "时间到了，还没有走到"),
                say!("call go again with the same place", "用同一个位置再调用一次 go"),
            );
        }

        let view = play.plugins.world().view_of_step();
        let way = point - foot;
        let mut missing = Mouse::missing(&view, way);
        // Up and down is left as it is.
        missing.y = 0.0;
        self.mouse.turn(play, missing);
        if missing.x.abs() <= FACES {
            self.faced = step;
        }
        // Somebody who runs needs a while to stop, and turns on the spot before a sharp corner.
        let speed = gone.length() / openwarband_play::Ticks::STEP.seconds();
        let near = flat(way).length() < speed * 0.12;
        let after = points.get(self.next + 1).map(|after| flat(*after - point));
        let sharp = after.is_none_or(|after| after.angle_to(flat(way)).abs() > 0.8);
        if missing.x.abs() > FACES || (near && sharp && speed > 1.5) {
            play.input.release(key("w"), now);
        } else {
            play.input.press(key("w"), now);
        }
        Going::Step
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_floor_closest_in_height_comes_first() {
        let mut scene = Scene::default();
        for z in [0.0, 3.0, 6.0] {
            let corners = [[-9.0, -9.0, z], [9.0, -9.0, z], [0.0, 9.0, z]].map(Into::into);
            scene.add_shape(&corners, "floor");
        }
        let at = |near| floors(&scene, 0.0, 0.0, near).first().map(|place| place.z);
        assert_eq!(
            [at(-1.0), at(2.0), at(3.2), at(50.0)],
            [Some(0.0), Some(3.0), Some(3.0), Some(6.0)]
        );
        assert!(floors(&scene, 50.0, 0.0, 0.0).is_empty());
    }

    #[test]
    fn missing_angles_are_to_the_right_and_down() {
        let view = View { place: DVec3::ZERO, yaw: 0.0, pitch: 0.0, fov: 1.0 };
        let missing = |x, y, z| Mouse::missing(&view, DVec3::new(x, y, z));
        assert!(missing(1.0, 0.0, 0.0).distance(DVec2::new(PI / 2.0, 0.0)) < 1e-9);
        assert!(missing(0.0, 1.0, -1.0).distance(DVec2::new(0.0, PI / 4.0)) < 1e-9);
    }
}
