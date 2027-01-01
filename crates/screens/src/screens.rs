//! The screens that are open, one over the other.

use crate::{
    Aim, Controls, Kind, Paintings, Part, Place, View,
    page::{Data, Press},
    spots::Touched,
};
use openwarband_table::{Words, say};
use std::{
    collections::BTreeMap,
    hash::{DefaultHasher, Hash, Hasher},
    sync::Arc,
};

/// Parts of a screen, things to choose from in a part, and bytes of a text.
pub const MOST_PARTS: usize = 20_000;
pub const MOST_ITEMS: usize = 20_000;
pub const MOST_TEXT: usize = 1 << 20;
/// Bytes of all texts of a screen together.
pub const MOST_TEXTS: usize = 4 << 20;
/// What a thing to choose from takes besides its text.
const ITEM: usize = 24;
/// Screens that a script may open at once, and those that can be open.
pub const MOST_SCREENS: usize = 64;

/// What the original calls a presentation, while it is open.
#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    /// Its number in the module.
    pub presentation: i64,
    /// Nobody can press anything on it.
    pub read_only: bool,
    /// It stays when another one is opened.
    pub stays: bool,
    /// The mesh behind everything. 0 and less for none.
    pub background: i64,
    /// Nothing of the game is seen behind it.
    pub dark: bool,
    /// It keeps this width for a height of 1, in the middle of the window. Without it, it is stretched to the
    /// window, as presentations are.
    pub shape: Option<f32>,
    parts: Vec<Part>,
    /// What its file calls the buttons that are pressed, by their numbers, and a press on anything else.
    pub(crate) presses: BTreeMap<i64, Press>,
    /// The names in its state that parts write into.
    pub(crate) writes: BTreeMap<i64, String>,
    /// What a button is called where nothing stands on it, for somebody who does not see it.
    pub(crate) reads: BTreeMap<i64, String>,
    /// What buttons change about the state of the screen itself.
    pub(crate) turns: BTreeMap<i64, Data>,
    pub(crate) press: Option<String>,
    /// New parts go into this one.
    container: Option<u32>,
    /// Milliseconds since it was opened.
    pub time: f64,
    /// When it closes.
    ends: Option<f64>,
    /// Bytes that its texts take.
    bytes: usize,
}

impl Screen {
    pub(crate) fn new(what: Opened) -> Self {
        Self {
            presentation: what.presentation,
            read_only: what.flags & 1 != 0,
            stays: what.flags & 2 != 0,
            background: what.background,
            dark: false,
            shape: None,
            parts: vec![],
            presses: BTreeMap::new(),
            writes: BTreeMap::new(),
            reads: BTreeMap::new(),
            turns: BTreeMap::new(),
            press: None,
            container: None,
            time: 0.0,
            ends: None,
            bytes: 0,
        }
    }

    pub(crate) fn empty(presentation: i64) -> Self {
        Self::new(Opened { presentation, flags: 2, background: 0 })
    }

    /// Whether a screen that was just made is the same as one that is open, but for what the player has done to
    /// that.
    pub(crate) fn is_like(&self, open: &Self) -> bool {
        let same = |(new, old): (&Part, &Part)| {
            new == old || *new == Part { scrolled: new.scrolled, ..old.clone() }
        };
        self.parts.len() == open.parts.len()
            && self.parts.iter().zip(&open.parts).all(same)
            && self.reads == open.reads
            && (self.dark, self.shape, &self.presses, &self.writes, &self.turns, &self.press)
                == (open.dark, open.shape, &open.presses, &open.writes, &open.turns, &open.press)
    }

    /// Takes over from the one before how far things are scrolled, if it has the same parts.
    pub(crate) fn scroll_as(&mut self, before: &Self) {
        if self.parts.len() == before.parts.len() {
            for (new, old) in self.parts.iter_mut().zip(&before.parts) {
                if new.kind == old.kind && new.size == old.size {
                    new.scrolled = old.scrolled;
                }
            }
        }
    }

    pub fn parts(&self) -> &[Part] {
        &self.parts
    }

    pub fn part(&self, number: i64) -> Option<&Part> {
        self.parts.get(usize::try_from(number).ok()?)
    }

    pub fn part_mut(&mut self, number: i64) -> Option<&mut Part> {
        self.parts.get_mut(usize::try_from(number).ok()?)
    }

    /// Adds a part and gives its number. They count from 0 in the order in which they are made, and nothing
    /// else takes a number.
    pub fn create(&mut self, kind: Kind, text: &str) -> Result<i64, Words> {
        if self.parts.len() >= MOST_PARTS {
            return Err(say!(
                "a screen has at most {MOST_PARTS} parts",
                "一屏最多 {MOST_PARTS} 个部件"
            ));
        }
        let mut part = Part::new(kind);
        part.inside = self.container;
        self.parts.push(part);
        let number = self.parts.len() as i64 - 1;
        self.set_text(number, text)?;
        Ok(number)
    }

    pub fn set_text(&mut self, number: i64, text: &str) -> Result<(), Words> {
        self.write(number, text, |part| Some(&mut part.text))
    }

    pub fn set_tooltip(&mut self, number: i64, text: &str) -> Result<(), Words> {
        self.write(number, text, |part| Some(&mut part.tooltip))
    }

    /// The name of the material that the mesh of a part has instead of its own.
    pub fn set_material(&mut self, number: i64, name: &str) -> Result<(), Words> {
        self.write(number, name, |part| Some(&mut part.material))
    }

    /// Whether there is a part with this number.
    pub fn has(&self, number: i64) -> bool {
        usize::try_from(number).is_ok_and(|number| number < self.parts.len())
    }

    /// Changes one of the things to choose from. They count from 0.
    pub fn set_item(&mut self, number: i64, item: i64, text: &str) -> Result<(), Words> {
        self.write(number, text, |part| part.items.get_mut(usize::try_from(item).ok()?))
    }

    /// Puts another text into a part, if there is room for it.
    fn write(
        &mut self,
        number: i64,
        text: &str,
        place: impl FnOnce(&mut Part) -> Option<&mut String>,
    ) -> Result<(), Words> {
        let part = usize::try_from(number).ok().and_then(|n| self.parts.get_mut(n));
        let Some(old) = part.and_then(place).filter(|old| *old != text) else { return Ok(()) };
        let bytes = self.bytes - old.len() + text.len();
        fits(text, bytes)?;
        self.bytes = bytes;
        // A new string, since an old one that was longer would keep its room.
        *old = text.to_owned();
        Ok(())
    }

    pub fn add_item(&mut self, number: i64, text: &str) -> Result<(), Words> {
        let bytes = self.bytes + text.len() + ITEM;
        let Some(part) = self.part_mut(number) else { return Ok(()) };
        fits(text, bytes)?;
        if part.items.len() >= MOST_ITEMS {
            return Err(say!(
                "a list has at most {MOST_ITEMS} lines",
                "一个列表最多 {MOST_ITEMS} 项"
            ));
        }
        part.items.push(text.to_owned());
        self.bytes = bytes;
        Ok(())
    }

    /// Puts a part into another one, or into none.
    pub fn put_into(&mut self, number: i64, container: i64) {
        // Only into one that was made before it, so that no part lies in itself.
        let container = u32::try_from(container).ok().filter(|n| i64::from(*n) < number);
        if let Some(part) = self.part_mut(number) {
            part.inside = container;
        }
    }

    /// New parts go into this one, or into none.
    pub fn fill(&mut self, container: i64) {
        self.container = u32::try_from(container).ok().filter(|n| self.parts.len() > *n as usize);
    }

    /// Changes a part over some milliseconds.
    pub fn change(&mut self, number: i64, to: Aim, lasts: f64) {
        let time = self.time;
        if let Some(part) = self.part_mut(number) {
            part.change(to, time, lasts);
        }
    }

    /// Closes it after so many milliseconds, counted from now.
    pub fn close_in(&mut self, milliseconds: f64) {
        self.ends = Some(self.time + milliseconds);
    }
}

/// Whether there is room for a text, if all of the screen take so many bytes with it.
fn fits(text: &str, all: usize) -> Result<(), Words> {
    let (size, most) = (text.len() >> 10, MOST_TEXT >> 10);
    if text.len() > MOST_TEXT {
        return Err(say!(
            "a text has {size} KB, and {most} are the most",
            "一段文字有 {size} KB，最多 {most}"
        ));
    }
    if all > MOST_TEXTS {
        let most = MOST_TEXTS >> 10;
        return Err(say!(
            "the texts of a screen have more than {most} KB together",
            "一屏的文字加起来超过 {most} KB"
        ));
    }
    Ok(())
}

/// What a presentation says about itself in the files of a module.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Opened {
    pub presentation: i64,
    pub flags: u32,
    pub background: i64,
}

/// What controls look like, on every screen. It is that of the original until somebody sets another one.
#[derive(Clone, Debug, PartialEq)]
pub struct Look(pub Arc<Controls>);

impl Default for Look {
    fn default() -> Self {
        Self(Controls::original())
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Screens {
    /// The last one lies over the others.
    pub(crate) open: Vec<Screen>,
    /// What scripts have asked for, in order.
    asked: Vec<i64>,
    /// Which one scripts talk about.
    pub(crate) active: Option<usize>,
    /// Where the pointer is.
    pub pointer: Place,
    /// Said next to the pointer.
    pub tooltip: String,
    /// The box that is typed into: the number of its presentation, and its own.
    pub focus: Option<[i64; 2]>,
    /// The names of things in a scene are shown.
    pub names_things: bool,
    /// What the player is touching.
    pub(crate) touched: Touched,
    /// The state that the player has turned screens of the engine to, by their numbers.
    pub(crate) turned: BTreeMap<i64, Data>,
    /// What controls look like.
    pub controls: Look,
    /// What the tableaus show that are on open screens. Whoever runs scripts puts them here.
    pub paintings: Paintings,
}

impl Screens {
    /// Remembers a screen that a script wants. Whoever runs the scripts opens it when this one is through.
    pub fn ask(&mut self, presentation: i64) -> Result<(), Words> {
        if self.asked.len() >= MOST_SCREENS {
            return Err(say!(
                "a script opens more than {MOST_SCREENS} screens at once",
                "一个脚本一次打开了超过 {MOST_SCREENS} 屏"
            ));
        }
        self.asked.push(presentation);
        Ok(())
    }

    pub fn take_asked(&mut self) -> Vec<i64> {
        std::mem::take(&mut self.asked)
    }

    /// Opens an empty screen over all others and talks about it from then on. Others close, unless their
    /// presentation is marked to stay.
    pub fn open(&mut self, what: Opened) -> Result<(), Words> {
        self.open.retain(|screen| screen.stays && screen.presentation != what.presentation);
        if self.open.len() >= MOST_SCREENS {
            self.active = None;
            return Err(say!(
                "{MOST_SCREENS} screens are open, and there is no room for another one",
                "已经开着 {MOST_SCREENS} 屏，放不下更多"
            ));
        }
        self.open.push(Screen::new(what));
        self.active = Some(self.open.len() - 1);
        Ok(())
    }

    pub fn screens(&self) -> &[Screen] {
        &self.open
    }

    pub fn is_open(&self, presentation: i64) -> bool {
        self.open.iter().any(|screen| screen.presentation == presentation)
    }

    /// The open screen of a presentation.
    pub fn of(&mut self, presentation: i64) -> Option<&mut Screen> {
        self.open.iter_mut().find(|screen| screen.presentation == presentation)
    }

    /// Makes scripts talk about an open screen.
    pub fn activate(&mut self, presentation: i64) -> bool {
        self.active = self.open.iter().position(|screen| screen.presentation == presentation);
        self.active.is_some()
    }

    /// What a view is called among tableaus: a number below zero for the person, and one that depends on how he is
    /// seen.
    pub(crate) fn key(view: &View) -> (i64, i64) {
        let mut hasher = DefaultHasher::new();
        format!("{view:?}").hash(&mut hasher);
        (-1 - view.person.max(0), hasher.finish() as i64)
    }

    /// The views on open screens, by the same names.
    pub fn views(&self) -> impl Iterator<Item = ((i64, i64), Arc<View>)> {
        let parts = self.open.iter().flat_map(Screen::parts);
        parts.filter_map(|part| part.view.clone()).map(|view| (Self::key(&view), view))
    }

    /// The tableaus that are on open screens, with their values.
    pub fn tableaus(&self) -> impl Iterator<Item = (i64, i64)> {
        let parts = self.open.iter().flat_map(Screen::parts);
        parts.filter_map(|part| match part.kind {
            Kind::View => part.view.as_deref().map(Self::key),
            Kind::Tableau { tableau, value, .. } | Kind::TableauButton { tableau, value, .. } => {
                Some((tableau, value))
            }
            _ => None,
        })
    }

    /// Whether a presentation of the module is open, or a script wants one.
    pub fn has_presentations(&self) -> bool {
        !self.asked.is_empty() || self.open.iter().any(|screen| screen.presentation >= 0)
    }

    /// The same, without looking at this one.
    pub fn presents_beside(&self, other: Option<i64>) -> bool {
        let open = self.open.iter().map(|screen| screen.presentation);
        open.filter(|one| *one >= 0).chain(self.asked.iter().copied()).any(|one| Some(one) != other)
    }

    /// Whether one of the module is there already, and not only wanted.
    pub fn has_open_presentation(&self) -> bool {
        self.open.iter().any(|screen| screen.presentation >= 0)
    }

    /// Closes the presentations of the module. Those that are wanted still open.
    pub fn close_presentations(&mut self) {
        self.open.retain(|screen| screen.presentation < 0);
        self.active = None;
    }

    /// Closes one of them, and does not open it any more.
    pub fn close(&mut self, presentation: i64) {
        self.open.retain(|screen| screen.presentation != presentation);
        self.asked.retain(|asked| *asked != presentation);
        self.active = None;
    }

    /// Whether something is open that the player can touch, so that the pointer has to be free.
    pub fn wants_pointer(&self) -> bool {
        self.open.iter().any(|screen| !screen.read_only)
    }

    /// The screen that scripts talk about.
    pub fn active(&mut self) -> Option<&mut Screen> {
        self.open.get_mut(self.active?)
    }

    /// Lets some milliseconds pass, and closes what has come to its end.
    pub fn advance(&mut self, milliseconds: f64) {
        for screen in &mut self.open {
            screen.time += milliseconds;
            for part in &mut screen.parts {
                part.advance(screen.time);
            }
        }
        let active = self.active.and_then(|n| self.open.get(n)).map(|screen| screen.presentation);
        self.open.retain(|screen| screen.ends.is_none_or(|ends| screen.time < ends));
        self.active = active.and_then(|p| self.open.iter().position(|s| s.presentation == p));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Flags;

    fn opened(presentation: i64, flags: u32) -> Opened {
        Opened { presentation, flags, background: 0 }
    }

    fn one() -> Screens {
        let mut screens = Screens::default();
        screens.open(opened(7, 0)).unwrap();
        screens
    }

    #[test]
    fn parts_count_from_zero_and_know_what_they_lie_in() {
        let mut screens = one();
        let screen = screens.active().unwrap();
        let text = Kind::Text(Flags::SCROLLS);
        let made = [text, Kind::Mesh(3)].map(|kind| screen.create(kind, "").unwrap());
        screen.fill(0);
        let inside = screen.create(text, "in it").unwrap();
        screen.fill(-1);
        let after = screen.create(Kind::Combo, "").unwrap();
        assert_eq!((made, inside, after), ([0, 1], 2, 3));
        let within: Vec<_> = screen.parts().iter().map(|part| part.inside).collect();
        assert_eq!(within, [None, None, Some(0), None]);
    }

    #[test]
    fn what_changes_over_time_goes_at_an_even_speed() {
        // A plane that goes from 100 to 900 in two seconds, measured in the running original.
        let mut screens = one();
        let screen = screens.active().unwrap();
        let plane = screen.create(Kind::Mesh(1), "").unwrap();
        screen.part_mut(plane).unwrap().set(Aim::At([100.0, 500.0]));
        screen.change(plane, Aim::At([900.0, 500.0]), 2000.0);
        let mut seen = |milliseconds| {
            screens.advance(milliseconds);
            screens.active().unwrap().part(plane).unwrap().at[0]
        };
        let places = [seen(283.0), seen(333.0), seen(316.0), seen(5000.0)];
        let measured = [213.9, 346.7, 473.6, 900.0];
        assert!(places.iter().zip(measured).all(|(a, b)| (a - b).abs() < 1.0), "{places:?}");
    }

    #[test]
    fn a_value_that_is_set_ends_the_change_on_its_way() {
        let mut screens = one();
        let screen = screens.active().unwrap();
        let text = screen.create(Kind::Text(Flags::LEFT), "").unwrap();
        screen.change(text, Aim::Alpha(0.0), 1000.0);
        screen.change(text, Aim::Color([1.0, 0.0, 0.0]), 1000.0);
        screens.advance(500.0);
        let part = screens.active().unwrap().part_mut(text).unwrap();
        part.set(Aim::Alpha(0.9));
        screens.advance(500.0);
        let part = screens.active().unwrap().part(text).unwrap();
        assert_eq!((part.alpha, part.color), (0.9, Some([1.0, 0.0, 0.0, 1.0])));
        assert!(part.changes.is_empty());
    }

    #[test]
    fn a_new_screen_closes_all_that_are_not_marked_to_stay() {
        let mut screens = Screens::default();
        for (presentation, flags) in [(1, 0), (2, 2), (3, 3), (4, 0), (2, 2)] {
            screens.open(opened(presentation, flags)).unwrap();
        }
        let open: Vec<_> = screens.screens().iter().map(|screen| screen.presentation).collect();
        assert_eq!(open, [3, 2]);
        assert!(screens.is_open(3) && !screens.is_open(4));
        assert!(screens.activate(3) && !screens.activate(4));
    }

    #[test]
    fn a_screen_closes_after_its_time() {
        let mut screens = one();
        screens.active().unwrap().close_in(1000.0);
        screens.advance(999.0);
        assert!(screens.is_open(7));
        // Said again, it counts from then on.
        screens.active().unwrap().close_in(0.0);
        screens.advance(1.0);
        assert!(!screens.is_open(7) && screens.active().is_none());
    }

    #[test]
    fn nothing_grows_without_an_end() {
        let mut screens = one();
        let screen = screens.active().unwrap();
        let list = screen.create(Kind::ListBox, "").unwrap();
        assert!((0..MOST_ITEMS).all(|_| screen.add_item(list, "a").is_ok()));
        assert!(screen.add_item(list, "a").is_err());
        assert!(screen.set_text(list, &"a".repeat(MOST_TEXT + 1)).is_err());
        assert!((1..MOST_PARTS).all(|_| screen.create(Kind::Slider, "").is_ok()));
        assert!(screen.create(Kind::Slider, "").is_err());
        assert!((0..MOST_SCREENS).all(|_| screens.ask(1).is_ok()));
        assert!(screens.ask(1).is_err());
        assert_eq!(screens.take_asked().len(), MOST_SCREENS);
        // Those that stay when others are opened.
        assert!((7..70).all(|n| screens.open(opened(n, 2)).is_ok()));
        assert!(screens.open(opened(70, 2)).is_ok() && screens.open(opened(71, 2)).is_err());
    }

    #[test]
    fn the_texts_of_a_screen_have_a_limit_together() {
        let mut screens = one();
        let screen = screens.active().unwrap();
        let long = "a".repeat(MOST_TEXT);
        let parts: Vec<_> =
            (0..5).map(|_| screen.create(Kind::Text(Flags::LEFT), "").unwrap()).collect();
        assert!(parts[..4].iter().all(|part| screen.set_text(*part, &long).is_ok()));
        assert!(screen.set_text(parts[4], "a").is_err());
        assert!(screen.set_tooltip(parts[4], "a").is_err());
        assert!(screen.add_item(parts[4], "").is_err());
        // A shorter one makes room.
        screen.set_text(parts[0], "").unwrap();
        assert!(screen.set_text(parts[4], &long).is_ok());
        assert_eq!(screen.part(parts[0]).unwrap().text, "");
    }

    #[test]
    fn a_text_that_gets_shorter_gives_its_room_back() {
        let mut screens = one();
        let screen = screens.active().unwrap();
        let long = "a".repeat(MOST_TEXT);
        for _ in 0..20 {
            let part = screen.create(Kind::Text(Flags::LEFT), &long).unwrap();
            screen.set_tooltip(part, &long).unwrap();
            screen.set_text(part, "short").unwrap();
            screen.set_tooltip(part, "").unwrap();
        }
        let room = |part: &Part| part.text.capacity() + part.tooltip.capacity();
        assert!(screen.parts().iter().map(room).sum::<usize>() < MOST_TEXTS);
    }
}
