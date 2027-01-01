//! Screens for somebody who reads them and does not see them, such as an AI: their texts from the top down, and what can
//! be pressed or written into. Whatever is read can be used, also what is scrolled away.

use crate::{Act, Happened, Kind, Pages, Part, Place, Screen, Screens, Spot, What, Zone};

/// Something that the player can press, change or write into.
#[derive(Clone, Debug, PartialEq)]
pub struct Handle {
    pub presentation: i64,
    pub part: u32,
    /// `button`, `check`, `choice`, `number` or `field`.
    pub kind: &'static str,
    /// What the file of the screen calls it. Empty on presentations.
    pub name: String,
    /// What stands on it or in it, and the other texts in its row.
    pub text: String,
    pub beside: String,
    /// Its place among all with this name, or with this text if it has none, from 1.
    pub line: usize,
    /// It does something.
    pub is_on: bool,
    pub value: f64,
    pub items: Vec<String>,
}

/// What a screen says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reading {
    /// The name of the screen, or the number of a presentation.
    pub name: String,
    /// Its rows of texts.
    pub texts: Vec<String>,
    pub handles: Vec<Handle>,
}

/// Units between two texts of one row, at most.
const ROW: f32 = 8.0;

fn kind(kind: Kind) -> Option<&'static str> {
    Some(match kind {
        Kind::CheckBox { .. } | Kind::Check => "check",
        Kind::Combo | Kind::ComboLabel | Kind::ListBox => "choice",
        Kind::Slider | Kind::NumberBox | Kind::WideNumber => "number",
        kind if kind.is_typed() => "field",
        Kind::Progress => return None,
        kind if kind.is_control() => "button",
        _ => return None,
    })
}

/// Where a part lies, from the lower left corner of its screen, and whether it is there at all.
fn lies(screen: &Screen, part: &Part) -> (Place, bool) {
    let (mut at, mut shown, mut inside) = (part.at, part.shown, part.inside);
    // A part lies in one that was made before it, so this comes to an end.
    while let Some(outer) = inside.and_then(|outer| screen.part(outer.into())) {
        at = [at[0] + outer.at[0] - outer.scrolled[0], at[1] + outer.at[1] + outer.scrolled[1]];
        (shown, inside) = (shown && outer.shown, outer.inside);
    }
    (at, shown)
}

impl Screen {
    fn reading(&self) -> Reading {
        let mut all: Vec<(Place, u32, &Part)> = vec![];
        for (part, number) in self.parts().iter().zip(0..) {
            let (at, shown) = lies(self, part);
            let says = matches!(part.kind, Kind::Text(_)) && !part.text.trim().is_empty();
            if shown && (says || !self.read_only && kind(part.kind).is_some()) {
                all.push((at, number, part));
            }
        }
        all.sort_by(|(a, ..), (b, ..)| b[1].total_cmp(&a[1]));
        let mut out = Reading::default();
        while let Some(([_, top], ..)) = all.first() {
            let count = all.iter().take_while(|([_, y], ..)| top - y < ROW).count();
            let mut row: Vec<_> = all.drain(..count).collect();
            row.sort_by(|(a, ..), (b, ..)| a[0].total_cmp(&b[0]));
            let clean = |text: &str| text.replace('^', " ").trim().to_owned();
            let texts = row.iter().filter(|(.., part)| matches!(part.kind, Kind::Text(_)));
            let texts: Vec<String> = texts.map(|(.., part)| clean(&part.text)).collect();
            let beside = texts.join(" | ");
            for (_, number, part) in &row {
                let Some(kind) = kind(part.kind).filter(|_| !self.read_only) else { continue };
                let number = *number;
                let press = self.presses.get(&number.into());
                let name = match kind {
                    "field" => self.writes.get(&number.into()).cloned(),
                    _ => press.map(|press| press.name.clone()),
                };
                let reads = self.reads.get(&number.into()).filter(|_| part.text.is_empty());
                let text = clean(reads.unwrap_or(&part.text));
                let name = name.unwrap_or_default();
                let is_same = |other: &&Handle| match name.is_empty() {
                    true => other.name.is_empty() && other.text == text,
                    false => other.name == name,
                };
                out.handles.push(Handle {
                    presentation: self.presentation,
                    part: number,
                    kind,
                    line: out.handles.iter().filter(is_same).count() + 1,
                    name,
                    text,
                    beside: beside.clone(),
                    is_on: part.enabled,
                    value: part.value,
                    items: part.items.clone(),
                });
            }
            if !beside.is_empty() {
                out.texts.push(beside);
            }
        }
        out
    }
}

impl Screens {
    /// The uppermost screen on which the player can do something, or else the uppermost one that says something.
    pub fn read(&self) -> Option<Reading> {
        let screens = self.in_order().rev().map(|screen| (screen, screen.reading()));
        let mut says =
            screens.filter(|(_, read)| !read.handles.is_empty() || !read.texts.is_empty());
        let first = says.next()?;
        let own = |(_, read): &(&Screen, Reading)| !read.handles.is_empty();
        let (screen, mut reading) =
            if own(&first) { first } else { says.find(own).unwrap_or(first) };
        let name = Pages::name(screen.presentation);
        reading.name = name.map_or_else(|| screen.presentation.to_string(), str::to_owned);
        Some(reading)
    }

    /// Presses something, wherever it lies.
    pub fn press_handle(&mut self, handle: &Handle) -> Vec<Happened> {
        let spot = handle.spot(Zone::Whole);
        let acts = [Act::Move(spot.at), Act::Down(0), Act::Up(0)];
        acts.iter().flat_map(|act| self.act(act, &[spot])).collect()
    }

    /// Gives a number or a choice this value, as far as it can have it.
    pub fn set_handle(&mut self, handle: &Handle, value: f64) -> Vec<Happened> {
        let Handle { presentation, part, .. } = *handle;
        let part = i64::from(part);
        let own = self.of(presentation).and_then(|screen| screen.part_mut(part));
        let Some(own) = own.filter(|own| own.enabled) else { return vec![] };
        let most = if own.items.is_empty() { own.most } else { own.items.len() as f64 - 1.0 };
        own.value = value.max(own.least).min(most.max(own.least));
        vec![Happened { presentation, part, what: What::Change(own.value) }]
    }

    /// Writes this into a field in place of what is there.
    pub fn write_handle(&mut self, handle: &Handle, text: &str) -> Vec<Happened> {
        let spot = handle.spot(Zone::Typing);
        let letters = handle.text.chars().count();
        let mut out = vec![];
        let press = [Act::Move(spot.at), Act::Down(0), Act::Up(0)];
        let erase = std::iter::repeat_n(Act::Erase, letters);
        for act in press.into_iter().chain(erase).chain([Act::Write(text.to_owned())]) {
            out.extend(self.act(&act, &[spot]));
        }
        out
    }
}

impl Handle {
    /// A place that belongs to it alone.
    fn spot(&self, zone: Zone) -> Spot {
        let edges = [0.0, 0.0, 1000.0, 750.0];
        Spot {
            presentation: self.presentation,
            part: self.part,
            zone,
            edges,
            at: [500.0, 375.0],
            unit: [1.0; 2],
            reach: 0.0,
        }
    }
}
