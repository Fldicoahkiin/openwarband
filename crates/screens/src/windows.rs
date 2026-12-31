//! The screens that the engine opens by itself: the main menu, game menus and talks. They are made from files, and
//! lie under the presentations of the module.

use crate::{
    Happened, Screen, Screens, What,
    page::{Data, Datum, ORIGINAL, Page, Press, Speech},
};
use std::collections::BTreeMap;

/// The files that screens are made from. Those of the original are there from the start, and somebody can put his
/// own in their place.
#[derive(Clone, Debug)]
pub struct Pages {
    original: BTreeMap<&'static str, Page>,
    own: BTreeMap<String, Page>,
    /// Numbers and texts that every page can use, such as those of `game_variables.txt`.
    pub variables: Data,
}

impl Default for Pages {
    fn default() -> Self {
        let read = |(name, text)| (name, Page::read(text).expect("the tests read them"));
        Self { original: ORIGINAL.map(read).into(), own: BTreeMap::new(), variables: Data::new() }
    }
}

impl Pages {
    pub fn get(&self, name: &str) -> Option<&Page> {
        self.own.get(name).or_else(|| self.original.get(name))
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

    /// The names of the screens that the engine opens by itself.
    pub fn names(&self) -> impl Iterator<Item = &'static str> {
        self.original.keys().copied()
    }

    /// The number that a screen of the engine has among all screens. Presentations count from 0, and these below.
    pub(crate) fn number(&self, name: &str) -> Option<i64> {
        ORIGINAL.iter().position(|(known, _)| *known == name).map(|place| -1 - place as i64)
    }
}

impl Screens {
    /// Shows a screen of the engine with this in it, or takes it away. What does not change stays as the player
    /// has left it. The later ones of `pages` lie over the others.
    pub fn show(&mut self, pages: &Pages, name: &str, data: Option<(&Data, &Speech)>) {
        let Some(number) = pages.number(name) else { return };
        let nothing = Data::new();
        let turned = self.turned.get(&number).unwrap_or(&nothing);
        let made = data.zip(pages.get(name)).map(|((data, speech), page)| {
            // It has been made once when it was read, so only what it is given can be too much.
            let given = [turned, data, &pages.variables];
            page.make(number, &given, speech).unwrap_or_else(|_| Screen::empty(number))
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
