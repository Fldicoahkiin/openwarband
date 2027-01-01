//! The screens that the engine opens by itself: the main menu, game menus and talks. They are made from files, and
//! lie under the presentations of the module.

use crate::{
    Controls, Happened, Screen, Screens, What,
    page::{Data, Datum, ORIGINAL, Page, Press, SEALED, Speech},
};
use std::{collections::BTreeMap, sync::Arc};

/// The files that screens are made from. Those of the original are there from the start, and somebody can put his
/// own in their place.
#[derive(Clone, Debug)]
pub struct Pages {
    original: BTreeMap<&'static str, Page>,
    own: BTreeMap<String, Page>,
    sealed: BTreeMap<&'static str, Page>,
    /// Numbers and texts that every page can use, such as those of `game_variables.txt`.
    pub variables: Data,
}

impl Default for Pages {
    fn default() -> Self {
        let read = |(name, text)| (name, Page::read(text).expect("the tests read them"));
        Self {
            original: ORIGINAL.map(read).into(),
            own: BTreeMap::new(),
            sealed: SEALED.map(read).into(),
            variables: Data::new(),
        }
    }
}

impl Pages {
    pub fn get(&self, name: &str) -> Option<&Page> {
        let usual = || self.own.get(name).or_else(|| self.original.get(name));
        self.sealed.get(name).or_else(usual)
    }

    pub fn original(&self, name: &str) -> Option<&Page> {
        self.original.get(name)
    }

    /// Takes another page for a screen, or goes back to that of the original.
    pub fn set(&mut self, name: &str, page: Option<Page>) {
        match page {
            Some(page) => drop(self.own.insert(name.to_owned(), page)),
            None => drop(self.own.remove(name)),
        }
    }

    /// The names of the screens that the engine opens by itself and that somebody can put his own in place of.
    pub fn names(&self) -> impl Iterator<Item = &'static str> {
        self.original.keys().copied()
    }

    /// The number that a screen of the engine has among all screens. Presentations count from 0, and these below.
    pub(crate) fn number(&self, name: &str) -> Option<i64> {
        let mut all = ORIGINAL.iter().chain(&SEALED);
        all.position(|(known, _)| *known == name).map(|place| -1 - place as i64)
    }

    /// What the screen of a number is called.
    pub(crate) fn name(number: i64) -> Option<&'static str> {
        let place = usize::try_from(-1 - number).ok()?;
        ORIGINAL.iter().chain(&SEALED).nth(place).map(|(name, _)| *name)
    }
}

impl Screens {
    /// Whether nobody can change a screen, see [`SEALED`].
    pub(crate) fn is_sealed(&self, screen: &Screen) -> bool {
        screen.presentation < -(ORIGINAL.len() as i64)
    }

    /// The screens from the lowest to the uppermost.
    pub(crate) fn in_order(&self) -> impl DoubleEndedIterator<Item = &Screen> {
        let open = || self.screens().iter();
        let others = open().filter(|screen| !self.is_sealed(screen));
        others.chain(open().filter(|screen| self.is_sealed(screen)))
    }

    /// The number of the screen that has to be answered before anything else can be touched.
    pub(crate) fn sealed(&self) -> Option<i64> {
        let mut open = self.screens().iter();
        open.find(|screen| self.is_sealed(screen)).map(|screen| screen.presentation)
    }

    /// Whether the player is asked for something that no module and no plugin may hide or change, see [`SEALED`].
    pub fn has_sealed(&self) -> bool {
        self.sealed().is_some()
    }

    /// What the controls of a screen look like.
    pub(crate) fn controls_of(&self, screen: &Screen) -> Arc<Controls> {
        if self.is_sealed(screen) { Controls::original() } else { self.controls.0.clone() }
    }

    /// Shows a screen of the engine with this in it, or takes it away. What does not change stays as the player
    /// has left it. The later ones of `pages` lie over the others.
    pub fn show(&mut self, pages: &Pages, name: &str, data: Option<(&Data, &Speech)>) {
        let Some(number) = pages.number(name) else { return };
        let nothing = Data::new();
        let turned = self.turned.get(&number).unwrap_or(&nothing);
        let made = data.zip(pages.get(name)).map(|((data, speech), page)| {
            // It has been made once when it was read, so only what it is given can be too much.
            let made = match pages.sealed.contains_key(name) {
                true => page.make(number, &[data], &Speech { words: &|_| None, ..*speech }),
                false => page.make(number, &[turned, data, &pages.variables], speech),
            };
            made.unwrap_or_else(|_| Screen::empty(number))
        });
        if made.is_none() {
            self.turned.remove(&number);
        }
        let at = self.open.iter().position(|screen| screen.presentation == number);
        match (at, made) {
            (Some(at), Some(mut made)) if !made.is_like(&self.open[at]) => {
                made.scroll_as(&self.open[at]);
                self.open[at] = made;
            }
            (Some(at), None) => drop(self.open.remove(at)),
            (None, Some(made)) => {
                if self.is_sealed(&made) {
                    // What the player holds and where he types belongs to what he saw before.
                    self.let_go();
                }
                // The pointer has not been over anything of it yet.
                self.touched.over = None;
                let below = self.open.iter().filter(|s| (number..0).contains(&s.presentation));
                self.open.insert(below.count(), made);
            }
            _ => return,
        }
        self.active = None;
    }

    /// Turns a screen of the engine to another state, as its buttons do. It can be done before the screen is shown.
    pub fn turn(&mut self, pages: &Pages, name: &str, state: Data) {
        if let Some(number) = pages.number(name) {
            self.turned.entry(number).or_default().extend(state);
        }
    }

    /// Something of the state that the player has turned a screen of the engine to.
    pub fn state(&self, pages: &Pages, name: &str, of: &str) -> Option<&Datum> {
        self.turned.get(&pages.number(name)?)?.get(of)
    }

    /// The press of the control under the pointer.
    pub fn under(&self) -> Option<&Press> {
        let ([presentation, part], _) = self.touched.over?;
        let screen = self.open.iter().find(|screen| screen.presentation == presentation)?;
        screen.presses.get(&part)
    }

    /// What a screen of the engine calls something that has happened to it, if it has a name for that. If it changes
    /// the state of the screen, that is seen the next time that it is shown.
    pub fn pressed(&mut self, happened: &Happened) -> Option<Press> {
        let screen = self.open.iter().find(|s| s.presentation == happened.presentation)?;
        match happened.what {
            What::Change(value) => {
                if let Some(name) = screen.writes.get(&happened.part) {
                    let text = screen.part(happened.part)?.text.clone();
                    let turned = self.turned.entry(happened.presentation).or_default();
                    turned.insert(name.clone(), Datum::Text(text));
                }
                if let Some(turn) = screen.turns.get(&happened.part) {
                    let turned = self.turned.entry(happened.presentation).or_default();
                    turned.extend(turn.clone());
                }
                screen.presses.get(&happened.part).map(|press| Press { value, ..press.clone() })
            }
            What::Press(0) if !screen.part(happened.part)?.kind.is_control() => {
                screen.press.clone().map(|name| Press { name, line: None, value: 0.0 })
            }
            _ => None,
        }
    }
}
