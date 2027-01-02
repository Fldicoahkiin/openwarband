//! The player at the map of a campaign: from where he looks at it, what he points at, and where he sends his party.
//!
//! The eye looks at a place above the ground, from a distance that alone says how far down it looks. Keys, the wheel, and
//! the pointer at the sides of the window speed the view up, and it slows down by itself. It follows a party until the
//! player moves it. The numbers are those of the original.

use crate::{Change, Event, Module, View, World};
use glam::{DVec2, DVec3};
use openwarband_script::{Aim, Machine};
use openwarband_table::{Origin, Parameter, Parameters};
use openwarband_words::say;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// Where WSE2 keeps what a module sets of its own.
const CONFIG: &str = "module_config.ini";

/// What the player sees of the map, and how he moves over it.
pub static PARAMETERS: [Parameter; 43] = [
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
        3.5,
        [0.01, 1000.0],
        Origin::File(CONFIG, "fMapCameraMinZoom"),
        || {
            say!(
                "Units from the eye to what it looks at, when it is nearest.",
                "镜头拉到最近时，眼睛离它看着的地方多少个单位。"
            )
        },
    ),
    Parameter::number(
        "map.distance",
        175.0,
        [1.0, 10_000.0],
        Origin::File("module.ini", "map_max_distance"),
        || say!("The same when it is farthest away.", "拉到最远时是多少。"),
    ),
    Parameter::number(
        "map.tilt_least",
        0.1,
        [0.0, FRAC_PI_2],
        Origin::File("module.ini", "map_min_elevation"),
        || {
            say!(
                "Radians by which the view looks down at least.",
                "镜头至少向下看多少，单位是弧度。"
            )
        },
    ),
    Parameter::number(
        "map.tilt_most",
        FRAC_PI_2,
        [0.0, FRAC_PI_2],
        Origin::File("module.ini", "map_max_elevation"),
        || say!("The same at most: this is straight down.", "最多向下看多少，这个数是正上方往下。"),
    ),
    Parameter::number("map.first_distance", 5.0, [0.01, 10_000.0], Origin::Program, || {
        say!("The same at the beginning.", "一开始是多少。")
    }),
    Parameter::number("map.far", 300.0, [1.0, 10_000.0], Origin::Program, || {
        say!("Units from the eye to the end of what is drawn.", "从眼睛起，画到多少个单位远。")
    }),
    Parameter::number("map.fov", 40.0, [5.0, 150.0], Origin::Program, || {
        say!(
            "Degrees that the picture shows from its lower to its upper edge.",
            "画面从下到上看到多少度。"
        )
    }),
    Parameter::number("map.above", 1.0, [0.0, 100.0], Origin::Program, || {
        say!(
            "Units above the party that the view follows, where it looks.",
            "镜头看着它跟的队伍上面多少个单位高的地方。"
        )
    }),
    Parameter::number("map.tilt", 0.23, [0.0, FRAC_PI_2], Origin::Program, || {
        say!(
            "Radians by which the view looks down, before what its distance adds.",
            "镜头向下看多少弧度，还要加上下一项。"
        )
    }),
    Parameter::number("map.tilt_by_distance", 0.014, [0.0, 10.0], Origin::Program, || {
        say!("Radians that each unit of its distance adds.", "离得每远一个单位再加多少弧度。")
    }),
    Parameter::number("map.slide", 10.0, [0.0, 10_000.0], Origin::Program, || {
        say!(
            "How fast W, A, S and D move the view: as if it were so many units farther away than it is.",
            "用 W、A、S、D 移动镜头的快慢：离得越远移得越快，算的时候多加这么多个单位。"
        )
    }),
    Parameter::number("map.wheel", 0.2, [0.0, 0.9], Origin::Program, || {
        say!(
            "The share of its distance that a turn of the wheel brings the view nearer or farther.",
            "滚轮滚一下，镜头拉近或拉远自己距离的几分之几。"
        )
    }),
    Parameter::number("map.turn", 0.2217, [0.0, 10.0], Origin::Program, || {
        say!(
            "How much each point that the pointer goes to the side turns the view, while the right button is down.",
            "按住右键往旁边拖，指针每走一个像素，镜头转多少。"
        )
    }),
    Parameter::number("map.turn_keys", 1.1, [0.0, 100.0], Origin::Program, || {
        say!("The same for 1 and 3 of the number pad.", "按住小键盘的 1 或 3 时转多少。")
    }),
    Parameter::number("map.push", 0.1, [0.0, 10.0], Origin::Program, || {
        say!(
            "How much it turns, or comes nearer, for each point that the mouse goes on beyond an edge of the window.",
            "指针贴着窗口边缘还往外推，每推一个像素，镜头转多少或拉近拉远多少。"
        )
    }),
    Parameter::number("map.reach", 0.3, [0.0, 100.0], Origin::Program, || {
        say!(
            "How near a party has to be to where he points, for him to point at it. In units.",
            "指针离队伍多近时算指着它，按地图的单位。"
        )
    }),
    Parameter::number("map.reach_town", 0.6, [0.0, 100.0], Origin::Program, || {
        say!(
            "The same for towns, castles, villages and others that stay where they are.",
            "指着城镇、城堡、村庄这类不会动的地方时，要多近。"
        )
    }),
    Parameter::number("map.hurry", 10.0, [1.0, 100.0], Origin::Program, || {
        say!(
            "How many times faster time goes while Space and Ctrl are down together.",
            "同时按住空格和 Ctrl 时，时间快几倍。"
        )
    }),
    Parameter::number(
        "map.sun_moves",
        1.0,
        [0.0, 1.0],
        Origin::File(CONFIG, "bMapSunMoves"),
        || {
            say!(
                "1 if the sun goes round with the hour, and 0 if it always stands in the north-east.",
                "1 是太阳跟着钟点走，0 是一直在东北边。"
            )
        },
    ),
    Parameter::number("map.ground_reach", 10.0, [0.1, 1000.0], Origin::Program, || {
        say!("Units that a texture of the ground reaches.", "地面的一张贴图铺多少个单位。")
    }),
    Parameter::number(
        "map.sea_direction",
        -40.0,
        [-360.0, 360.0],
        Origin::File("module.ini", "map_sea_direction"),
        || say!("Degrees by which foam is turned.", "浪花的贴图转多少度。"),
    ),
    Parameter::number(
        "map.sea_rotation",
        300.0,
        [-360.0, 360.0],
        Origin::File("module.ini", "map_sea_wave_rotation"),
        || {
            say!(
                "Degrees by which the waves of the sea are turned. They run around the middle of the map, and somewhere they meet.",
                "海浪转多少度。海浪绕着地图中心排一圈，首尾相接的地方有一道缝。"
            )
        },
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
    Parameter::number("map.trees", 1.0, [0.0, 20.0], Origin::Program, || {
        say!("Trees on each triangle of forest.", "树林的每个三角形上有几棵树。")
    }),
    Parameter::number("map.tree_size", 1.0, [0.01, 100.0], Origin::Program, || {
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
    Parameter::number("map.gait", 2.3, [0.0, 100.0], Origin::Program, || {
        say!(
            "How often the legs of whoever walks go round in a second.",
            "走路的图标每秒迈几轮步子。"
        )
    }),
    Parameter::number("map.name", 0.78, [0.0, 10.0], Origin::Measured, || {
        say!(
            "How large the names of villages are, for a view that is as far away as they are.",
            "村庄的名称有多大，按镜头和它一样远时算。"
        )
    }),
    Parameter::number("map.name_medium", 1.17, [0.0, 10.0], Origin::Measured, || {
        say!(
            "The same with `pf_label_medium`, as castles have it.",
            "带 `pf_label_medium` 的，例如城堡。"
        )
    }),
    Parameter::number("map.name_large", 1.6, [0.0, 10.0], Origin::Measured, || {
        say!(
            "The same with `pf_label_large`, as towns have it.",
            "带 `pf_label_large` 的，例如城镇。"
        )
    }),
    Parameter::number("map.name_near", 16.0, [0.0, 1000.0], Origin::Measured, || {
        say!(
            "Names grow with the distance of the view. It counts as so many units more, so that they do not vanish nearby.",
            "镜头离得越远，名称越大。算的时候多加这么多个单位，近处才不会太小。"
        )
    }),
    Parameter::number("map.count", 13.2, [0.0, 1000.0], Origin::Measured, || {
        say!(
            "How large the number of people beside a party is, one unit away from the eye.",
            "队伍旁边的人数有多大，按离眼睛一个单位算。"
        )
    }),
];

/// `pf_no_label` in `header_parties.py`.
const NO_LABEL: i64 = 0x8_0000;

/// Keys by the numbers of `header_triggers.py`.
mod key {
    pub const AHEAD: [i64; 2] = [0x11, 0xc8];
    pub const BACK: [i64; 2] = [0x1f, 0xd0];
    pub const LEFT: [i64; 2] = [0x1e, 0xcb];
    pub const RIGHT: [i64; 2] = [0x20, 0xcd];
    pub const TURN_RIGHT: [i64; 1] = [0x4f];
    pub const TURN_LEFT: [i64; 1] = [0x51];
    pub const WAIT: [i64; 1] = [0x39];
    pub const HURRY: [i64; 2] = [0x1d, 0x9d];
}

/// The present values of what this module needs in each step.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Rules {
    least: DVec2,
    most: DVec2,
    /// The least and the most distance, and that of the beginning.
    distances: [f64; 2],
    /// Radians at least and at most.
    tilts: [f64; 2],
    first: f64,
    above: f64,
    fov: f64,
    tilt: f64,
    tilt_by_distance: f64,
    slide: f64,
    wheel: f64,
    turn: f64,
    turn_keys: f64,
    push: f64,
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
            distances: [value("map.nearest"), value("map.distance")],
            tilts: [value("map.tilt_least"), value("map.tilt_most")],
            first: value("map.first_distance"),
            above: value("map.above"),
            fov: angle("map.fov"),
            tilt: value("map.tilt"),
            tilt_by_distance: value("map.tilt_by_distance"),
            slide: value("map.slide"),
            wheel: value("map.wheel"),
            turn: value("map.turn"),
            turn_keys: value("map.turn_keys"),
            push: value("map.push"),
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

/// The parts of the day by the hour at which each ends: the name in `ui.csv`, and what it says without that.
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

/// The player's view of the map.
#[derive(Clone, Debug)]
pub struct Overlook {
    rules: Rules,
    /// What the eye looks at.
    middle: DVec3,
    /// To the left of north.
    yaw: f64,
    /// Units from the eye to what it looks at.
    distance: f64,
    /// How fast it slides over the map, turns to the left and goes away, as far as the player moves it.
    slides: DVec2,
    turns: f64,
    leaves: f64,
    /// The party that it follows, and how fast it does.
    follows: Option<i64>,
    drifts: DVec3,
    /// Where the pointer is: 1000 from left to right, and 750 from below.
    pointer: DVec2,
    /// How far the mouse has gone on beyond the edge of the window that the pointer is at, to the right and up.
    pushed: DVec2,
    /// The right button turns the view, and the left one has been pressed on the map.
    holds: bool,
    pressed: bool,
    /// The party below the pointer, and the ground there.
    points_at: Option<i64>,
    ground: Option<[f32; 2]>,
    /// The map was there in the last step.
    there: bool,
    /// Width and height of the window, in points.
    window: DVec2,
}

impl Default for Overlook {
    fn default() -> Self {
        let rules = Rules::default();
        Self {
            rules,
            middle: DVec3::ZERO,
            yaw: 0.0,
            distance: rules.first,
            slides: DVec2::ZERO,
            turns: 0.0,
            leaves: 0.0,
            follows: Some(0),
            drifts: DVec3::ZERO,
            pointer: DVec2::new(500.0, 375.0),
            pushed: DVec2::ZERO,
            holds: false,
            pressed: false,
            points_at: None,
            ground: None,
            there: false,
            window: DVec2::new(1000.0, 750.0),
        }
    }
}

/// How far the view goes in a second for each unit of its speed, and the share of that which it loses.
const GOES: f64 = 10.0;
const SLOWS: f64 = 9.8;
/// How fast it speeds up towards the party that it follows, and the share of that which it loses.
const FOLLOWS: f64 = 4.0;
const FOLLOWS_SLOWS: f64 = 2.0;
/// It stays where it is while the party is this near, in shares of the distance from which it is seen. One that is far
/// away does not speed it up more than one that is a part of the map away.
const LETS_GO: f64 = 0.05;
const FAR_AWAY: f64 = 1.0 / 45.0;
/// The eye stays this many units above the ground that is as far before it.
const OVER_GROUND: f64 = 0.5;
/// The view of who wants to see farther than this along a ray sees nothing there.
const LONGEST: f64 = 2000.0;
/// The pointer is at an edge of the window that is this near, of 1000 from left to right.
const EDGE: f64 = 10.0;
/// What counts for the player's own party and for others, in the square of their distance from the eye.
const OTHERS_FIRST: f64 = 0.4;
const OWN_LAST: f64 = 0.35;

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
        let Rules { least, most, distances: [near, far], .. } = self.rules;
        // A module can have its limits the wrong way round.
        let flat = self.middle.truncate().max(least).min(most.max(least));
        self.middle = flat.extend(self.middle.z);
        self.distance = self.distance.max(near).min(far.max(near));
    }

    /// Units from the eye to what it looks at.
    pub fn distance(&self) -> f64 {
        self.distance
    }

    /// The party or the place that the pointer is on.
    pub fn points_at(&self) -> Option<Aim> {
        self.points_at.map(Aim::Party).or(self.ground.map(Aim::Place))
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
        let Rules { tilt, tilt_by_distance, tilts: [least, most], fov, .. } = self.rules;
        let pitch = -(tilt + tilt_by_distance * self.distance).max(least).min(most.max(least));
        let mut view = View { place: self.middle, yaw: self.yaw, pitch, fov };
        let forward = view.forward();
        view.place -= forward * self.distance;
        let before = (view.place + forward * OVER_GROUND).truncate();
        view.place.z = view.place.z.max(height(machine, before) + OVER_GROUND);
        view
    }

    /// From the eye through the pointer.
    fn ray(&self, view: &View) -> DVec3 {
        let forward = view.forward();
        let right = DVec3::new(view.yaw.cos(), view.yaw.sin(), 0.0);
        let half = (view.fov / 2.0).tan();
        let [across, up] =
            [self.pointer.x / 500.0 - 1.0, self.pointer.y / 375.0 - 1.0].map(|v| v * half);
        (forward + right * across * (self.window.x / self.window.y) + right.cross(forward) * up)
            .normalize()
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

    /// Finds what lies below the pointer: a party near the ray, or else the ground.
    fn look_below(&mut self, machine: &mut Machine) {
        let view = self.view(machine);
        let (from, way) = (view.place, self.ray(&view));
        let ground = Self::meets(machine, from, way);
        self.ground = ground.map(|place| place.truncate().as_vec2().into());
        if let Some(place) = self.ground {
            machine.pointer_on_map = place;
        }
        let end = ground.map_or(f64::MAX, |place| place.distance_squared(from) + 1.0);
        let main = machine.state.campaign.main_party;
        let near = |seen: openwarband_script::Seen| {
            let party = machine.state.campaign.party(seen.number)?;
            let middle = DVec3::from(seen.place.place.map(f64::from)) - from;
            let far = middle.dot(way);
            let aside = (middle - way * far).length();
            let own = if seen.number == main { OWN_LAST } else { 0.0 };
            let counts = middle.length_squared() - OTHERS_FIRST + own;
            let is_there = far > 0.0 && aside <= self.rules.reach[usize::from(party.is_static())];
            (is_there && counts <= end && party.flags & NO_LABEL == 0)
                .then_some((counts, seen.number))
        };
        let nearest = machine.seen().filter_map(near).min_by(|a, b| a.0.total_cmp(&b.0));
        self.points_at = nearest.map(|(_, number)| number);
    }

    /// Hears where the pointer goes, how far the mouse goes and what is pressed.
    fn hear(&mut self, module: &mut Module, event: &Event, seconds: f64) {
        let edge = |at: f64, end: f64| at < EDGE || at > end - EDGE;
        match (event.key.name(), event.change) {
            ("pointer", Change::Move(to)) => {
                let moved =
                    (DVec2::from(to) - self.pointer) * self.window / DVec2::new(1000.0, 750.0);
                self.pointer = to.into();
                if self.holds {
                    self.turns -= self.rules.turn * seconds * moved.x;
                }
                if !edge(self.pointer.x, 1000.0) {
                    self.pushed.x = 0.0;
                }
                if !edge(self.pointer.y, 750.0) {
                    self.pushed.y = 0.0;
                }
            }
            ("mouse", Change::Move([right, down])) => {
                let out = |at: f64, end: f64, by: f64| {
                    let leaves = at < EDGE && by < 0.0 || at > end - EDGE && by > 0.0;
                    if leaves { by } else { 0.0 }
                };
                self.pushed.x += out(self.pointer.x, 1000.0, right);
                self.pushed.y += out(self.pointer.y, 750.0, -down);
            }
            ("mouse_right" | "mouse_left", Change::Lost) => {
                (self.holds, self.pressed) = (false, false);
            }
            ("mouse_right", Change::Up) => self.holds = false,
            ("mouse_left", Change::Up) if std::mem::take(&mut self.pressed) => {
                self.look_below(&mut module.machine);
                let main = module.machine.state.campaign.main_party;
                let party = self.points_at.filter(|number| *number != main).map(Aim::Party);
                let ground = self.ground.filter(|place| module.machine.can_reach(main, *place));
                if let Some(aim) = party.or(ground.map(Aim::Place)) {
                    module.machine.send(Some(aim));
                }
                self.follows = Some(main);
            }
            // The bar below the map takes what is done on it.
            ("wheel" | "mouse_left" | "mouse_right", _)
                if module.covers(self.pointer.as_vec2().into()) => {}
            ("wheel", Change::Move([_, up])) if up != 0.0 => {
                self.leaves -= self.rules.wheel * self.distance * up.signum();
            }
            ("mouse_right", Change::Down) => self.holds = true,
            ("mouse_left", Change::Down) => self.pressed = true,
            _ => {}
        }
    }

    /// Takes in what the player has done in a step, before the module has its own.
    pub(crate) fn step(&mut self, module: &mut Module, events: &[Event], seconds: f64) {
        (module.machine.waits, module.machine.hurry) = (false, 1.0);
        if !module.on_map() {
            (self.there, self.holds, self.pressed) = (false, false, false);
            (self.points_at, self.ground) = (None, None);
            return;
        }
        self.window = DVec2::from(module.window().map(f64::from)).max(DVec2::ONE);
        if !self.there {
            self.there = true;
            self.follows = Some(module.machine.state.campaign.main_party);
            self.arrive(&module.machine);
        }
        if let Some((party, at_once)) = module.take_followed() {
            self.follows = Some(party);
            if at_once {
                self.arrive(&module.machine);
            }
        }
        let free = module.is_free();
        if free {
            events.iter().for_each(|event| self.hear(module, event, seconds));
            self.push(&module.machine, seconds);
            let down = |keys: &[i64]| keys.iter().any(|key| module.machine.keys.down.contains(key));
            let (waits, hurries) = (down(&key::WAIT), down(&key::HURRY));
            module.machine.waits = waits;
            module.machine.hurry = if hurries { self.rules.hurry } else { 1.0 };
        } else {
            (self.holds, self.pressed, self.pushed) = (false, false, DVec2::ZERO);
            (self.points_at, self.ground) = (None, None);
            // Whoever comes back has the pointer where it is then.
            for event in events {
                if let ("pointer", Change::Move(to)) = (event.key.name(), event.change) {
                    self.pointer = to.into();
                }
            }
        }
        self.go(&module.machine, seconds);
        let view = self.view(&module.machine);
        module.looks = [view.yaw, -view.pitch];
        if free {
            self.look_below(&mut module.machine);
            if module.covers(self.pointer.as_vec2().into()) {
                (self.points_at, self.ground) = (None, None);
            }
        }
    }

    /// Speeds the view up as long as keys are down, or the mouse pushes against an edge of the window.
    fn push(&mut self, machine: &Machine, seconds: f64) {
        let down = |keys: &[i64]| keys.iter().any(|key| machine.keys.down.contains(key));
        let both = |more: bool, less: bool| f64::from(u8::from(more)) - f64::from(u8::from(less));
        let right = both(down(&key::RIGHT), down(&key::LEFT));
        let ahead = both(down(&key::AHEAD), down(&key::BACK));
        if right != 0.0 || ahead != 0.0 {
            let way = DVec2::from_angle(self.yaw).rotate(DVec2::new(right, ahead));
            self.slides += way * (self.rules.slide + self.distance) * seconds;
            self.follows = None;
        }
        let left = both(down(&key::TURN_LEFT), down(&key::TURN_RIGHT));
        self.turns += left * self.rules.turn_keys * seconds;
        let pushed = self.pushed * self.rules.push;
        self.turns -= pushed.x.clamp(-1.0, 1.0) * seconds;
        self.leaves -= pushed.y.clamp(-2.0, 2.0) * self.distance * seconds;
    }

    /// Goes on as fast as it is now, and slower than before.
    fn go(&mut self, machine: &Machine, seconds: f64) {
        self.middle += (self.slides * GOES * seconds).extend(0.0);
        self.yaw = (self.yaw + self.turns * GOES * seconds + PI).rem_euclid(TAU) - PI;
        self.distance += self.leaves * GOES * seconds;
        self.stay_within();
        let left = (1.0 - SLOWS * seconds).max(0.0);
        self.slides *= left;
        self.turns *= left;
        self.leaves *= left;
        match self.follows.and_then(|number| party(machine, number)) {
            Some(place) => {
                let away = place + DVec3::Z * self.rules.above - self.middle;
                if away.length() > LETS_GO * self.distance {
                    let most = (self.rules.most - self.rules.least).length() * FAR_AWAY;
                    let flat = away.truncate().clamp(DVec2::splat(-most), DVec2::splat(most));
                    self.drifts += flat.extend(away.z) * FOLLOWS * seconds;
                }
            }
            None => self.drifts = DVec3::ZERO,
        }
        self.middle += self.drifts * seconds;
        self.stay_within();
        self.drifts *= 1.0 - FOLLOWS_SLOWS * seconds;
    }

    /// Goes at once to what it follows, and stands still there.
    fn arrive(&mut self, machine: &Machine) {
        (self.slides, self.turns, self.leaves) = (DVec2::ZERO, 0.0, 0.0);
        self.drifts = DVec3::ZERO;
        if let Some(place) = self.follows.and_then(|number| party(machine, number)) {
            self.middle = place + DVec3::Z * self.rules.above;
        }
        self.stay_within();
    }
}

impl World {
    /// Goes to where the player's party is now. This is for whoever has moved it between two steps.
    pub fn look_at_party(&mut self) {
        let Some(module) = self.module.as_ref().filter(|module| module.on_map()) else { return };
        let main = module.machine.state.campaign.main_party;
        (self.overlook.follows, self.overlook.there) = (Some(main), true);
        self.overlook.arrive(&module.machine);
        let view = self.overlook.view(&module.machine);
        self.lead(Some(view));
    }
}
