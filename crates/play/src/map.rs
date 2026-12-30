//! The player at the map of a campaign: from where he looks at it, what he points at, and where he sends his party.
//!
//! The texts of the game say what the keys do: the left button sends the party somewhere, the right one turns the
//! view, the wheel brings it nearer, W, A, S and D move it, and the party waits while Space is down. How fast and
//! how far any of that goes is published only in part. What is not is a parameter that says so.

use crate::{Change, Event, Module, View, World};
use glam::{DVec2, DVec3};
use openwarband_script::{Aim, Machine};
use openwarband_table::{Origin, Parameter, Parameters};
use openwarband_words::say;
use std::f64::consts::{PI, TAU};

/// What the player sees of the map, and how he moves over it.
pub static PARAMETERS: [Parameter; 34] = [
    Parameter::number(
        "map.west",
        -180.0,
        [-100_000.0, 100_000.0],
        Origin::File("module.ini", "map_min_x"),
        || say!("How far to the west the view goes.", "镜头最西能到哪里。"),
    ),
    Parameter::number(
        "map.east",
        180.0,
        [-100_000.0, 100_000.0],
        Origin::File("module.ini", "map_max_x"),
        || say!("How far to the east the view goes.", "镜头最东能到哪里。"),
    ),
    Parameter::number(
        "map.south",
        -145.0,
        [-100_000.0, 100_000.0],
        Origin::File("module.ini", "map_min_y"),
        || say!("How far to the south the view goes.", "镜头最南能到哪里。"),
    ),
    Parameter::number(
        "map.north",
        145.0,
        [-100_000.0, 100_000.0],
        Origin::File("module.ini", "map_max_y"),
        || say!("How far to the north the view goes.", "镜头最北能到哪里。"),
    ),
    Parameter::number(
        "map.nearest",
        0.5,
        [0.01, 10.0],
        Origin::File("module.ini", "map_min_elevation"),
        || {
            say!(
                "How high the view is when it is nearest. `map.distance` says what that means.",
                "镜头拉到最近时有多高，换算见 `map.distance`。"
            )
        },
    ),
    Parameter::number(
        "map.farthest",
        1.0,
        [0.01, 10.0],
        Origin::File("module.ini", "map_max_elevation"),
        || say!("The same when it is farthest away.", "镜头拉到最远时有多高。"),
    ),
    Parameter::number("map.distance", 90.0, [1.0, 10_000.0], Origin::Unknown, || {
        say!(
            "Units from the eye to the middle of the picture at a height of 1. At another height it is as many times its third power.",
            "高度是 1 时，眼睛离画面中间多少个单位。别的高度乘上它的三次方。"
        )
    }),
    Parameter::number(
        "map.far",
        175.0,
        [1.0, 10_000.0],
        Origin::File("module.ini", "map_max_distance"),
        || say!("Units from the eye to the end of what is drawn.", "从眼睛起，画到多少个单位远。"),
    ),
    Parameter::number("map.fov", 60.0, [5.0, 150.0], Origin::Unknown, || {
        say!(
            "Degrees that the picture shows from its lower to its upper edge.",
            "画面从下到上看到多少度。"
        )
    }),
    Parameter::number("map.tilt", 50.0, [1.0, 89.0], Origin::Unknown, || {
        say!("Degrees by which the view looks down at first.", "一开始向下看多少度。")
    }),
    Parameter::number("map.tilt_least", 25.0, [1.0, 89.0], Origin::Unknown, || {
        say!("The least that the player can look down.", "玩家最少向下看多少度。")
    }),
    Parameter::number("map.tilt_most", 85.0, [1.0, 89.0], Origin::Unknown, || {
        say!("The most.", "最多向下看多少度。")
    }),
    Parameter::number("map.turn", 0.25, [0.0, 10.0], Origin::Unknown, || {
        say!(
            "Degrees that the view turns when the pointer goes a thousandth of the width of the window with the right button down.",
            "按住右键时，指针每走窗口宽度的千分之一，镜头转多少度。"
        )
    }),
    Parameter::number("map.wheel", 0.04, [0.0, 1.0], Origin::Unknown, || {
        say!("How much lower the view is for a notch of the wheel.", "滚轮转一格，镜头低多少。")
    }),
    Parameter::number("map.zoom", 0.4, [0.0, 10.0], Origin::Unknown, || {
        say!(
            "How much lower it gets in a second while a key for that is down.",
            "按住拉近的键时，每秒低多少。"
        )
    }),
    Parameter::number("map.slide", 0.9, [0.0, 100.0], Origin::Unknown, || {
        say!(
            "How fast the view moves over the map, in a second: so many times its distance.",
            "镜头在地图上移动的速度：每秒走它到地面距离的几倍。"
        )
    }),
    Parameter::number("map.slide_edge", 4.0, [0.0, 100.0], Origin::Unknown, || {
        say!(
            "How near the edge of the window the pointer moves the view, in thousandths of its width. 0 is never.",
            "指针离窗口边缘多近时镜头跟着移动，单位是窗口宽度的千分之一。0 是不移动。"
        )
    }),
    Parameter::number("map.reach", 0.5, [0.0, 100.0], Origin::Unknown, || {
        say!(
            "Units from the middle of a party within which the pointer is on it.",
            "指针离一支队伍的中间多少个单位以内，算是指着它。"
        )
    }),
    Parameter::number("map.reach_town", 1.0, [0.0, 100.0], Origin::Unknown, || {
        say!(
            "The same for towns and whatever else stays in its place.",
            "城镇这类不动的东西是多少。"
        )
    }),
    Parameter::number("map.hurry", 4.0, [1.0, 100.0], Origin::Unknown, || {
        say!("How many times faster time goes while Ctrl is down.", "按住 Ctrl 时，时间快几倍。")
    }),
    Parameter::number("map.ground_reach", 10.0, [0.1, 1000.0], Origin::Unknown, || {
        say!("Units that a texture of the ground reaches.", "地面的一张贴图铺多少个单位。")
    }),
    Parameter::number(
        "map.sea_direction",
        -40.0,
        [-360.0, 360.0],
        Origin::File("module.ini", "map_sea_direction"),
        || say!("Degrees by which the picture of the sea is turned.", "海面的贴图转多少度。"),
    ),
    Parameter::number(
        "map.sea_speed_x",
        0.02,
        [-10.0, 10.0],
        Origin::File("module.ini", "map_sea_speed_x"),
        || {
            say!(
                "How far it moves along its width in a second, in parts of itself.",
                "它每秒沿自己的宽移动多少，按自己的大小算。"
            )
        },
    ),
    Parameter::number(
        "map.sea_speed_y",
        -0.02,
        [-10.0, 10.0],
        Origin::File("module.ini", "map_sea_speed_y"),
        || say!("The same along its height.", "沿自己的高移动多少。"),
    ),
    Parameter::number(
        "map.river_direction",
        140.0,
        [-360.0, 360.0],
        Origin::File("module.ini", "map_river_direction"),
        || say!("Degrees by which the picture of rivers is turned.", "河面的贴图转多少度。"),
    ),
    Parameter::number(
        "map.river_speed_x",
        0.01,
        [-10.0, 10.0],
        Origin::File("module.ini", "map_river_speed_x"),
        || {
            say!(
                "How far it moves along its width in a second, in parts of itself.",
                "它每秒沿自己的宽移动多少，按自己的大小算。"
            )
        },
    ),
    Parameter::number(
        "map.river_speed_y",
        -0.01,
        [-10.0, 10.0],
        Origin::File("module.ini", "map_river_speed_y"),
        || say!("The same along its height.", "沿自己的高移动多少。"),
    ),
    Parameter::number("map.trees", 0.5, [0.0, 20.0], Origin::Unknown, || {
        say!("Trees on a square unit of forest.", "树林里每平方单位有几棵树。")
    }),
    Parameter::number("map.tree_size", 0.5, [0.01, 100.0], Origin::Unknown, || {
        say!("How large a tree is, compared with its mesh.", "一棵树有多大，和它的网格相比。")
    }),
    Parameter::whole(
        "map.tree_kinds",
        17.0,
        [0.0, 26.0],
        Origin::File("module.ini", "map_tree_types"),
        || {
            say!(
                "How many of the meshes from `map_tree_a` on are used.",
                "从 `map_tree_a` 起用几种树。"
            )
        },
    ),
    Parameter::whole(
        "map.tree_kinds_snow",
        3.0,
        [0.0, 26.0],
        Origin::File("module.ini", "map_snow_tree_types"),
        || say!("The same from `snow_tree_a` on.", "从 `snow_tree_a` 起用几种。"),
    ),
    Parameter::whole(
        "map.tree_kinds_steppe",
        5.0,
        [0.0, 26.0],
        Origin::File("module.ini", "map_steppe_tree_types"),
        || say!("The same from `steppe_tree_a` on.", "从 `steppe_tree_a` 起用几种。"),
    ),
    Parameter::whole(
        "map.tree_kinds_desert",
        4.0,
        [0.0, 26.0],
        Origin::File("module.ini", "map_desert_tree_types"),
        || say!("The same from `desert_tree_a` on.", "从 `desert_tree_a` 起用几种。"),
    ),
    Parameter::number("map.gait", 60.0, [0.0, 10_000.0], Origin::Unknown, || {
        say!(
            "How fast icons walk: so much of the time that their meshes count goes by in a second.",
            "图标走路的速度：每秒走过网格自己的多少时间。"
        )
    }),
];

/// Keys by the numbers of `header_triggers.py`.
mod key {
    pub const AHEAD: [i64; 2] = [0x11, 0xc8];
    pub const BACK: [i64; 2] = [0x1f, 0xd0];
    pub const LEFT: [i64; 2] = [0x1e, 0xcb];
    pub const RIGHT: [i64; 2] = [0x20, 0xcd];
    pub const NEARER: [i64; 1] = [0x4e];
    pub const FARTHER: [i64; 1] = [0x4a];
    pub const WAIT: [i64; 1] = [0x39];
    pub const HURRY: [i64; 2] = [0x1d, 0x9d];
}

/// The present values of what this module needs in each step.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Rules {
    least: DVec2,
    most: DVec2,
    elevations: [f64; 2],
    distance: f64,
    fov: f64,
    tilts: [f64; 2],
    turn: f64,
    wheel: f64,
    zoom: f64,
    slide: f64,
    edge: f64,
    reach: [f64; 2],
    hurry: f64,
}

impl Rules {
    fn of(parameters: &Parameters) -> Self {
        let value = |name| parameters.value(name);
        let angle = |name| parameters.value(name).to_radians();
        Self {
            least: DVec2::new(value("map.west"), value("map.south")),
            most: DVec2::new(value("map.east"), value("map.north")),
            elevations: [value("map.nearest"), value("map.farthest")],
            distance: value("map.distance"),
            fov: angle("map.fov"),
            tilts: [angle("map.tilt_least"), angle("map.tilt_most")],
            turn: angle("map.turn"),
            wheel: value("map.wheel"),
            zoom: value("map.zoom"),
            slide: value("map.slide"),
            edge: value("map.slide_edge"),
            reach: [value("map.reach"), value("map.reach_town")],
            hurry: value("map.hurry"),
        }
    }
}

impl Default for Rules {
    fn default() -> Self {
        Self::of(&Parameters::of(&PARAMETERS))
    }
}

/// The parts of the day by the hour at which each ends: the name in `ui.csv`, and what it says without that. The game
/// has these words in this order. When each begins is a guess.
const TIMES: [(f64, &str, &str); 11] = [
    (1.0, "ui_midnight", "Midnight"),
    (4.0, "ui_late_night", "Late night"),
    (6.0, "ui_dawn", "Dawn"),
    (8.0, "ui_early_morning", "Early morning"),
    (11.0, "ui_morning", "Morning"),
    (13.0, "ui_noon", "Noon"),
    (16.0, "ui_afternoon", "Afternoon"),
    (18.0, "ui_late_afternoon", "Late afternoon"),
    (20.0, "ui_dusk", "Dusk"),
    (23.0, "ui_evening", "Evening"),
    (24.0, "ui_midnight", "Midnight"),
];

pub(crate) fn time_of_day(hour: f64) -> (&'static str, &'static str) {
    let time = TIMES.iter().find(|(end, ..)| hour < *end).unwrap_or(&TIMES[0]);
    (time.1, time.2)
}

/// What a button that is down does as the pointer moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hold {
    Turn,
    Drag,
}

/// The player's view of the map.
#[derive(Clone, Debug)]
pub struct Overlook {
    rules: Rules,
    /// What the view turns around.
    middle: DVec3,
    /// To the left of north, and how far it looks down.
    yaw: f64,
    tilt: f64,
    elevation: f64,
    /// The party that it follows.
    follows: Option<i64>,
    /// Where the pointer is: 1000 from left to right, and 750 from below.
    pointer: DVec2,
    hold: Option<Hold>,
    /// The place or the party below the pointer.
    points_at: Option<Aim>,
    /// The map was there in the last step.
    there: bool,
    /// How wide the window is, compared with its height.
    aspect: f64,
}

impl Default for Overlook {
    fn default() -> Self {
        let rules = Rules::default();
        let tilt = PARAMETERS.iter().find(|one| one.name == "map.tilt");
        Self {
            rules,
            middle: DVec3::ZERO,
            yaw: 0.0,
            tilt: tilt.map_or(1.0, |one| one.start.to_radians()),
            elevation: (rules.elevations[0] + rules.elevations[1]) / 2.0,
            follows: Some(0),
            pointer: DVec2::new(500.0, 375.0),
            hold: None,
            points_at: None,
            there: false,
            aspect: 4.0 / 3.0,
        }
    }
}

/// The share of the way to where it should be that the view goes in a step.
const SETTLES: f64 = 0.15;
/// Units that the eye stays above the ground.
const ABOVE: f64 = 0.4;
/// The view of who wants to see farther than this along a ray sees nothing there.
const LONGEST: f64 = 2000.0;

/// The height of the ground, which is 0 beyond the map.
fn height(machine: &Machine, place: DVec2) -> f64 {
    let ground = machine.data().map.ground([place.x as f32, place.y as f32]);
    ground.map_or(0.0, |ground| f64::from(ground.height))
}

fn party(machine: &Machine, number: i64) -> Option<DVec3> {
    let party = machine.state.campaign.party(number).filter(|party| party.active)?;
    Some(DVec3::from(party.place.map(f64::from)))
}

impl Overlook {
    pub(crate) fn follow_parameters(&mut self, parameters: &Parameters) {
        let rules = Rules::of(parameters);
        if rules != self.rules {
            self.rules = rules;
            self.stay_within();
        }
    }

    fn stay_within(&mut self) {
        let Rules { least, most, elevations: [low, high], tilts, .. } = self.rules;
        // A module can have its limits the wrong way round.
        let flat = self.middle.truncate().max(least).min(most.max(least));
        self.middle = flat.extend(self.middle.z);
        self.elevation = self.elevation.max(low).min(high.max(low));
        self.tilt = self.tilt.max(tilts[0]).min(tilts[1].max(tilts[0]));
    }

    /// Units from the eye to the middle.
    pub fn distance(&self) -> f64 {
        self.rules.distance * self.elevation.powi(3)
    }

    /// The place or the party that the pointer is on.
    pub fn points_at(&self) -> Option<Aim> {
        self.points_at
    }

    /// Where the pointer is: 1000 from left to right, and 750 from below.
    pub fn pointer(&self) -> [f64; 2] {
        self.pointer.into()
    }

    /// From where the player sees the map, if he does.
    pub(crate) fn seen(&self, module: &Module) -> Option<View> {
        (self.there && module.on_map()).then(|| self.view(&module.machine))
    }

    fn view(&self, machine: &Machine) -> View {
        let mut view =
            View { place: self.middle, yaw: self.yaw, pitch: -self.tilt, fov: self.rules.fov };
        view.place -= view.forward() * self.distance();
        view.place.z = view.place.z.max(height(machine, view.place.truncate()) + ABOVE);
        view
    }

    /// From the eye through the pointer.
    fn ray(&self, view: &View) -> DVec3 {
        let forward = view.forward();
        let right = DVec3::new(view.yaw.cos(), view.yaw.sin(), 0.0);
        let half = (view.fov / 2.0).tan();
        let [across, up] =
            [self.pointer.x / 500.0 - 1.0, self.pointer.y / 375.0 - 1.0].map(|v| v * half);
        (forward + right * across * self.aspect + right.cross(forward) * up).normalize()
    }

    /// Where a ray meets the ground.
    fn meets(machine: &Machine, from: DVec3, way: DVec3) -> Option<DVec3> {
        let above = |far: f64| {
            let place = from + way * far;
            place.z - height(machine, place.truncate())
        };
        let mut far = 0.0;
        while far < LONGEST {
            // The higher it is, the longer the next step can be.
            let next = far + (above(far) * 0.5).max(0.2);
            if above(next) <= 0.0 {
                let (mut near, mut beyond) = (far, next);
                for _ in 0..16 {
                    let middle = (near + beyond) / 2.0;
                    if above(middle) > 0.0 { near = middle } else { beyond = middle }
                }
                return Some(from + way * beyond);
            }
            far = next;
        }
        None
    }

    /// What lies below the pointer: the party that is nearest to it, or else a place.
    fn look_below(&mut self, machine: &mut Machine) {
        let view = self.view(machine);
        let (from, way) = (view.place, self.ray(&view));
        let ground = Self::meets(machine, from, way);
        if let Some(place) = ground {
            machine.pointer_on_map = place.truncate().as_vec2().into();
        }
        let end = ground.map_or(LONGEST, |place| place.distance(from));
        let aside = |seen: openwarband_script::Seen| {
            let middle = DVec3::from(seen.place.place.map(f64::from)) - from;
            let far = middle.dot(way);
            let is_town = machine.state.campaign.party(seen.number)?.is_static();
            let reach = self.rules.reach[usize::from(is_town)];
            let share = (middle - way * far).length() / reach.max(1e-6);
            let near = share <= 1.0 && far > 0.0 && far < end + reach;
            // Whoever moves comes before the town that he passes.
            near.then_some(((is_town, share), seen.number))
        };
        let parties = machine.seen().filter(|seen| seen.number != 0).filter_map(aside);
        let nearest = parties.min_by(|((a, x), _), ((b, y), _)| a.cmp(b).then(x.total_cmp(y)));
        self.points_at = match nearest {
            Some((_, number)) => Some(Aim::Party(number)),
            None => ground.map(|place| Aim::Place([place.x as f32, place.y as f32])),
        };
    }

    fn point(&mut self, machine: &Machine, to: DVec2) {
        let before = self.pointer;
        self.pointer = to;
        let moved = to - before;
        match self.hold {
            Some(Hold::Turn) => {
                self.yaw = (self.yaw - moved.x * self.rules.turn + PI).rem_euclid(TAU) - PI;
                self.tilt -= moved.y * self.rules.turn;
            }
            Some(Hold::Drag) => {
                // What was below the pointer stays there, as far as the map is flat.
                let view = self.view(machine);
                let level = |pointer: DVec2| {
                    let way = Self { pointer, ..self.clone() }.ray(&view);
                    let far = (self.middle.z - view.place.z) / way.z;
                    (way.z < 0.0).then(|| (view.place + way * far).truncate())
                };
                if let (Some(from), Some(now)) = (level(before), level(to)) {
                    self.middle += (from - now).extend(0.0);
                    self.follows = None;
                }
            }
            None => {}
        }
    }

    /// Takes in what the player has done in a step, before the module has its own.
    pub(crate) fn step(&mut self, module: &mut Module, events: &[Event], seconds: f64) {
        (module.machine.waits, module.machine.hurry) = (false, 1.0);
        if !module.on_map() {
            (self.there, self.hold, self.points_at) = (false, None, None);
            return;
        }
        let window = module.window();
        self.aspect = f64::from(window[0]) / f64::from(window[1].max(1.0));
        if let Some(party) = module.take_followed() {
            self.follows = Some(party);
        }
        if !self.there {
            self.there = true;
            self.follows.get_or_insert(0);
            self.arrive(&module.machine);
        }
        let free = module.is_free();
        if !free {
            (self.hold, self.points_at) = (None, None);
        }
        for event in events {
            match (event.key.name(), event.change) {
                ("pointer", Change::Move(to)) => self.point(&module.machine, to.into()),
                // The bar below the map takes what is done on it.
                (
                    "wheel" | "mouse_left" | "mouse_middle" | "mouse_right",
                    Change::Down | Change::Move(_),
                ) if free && module.covers(self.pointer.as_vec2().into()) => {}
                ("wheel", Change::Move([_, up])) if free => {
                    self.elevation -= up * self.rules.wheel;
                }
                ("mouse_right", Change::Down) if free => self.hold = Some(Hold::Turn),
                ("mouse_middle", Change::Down) if free => self.hold = Some(Hold::Drag),
                ("mouse_right" | "mouse_middle", Change::Up | Change::Lost) => self.hold = None,
                ("mouse_left", Change::Down) if free => {
                    self.look_below(&mut module.machine);
                    if self.points_at.is_some() {
                        module.machine.send(self.points_at);
                        self.follows = Some(0);
                    }
                }
                _ => {}
            }
            self.stay_within();
        }
        if free {
            self.slide(&module.machine, seconds);
            let down = |keys: &[i64]| keys.iter().any(|key| module.machine.keys.down.contains(key));
            let (waits, hurries) = (down(&key::WAIT), down(&key::HURRY));
            module.machine.waits = waits;
            module.machine.hurry = if hurries { self.rules.hurry } else { 1.0 };
        }
        if let Some(place) = self.follows.and_then(|number| party(&module.machine, number)) {
            self.middle += (place - self.middle) * SETTLES;
        } else {
            let ground = height(&module.machine, self.middle.truncate());
            self.middle.z += (ground - self.middle.z) * SETTLES;
        }
        self.stay_within();
        if free && self.hold.is_none() {
            self.look_below(&mut module.machine);
            if module.covers(self.pointer.as_vec2().into()) {
                self.points_at = None;
            }
        }
    }

    /// Moves over the map as long as keys are down, or the pointer is at the edge of the window.
    fn slide(&mut self, machine: &Machine, seconds: f64) {
        let down = |keys: &[i64]| keys.iter().any(|key| machine.keys.down.contains(key));
        let both = |more: bool, less: bool| f64::from(u8::from(more)) - f64::from(u8::from(less));
        let DVec2 { x, y } = self.pointer;
        let edge = self.rules.edge;
        let at = |near: bool| near && edge > 0.0 && self.hold.is_none();
        let right =
            both(down(&key::RIGHT) || at(x > 1000.0 - edge), down(&key::LEFT) || at(x < edge));
        let ahead =
            both(down(&key::AHEAD) || at(y > 750.0 - edge), down(&key::BACK) || at(y < edge));
        if right != 0.0 || ahead != 0.0 {
            let way = DVec2::from_angle(self.yaw).rotate(DVec2::new(right, ahead)).normalize();
            self.middle += (way * self.rules.slide * self.distance() * seconds).extend(0.0);
            self.follows = None;
        }
        let nearer = both(down(&key::NEARER), down(&key::FARTHER));
        self.elevation -= nearer * self.rules.zoom * seconds;
        self.stay_within();
    }

    /// Goes at once to what it follows.
    fn arrive(&mut self, machine: &Machine) {
        if let Some(place) = self.follows.and_then(|number| party(machine, number)) {
            self.middle = place;
        }
        self.stay_within();
    }
}

impl World {
    /// Goes to where the player's party is now. This is for whoever has moved it between two steps.
    pub fn look_at_party(&mut self) {
        let Some(module) = self.module.as_ref().filter(|module| module.on_map()) else { return };
        (self.overlook.follows, self.overlook.there) = (Some(0), true);
        self.overlook.arrive(&module.machine);
        let view = self.overlook.view(&module.machine);
        self.lead(Some(view));
    }
}
