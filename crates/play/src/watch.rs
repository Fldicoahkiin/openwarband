//! From where the player of a mission is seen, by the rules of the original.
//!
//! Angles are in radians, and angles to a side grow to the left. What comes near something goes a part of the way in
//! each step that grows with the time.

use crate::{Scene, View};
use glam::{DAffine3, DQuat, DVec2, DVec3, EulerRot};
use openwarband_mission::AgentId;
use openwarband_table::{Origin, Parameter, Parameters};
use openwarband_words::say;
use std::f64::consts::{PI, TAU};

const CONFIG: &str = "rgl_config.ini";
const INI: &str = "module.ini";

pub static PARAMETERS: [Parameter; 20] = [
    Parameter::number("camera.height", 1.6, [0.0, 100.0], Origin::Program, || {
        say!(
            "Metres from the feet of the player up to what the camera of a mission turns around. It grows with his size.",
            "任务里的镜头绕着玩家脚底往上多少米的地方转。跟着体型变。"
        )
    }),
    Parameter::number("camera.crouching", 1.1, [0.0, 100.0], Origin::Program, || {
        say!("The same for somebody who crouches.", "蹲着时是多少米。")
    }),
    Parameter::number("camera.riding", 1.0, [0.0, 100.0], Origin::Program, || {
        say!("The same for a rider, without his horse.", "骑马时是多少米，不算马。")
    }),
    Parameter::number("camera.riding_by_size", 1.35, [0.0, 100.0], Origin::Program, || {
        say!("What a horse of the usual size adds to it.", "普通大小的马再加多少米。")
    }),
    Parameter::number("camera.distance", 1.3, [0.0, 100.0], Origin::Program, || {
        say!("Metres from there back to the camera, at first.", "镜头一开始离那里多少米。")
    }),
    Parameter::number("camera.distance_least", 0.7, [0.0, 100.0], Origin::Program, || {
        say!("As near as the player can bring it.", "玩家最近能拉到多少米。")
    }),
    Parameter::number("camera.distance_most", 1.6, [0.0, 100.0], Origin::Program, || {
        say!("As far as the player can bring it.", "玩家最远能拉到多少米。")
    }),
    Parameter::number("camera.distance_riding", 0.1, [0.0, 100.0], Origin::Program, || {
        say!("How much farther it is behind a rider.", "骑马时再远多少米。")
    }),
    Parameter::number("camera.moves", 2.1, [0.0, 1000.0], Origin::Program, || {
        say!(
            "Metres a second that it moves as long as the player holds + or - of the number pad.",
            "按住小键盘的 + 或 - 时，镜头每秒移动多少米。"
        )
    }),
    Parameter::number(
        "camera.can_move",
        1.0,
        [0.0, 1.0],
        Origin::File(INI, "can_adjust_camera_distance"),
        || say!("Whether the player can move it so: 1 or 0.", "玩家能不能这样移动镜头：1 或 0。"),
    ),
    Parameter::number("camera.raises", 0.37, [0.0, 10.0], Origin::Program, || {
        say!(
            "How far above what it turns around the middle of the picture is, for each metre of the distance.",
            "离得每远一米，画面中间比绕着转的地方高多少米。"
        )
    }),
    Parameter::number("camera.nearest", 0.25, [0.0, 100.0], Origin::Program, || {
        say!(
            "Metres that a wall behind the player leaves it at least.",
            "玩家背后有墙时，镜头至少留多少米。"
        )
    }),
    Parameter::number("camera.gap", 0.6, [0.0, 100.0], Origin::Program, || {
        say!(
            "Metres that it stays before a wall, counted from a little before the player.",
            "镜头在墙前面多少米停下，从玩家身前一点算起。"
        )
    }),
    Parameter::number("camera.follows", 11.0, [0.0, 1000.0], Origin::Program, || {
        say!(
            "How quickly it goes there: the share of the way in a second.",
            "镜头让开墙有多快：一秒走完剩下路程的多少倍。"
        )
    }),
    Parameter::number("camera.pitch", -0.2, [-1.5, 1.5], Origin::Program, || {
        say!(
            "Radians upwards that the player looks when a mission begins.",
            "任务开始时玩家往上看多少弧度。"
        )
    }),
    Parameter::number("camera.fov", 75.0, [1.0, 179.0], Origin::Program, || {
        say!(
            "Degrees that are seen from the lower to the upper edge of the picture.",
            "从画面下边到上边看到多少度。"
        )
    }),
    Parameter::number("camera.fov_near", 37.0, [1.0, 179.0], Origin::Program, || {
        say!("The same while the player looks closer.", "拉近看时是多少度。")
    }),
    Parameter::number("camera.zooms", 5.83, [0.0, 1000.0], Origin::Program, || {
        say!("How often a second it could go from one to the other.", "一秒能在两者之间来回几次。")
    }),
    Parameter::number("camera.no_zoom", 0.0, [0.0, 1.0], Origin::File(INI, "disable_zoom"), || {
        say!("With 1 the player cannot look closer.", "写 1 时玩家不能拉近看。")
    }),
    Parameter::number(
        "camera.sensitivity",
        0.5,
        [0.0, 1.0],
        Origin::File(CONFIG, "fMouseSensitivity"),
        || {
            say!(
                "How much the mouse turns the view of a mission, from 0 to 1.",
                "任务里鼠标转视线的快慢，从 0 到 1。"
            )
        },
    ),
];

/// [`PARAMETERS`] at present.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Rules {
    height: f64,
    crouching: f64,
    riding: [f64; 2],
    distance: [f64; 3],
    distance_riding: f64,
    moves: f64,
    raises: f64,
    nearest: f64,
    gap: f64,
    follows: f64,
    pitch: f64,
    fov: [f64; 2],
    zooms: f64,
    sensitivity: f64,
}

impl Rules {
    pub fn of(parameters: &Parameters) -> Self {
        let number = |name| parameters.value(name);
        let distance = ["camera.distance", "camera.distance_least", "camera.distance_most"];
        let can = |name| if number(name) > 0.0 { 1.0 } else { 0.0 };
        Self {
            height: number("camera.height"),
            crouching: number("camera.crouching"),
            riding: [number("camera.riding"), number("camera.riding_by_size")],
            distance: distance.map(number),
            distance_riding: number("camera.distance_riding"),
            moves: number("camera.moves") * can("camera.can_move"),
            raises: number("camera.raises"),
            nearest: number("camera.nearest"),
            gap: number("camera.gap"),
            follows: number("camera.follows"),
            pitch: number("camera.pitch"),
            fov: [number("camera.fov"), number("camera.fov_near")],
            zooms: number("camera.zooms") * (1.0 - can("camera.no_zoom")),
            sensitivity: number("camera.sensitivity"),
        }
    }
}

/// Whom it follows, as he is in this step.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Followed {
    pub who: AgentId,
    /// His place, with his size in it. A rider has that of his horse.
    pub place: DAffine3,
    pub size: f64,
    /// The size of his horse, and where that looks to the left of Y.
    pub horse: Option<[f64; 2]>,
    pub crouches: bool,
    /// He gets on a horse.
    pub mounts: bool,
    /// Where his body lies, if he has fallen.
    pub lies: Option<DVec3>,
    /// His head as seen from his place, if the picture shows what he sees.
    pub head: Option<DVec3>,
    /// He has just begun a strike whose way the mouse decides.
    pub aims: bool,
    /// He shoots or throws with what he holds.
    pub shoots: bool,
}

/// What the player wants of it.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Wants {
    /// Counts of the mouse to the right and down.
    pub mouse: DVec2,
    pub closer: bool,
    /// Nearer by 1 and farther by -1.
    pub nearer: f64,
    /// He looks at himself, and does not turn meanwhile.
    pub himself: bool,
    /// Radians to the left and up that a script turns it by.
    pub turned: DVec2,
}

/// How far up and down it can look.
const LOWEST: f64 = -1.36591;
const HIGHEST: f64 = 1.256637;
/// The raising grows up to this distance.
const RAISES_UP_TO: f64 = 1.5;
/// Metres that a surface is farther away from the camera if it is seen from the side: 2.5 times where the picture
/// begins.
const EDGE: f64 = 0.075;
/// How far from the head the eyes are, upwards and ahead.
const EYES: [f64; 2] = [0.15, 0.02];

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Watch {
    who: Option<AgentId>,
    pub yaw: f64,
    pub pitch: f64,
    /// What is left of how it has turned in the last step.
    slides: DVec2,
    /// Metres above the feet, and those that it is farther away because he rides.
    height: f64,
    riding: f64,
    /// What it turns around.
    middle: DVec3,
    /// Metres that the player has chosen, once he has seen a mission, and that a wall leaves of them.
    distance: Option<f64>,
    room: f64,
    /// From 0 to 1, how much closer he looks.
    zoom: f64,
    /// His head as it is followed.
    eyes: Option<DVec3>,
    /// Where he looked before he looked at himself.
    kept: Option<[f64; 2]>,
    horse: Option<f64>,
}

/// Goes a part of the way that grows with the time.
fn near(from: f64, to: f64, by: f64) -> f64 {
    from + (to - from) * by
}

fn wrap(angle: f64) -> f64 {
    (angle + PI).rem_euclid(TAU) - PI
}

impl Watch {
    /// A mission begins, whose player looks to there.
    pub fn begin(&mut self, yaw: f64, rules: &Rules) {
        *self = Self { yaw, pitch: rules.pitch, distance: self.distance, ..Self::default() };
    }

    /// Where the player looks. That is not where the camera looks while he looks at himself.
    pub fn looks(&self) -> [f64; 2] {
        self.kept.unwrap_or([self.yaw, self.pitch])
    }

    fn fov(&self, rules: &Rules) -> f64 {
        near(rules.fov[0], rules.fov[1], self.zoom)
    }

    /// Turns it with the mouse, which goes on for a moment after it has stopped.
    fn turn(&mut self, rules: &Rules, mouse: DVec2, aims: bool, seconds: f64) {
        let keeps = (1.0 - 20.0 * (0.02 + seconds - 8.0 * seconds * seconds)).max(0.0);
        let by = 0.04 * (4.0 * rules.sensitivity).exp() * if aims { 0.1 } else { 1.0 };
        self.slides = self.slides * keeps + mouse * (0.000_054 * by * self.fov(rules));
        self.yaw = wrap(self.yaw - self.slides.x);
        self.pitch = (self.pitch - self.slides.y).clamp(LOWEST, HIGHEST);
    }

    pub fn step(
        &mut self,
        rules: &Rules,
        followed: &Followed,
        wants: &Wants,
        scene: &Scene,
        seconds: f64,
    ) -> View {
        let is_new = self.who.replace(followed.who) != Some(followed.who);
        let zooms = rules.zooms * seconds;
        let closer = wants.closer && followed.lies.is_none();
        self.zoom = (self.zoom + if closer { zooms } else { -zooms }).clamp(0.0, 1.0);
        // Holding the key, he looks at himself from the front or from wherever he likes.
        let himself = wants.himself && followed.lies.is_none() && followed.head.is_none();
        match (himself, self.kept) {
            (true, None) => self.kept = Some([self.yaw, self.pitch]),
            (false, Some([yaw, pitch])) => {
                (self.yaw, self.pitch, self.kept) = (yaw, pitch, None);
            }
            _ => (),
        }
        self.turn(rules, wants.mouse, followed.aims, seconds);
        self.yaw = wrap(self.yaw + wants.turned.x);
        self.pitch = (self.pitch + wants.turned.y).clamp(LOWEST, HIGHEST);
        let [first, least, most] = rules.distance;
        let distance = self.distance.unwrap_or(first) - wants.nearer * rules.moves * seconds;
        let distance = distance.clamp(least.min(most), most);
        self.distance = Some(distance);
        let turned = followed.horse.map(|[_, yaw]| yaw);
        let turns = turned.zip(std::mem::replace(&mut self.horse, turned));
        if let Some(head) = followed.head {
            if let Some((now, before)) = turns.filter(|_| !followed.shoots && !is_new) {
                self.yaw = wrap(self.yaw + wrap(now - before));
            }
            return self.through_his_eyes(rules, followed, head, is_new, seconds);
        }
        self.eyes = None;
        let (height, riding, quick) = match (himself, followed.horse) {
            (true, None) => (0.8, 0.5, [3.0, 3.0]),
            (true, Some(_)) => (1.1, 1.0, [3.0, 3.0]),
            (false, Some([size, _])) => {
                (rules.riding[0] + rules.riding[1] * size, rules.distance_riding, [1.5, 1.0])
            }
            (false, None) if followed.crouches => {
                (rules.crouching * followed.size, 0.0, [1.5, 1.0])
            }
            (false, None) => (rules.height * followed.size, 0.0, [1.5, 1.0]),
        };
        let [height, riding] = match is_new {
            true => [height, riding],
            false => [
                near(self.height, height, quick[0] * seconds),
                near(self.riding, riding, quick[1] * seconds),
            ],
        };
        (self.height, self.riding) = (height, riding);
        let foot = followed.lies.unwrap_or(followed.place.translation);
        let middle = foot + DVec3::Z * height;
        let drags = (followed.mounts || followed.lies.is_some()) && !is_new;
        let share = if drags { (5.0 * seconds).min(1.0) } else { 1.0 };
        self.middle = self.middle.lerp(middle, share);
        if is_new {
            self.room = distance;
        }
        let look = View {
            place: self.middle,
            yaw: self.yaw,
            pitch: self.pitch,
            fov: self.fov(rules).to_radians(),
        };
        let front = look.forward();
        let (sin, cos) = self.yaw.sin_cos();
        let up = DVec3::new(cos, sin, 0.0).cross(front);
        let far = distance + riding;
        let raised = far.min(RAISES_UP_TO);
        let hinge = self.middle + up * (rules.raises * raised);
        let wanted = hinge - front * far;
        // From a little before the player and below, back to where it would be.
        let from = wanted + front * (1.25 * far) - up * (0.25 * raised);
        let ahead = (from - wanted).normalize_or(front);
        let way = wanted - ahead * 0.4 - from;
        let room = scene.ray_that_hides(from, way).map_or(far, |hit| {
            let slanted = hit.normal.dot(ahead).max(0.1);
            (way.length() * hit.share - rules.gap - EDGE / slanted).max(rules.nearest)
        });
        self.room = near(self.room, room, (rules.follows * seconds).min(1.0));
        View { place: hinge - front * self.room, ..look }
    }

    fn through_his_eyes(
        &mut self,
        rules: &Rules,
        followed: &Followed,
        head: DVec3,
        is_new: bool,
        seconds: f64,
    ) -> View {
        let before = self.eyes.filter(|_| !is_new).unwrap_or(head);
        let way = head - before;
        let eyes = match way.length() {
            far if far > 1.0 => head,
            far => before + way * (200.0 * far * seconds).clamp(0.0, 1.0),
        };
        self.eyes = Some(eyes);
        let fov = self.fov(rules).to_radians();
        let look = View { place: DVec3::ZERO, yaw: self.yaw, pitch: self.pitch, fov };
        let turn = DQuat::from_euler(EulerRot::ZXY, self.yaw, self.pitch, 0.0);
        let out = turn * DVec3::Z * EYES[0] + turn * DVec3::Y * EYES[1];
        View { place: followed.place.transform_point3(eyes) + out * followed.size, ..look }
    }

    /// Nobody is there yet whom it could follow: it stands above the middle of the scene.
    pub fn alone(&mut self, rules: &Rules, middle: DVec3, wants: &Wants, seconds: f64) -> View {
        self.who = None;
        self.turn(rules, wants.mouse, false, seconds);
        let fov = self.fov(rules).to_radians();
        View { place: middle + DVec3::Z * 10.0, yaw: self.yaw, pitch: self.pitch, fov }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    const SECONDS: f64 = 1.0 / 60.0;

    fn rules() -> Rules {
        Rules::of(&Parameters::of(&PARAMETERS))
    }

    fn man() -> Followed {
        Followed {
            who: 0,
            place: DAffine3::IDENTITY,
            size: 1.0,
            horse: None,
            crouches: false,
            mounts: false,
            lies: None,
            head: None,
            aims: false,
            shoots: false,
        }
    }

    /// Where it is after two seconds, if he looks up so far.
    fn after(followed: &Followed, pitch: f64, scene: &Scene) -> DVec3 {
        let mut watch = Watch::default();
        watch.begin(0.0, &rules());
        watch.pitch = pitch.clamp(LOWEST, HIGHEST);
        let step = |_| watch.step(&rules(), followed, &Wants::default(), scene, SECONDS).place;
        (0..240).map(step).last().unwrap()
    }

    fn is_near(at: DVec3, [y, z]: [f64; 2]) -> bool {
        at.distance(DVec3::new(0.0, y, z)) < 0.0015
    }

    /// The table in the description of the rules.
    #[test]
    fn it_stands_where_the_original_has_it() {
        let empty = Scene::default();
        let rider = Followed { horse: Some([1.0, 0.0]), ..man() };
        for (who, pitch, at) in [
            (man(), 0.0, [-1.3, 2.081]),
            (man(), -0.2, [-1.179, 2.330]),
            (man(), 9.0, [-0.859, 0.512]),
            (man(), -9.0, [0.206, 2.971]),
            (rider, 0.0, [-1.4, 2.868]),
        ] {
            let found = after(&who, pitch, &empty);
            assert!(is_near(found, at), "{pitch}: {found} instead of {at:?}");
        }
    }

    #[test]
    fn a_wall_brings_it_nearer_but_not_from_behind() {
        let wall = |y: f32, front: bool| {
            let mut scene = Scene::default();
            let at = |x: f32, z: f32| Vec3::new(x, y, z);
            let mut corners = [
                at(9.0, 0.0),
                at(-9.0, 0.0),
                at(-9.0, 9.0),
                at(9.0, 0.0),
                at(-9.0, 9.0),
                at(9.0, 9.0),
            ];
            if !front {
                corners.reverse();
            }
            scene.add_shape(&corners, "stone");
            scene
        };
        for (far, room) in [(0.6, 0.267), (0.8, 0.471), (1.0, 0.675), (1.2, 0.879), (1.5, 1.185)] {
            let found = after(&man(), 0.0, &wall(-far, true));
            assert!(is_near(found, [-room, 2.081]), "a wall at {far}: {found}");
        }
        assert!(is_near(after(&man(), 0.0, &wall(-2.0, true)), [-1.3, 2.081]));
        // One right before his face does not count, and neither does the back of a wall.
        assert!(is_near(after(&man(), 0.0, &wall(-1.0, false)), [-1.3, 2.081]));
    }

    #[test]
    fn the_mouse_turns_it_as_much_as_in_the_original() {
        let turned = |sensitivity: f64, steps: f64| {
            let rules = Rules { sensitivity, ..rules() };
            let mut watch = Watch::default();
            watch.begin(0.0, &rules);
            for step in 0..200 {
                let mouse = DVec2::X * if step == 0 { 1.0 } else { 0.0 };
                watch.turn(&rules, mouse, false, 1.0 / steps);
            }
            -watch.yaw.to_degrees()
        };
        for (sensitivity, steps, degrees) in [
            (0.5, 60.0, 0.0996),
            (0.0, 60.0, 0.0135),
            (1.0, 60.0, 0.736),
            (0.5, 30.0, 0.0772),
            (0.5, 120.0, 0.1235),
        ] {
            let found = turned(sensitivity, steps);
            assert!((found - degrees).abs() < degrees * 0.005, "{sensitivity} {steps}: {found}");
        }
    }

    #[test]
    fn he_can_look_at_himself_and_goes_on_where_he_looked_before() {
        let (rules, scene) = (rules(), Scene::default());
        let mut watch = Watch::default();
        watch.begin(0.5, &rules);
        let mouse = DVec2::new(40.0, 0.0);
        let himself = Wants { mouse, himself: true, ..Wants::default() };
        for _ in 0..30 {
            watch.step(&rules, &man(), &himself, &scene, SECONDS);
        }
        assert_eq!(watch.looks()[0], 0.5 - 0.0);
        assert!((watch.yaw - 0.5).abs() > 1.0);
        watch.step(&rules, &man(), &Wants::default(), &scene, SECONDS);
        assert_eq!(watch.looks(), [watch.yaw, watch.pitch]);
        assert!((watch.yaw - 0.5).abs() < 0.2);
    }
}
