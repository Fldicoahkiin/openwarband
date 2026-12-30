//! What an author writes, and what is wrong with it.

use crate::{
    Amount, Blend, Facing, Lines, Look, MOST_PARTICLES, Motion, Problem, Shape, Span, Sprite,
    fields::{ANY, Answer, Fields, Takes},
};
use openwarband_table::{Kind, Number, Table, Value, meant, numbers, short};
use std::{path::Path, sync::Arc};

/// Values that an effect takes.
pub const MOST_TAKES: usize = 32;
/// Things that an effect does.
pub const MOST_LINES: usize = 64;
/// Files of a sound to pick from.
pub const MOST_FILES: usize = 32;
/// Letters of a name.
const LONGEST: usize = 200;
/// Words that whoever starts an effect needs for other things, or that a curve does.
const TAKEN: [&str; 6] = ["by", "age", "at", "up", "way", "seed"];

/// A value that whoever starts an effect gives it.
#[derive(Clone, Debug, PartialEq)]
pub struct Take {
    pub name: String,
    pub from: f32,
    pub to: f32,
    /// If nobody says.
    pub start: f32,
    pub unit: String,
}

/// What a file has to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Needs {
    Sound,
    Image,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Effect {
    /// As its author knows it.
    pub name: Arc<str>,
    pub takes: Vec<Take>,
    pub lines: Vec<Line>,
    /// Every number in the file that has limits, for whoever tries out others. `dust.speed[2]` is the
    /// second number of `speed` in the line with `particles = "dust"`.
    pub numbers: Vec<Number>,
}

/// One thing that an effect does.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// Where it stands in the file.
    pub line: u32,
    /// Seconds from the start.
    pub at: f32,
    /// It only happens if each of these values is within its limits.
    pub when: Vec<(usize, [f32; 2])>,
    pub what: What,
}

#[derive(Clone, Debug, PartialEq)]
pub enum What {
    Mark(Mark),
    Particles(Box<Particles>),
    Shake(Shake),
    Sound(Sound),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub lines: Lines,
    /// Metres.
    pub radius: Amount,
    /// Seconds from the middle to the edge.
    pub opens: f32,
    /// It fades once whoever watches is this many metres away.
    pub stays_within: f32,
    /// Seconds that it takes to fade.
    pub fades: f32,
    /// With one more, the oldest one fades.
    pub at_once: usize,
    /// How many metres above and below its plane the ground may be.
    pub reach: f32,
    pub color: [f32; 3],
    pub alpha: f32,
    /// Broken edges next to the lines.
    pub rim: [f32; 3],
    pub rim_alpha: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Flow {
    /// All at once.
    Burst(Amount),
    /// This many a second, for some time or until the effect is stopped.
    Pour { rate: Amount, seconds: Option<f32> },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way {
    Ring { uneven: f32, rise: [f32; 2] },
    Up { aside: f32 },
    Ahead { aside: f32 },
    Ball,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Particles {
    pub flow: Flow,
    pub way: Way,
    pub starts: Span,
    pub speed: Span,
    pub life: Span,
    pub size: Span,
    pub alpha: Span,
    pub color: Amount<[f32; 3]>,
    pub turning: f32,
    pub motion: Motion,
    pub look: Look,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shake {
    /// Metres that the camera moves at first.
    pub strength: Amount,
    /// How fast it calms down: after 1/falls seconds a third is left.
    pub falls: f32,
    /// Metres from the place at which nothing is left of it.
    pub reach: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sound {
    /// One of them is played.
    pub files: Vec<Arc<Path>>,
    pub volume: Amount,
    pub pitch: Span,
    /// Goes on until the effect is stopped, and follows its values.
    pub looped: bool,
    pub near: f32,
    pub far: f32,
}

/// The four words that a line can begin with.
const KINDS: [&str; 4] = ["mark", "particles", "shake", "sound"];

/// The names in a line that begins with each of them.
const NAMES: [&[&str]; 4] = [
    &[
        "mark",
        "at",
        "when",
        "radius",
        "opens",
        "stays_within",
        "fades",
        "at_once",
        "reach",
        "rays",
        "forks",
        "arcs",
        "rough",
        "width",
        "widens",
        "colour",
        "alpha",
        "rim",
        "rim_alpha",
    ],
    &[
        "particles",
        "at",
        "when",
        "count",
        "rate",
        "for",
        "throw",
        "uneven",
        "rise",
        "aside",
        "starts",
        "speed",
        "drag",
        "gravity",
        "bounce",
        "swirl",
        "life",
        "size",
        "grows",
        "colour",
        "alpha",
        "fading",
        "bright",
        "adds",
        "soft",
        "streaks",
        "turning",
    ],
    &["shake", "at", "when", "falls", "reach"],
    &["sound", "at", "when", "volume", "pitch", "loop", "near", "far"],
];

/// A square across the way of whoever looks at it.
pub fn square() -> Shape {
    let corner = |x: f32, z: f32| ([x, 0.0, z], [x + 0.5, 0.5 - z]);
    let [a, b, c, d] = [corner(-0.5, -0.5), corner(0.5, -0.5), corner(0.5, 0.5), corner(-0.5, 0.5)];
    Arc::new([a, b, c, a, c, d])
}

/// A broken piece of stone: four faces, none like the other.
fn shard() -> Shape {
    let [a, b, c, d] =
        [[-0.5, -0.16, -0.12], [0.45, -0.22, -0.2], [0.08, 0.38, -0.1], [-0.05, 0.02, 0.33]];
    let faces = [[a, c, b], [a, b, d], [b, c, d], [c, a, d]];
    faces.into_iter().flatten().map(|corner| (corner, [0.0; 2])).collect()
}

impl Effect {
    /// Reads the text of a file.
    pub fn parse(name: &str, text: &str) -> Answer<Self> {
        Self::read(name, text).map_err(|problem| problem.in_file(name))
    }

    fn read(name: &str, text: &str) -> Answer<Self> {
        let table = openwarband_table::parse(text)?;
        let whole = Fields::of(&table, "an effect".into(), 1, &[]);
        let takes = match whole.get("takes") {
            Some(value) => takes(value)?,
            None => vec![],
        };
        if let Some((name, value)) = whole.named().iter().find(|(name, _)| name != "takes") {
            let what = format!("an effect has no `{}`", short(name));
            return Err(Problem::new(value.line, what)
                .hint("It has `takes`, and lines in braces, such as { sound = \"land.ogg\" }."));
        }
        let names: Vec<&str> = takes.iter().map(|take| take.name.as_str()).collect();
        let lines = whole.listed();
        if lines.len() > MOST_LINES {
            let what =
                format!("the effect does {} things, and {MOST_LINES} are the most", lines.len());
            return Err(Problem::new(lines[MOST_LINES].line, what));
        }
        if lines.is_empty() {
            return Err(Problem::new(1, "the effect does nothing")
                .hint("Give it lines in braces, such as { sound = \"land.ogg\" }."));
        }
        let lines = lines.iter().map(|value| line(value, &names)).collect::<Answer<_>>()?;
        Ok(Self { name: name.into(), takes, lines, numbers: named(&table) })
    }

    /// The number of a value by its name. The error is a sentence.
    pub fn take(&self, name: &str) -> Result<usize, String> {
        let found = self.takes.iter().position(|take| take.name == name);
        found.ok_or_else(|| {
            let known = meant(name, self.takes.iter().map(|take| take.name.as_str()));
            format!("{} takes no value `{}`. {known}", self.name, short(name))
        })
    }

    /// The files that it needs, as they are written in it and with the line, for whoever finds out
    /// where they are.
    pub fn files(&mut self) -> impl Iterator<Item = (u32, Needs, &mut Arc<Path>)> {
        self.lines.iter_mut().flat_map(|line| {
            let number = line.line;
            let (needs, files) = match &mut line.what {
                What::Sound(sound) => (Needs::Sound, &mut sound.files[..]),
                What::Particles(particles) => match &mut particles.look.sprite {
                    Sprite::Named(path) => (Needs::Image, std::slice::from_mut(path)),
                    _ => (Needs::Image, &mut [][..]),
                },
                _ => (Needs::Image, &mut [][..]),
            };
            files.iter_mut().map(move |file| (number, needs, file))
        })
    }
}

/// The numbers of a file that has been read, by names that stay the same as long as its lines do.
fn named(table: &Table) -> Vec<Number> {
    let mut out = vec![];
    if let Some(takes) = table.get("takes") {
        numbers(takes, "takes", &mut out);
    }
    let mut known: Vec<String> = vec![];
    for line in &table.listed {
        let Kind::Table(fields) = &line.kind else { continue };
        let Some((kind, first)) = fields.named.iter().find(|(n, _)| KINDS.contains(&&**n)) else {
            continue;
        };
        // `particles = "leaf.png"` is a line called leaf, and `shake = 0.1` one called shake.
        let name = match &first.kind {
            Kind::Text(text) if kind != "sound" => text.split('.').next().unwrap_or(kind),
            _ => kind,
        };
        known.push(name.to_owned());
        let count = known.iter().filter(|known| *known == name).count();
        let name = if count > 1 { format!("{name}{count}") } else { name.to_owned() };
        for (field, value) in &fields.named {
            let name = if field == kind { name.clone() } else { format!("{name}.{field}") };
            numbers(value, &name, &mut out);
        }
    }
    out
}

fn takes(value: &Value) -> Answer<Vec<Take>> {
    let fields = Fields::new(value, "`takes`", &[])?;
    if let Some(value) = fields.listed().first() {
        return Err(Problem::new(value.line, "a value in `takes` has no name")
            .hint("Such as drop = { from = 0, to = 250, start = 8 }."));
    }
    let named = fields.named();
    if named.len() > MOST_TAKES {
        let what =
            format!("the effect takes {} values, and {MOST_TAKES} are the most", named.len());
        return Err(Problem::new(value.line, what));
    }
    named
        .iter()
        .map(|(name, value)| {
            if TAKEN.contains(&name.as_str()) || name.len() > LONGEST {
                let what = format!("a value cannot be called `{}`", short(name));
                return Err(Problem::new(value.line, what));
            }
            let fields = Fields::new(value, format!("`{}`", short(name)), &[])?;
            let all = ANY;
            let need = |name: &'static str| {
                if fields.has(name) { Ok(()) } else { Err(fields.need(name)) }
            };
            need("from")?;
            need("to")?;
            let (from, to) =
                (fields.number("from", all.clone(), 0.0)?, fields.number("to", all, 0.0)?);
            if from > to {
                let what = format!("`{}` goes from {from} to {to}", short(name));
                return Err(Problem::new(value.line, what).hint("`from` is the smaller one."));
            }
            let start = fields.number("start", from..=to, from)?;
            let unit = fields.text("unit")?.unwrap_or_default();
            if unit.len() > LONGEST {
                return Err(Problem::new(value.line, "the unit is too long"));
            }
            fields.finish()?;
            Ok(Take { name: name.clone(), from, to, start, unit: unit.into() })
        })
        .collect()
}

fn line(value: &Value, takes: Takes) -> Answer<Line> {
    let fields = Fields::new(value, "a line of an effect", takes)?;
    let kinds: Vec<_> =
        fields.named().iter().filter(|(name, _)| KINDS.contains(&&**name)).collect();
    let kind = match kinds[..] {
        [(kind, _)] => kind,
        [] => {
            let what = "the line does not say what it does";
            let known = fields.named().first().map(|(name, _)| meant(name, KINDS));
            let hint =
                known.unwrap_or_else(|| "It has `mark`, `particles`, `shake` or `sound`.".into());
            return Err(Problem::new(value.line, what).hint(hint));
        }
        [(one, _), (other, value), ..] => {
            let what = format!("the line has both `{one}` and `{other}`");
            return Err(Problem::new(value.line, what).hint("Write a line for each."));
        }
    };
    let fields = Fields::new(value, format!("a line with `{kind}`"), takes)?;
    let names = KINDS.iter().position(|known| known == kind).map_or(&[][..], |n| NAMES[n]);
    fields.check(names)?;
    let at = fields.number("at", 0.0..=60.0, 0.0)?;
    let when = fields.get("when").map_or(Ok(vec![]), |value| when(value, takes))?;
    let what = match kind.as_str() {
        "mark" => What::Mark(mark(&fields)?),
        "particles" => What::Particles(particles(&fields)?.into()),
        "shake" => What::Shake(Shake {
            strength: fields.amount("shake", 0.0..=2.0, None)?,
            falls: fields.number("falls", 0.1..=100.0, 9.0)?,
            reach: fields.number("reach", 0.1..=1000.0, 30.0)?,
        }),
        _ => What::Sound(sound(&fields)?),
    };
    fields.finish()?;
    Ok(Line { line: value.line, at, when, what })
}

/// `{ drop = { 8, 250 } }`
fn when(value: &Value, takes: Takes) -> Answer<Vec<(usize, [f32; 2])>> {
    let Kind::Table(table) = &value.kind else {
        let what = format!("`when` has to be a table, and is {}", value.what());
        return Err(Problem::new(value.line, what).hint("Such as { drop = { 8, 250 } }."));
    };
    if let Some(value) = table.listed.first() {
        return Err(
            Problem::new(value.line, "`when` needs names").hint("Such as { drop = { 8, 250 } }.")
        );
    }
    table
        .named
        .iter()
        .map(|(name, value)| {
            let Some(take) = takes.iter().position(|take| take == name) else {
                let what =
                    format!("`when` asks for `{}`, which the effect does not take", short(name));
                return Err(Problem::new(value.line, what).hint(meant(name, takes.iter().copied())));
            };
            Ok((take, crate::fields::span(value, name, &ANY)?))
        })
        .collect()
}

/// Names of files are checked by whoever opens them.
fn name(value: &Value, what: &str) -> Answer<Arc<Path>> {
    match &value.kind {
        Kind::Text(text) if (1..=LONGEST).contains(&text.len()) => Ok(Path::new(text).into()),
        _ => {
            let what = format!("{what} has to be the name of a file, and is {}", value.what());
            Err(Problem::new(value.line, what))
        }
    }
}

fn sound(fields: &Fields) -> Answer<Sound> {
    let value = fields.get("sound").ok_or_else(|| fields.need("sound"))?;
    let files = match &value.kind {
        Kind::Table(table) => {
            if let Some((_, value)) = table.named.first() {
                return Err(Problem::new(value.line, "the list of sounds has names in it"));
            }
            if !(1..=MOST_FILES).contains(&table.listed.len()) {
                let count = table.listed.len();
                let what =
                    format!("a sound picks from 1 to {MOST_FILES} files, and not from {count}");
                return Err(Problem::new(value.line, what));
            }
            table.listed.iter().map(|value| name(value, "a sound")).collect::<Answer<_>>()?
        }
        _ => vec![name(value, "a sound")?],
    };
    Ok(Sound {
        files,
        volume: fields.amount("volume", 0.0..=4.0, Some(1.0))?,
        pitch: fields.span("pitch", 0.1..=8.0, Some([1.0; 2]))?,
        looped: fields.flag("loop")?,
        near: fields.number("near", 0.01..=1000.0, 2.0)?,
        far: fields.number("far", 0.02..=10_000.0, 120.0)?,
    })
}

fn plain_color(fields: &Fields, name: &'static str, other: [f32; 3]) -> Answer<[f32; 3]> {
    match fields.color(name, other)? {
        Amount::Fixed(color) => Ok(color),
        Amount::Along { .. } => {
            Err(Problem::new(fields.line(), format!("{name} of a mark cannot follow a value")))
        }
    }
}

fn mark(fields: &Fields) -> Answer<Mark> {
    fields.choice("mark", &[("crack", ())], ())?;
    let whole = |[low, high]: [f32; 2]| [low.round() as u32, high.round() as u32];
    let rays = match fields.span("rays", 1.0..=24.0, Some([7.0, 11.0]))? {
        Amount::Fixed(rays) => whole(rays),
        Amount::Along { .. } => {
            return Err(Problem::new(fields.line(), "rays of a mark cannot follow a value"));
        }
    };
    Ok(Mark {
        lines: Lines {
            rays,
            forks: fields.number("forks", 0.0..=4.0, 1.4)?,
            arcs: fields.number("arcs", 0.0..=1.0, 0.55)?,
            rough: fields.number("rough", 0.0..=1.5, 0.5)?,
            width: [
                fields.number("width", 0.0..=1.0, 0.022)?,
                fields.number("widens", 0.0..=0.2, 0.017)?,
            ],
        },
        radius: fields.amount("radius", 0.0..=20.0, None)?,
        opens: fields.number("opens", 0.0..=10.0, 0.07)?,
        stays_within: fields.number("stays_within", 0.0..=1000.0, 22.0)?,
        fades: fields.number("fades", 0.0..=60.0, 2.2)?,
        at_once: fields.number("at_once", 1.0..=16.0, 4.0)?.round() as usize,
        reach: fields.number("reach", 0.05..=5.0, 0.6)?,
        color: plain_color(fields, "colour", [0.045, 0.036, 0.032])?,
        alpha: fields.number("alpha", 0.0..=1.0, 0.93)?,
        rim: plain_color(fields, "rim", [0.50, 0.46, 0.41])?,
        rim_alpha: fields.number("rim_alpha", 0.0..=1.0, 0.35)?,
    })
}

fn particles(fields: &Fields) -> Answer<Particles> {
    let looks = "`dust`, `grit`, `glow`, or a picture such as \"leaf.png\"";
    let word = fields.text("particles")?.unwrap_or_default();
    let line = fields.get("particles").map_or(fields.line(), |value| value.line);
    let sprite = match word {
        "dust" => Sprite::Puff,
        "grit" => Sprite::None,
        "glow" => Sprite::Glow,
        file if file.to_ascii_lowercase().ends_with(".png") && file.len() <= LONGEST => {
            Sprite::Named(Path::new(file).into())
        }
        other => {
            let what = format!("there are no particles \"{}\"", short(other));
            return Err(Problem::new(line, what).hint(format!("There are {looks}.")));
        }
    };
    let (grit, glow) = (sprite == Sprite::None, sprite == Sprite::Glow);

    let life = fields.span("life", 0.02..=60.0, None)?;
    let flow = match (fields.has("count"), fields.has("rate")) {
        (true, false) => Flow::Burst(fields.amount("count", 0.0..=2000.0, None)?),
        (false, true) => Flow::Pour {
            rate: fields.amount("rate", 0.0..=5000.0, None)?,
            seconds: match fields.has("for") {
                true => Some(fields.number("for", 0.0..=600.0, 0.0)?),
                false => None,
            },
        },
        (both, _) => {
            let what = if both { "has both `count` and `rate`" } else { "needs `count` or `rate`" };
            return Err(Problem::new(line, format!("a line with `particles` {what}"))
                .hint("`count` throws them all at once, `rate` this many a second."));
        }
    };
    if let Flow::Pour { rate, .. } = &flow {
        let most = |amount: &Amount| match amount {
            Amount::Fixed(number) => *number,
            Amount::Along { curve, .. } => curve.0.iter().map(|(_, y)| *y).fold(0.0, f32::max),
        };
        let longest = match &life {
            Amount::Fixed([_, high]) => *high,
            Amount::Along { curve, .. } => curve.0.iter().map(|(_, y)| y[1]).fold(0.0, f32::max),
        };
        let all = most(rate) * longest;
        if all > MOST_PARTICLES as f32 {
            let what = format!(
                "there would be {all:.0} particles at a time, and {MOST_PARTICLES} are the most"
            );
            return Err(
                Problem::new(line, what).hint("Make fewer of them, or let them live shorter.")
            );
        }
    }

    let throw = fields.choice("throw", &[("ring", 0), ("up", 1), ("ahead", 2), ("ball", 3)], 1)?;
    let aside = |other| Ok::<_, Problem>(fields.number("aside", 0.0..=180.0, other)?.to_radians());
    let way = match throw {
        0 => Way::Ring {
            uneven: fields.number("uneven", 0.0..=1.0, 0.25)?,
            rise: fixed(fields, "rise", 0.0..=4.0, [0.04, 0.32])?,
        },
        1 => Way::Up { aside: aside(40.0)? },
        2 => Way::Ahead { aside: aside(12.0)? },
        _ => Way::Ball,
    };
    let bounce = fields.has("bounce").then(|| fields.number("bounce", 0.0..=0.95, 0.0));
    let swirl = fixed_pair(fields, "swirl", [0.01..=100.0, 0.0..=200.0])?.unwrap_or([1.0, 0.0]);
    let motion = Motion {
        drag: fields.number("drag", 0.0..=60.0, if grit { 0.2 } else { 0.0 })?,
        turn_drag: 0.0,
        gravity: fields.number("gravity", -100.0..=100.0, if grit { 9.8 } else { 0.0 })?,
        bounce: bounce.transpose()?,
        swirl,
    };
    let facing = match fields.flag("streaks")? {
        true => Facing::Way,
        false if grit => Facing::Free,
        false => Facing::Eye,
    };
    // Dust is there at once and gone slowly. Pieces of stone go at the very end.
    let fading: &[(f32, f32)] = if grit {
        &[(0.0, 1.0), (0.8, 1.0), (1.0, 0.0)]
    } else {
        &[(0.0, 1.0), (0.35, 0.72), (1.0, 0.0)]
    };
    let colors = fields.colors("colour", if grit { [0.34, 0.31, 0.27] } else { [1.0; 3] })?;
    let (color, over) = colors;
    let look = Look {
        shape: if grit { shard() } else { square() },
        sprite,
        facing,
        blend: if fields.flag_or("adds", glow)? { Blend::Add } else { Blend::Mix },
        soft: fields.number("soft", 0.0..=20.0, if grit { 0.0 } else { 0.1 })?,
        bright: fields.number("bright", 0.0..=100.0, 1.0)?,
        size: fields.over_life("grows", 0.0..=100.0, &[(0.0, 1.0)])?,
        alpha: fields.over_life("fading", 0.0..=1.0, fading)?,
        color: over,
        shaded: grit,
    };
    Ok(Particles {
        flow,
        way,
        starts: fields.span("starts", 0.0..=100.0, Some([0.0; 2]))?,
        speed: fields.span("speed", 0.0..=200.0, Some([0.0; 2]))?,
        life,
        size: fields.span("size", 0.0..=50.0, None)?,
        alpha: fields.span("alpha", 0.0..=1.0, Some([1.0; 2]))?,
        color,
        turning: fields.number("turning", 0.0..=100.0, if grit { 14.0 } else { 0.6 })?,
        motion,
        look,
    })
}

/// Two numbers that follow nothing.
fn fixed(
    fields: &Fields,
    name: &'static str,
    range: std::ops::RangeInclusive<f32>,
    other: [f32; 2],
) -> Answer<[f32; 2]> {
    match fields.span(name, range, Some(other))? {
        Amount::Fixed(pair) => Ok(pair),
        Amount::Along { .. } => {
            Err(Problem::new(fields.line(), format!("{name} cannot follow a value")))
        }
    }
}

/// `swirl = { size, strength }`
fn fixed_pair(
    fields: &Fields,
    name: &'static str,
    ranges: [std::ops::RangeInclusive<f32>; 2],
) -> Answer<Option<[f32; 2]>> {
    let Some(value) = fields.get(name) else { return Ok(None) };
    let parts = match &value.kind {
        Kind::Table(table) if table.named.is_empty() => &table.listed[..],
        _ => &[],
    };
    let [one, other] = parts else {
        let what = format!("{name} has to be two numbers, and is {}", value.what());
        return Err(Problem::new(value.line, what).hint(
            "How large the swirls are in metres, and how hard they push, such as { 1.5, 4 }.",
        ));
    };
    let [a, b] = ranges;
    Ok(Some([crate::fields::number(one, name, &a)?, crate::fields::number(other, name, &b)?]))
}
