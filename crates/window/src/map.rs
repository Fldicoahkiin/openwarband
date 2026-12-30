//! The map of a campaign in the window: parties and battles where they are now, their names, and what the player
//! points at.

use anyhow::Result;
use glam::{Affine3A, Mat3, Vec3};
use openwarband_play::{Parameters, World};
use openwarband_render::{Camera, Renderer};
use openwarband_screens::{Drawn, Flags, Kind, Opened, Paint, Quad, Screens, Shelf, draw};
use openwarband_script::{Aim, Machine};
use openwarband_stage::{
    map::{Chart, Making, Token},
    map_light::Weather,
};
use std::collections::HashMap;

/// `pf_label_medium`, `pf_label_large`, `pf_no_label` and `pf_show_faction` in `header_parties.py`.
const MEDIUM: i64 = 0x1000;
const LARGE: i64 = 0x2000;
const NO_LABEL: i64 = 0x8_0000;
const SHOW_FACTION: i64 = 0x40_0000;

/// How large names are, with those of parties and villages, of castles, and of towns. The files only have three
/// words for it.
const SIZES: [f32; 3] = [0.8, 1.0, 1.3];
/// Names nearer to the eye than the middle of the picture are larger, and others smaller, up to so many times.
const RANGE: [f32; 2] = [0.6, 1.5];
/// Units between an icon and its name, and between an icon and the sign of a battle.
const OVER: f32 = 0.05;
const OVER_BATTLE: f32 = 0.35;
/// Lines of what is said about a party that the player points at.
const MOST_LINES: usize = 24;

/// What the map is made with, by the present parameters.
pub(crate) fn making(parameters: &Parameters) -> Making {
    let real = |name| parameters.value(name) as f32;
    let speed = |x, y| glam::Vec2::new(real(x), real(y));
    Making {
        reach: real("map.ground_reach"),
        sea: (real("map.sea_direction"), speed("map.sea_speed_x", "map.sea_speed_y")),
        river: (real("map.river_direction"), speed("map.river_speed_x", "map.river_speed_y")),
        trees: real("map.trees"),
        tree_size: real("map.tree_size"),
        tree_kinds: [
            "map.tree_kinds",
            "map.tree_kinds_snow",
            "map.tree_kinds_steppe",
            "map.tree_kinds_desert",
        ]
        .map(|name| parameters.value(name) as usize),
    }
}

/// Where parties were in the last two steps, so that they move smoothly between them.
#[derive(Default)]
struct Places {
    step: u64,
    hours: f64,
    /// Time has gone on in the last step.
    passes: bool,
    now: HashMap<i64, Vec3>,
    before: HashMap<i64, Vec3>,
}

impl Places {
    fn follow(&mut self, machine: &Machine, step: u64) {
        if self.step == step {
            return;
        }
        let now = machine.seen().map(|seen| (seen.number, Vec3::from(seen.place.place))).collect();
        let before = std::mem::replace(&mut self.now, now);
        self.before = if self.step + 1 == step { before } else { HashMap::new() };
        let hours = machine.state.campaign.hours;
        self.passes = hours > self.hours;
        (self.step, self.hours) = (step, hours);
    }

    fn at(&self, number: i64, part: f32) -> Option<Vec3> {
        let now = *self.now.get(&number)?;
        // Whoever is put elsewhere does not fly there.
        let before = self.before.get(&number).filter(|before| before.distance(now) < 1.0);
        Some(before.map_or(now, |before| before.lerp(now, part)))
    }
}

/// What letters are made from, and the size of the window in points.
#[derive(Clone, Copy)]
pub(crate) struct Labels<'s> {
    pub shelf: &'s dyn Shelf,
    pub size: [f32; 2],
}

/// The map with what is written on it.
pub(crate) struct Atlas<'a> {
    pub chart: Chart<'a>,
    places: Places,
}

/// Where a place is on the screen, in the units of screens, and how far away.
fn on_screen(camera: &Camera, place: Vec3) -> Option<([f32; 2], f32)> {
    let [eye, right, up, forward] =
        [camera.position, camera.right, camera.up, camera.forward].map(Vec3::from);
    let way = place - eye;
    let far = way.dot(forward);
    let half = [camera.right_edge, camera.top_edge].map(|edge| edge / camera.near);
    let at = [
        500.0 + 500.0 * way.dot(right) / (far * half[0]),
        375.0 + 375.0 * way.dot(up) / (far * half[1]),
    ];
    let seen = far > camera.near && far < camera.far;
    let near = (-200.0..1200.0).contains(&at[0]) && (-50.0..800.0).contains(&at[1]);
    (seen && near).then_some((at, far))
}

fn rgb(color: i64) -> [f32; 4] {
    let channel = |shift: i64| (color >> shift & 0xff) as f32 / 255.0;
    [channel(16), channel(8), channel(0), 1.0]
}

/// Texts for one picture, which nobody can touch.
struct Page {
    screens: Screens,
    /// A window that is wider than 4 by 3 makes letters of screens wider. Those on the map stay as they are.
    narrow: f32,
}

impl Page {
    fn new(aspect: f32) -> Self {
        let mut screens = Screens::default();
        let opened = screens.open(Opened { presentation: -1, flags: 1, background: 0 });
        debug_assert!(opened.is_ok(), "it is the only one");
        Self { screens, narrow: 4.0 / 3.0 / aspect }
    }

    /// Beyond the most that a screen can hold, one more is not missed.
    fn write(&mut self, text: &str, flags: Flags, at: [f32; 2], size: f32, color: [f32; 4]) {
        let narrow = self.narrow;
        let Some(screen) = self.screens.active() else { return };
        if let Ok(number) = screen.create(Kind::Text(flags), text)
            && let Some(part) = screen.part_mut(number)
        {
            (part.at, part.scale, part.color) = (at, [size * narrow, size], Some(color));
        }
    }
}

const NAME: Flags = Flags(Flags::CENTER.0 | Flags::SINGLE_LINE.0 | Flags::RIM.0);

impl<'a> Atlas<'a> {
    pub fn new(chart: Chart<'a>) -> Self {
        Self { chart, places: Places::default() }
    }

    /// Brings parties, battles and the light up to a moment `part` of the way from the step before to this one.
    pub fn follow<'w>(
        &mut self,
        renderer: &mut Renderer,
        world: &'w World,
        (step, part): (u64, f64),
        time: f32,
    ) -> Result<()> {
        let Some(module) = &world.module else { return Ok(()) };
        let machine = &module.machine;
        let campaign = &machine.state.campaign;
        let percent = |number: i64| number.clamp(0, 100) as u32;
        self.chart.shine(&Weather {
            hour: machine.hour_of_day() as f32,
            clouds: percent(campaign.clouds),
            haze: percent(campaign.haze),
        })?;
        self.places.follow(machine, step);
        let places = &self.places;
        let token = |seen: openwarband_script::Seen<'w>| {
            let axes = Mat3::from_cols_array_2d(&seen.place.axes);
            let place = places.at(seen.number, part as f32)?;
            Some(Token {
                number: u32::try_from(seen.number).ok()?,
                place: Affine3A::from_mat3_translation(axes, place),
                icon: seen.icon,
                banner: seen.banner,
                extra: seen.extra_icon,
                walks: seen.moves && places.passes,
                particles: seen.particles,
            })
        };
        let tokens: Vec<Token> = machine.seen().filter_map(token).collect();
        let above = |number: i64| {
            let place = places.at(number, part as f32)?;
            Some(place + Vec3::Z * self.chart.top(campaign.party(number)?.icon))
        };
        let battles = campaign.battles.iter().filter_map(|battle| {
            let sides = [above(battle.attacker), above(battle.defender)];
            // The player sees only one side of some.
            let one = sides[0].or(sides[1])?;
            Some((one + sides[1].unwrap_or(one)) / 2.0 + Vec3::Z * OVER_BATTLE)
        });
        let battles: Vec<Vec3> = battles.collect();
        let pace = world.parameters.value("map.gait") as f32;
        self.chart.show(renderer, tokens, &battles, (time, pace))
    }

    /// The names of everything that the player sees, and what is to be said about what he points at.
    pub fn letters(
        &self,
        world: &World,
        camera: &Camera,
        part: f64,
        labels: &Labels,
    ) -> Vec<Drawn> {
        let Some(module) = &world.module else { return vec![] };
        let machine = &module.machine;
        let aspect = labels.size[0] / labels.size[1].max(1.0);
        let middle = world.overlook.distance() as f32;
        let mut page = Page::new(aspect);
        for seen in machine.seen() {
            let Some(party) = machine.state.campaign.party(seen.number) else { continue };
            if party.flags & NO_LABEL != 0 {
                continue;
            }
            let Some(place) = self.places.at(seen.number, part as f32) else { continue };
            let over = place + Vec3::Z * (self.chart.top(seen.icon) + OVER);
            let Some((at, far)) = on_screen(camera, over) else { continue };
            let size = SIZES[match party.flags {
                flags if flags & LARGE != 0 => 2,
                flags if flags & MEDIUM != 0 => 1,
                _ => 0,
            }];
            let size = size * (middle / far).clamp(RANGE[0], RANGE[1]);
            let mut lines = vec![name_of(&seen, party.is_static())];
            if party.flags & SHOW_FACTION != 0
                && let Some(faction) = faction(machine, party.faction)
            {
                lines.push(faction.to_owned());
            }
            if !seen.remark.is_empty() {
                lines.push(seen.remark.to_owned());
            }
            page.write(&lines.join("^"), NAME, at, size, rgb(seen.color));
        }
        let mut out = vec![draw(&page.screens, labels.shelf, labels.size)];
        if let Some(Aim::Party(number)) = world.overlook.points_at() {
            out.push(told(machine, number, world.overlook.pointer(), labels, aspect));
        }
        out
    }
}

fn faction(machine: &Machine, number: i64) -> Option<&str> {
    let faction = machine.state.campaign.factions.get(usize::try_from(number).ok()?)?;
    Some(&faction.name).filter(|name| !name.is_empty()).map(String::as_str)
}

/// Whoever goes about on the map is counted.
fn name_of(seen: &openwarband_script::Seen, is_static: bool) -> String {
    if is_static { seen.name.to_owned() } else { format!("{} ({})", seen.name, seen.people) }
}

/// What the player reads beside the pointer: who it is, to whom they belong, and whom he sees among them.
fn about(machine: &Machine, number: i64) -> Vec<String> {
    let campaign = &machine.state.campaign;
    let Some(seen) = machine.seen().find(|seen| seen.number == number) else { return vec![] };
    let Some(party) = campaign.party(number) else { return vec![] };
    let mut lines = vec![name_of(&seen, party.is_static())];
    lines.extend(faction(machine, party.faction).map(str::to_owned));
    if !seen.remark.is_empty() {
        lines.push(seen.remark.to_owned());
    }
    if !party.is_static() {
        let stack = |stack: &openwarband_script::Stack| {
            let troop = campaign.troops.get(usize::try_from(stack.troop).ok()?)?;
            Some(format!("{} {}", stack.count, troop.name))
        };
        lines.extend(party.members.iter().filter_map(stack));
    }
    if lines.len() > MOST_LINES {
        lines.truncate(MOST_LINES - 1);
        lines.push("...".into());
    }
    lines
}

/// Size of the letters beside the pointer, their distance from it and from the edge of the field behind them, and
/// the colour of that.
const TOLD: f32 = 0.9;
const BESIDE: f32 = 14.0;
const MARGIN: f32 = 6.0;
const FIELD: [u8; 4] = [12, 10, 8, 200];

fn told(machine: &Machine, number: i64, pointer: [f64; 2], labels: &Labels, aspect: f32) -> Drawn {
    let text = about(machine, number).join("^");
    if text.is_empty() {
        return Drawn::default();
    }
    let lay = |at: [f32; 2]| {
        let mut page = Page::new(aspect);
        page.write(&text, Flags::LEFT, at, TOLD, [1.0; 4]);
        draw(&page.screens, labels.shelf, labels.size)
    };
    // The area that letters take, in points of the window from its upper left corner.
    let area = |drawn: &Drawn| {
        let corners = || drawn.quads.iter().flat_map(|quad| quad.places);
        let fold = |n: usize, start: f32, pick: fn(f32, f32) -> f32| {
            corners().map(|corner| corner[n]).fold(start, pick)
        };
        [
            fold(0, f32::MAX, f32::min),
            fold(1, f32::MAX, f32::min),
            fold(0, f32::MIN, f32::max),
            fold(1, f32::MIN, f32::max),
        ]
    };
    let [wide, high] = labels.size;
    let units = [wide / 1000.0, high / 750.0];
    let [left, top, right, lower] = area(&lay([0.0; 2]));
    let size = [(right - left) / units[0], (lower - top) / units[1]];
    let [x, y] = pointer.map(|v| v as f32);
    // To the right of the pointer and below it, unless there is no room.
    let x = if x + BESIDE + size[0] > 1000.0 { x - BESIDE - size[0] } else { x + BESIDE };
    let y = (y - BESIDE - size[1]).max(MARGIN);
    let mut drawn = lay([x.max(MARGIN), y]);
    let [left, top, right, lower] = area(&drawn);
    let margin = MARGIN * units[1];
    let (left, top, right, lower) = (left - margin, top - margin, right + margin, lower + margin);
    drawn.quads.insert(
        0,
        Quad {
            places: [[left, top], [right, top], [right, lower], [left, lower]],
            uvs: [[0.0; 2]; 4],
            colors: [FIELD; 4],
        },
    );
    drawn.runs.insert(0, (Paint::Plain, 1));
    drawn
}
