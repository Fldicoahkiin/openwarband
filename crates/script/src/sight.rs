//! What scripts do to the picture of a mission: its camera, particles, lamps and weather.
//!
//! Nothing here is drawn. Whoever shows the game reads it from [`Sight`], and says there what the player sees,
//! since scripts ask for that too.

use crate::{
    extras::MOST_LEVEL,
    machine::{Does, Given, Machine},
    online::Role,
    state::Position,
    triggers::Place,
};
use glam::{Mat3, Quat, Vec3};
use openwarband_mission::{Mission, Sort};
use openwarband_words::say;
use std::collections::VecDeque;

/// `ti_on_init_item` in `header_triggers.py`.
pub(crate) const ON_INIT_ITEM: i64 = -50;
/// `ti_on_init_scene_prop`.
pub(crate) const ON_INIT_PROP: i64 = -40;
/// `gk_cam_toggle` in `header_triggers.py`.
const CHANGE_VIEW: i64 = 21;

/// Degrees that the camera of the original sees from the lower to the upper edge of the picture.
///
/// That an aperture is measured from bottom to top was found with pictures of WSE2 1.1.5.9, 2160 by 1369, that were
/// taken after `mission_cam_set_aperture` with 60: ours lie over them with 60 degrees from bottom to top, and neither
/// with the 46.8 that 60 from left to right would be on a picture of 4 to 3, nor with the 40.2 on one of this shape.
const APERTURE: f32 = 75.0;
/// Particles and lamps that scripts have hung onto things, at most.
const MOST_HUNG: usize = 4096;
/// Bursts that wait to be drawn. The oldest go first if nobody draws them.
const MOST_BURSTS: usize = 512;
/// Seconds that the camera or the colour may take for one way.
const MOST_SECONDS: f64 = 86_400.0;
/// How much slower a way may begin and end than it goes in between.
const MOST_SMOOTH: i64 = 1000;
/// Metres to the back of the world, where `module.ini` says nothing about `far_plane_distance`.
const FAR: f32 = 1250.0;
/// Width and height of the screen as scripts count them.
const SCREEN: [f32; 2] = [1.0, 0.75];

/// Where a mission is seen from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eye {
    /// Its axes point to the right, to the front and up.
    pub at: Position,
    /// Degrees from the lower to the upper edge of the picture. A wider one shows more to the sides.
    pub aperture: f32,
}

impl Default for Eye {
    fn default() -> Self {
        Self { at: Position::default(), aperture: APERTURE }
    }
}

impl Eye {
    /// Radians from the lower to the upper edge of the picture.
    pub fn height(&self) -> f32 {
        self.aperture.clamp(0.1, 179.0).to_radians()
    }

    fn axes(&self) -> [Vec3; 3] {
        self.at.axes.map(Vec3::from)
    }
}

/// Something that goes over into something else.
trait Goes: Copy {
    fn towards(self, other: Self, part: f32) -> Self;
}

impl Goes for f32 {
    fn towards(self, other: Self, part: f32) -> Self {
        self + (other - self) * part
    }
}

impl<const N: usize> Goes for [f32; N] {
    fn towards(self, other: Self, part: f32) -> Self {
        std::array::from_fn(|n| self[n].towards(other[n], part))
    }
}

impl Goes for Position {
    /// Turns the shorter way.
    fn towards(self, other: Self, part: f32) -> Self {
        let turn =
            |axes: [[f32; 3]; 3]| Quat::from_mat3(&Mat3::from_cols_array_2d(&axes)).normalize();
        let turned = turn(self.axes).slerp(turn(other.axes), part);
        // At its ends it is what the script has said, to the last bit.
        let axes = match part {
            0.0 => self.axes,
            1.0 => other.axes,
            _ => Mat3::from_quat(turned).to_cols_array_2d(),
        };
        Self { place: self.place.towards(other.place, part), axes }
    }
}

/// The way from one value to another.
#[derive(Clone, Copy, Debug)]
struct Way<T> {
    from: T,
    to: T,
    /// Seconds that have passed, and those that all of it takes.
    passed: f64,
    length: f64,
    /// How much slower it begins and ends than it goes in between. With 0 it always goes alike.
    smooth: f32,
}

impl<T: Goes> Way<T> {
    fn at(value: T) -> Self {
        Self { from: value, to: value, passed: 0.0, length: 0.0, smooth: 0.0 }
    }

    fn part(&self) -> f32 {
        let part = if self.passed < self.length { self.passed / self.length } else { 1.0 } as f32;
        let half = self.smooth * std::f32::consts::PI / 2.0;
        match half > 0.0 {
            true => 0.5 + ((part - 0.5) * 2.0 * half).atan() / (2.0 * half.atan()),
            false => part,
        }
    }

    fn now(&self) -> T {
        self.from.towards(self.to, self.part())
    }

    /// Goes to another value in so many milliseconds, from where it is now.
    fn go(&mut self, to: T, milliseconds: i64, smooth: i64) {
        let smooth = smooth.clamp(0, MOST_SMOOTH) as f32;
        let length = (milliseconds.max(0) as f64 / 1000.0).min(MOST_SECONDS);
        *self = Self { from: self.now(), to, passed: 0.0, length, smooth };
    }

    fn pass(&mut self, seconds: f64) {
        self.passed = (self.passed + seconds).min(self.length);
    }
}

/// Who leads the camera.
#[derive(Clone, Copy, Debug, Default)]
enum Lead {
    /// The engine, behind the player or through his eyes.
    #[default]
    Engine,
    Script {
        at: Way<Position>,
        aperture: Way<f32>,
    },
    /// The engine again. The camera is on its way there from where the script has left it, as a share of it.
    Back {
        from: Eye,
        way: Way<f32>,
    },
}

/// An agent whom the camera of a script goes with. Its place is counted from his then.
#[derive(Clone, Copy, Debug)]
struct Followed {
    agent: i64,
    /// It turns with him as well.
    turns: bool,
    at: Position,
}

/// A movement that the camera of a script goes through, with the place from where it begins.
#[derive(Clone, Copy, Debug)]
struct Film {
    action: u16,
    passed: f32,
    from: Position,
}

/// How far the view of the player still turns by itself.
#[derive(Clone, Copy, Debug, Default)]
struct Turning {
    /// Radians to the left and up.
    left: [f32; 2],
    seconds: f32,
}

/// Something that particles and lamps hang from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Holder {
    /// A prop of the scene, by its number among all of them.
    Prop(i64),
    /// An item of this kind that an agent has.
    Item { agent: i64, kind: u32 },
    /// A place that does not move.
    Place(Position),
}

/// How many particles come at a time.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Flow {
    /// As the particle system says. One that does not always emit waits for `particle_system_emit`.
    #[default]
    Usual,
    /// So many, in so many seconds. In no time they come as fast as the particle system says.
    Some { count: i64, seconds: f32 },
}

/// What hangs from something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hung {
    Particles {
        system: i64,
        flow: Flow,
    },
    /// `flicker` is the share of the light that comes and goes, each time after so many seconds.
    Lamp {
        flicker: f32,
        seconds: f32,
        /// Metres that it reaches, if a script says so. Otherwise that follows from its colour.
        range: Option<f32>,
    },
}

/// Particles or a lamp that a script has hung onto something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hanging {
    /// No other one ever has this number.
    pub number: u64,
    pub holder: Holder,
    /// Metres along the axes of what it hangs from.
    pub offset: [f32; 3],
    /// What the script has named as the colour, where 1 is white.
    pub color: [f32; 3],
    pub what: Hung,
    /// It came with a prop that has stood in the scene from the beginning, so whoever draws the scene may have it.
    pub of_scene: bool,
}

/// Particles that come all at once.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Burst {
    /// They count up from one burst to the next.
    pub number: u64,
    pub system: i64,
    pub at: Position,
    /// Share of the particles that the system gives off in one second.
    pub strength: f32,
}

/// The weather of a mission, as far as its picture goes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Weather {
    pub hour: u32,
    /// From 0 to 100.
    pub clouds: i64,
    pub haze: i64,
    /// Metres that one can see, and the colour as red, green and blue in one number.
    pub fog: Option<(f32, Option<u32>)>,
    /// The row of `skyboxes.txt` that a script has chosen.
    pub sky: Option<usize>,
    /// The light of the sun, that from the sky, and that from the ground, where scripts have chosen it.
    pub light: [Option<[f32; 3]>; 3],
    /// Rain and snow, in hundredths.
    pub falls: [i64; 2],
    /// Fog that is thicker below a height: that height, over how many metres it gets thicker, and by how many times.
    pub low_fog: Option<[f32; 3]>,
    /// Waves on the water: how high they are and from one to the next in metres, and how fast compared with those of the
    /// world.
    pub waves: Option<[f32; 3]>,
    /// What moves plants: how far at their tips and from one gust to the next in metres, and how fast a gust goes in
    /// metres a second.
    pub wind: Option<[f32; 3]>,
    /// Where rain, waves and gusts go, in degrees from +X towards +Y.
    pub toward: Option<i64>,
}

/// Tells the light of the sun, that from the sky, and that from the ground.
pub type Skies = Box<dyn Fn(&Weather) -> [[f32; 3]; 3]>;

/// What scripts do to the picture of a mission, and what they want to know of it.
pub struct Sight {
    /// What the player sees now if no script leads the camera, and how wide the picture is for its height. Whoever
    /// shows the game says it.
    pub seen: Eye,
    pub aspect: f32,
    /// Whoever knows the tables of the sky answers here. Without it, there is no light.
    pub skies: Option<Skies>,
    /// The player looks through the eyes of the one whom he plays.
    pub first_person: bool,
    pub weather: Weather,
    /// Radians to the left and up by which the view of the player turns in this step besides what he does himself.
    pub turned: [f32; 2],
    turning: Turning,
    lead: Lead,
    follows: Option<Followed>,
    film: Option<Film>,
    /// Red, green, blue and how much of the picture it covers.
    tint: Way<[f32; 4]>,
    hanging: Vec<Hanging>,
    bursts: VecDeque<Burst>,
    count: u64,
    /// The scene is there. Before that, nobody knows its light.
    is_lit: bool,
}

impl Default for Sight {
    fn default() -> Self {
        Self {
            seen: Eye::default(),
            aspect: 4.0 / 3.0,
            skies: None,
            first_person: false,
            weather: Weather::default(),
            turned: [0.0; 2],
            turning: Turning::default(),
            lead: Lead::Engine,
            follows: None,
            film: None,
            tint: Way::at([0.0; 4]),
            hanging: vec![],
            bursts: VecDeque::new(),
            count: 0,
            is_lit: false,
        }
    }
}

impl Sight {
    /// A mission begins, and everything of the one before is over.
    pub(crate) fn begin(&mut self, weather: Weather) {
        let Self { skies, first_person, seen, aspect, count, .. } = std::mem::take(self);
        *self = Self { skies, first_person, seen, aspect, count, weather, ..Self::default() };
    }

    /// The scene is there now.
    pub(crate) fn light_up(&mut self) {
        self.is_lit = true;
    }

    /// Lets time pass for whatever is on its way.
    pub(crate) fn pass(&mut self, seconds: f64) {
        self.tint.pass(seconds);
        match &mut self.lead {
            Lead::Engine => {}
            Lead::Script { at, aperture } => {
                at.pass(seconds);
                aperture.pass(seconds);
            }
            Lead::Back { way, .. } => {
                way.pass(seconds);
                if way.part() >= 1.0 {
                    self.lead = Lead::Engine;
                }
            }
        }
    }

    /// Where the picture is taken from, if the engine would take it from `own`.
    pub fn eye(&self, own: Eye) -> Eye {
        match &self.lead {
            Lead::Engine => own,
            Lead::Script { at, aperture } => {
                let (own, aperture) = (at.now(), aperture.now());
                let at = match self.follows {
                    Some(Followed { turns: true, at, .. }) => at.with(&own),
                    Some(Followed { at, .. }) => {
                        Position { place: moved(own.place, at.place), ..own }
                    }
                    None => own,
                };
                Eye { at, aperture }
            }
            Lead::Back { from, way } => {
                let part = way.now();
                let at = from.at.towards(own.at, part);
                Eye { at, aperture: from.aperture.towards(own.aperture, part) }
            }
        }
    }

    /// Whether a script leads the camera, or has just stopped.
    pub fn leads(&self) -> bool {
        !matches!(self.lead, Lead::Engine)
    }

    /// The colour that lies over the picture, and how much of it that covers.
    pub fn tint(&self) -> [f32; 4] {
        self.tint.now()
    }

    /// All particles and lamps that hang from things, in the order of their numbers.
    pub fn hanging(&self) -> &[Hanging] {
        &self.hanging
    }

    /// The last bursts, in the order of their numbers.
    pub fn bursts(&self) -> impl Iterator<Item = &Burst> {
        self.bursts.iter()
    }

    /// Takes away what hangs from something that is gone.
    pub fn let_go(&mut self, gone: impl Fn(&Holder) -> bool) {
        self.hanging.retain(|hanging| !gone(&hanging.holder));
    }

    fn number(&mut self) -> u64 {
        self.count += 1;
        self.count
    }

    /// The light of the sun, that from the sky, and that from the ground. The original knows none of them before the
    /// scene is there.
    fn light(&self, which: usize) -> [f32; 3] {
        let own = || self.skies.as_ref().map_or([0.0; 3], |skies| skies(&self.weather)[which]);
        if self.is_lit { self.weather.light[which].unwrap_or_else(own) } else { [0.0; 3] }
    }

    /// Where a point of the world is on the screen, as scripts count it. What lies behind the eye is far outside.
    fn projected(&self, point: Vec3) -> [f32; 2] {
        let eye = self.eye(self.seen);
        let [right, front, up] = eye.axes();
        let way = point - Vec3::from(eye.at.place);
        let away = way.dot(front);
        if away <= 0.0 {
            return SCREEN.map(|size| size * -10.0);
        }
        let high = (eye.height() / 2.0).tan();
        let x = way.dot(right) / (away * high * self.aspect);
        let y = way.dot(up) / (away * high);
        [(x + 1.0) / 2.0 * SCREEN[0], (y + 1.0) / 2.0 * SCREEN[1]]
    }

    /// The point of the world that is so far away behind a point of the screen.
    fn behind(&self, [x, y]: [f32; 2], far: f32) -> Vec3 {
        let eye = self.eye(self.seen);
        let [right, front, up] = eye.axes();
        let high = (eye.height() / 2.0).tan();
        let [x, y] = [x / SCREEN[0] * 2.0 - 1.0, y / SCREEN[1] * 2.0 - 1.0];
        let way = front + right * (x * high * self.aspect) + up * (y * high);
        Vec3::from(eye.at.place) + way * far
    }
}

/// Red, green, blue and how much it covers, of a number such as 0xFF102030.
fn color(number: i64) -> [f32; 4] {
    [16, 8, 0, 24].map(|shift| (number >> shift & 0xff) as f32 / 255.0)
}

fn moved(place: [f32; 3], by: [f32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|n| place[n] + by[n])
}

impl Machine {
    /// Where somebody is whom the camera goes with.
    fn place_of_agent(&self, agent: i64) -> Option<Position> {
        let agents = &self.mission.as_ref()?.agents;
        Some(agents.frame(agents.find(agent)?).into())
    }

    /// Lets the camera of a script go with somebody, or through a movement. At the end of that, the engine has it again.
    fn carry_camera(&mut self, seconds: f64) {
        if let Some(Followed { agent, .. }) = self.sight.follows {
            let at = self.place_of_agent(agent);
            match at.zip(self.sight.follows.as_mut()) {
                Some((at, follows)) => follows.at = at,
                None => self.sight.follows = None,
            }
        }
        let (Some(mut film), Some(mission)) = (self.sight.film, &self.mission) else { return };
        film.passed += seconds as f32;
        let place = mission.rules.film(film.action, film.passed);
        match (place, &mut self.sight.lead) {
            (Some(place), Lead::Script { at, .. }) => {
                *at = Way::at(film.from.with(&place.into()));
                self.sight.film = Some(film);
            }
            (None, lead @ Lead::Script { .. }) => (*lead, self.sight.film) = (Lead::Engine, None),
            _ => self.sight.film = None,
        }
    }

    /// Turns the view of the player a little further, if a script wants it.
    fn turn_view(&mut self, seconds: f64) {
        let Turning { left, seconds: rest } = self.sight.turning;
        let share = if rest > seconds as f32 { seconds as f32 / rest } else { 1.0 };
        self.sight.turned = left.map(|left| left * share);
        let seconds = (rest - seconds as f32).max(0.0);
        self.sight.turning = Turning { left: left.map(|left| left * (1.0 - share)), seconds };
    }
}

/// Turns the view of whoever plays an agent. Turns that come together add up, and the longer time counts for what is
/// left of all.
fn turn_view(m: &mut Machine, v: Given) -> bool {
    let (Some(id), values) = (m.whom(v, 0), m.values(v)) else { return true };
    let is_own = m.mission.as_ref().is_some_and(|mission| mission.player == Some(id));
    if is_own && m.online.role != Role::Guest {
        let [up, left] = [1, 2].map(|at| values.real(at).to_radians());
        let turning = &mut m.sight.turning;
        turning.left = [turning.left[0] + left, turning.left[1] + up];
        turning.seconds = turning.seconds.max((values.get(3).max(0) as f32 / 1000.0).min(3600.0));
    }
    true
}

fn moves(m: &mut Machine, change: impl FnOnce(&mut Way<Position>, &mut Way<f32>)) -> bool {
    // Without a mission, and while the engine leads the camera, it stays where it is.
    if m.mission.is_some()
        && let Lead::Script { at, aperture } = &mut m.sight.lead
    {
        change(at, aperture);
    }
    true
}

fn set_mode(m: &mut Machine, v: Given) -> bool {
    if m.mission.is_none() {
        return true;
    }
    let seen = m.sight.seen;
    let now = m.sight.eye(seen);
    let by_hand = m.get(v, 0) != 0;
    m.sight.lead = match m.sight.lead {
        Lead::Script { at, aperture } if by_hand => Lead::Script { at, aperture },
        _ if by_hand => Lead::Script { at: Way::at(now.at), aperture: Way::at(now.aperture) },
        Lead::Script { .. } if m.get(v, 1) > 0 => {
            let mut way = Way::at(0.0);
            way.go(1.0, m.get(v, 1), m.get(v, 2));
            Lead::Back { from: now, way }
        }
        Lead::Back { from, way } => Lead::Back { from, way },
        _ => Lead::Engine,
    };
    true
}

/// Lets particles come from something, at a place that it takes along.
pub(crate) fn hang_from(m: &mut Machine, holder: Holder, system: i64, offset: [f32; 3]) -> bool {
    m.look(m.sight.hanging.len());
    if m.sight.hanging.len() >= MOST_HUNG {
        m.wrong(say!(
            "{MOST_HUNG} particles and lamps hang from things already, and there is no room for more",
            "已经挂了 {MOST_HUNG} 个粒子和灯，放不下更多"
        ));
        return true;
    }
    let number = m.sight.number();
    let what = Hung::Particles { system, flow: Flow::Usual };
    let hanging = Hanging { number, holder, offset, color: [1.0; 3], what, of_scene: false };
    m.sight.hanging.push(hanging);
    true
}

/// Takes away the lamps that hang from something.
pub(crate) fn put_out(m: &mut Machine, from: Holder) {
    m.look(m.sight.hanging.len());
    m.sight.hanging.retain(|own| own.holder != from || !matches!(own.what, Hung::Lamp { .. }));
}

/// Takes away the particles that hang from something: those of one system, or all.
pub(crate) fn take_from(m: &mut Machine, from: Holder, which: Option<i64>) {
    m.look(m.sight.hanging.len());
    m.sight.hanging.retain(|own| {
        let is_it = matches!(own.what, Hung::Particles { system, .. } if which.is_none_or(|which| which == system));
        own.holder != from || !is_it
    });
}

/// Sets something about the air of a mission from three numbers, each within its limits. It ends if the one at `counts`
/// is 0.
fn air(
    m: &mut Machine,
    v: Given,
    limits: [[f32; 2]; 3],
    counts: usize,
    which: fn(&mut Weather) -> &mut Option<[f32; 3]>,
) -> bool {
    let values = std::array::from_fn(|at| {
        let value = m.values(v).real(at);
        let [least, most] = limits[at];
        if value.is_finite() { value.clamp(least, most) } else { least }
    });
    if m.mission.is_some() {
        *which(&mut m.sight.weather) = Some(values).filter(|values| values[counts] > 0.0);
    }
    true
}

/// The prop or the item that the trigger belongs to which runs.
fn holder(m: &Machine) -> Option<Holder> {
    let happening = &m.happening;
    let prop = happening.thing.map(|prop| prop as i64);
    let first = prop.or(happening.values.first().copied())?;
    match happening.place? {
        Place::Prop(_) => Some(Holder::Prop(first)),
        // One that lies on the ground is a thing of the scene.
        Place::Item(_) if happening.kind == ON_INIT_ITEM && prop.is_some() => {
            Some(Holder::Prop(first))
        }
        Place::Item(kind) if happening.kind == ON_INIT_ITEM => {
            Some(Holder::Item { agent: first, kind })
        }
        _ => None,
    }
}

/// Hangs something onto the thing whose trigger runs, or puts it at a place.
fn hang(m: &mut Machine, what: Hung, at: Option<Position>) -> bool {
    let holder = at.map(Holder::Place).or_else(|| holder(m));
    let happening = &m.happening;
    let (offset, color) = (happening.offset, happening.color);
    let thing = |mission: &Mission| Some(mission.things.get(happening.thing?)?.sort);
    let sort = m.mission.as_deref().and_then(thing);
    let of_scene = happening.kind == ON_INIT_PROP && sort == Some(Sort::Prop);
    let Some(holder) = holder else {
        m.wrong(say!(
            "nothing is there that this could hang from; it belongs into a trigger of a prop, or into `ti_on_init_item`",
            "没有东西可以挂；这个操作只能写在物件的触发器或 `ti_on_init_item` 里"
        ));
        return true;
    };
    // Those that a script lets flow have been there before in most cases.
    if let Hung::Particles { system, flow: flow @ Flow::Some { .. } } = what {
        let same = |own: &&mut Hanging| {
            own.holder == holder
                && matches!(own.what, Hung::Particles { system: own, .. } if own == system)
        };
        if let Some(own) = m.sight.hanging.iter_mut().rev().find(same) {
            own.what = Hung::Particles { system, flow };
            return true;
        }
    }
    // The same trigger may run again for the same thing.
    m.look(m.sight.hanging.len());
    let known = |own: &Hanging| {
        let same = match (own.what, what) {
            (Hung::Particles { system: own, .. }, Hung::Particles { system, .. }) => own == system,
            (own, new) => own == new,
        };
        same && (own.holder, own.offset, own.color) == (holder, offset, color)
    };
    if m.sight.hanging.iter().any(known) {
        return true;
    }
    if m.sight.hanging.len() >= MOST_HUNG {
        m.wrong(say!(
            "{MOST_HUNG} particles and lamps hang from things already, and there is no room for more",
            "已经挂了 {MOST_HUNG} 个粒子和灯，放不下更多"
        ));
        return true;
    }
    let number = m.sight.number();
    m.sight.hanging.push(Hanging { number, holder, offset, color, what, of_scene });
    true
}

fn burst(m: &mut Machine, v: Given) -> bool {
    if m.mission.is_none() {
        return true;
    }
    let percent = if v.count > 2 { m.get(v, 2) } else { 100 };
    let (system, at) = (m.get(v, 0), m.position(v, 1));
    let strength = percent.clamp(0, 10_000) as f32 / 100.0;
    let number = m.sight.number();
    let bursts = &mut m.sight.bursts;
    if bursts.len() >= MOST_BURSTS {
        bursts.pop_front();
    }
    bursts.push_back(Burst { number, system, at, strength });
    true
}

fn set_light(m: &mut Machine, v: Given, which: usize) -> bool {
    let light = [0, 1, 2].map(|at| (m.real(v, at) as f32).clamp(0.0, 1000.0));
    m.sight.weather.light[which] = Some(light);
    true
}

fn get_light(m: &mut Machine, v: Given, which: usize) -> bool {
    let place = m.sight.light(which);
    m.put_position(v, 0, Position { place, ..Position::default() })
}

impl Machine {
    /// The weather in which a mission begins.
    pub fn weather(&self) -> Weather {
        let campaign = &self.state.campaign;
        let hour = self.hour_of_day() as u32;
        let [clouds, haze] = [campaign.clouds, campaign.haze].map(|share| share.round() as i64);
        Weather { hour, clouds, haze, ..Weather::default() }
    }

    /// Lets time pass for the camera, and hears whether the player wants to see through other eyes.
    pub(crate) fn look_on(&mut self, seconds: f64) {
        self.sight.pass(seconds);
        self.carry_camera(seconds);
        self.turn_view(seconds);
        if self.mission.is_some() && self.keys.clicks(CHANGE_VIEW) {
            self.sight.first_person ^= true;
        }
    }
}

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    // The camera.
    ("mission_cam_set_mode", set_mode),
    ("mission_cam_get_position", |m, v| {
        let eye = m.sight.eye(m.sight.seen);
        m.put_position(v, 0, eye.at)
    }),
    ("mission_cam_set_position", |m, v| {
        let to = m.position(v, 0);
        moves(m, |at, _| *at = Way::at(to))
    }),
    ("mission_cam_animate_to_position", |m, v| {
        let (to, time, smooth) = (m.position(v, 0), m.get(v, 1), m.get(v, 2));
        moves(m, |at, _| at.go(to, time, smooth))
    }),
    ("mission_cam_get_aperture", |m, v| {
        let eye = m.sight.eye(m.sight.seen);
        m.put(v, 0, eye.aperture.round() as i64);
        true
    }),
    ("mission_cam_set_aperture", |m, v| {
        let to = m.get(v, 0).clamp(1, 170) as f32;
        moves(m, |_, aperture| *aperture = Way::at(to))
    }),
    ("mission_cam_animate_to_aperture", |m, v| {
        let (to, time, smooth) = (m.get(v, 0).clamp(1, 170) as f32, m.get(v, 1), m.get(v, 2));
        moves(m, |_, aperture| aperture.go(to, time, smooth))
    }),
    ("mission_cam_animate_to_position_and_aperture", |m, v| {
        let (place, wide) = (m.position(v, 0), m.get(v, 1).clamp(1, 170) as f32);
        let (time, smooth) = (m.get(v, 2), m.get(v, 3));
        moves(m, |at, aperture| {
            at.go(place, time, smooth);
            aperture.go(wide, time, smooth);
        })
    }),
    ("mission_cam_set_target_agent", |m, v| {
        if let Some(agent) = m.whom(v, 0).map(|id| id as i64)
            && let Some(at) = m.place_of_agent(agent)
        {
            m.sight.follows = Some(Followed { agent, turns: m.get(v, 1) != 0, at });
        }
        true
    }),
    ("mission_cam_clear_target_agent", |m, _| {
        m.sight.follows = None;
        true
    }),
    ("mission_cam_set_animation", |m, v| {
        if let (Some(Some(action)), Lead::Script { at, .. }) = (m.action(v, 0), &m.sight.lead) {
            m.sight.film = Some(Film { action, passed: 0.0, from: at.now() });
        }
        true
    }),
    ("agent_add_view_rotation", turn_view),
    ("mission_cam_set_screen_color", |m, v| {
        m.sight.tint = Way::at(color(m.get(v, 0)));
        true
    }),
    ("mission_cam_animate_to_screen_color", |m, v| {
        let (to, time) = (color(m.get(v, 0)), m.get(v, 1));
        m.sight.tint.go(to, time, 0);
        true
    }),
    ("is_camera_in_first_person", |m, _| m.sight.first_person),
    ("set_camera_in_first_person", |m, v| {
        m.sight.first_person = m.get(v, 0) != 0;
        true
    }),
    ("position_get_screen_projection", |m, v| {
        let [x, y] = m.sight.projected(m.position(v, 1).place.into());
        m.put_position(v, 0, Position { place: [x, y, 0.0], ..Position::default() })
    }),
    ("mouse_get_world_projection", |m, v| {
        let settings = &m.data().settings;
        let far = settings.get("far_plane_distance").and_then(|text| text.trim().parse().ok());
        let far = far.filter(|far| (1.0..=100_000.0).contains(far)).unwrap_or(FAR);
        let pointer = m.screens.pointer.map(|length| length / 1000.0);
        let (eye, place) = (m.sight.eye(m.sight.seen).at, m.sight.behind(pointer, far).to_array());
        m.put_position(v, 0, eye);
        m.put_position(v, 1, Position { place, ..eye })
    }),
    // What burns, smokes and shines. The original has no unit for these two: they count in hundredths.
    ("set_position_delta", |m, v| {
        m.happening.offset = [0, 1, 2].map(|at| m.get(v, at) as f32 / 100.0);
        true
    }),
    ("set_current_color", |m, v| {
        m.happening.color = [0, 1, 2].map(|at| m.get(v, at).clamp(0, 25_500) as f32 / 100.0);
        true
    }),
    ("add_point_light", add_lamp),
    ("add_point_light_to_entity", add_lamp),
    ("particle_system_add_new", |m, v| {
        let at = (v.count > 1).then(|| m.position(v, 1));
        let system = m.get(v, 0);
        hang(m, Hung::Particles { system, flow: Flow::Usual }, at)
    }),
    ("particle_system_emit", |m, v| {
        let (system, count) = (m.get(v, 0), m.get(v, 1).max(0));
        let seconds = m.get(v, 2).max(0) as f32 / 100.0;
        hang(m, Hung::Particles { system, flow: Flow::Some { count, seconds } }, None)
    }),
    // WSE2 reads the level from a second value, of which its header knows nothing, and only looks at the first one.
    ("set_forced_lod", |m, v| {
        let (first, last) = (m.get(v, 0), m.get(v, v.count.saturating_sub(1)));
        if !(0..=i64::from(MOST_LEVEL)).contains(&first) {
            return true;
        }
        let level = last.clamp(0, MOST_LEVEL.into()) as u8;
        match holder(m) {
            Some(Holder::Prop(prop)) => {
                let mission = m.mission.as_mut();
                let prop = mission.and_then(|own| Some((own.things.find(prop)?, own)));
                prop.into_iter().for_each(|(prop, own)| {
                    own.things.change(prop, |thing| thing.level = level);
                });
            }
            Some(Holder::Item { .. }) => {
                m.made.iter_mut().for_each(|made| made.level = level);
            }
            _ => {}
        }
        true
    }),
    // From whatever the trigger belongs to that runs.
    ("particle_system_remove", |m, v| {
        let system = if v.count > 0 { m.get(v, 0) } else { -1 };
        if let Some(holder) = holder(m) {
            take_from(m, holder, Some(system).filter(|system| *system != -1));
        }
        true
    }),
    ("scene_set_height_fog", |m, v| {
        air(m, v, [[-1e5, 1e5], [0.1, 1e5], [0.0, 20.0]], 2, |weather| &mut weather.low_fog)
    }),
    ("scene_set_water_waves", |m, v| {
        air(m, v, [[0.0, 5.0], [1.0, 100.0], [0.0, 10.0]], 0, |weather| &mut weather.waves)
    }),
    ("scene_set_flora_wind", |m, v| {
        air(m, v, [[0.0, 2.0], [1.0, 200.0], [0.0, 50.0]], 0, |weather| &mut weather.wind)
    }),
    // The light from the sky is worked out anew for each picture, and nothing of it is kept that could be out of date.
    ("scene_rebake_sky_cube", |_, _| true),
    ("scene_set_weather_direction", |m, v| {
        let degrees = m.get(v, 0);
        m.sight.weather.toward = (degrees >= 0).then_some(degrees % 360);
        true
    }),
    ("particle_system_burst", burst),
    ("particle_system_burst_no_sync", burst),
    // The weather.
    ("scene_set_day_time", |m, v| {
        m.sight.weather.hour = m.get(v, 0).rem_euclid(24) as u32;
        true
    }),
    ("set_rain", |m, v| {
        let strength = m.get(v, 1).clamp(0, 1000);
        m.sight.weather.falls = match m.get(v, 0) {
            1 => [strength, 0],
            2 => [0, strength],
            _ => [0; 2],
        };
        true
    }),
    ("set_fog_distance", |m, v| {
        let color = (v.count > 1).then(|| m.get(v, 1) as u32 & 0xff_ffff);
        let known = m.sight.weather.fog.and_then(|(_, color)| color);
        m.sight.weather.fog = Some((m.get(v, 0).max(1) as f32, color.or(known)));
        true
    }),
    ("set_skybox", |m, v| {
        let [plain, bright] = [0, 1].map(|at| usize::try_from(m.get(v, at)).ok());
        m.sight.weather.sky = bright.or(plain);
        true
    }),
    ("set_startup_sun_light", |m, v| set_light(m, v, 0)),
    ("set_startup_ambient_light", |m, v| set_light(m, v, 1)),
    ("set_startup_ground_ambient_light", |m, v| set_light(m, v, 2)),
    ("get_startup_sun_light", |m, v| get_light(m, v, 0)),
    ("get_startup_ambient_light", |m, v| get_light(m, v, 1)),
    ("get_startup_ground_ambient_light", |m, v| get_light(m, v, 2)),
];

fn add_lamp(m: &mut Machine, v: Given) -> bool {
    let [flicker, seconds, range] = [0, 1, 2].map(|at| m.get(v, at));
    if flicker < 0 || seconds < 0 {
        return true;
    }
    let (flicker, seconds) = (flicker.min(100) as f32 / 100.0, seconds.min(100_000) as f32 / 100.0);
    let range = (range > 0).then(|| range.min(10_000) as f32);
    hang(m, Hung::Lamp { flicker, seconds, range }, None)
}
