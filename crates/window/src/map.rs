//! The map of a campaign in the window: parties and battles where they are now, their names, and what the player
//! points at.

use anyhow::Result;
use glam::{Affine3A, Mat3, Vec3};
use openwarband_play::{Parameters, World};
use openwarband_render::{Camera, Renderer, StrokeCorner};
use openwarband_screens::{
    Breaks, Drawn, Flags, Font, Kind, Label, Letter, Opened, Paint, Quad, Screens, Shelf, draw,
};
use openwarband_script::{Aim, Machine};
use openwarband_stage::{
    map::{Chart, Making, Token},
    map_light::Weather,
};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

/// `pf_label_medium`, `pf_label_large` and `pf_no_label` in `header_parties.py`.
const MEDIUM: i64 = 0x1000;
const LARGE: i64 = 0x2000;
const NO_LABEL: i64 = 0x8_0000;

/// How far the middle of a name is above its party: units towards the sky for towns and for others, and shares of a
/// letter towards the upper edge of the picture.
const TOWARDS_SKY: [f32; 2] = [0.4, 0.66];
const TOWARDS_EDGE: [f32; 2] = [0.33, 0.34];
/// How wide a name can be, in letters as wide as those of Chinese. A longer one is smaller.
const WIDEST: f32 = 3.77;
/// Where the number of people begins beside a party, and how high its middle is, in units.
const BESIDE_PARTY: f32 = 0.055;
const MIDDLE_OF_PARTY: f32 = 0.08;
/// The width of a Chinese letter for a size of 1, on a screen that is 750 high, and how far down the next line is, in
/// letters.
const LETTER: f32 = 18.8;
const NEXT_LINE: f32 = 1.2;
/// Units of such a screen for one of the map that is one away from the eye, for a view of 40 degrees.
const UNIT: f32 = 1030.3;
/// Units by which names go towards the upper edge of the picture, for each unit that the view is away.
const LIFT: f32 = 0.0047;
/// How much brighter than its faction a name is.
const BRIGHT: f32 = 1.2;
/// Points of the picture of the font by which the rim reaches beyond a letter.
const RIM: f32 = 7.0;
/// Lines that are kept as they are written. With more, all are written anew.
const MOST_WRITTEN: usize = 4096;
/// Lines of what is said about a party that the player points at.
const MOST_LINES: usize = 24;

/// What the map is made with, by the present parameters.
pub(crate) fn making(parameters: &Parameters) -> Making {
    let real = |name| parameters.value(name) as f32;
    let speed = |x, y| glam::Vec2::new(real(x), real(y));
    Making {
        reach: real("map.ground_reach"),
        sea: real("map.sea_rotation"),
        foam: (real("map.sea_direction"), speed("map.sea_speed_x", "map.sea_speed_y")),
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
        self.step = step;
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
    /// Lines as they are written, by their text and whether they begin at a place.
    written: RefCell<HashMap<(String, bool), Rc<Written>>>,
}

/// A line as strokes have it: where its letters are, in units of a screen that is 750 high, and what they show of the
/// picture of the font. It goes around the middle of a place, or begins there and has it halfway up.
#[derive(Debug, Default)]
struct Written {
    letters: Vec<([f32; 4], [f32; 4])>,
    width: f32,
}

impl Written {
    fn new(font: &Font, text: &str, begins: bool) -> Self {
        let laid = Label {
            text,
            flags: Flags::SINGLE_LINE,
            at: [0.0; 2],
            scale: [1.0; 2],
            size: None,
            breaks: Breaks::Spaces,
        };
        let laid = laid.lay(font);
        let [across, high] = laid.point;
        let ink = |(letter, [x, y]): &(Letter, [f32; 2])| {
            let [l, t, r, b] = letter.area;
            [*x, y - (b - t) * high, x + (r - l) * across, *y]
        };
        let mut around = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for [l, b, r, t] in laid.letters.iter().map(ink).filter(|[l, _, r, _]| r > l) {
            let [left, lower, right, upper] = around;
            around = [left.min(l), lower.min(b), right.max(r), upper.max(t)];
        }
        let [left, lower, right, upper] = around;
        let (x, y) = (if begins { left } else { (left + right) / 2.0 }, (lower + upper) / 2.0);
        let more = font.reach(RIM);
        let letters = laid.letters.iter().map(|one| {
            let [l, t, r, b] = one.0.area;
            let [l, t, r, b] = [l - more[0], t - more[1], r + more[2], b + more[3]];
            let [x0, y0, x1, y1] = ink(one);
            let place = [
                x0 - more[0] * across - x,
                y0 - more[3] * high - y,
                x1 + more[2] * across - x,
                y1 + more[1] * high - y,
            ];
            let [w, h] = font.picture;
            (place, [l / w, b / h, r / w, t / h])
        });
        Self { letters: letters.collect(), width: (right - left).max(0.0) }
    }

    /// Puts it into a scene. `right` and `up` are as long as a unit of the line.
    fn put(&self, at: Vec3, [right, up]: [Vec3; 2], color: [f32; 4], out: &mut Vec<StrokeCorner>) {
        for ([x0, y0, x1, y1], [u0, v0, u1, v1]) in &self.letters {
            let corner = |x: f32, y: f32, u: f32, v: f32| StrokeCorner {
                position: (at + right * x + up * y).into(),
                color,
                uv: [u, v],
            };
            let [a, b, c, d] = [
                corner(*x0, *y0, *u0, *v0),
                corner(*x1, *y0, *u1, *v0),
                corner(*x1, *y1, *u1, *v1),
                corner(*x0, *y1, *u0, *v1),
            ];
            out.extend([a, b, c, a, c, d]);
        }
    }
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

impl<'a> Atlas<'a> {
    pub fn new(chart: Chart<'a>) -> Self {
        Self { chart, places: Places::default(), written: RefCell::default() }
    }

    /// Brings parties, battles and the light up to a moment `part` of the way from the step before to this one, for
    /// somebody who looks from `eye`.
    pub fn follow<'w>(
        &mut self,
        renderer: &mut Renderer,
        world: &'w World,
        (step, part): (u64, f64),
        time: f32,
        eye: Vec3,
    ) -> Result<()> {
        let Some(module) = &world.module else { return Ok(()) };
        let machine = &module.machine;
        let campaign = &machine.state.campaign;
        let weather = Weather {
            hour: machine.hour_of_day() as f32,
            clouds: campaign.clouds as f32 / 100.0,
            haze: campaign.haze as f32 / 100.0,
            day: ["map.dawn", "map.dusk"].map(|name| world.parameters.value(name) as f32),
            sun_moves: world.parameters.value("map.sun_moves") != 0.0,
            distance: world.overlook.distance() as f32,
        };
        self.chart.shine(&weather, time)?;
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
                walks: seen.moves,
                in_battle: seen.in_battle,
                is_static: seen.is_static,
                opacity: seen.opacity,
                particles: seen.particles,
            })
        };
        let tokens: Vec<Token> = machine.seen().filter_map(token).collect();
        let pace = world.parameters.value("map.gait") as f32;
        self.chart.show(renderer, tokens, eye, (time, pace))
    }

    /// The names of places and the numbers beside parties. They stand in the scene, so that what is nearer hides them.
    /// Those that are farther away come first.
    pub fn names(
        &self,
        world: &World,
        camera: &Camera,
        part: f64,
        font: &Font,
    ) -> Vec<StrokeCorner> {
        let Some(module) = &world.module else { return vec![] };
        let machine = &module.machine;
        let value = |name| world.parameters.value(name) as f32;
        let sizes = ["map.name", "map.name_medium", "map.name_large"].map(value);
        let count_size = value("map.count");
        let grown = world.overlook.distance() as f32 + value("map.name_near");
        let [eye, right, up, forward] =
            [camera.position, camera.right, camera.up, camera.forward].map(Vec3::from);
        let mut written = self.written.borrow_mut();
        if written.len() > MOST_WRITTEN {
            written.clear();
        }
        let mut lines = vec![];
        for seen in machine.seen() {
            let Some(party) = machine.state.campaign.party(seen.number) else { continue };
            let Some(place) = self.places.at(seen.number, part as f32) else { continue };
            let is_sign = seen.in_battle && !seen.is_static;
            if is_sign || party.flags & NO_LABEL != 0 || (place - eye).dot(forward) < 0.0 {
                continue;
            }
            let color = rgb(seen.color).map(|part| part * BRIGHT);
            let mut line = |text: &str, at: Vec3, size: f32| {
                let begins = !party.is_static();
                let known = written
                    .entry((text.to_owned(), begins))
                    .or_insert_with(|| Rc::new(Written::new(font, text, begins)));
                lines.push(((at - eye).dot(forward), known.clone(), at, size / UNIT, color));
            };
            if !party.is_static() {
                let beside = place + right * BESIDE_PARTY + Vec3::Z * MIDDLE_OF_PARTY;
                line(&count(machine, seen.number), beside, count_size);
                continue;
            }
            let class = match party.flags {
                flags if flags & LARGE != 0 => 2,
                flags if flags & MEDIUM != 0 => 1,
                _ => 0,
            };
            let size = sizes[class] * grown;
            let letter = size * LETTER / UNIT;
            let town = usize::from(class != 2);
            let middle = place
                + Vec3::Z * TOWARDS_SKY[town]
                + up * (letter * TOWARDS_EDGE[town] + LIFT * grown);
            line(seen.name, middle, size);
            if !seen.remark.is_empty() {
                line(seen.remark, middle - up * letter * NEXT_LINE, size);
            }
        }
        lines.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut out = vec![];
        for (_, line, at, unit, color) in lines {
            let unit = unit * (WIDEST * LETTER / line.width.max(1.0)).min(1.0);
            line.put(at, [right * unit, up * unit], color, &mut out);
        }
        out
    }

    /// What is written beside the pointer.
    pub fn told(&self, world: &World, labels: &Labels) -> Drawn {
        let Some(module) = &world.module else { return Drawn::default() };
        let aspect = labels.size[0] / labels.size[1];
        match world.overlook.points_at() {
            Some(Aim::Party(number)) => {
                told(&module.machine, number, world.overlook.pointer(), labels, aspect)
            }
            _ => Drawn::default(),
        }
    }
}

fn faction(machine: &Machine, number: i64) -> Option<&str> {
    let faction = machine.state.campaign.factions.get(usize::try_from(number).ok()?)?;
    Some(&faction.name).filter(|name| !name.is_empty()).map(String::as_str)
}

/// How many people there are in a party, and how many prisoners it has.
fn count(machine: &Machine, number: i64) -> String {
    let Some(party) = machine.state.campaign.party(number) else { return String::new() };
    let of = |stacks: &[openwarband_script::Stack]| stacks.iter().map(|own| own.count).sum::<i64>();
    match (of(&party.members), of(&party.prisoners)) {
        (people, 0) => people.to_string(),
        (people, prisoners) => format!("{people}+{prisoners}"),
    }
}

/// A line of what the player reads beside the pointer.
struct Line {
    text: String,
    color: [f32; 4],
    /// Lines in the middle are large, and those at the left are smaller.
    in_middle: bool,
}

impl Line {
    fn large(text: String, color: i64) -> Self {
        Self { text, color: rgb(color), in_middle: true }
    }

    fn small(text: String, color: i64) -> Self {
        Self { text, color: rgb(color), in_middle: false }
    }

    /// The size of its letters, and how high it is.
    fn size(&self) -> [f32; 2] {
        if self.in_middle { [1.0, 20.5] } else { [0.74, 14.9] }
    }
}

const TITLE: i64 = 0xD8C8E0;
const DOES: i64 = 0xC8BEA8;
const HEADING: i64 = 0xE0941E;
const TROOP: i64 = 0xE4CCEE;
const PRISONER: i64 = 0xCCAE6E;

/// What the player reads beside the pointer: who it is and what they do, and for a party that moves, whom he sees
/// among them and among their prisoners.
fn about(machine: &Machine, number: i64) -> Vec<Line> {
    let campaign = &machine.state.campaign;
    let Some(seen) = machine.seen().find(|seen| seen.number == number) else { return vec![] };
    let Some(party) = campaign.party(number) else { return vec![] };
    let word = |name: &str, usual: &str| machine.words.text(name).unwrap_or(usual).to_owned();
    let title = match party.is_static() {
        true => seen.name.to_owned(),
        false => format!("{} ({})", seen.name, count(machine, number)),
    };
    let mut lines = vec![Line::large(title, TITLE)];
    if party.is_static() {
        lines
            .extend(faction(machine, party.faction).map(|name| Line::large(name.to_owned(), DOES)));
    }
    if !seen.remark.is_empty() {
        lines.push(Line::large(seen.remark.to_owned(), DOES));
    }
    if !party.is_static() {
        let of = |stacks: &[openwarband_script::Stack], color| {
            let line = |stack: &openwarband_script::Stack| {
                let troop = campaign.troops.get(usize::try_from(stack.troop).ok()?)?;
                let number = match troop.is_hero() {
                    true => format!("{}%", 100 - troop.hurt.clamp(0, 100)),
                    false => stack.count.to_string(),
                };
                Some(Line::small(format!("{} ({number})", troop.name), color))
            };
            stacks.iter().filter_map(line).collect::<Vec<_>>()
        };
        lines.push(Line::large(word("ui_troops", "Troops:"), HEADING));
        lines.extend(of(&party.members, TROOP));
        let prisoners = of(&party.prisoners, PRISONER);
        if !prisoners.is_empty() {
            lines.push(Line::large(word("ui_prisoners", "Prisoners:"), HEADING));
            lines.extend(prisoners);
        }
    }
    if lines.len() > MOST_LINES {
        lines.truncate(MOST_LINES - 1);
        lines.push(Line::small("...".into(), TROOP));
    }
    lines
}

/// How far the field with those lines is from the pointer, how far they are from its edge, and its colour.
const BESIDE: f32 = 14.0;
const MARGIN: f32 = 12.0;
const FIELD: [u8; 4] = [10, 44, 12, 190];

fn told(machine: &Machine, number: i64, pointer: [f64; 2], labels: &Labels, aspect: f32) -> Drawn {
    let lines = about(machine, number);
    if lines.is_empty() {
        return Drawn::default();
    }
    // Letters keep their shape in a window that is wider than 4 by 3.
    let narrow = 4.0 / 3.0 / aspect;
    let font = labels.shelf.font();
    let wide = |line: &Line| Written::new(font, &line.text, true).width * line.size()[0] * narrow;
    let wide = lines.iter().map(wide).fold(0.0, f32::max) + 2.0 * MARGIN * narrow;
    let high = lines.iter().map(|line| line.size()[1]).sum::<f32>() + 2.0 * MARGIN;
    let [x, y] = pointer.map(|v| v as f32);
    // To the right of the pointer and below it, unless there is no room.
    let left = if x + BESIDE + wide > 1000.0 { x - BESIDE - wide } else { x + BESIDE }.max(0.0);
    let top = (y - BESIDE).max(high.min(750.0));
    let mut page = Page::new(aspect);
    let mut at = top - MARGIN;
    for line in &lines {
        let [size, height] = line.size();
        at -= height;
        let (flags, x) = match line.in_middle {
            true => (Flags::CENTER, left + wide / 2.0),
            false => (Flags::LEFT, left + MARGIN * narrow),
        };
        page.write(&line.text, Flags(flags.0 | Flags::SINGLE_LINE.0), [x, at], size, line.color);
    }
    let mut drawn = draw(&page.screens, labels.shelf, labels.size);
    let point =
        |x: f32, y: f32| [x / 1000.0 * labels.size[0], (750.0 - y) / 750.0 * labels.size[1]];
    let right = left + wide;
    let places =
        [point(left, top), point(right, top), point(right, top - high), point(left, top - high)];
    drawn.quads.insert(0, Quad { places, uvs: [[0.0; 2]; 4], colors: [FIELD; 4] });
    drawn.runs.insert(0, (Paint::Plain, 1));
    drawn
}
