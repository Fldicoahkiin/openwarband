//! The windows that the player opens over the map, a menu or a scene, such as the one of his character. What they look
//! like stands in files of their names, see `docs/screens.md`. Here is what they are given and what their buttons do.
//! What changes the campaign is done by [`openwarband_script::DEEDS`].

mod about;
mod address;
mod character;
mod escape;
mod goods;
mod notes;
mod party;
mod question;

use crate::{Module, input::Hand};
pub(crate) use address::Touch;
use character::Character;
use escape::{Escape, Save};
use goods::Goods;
use notes::Notes;
use openwarband_screens::{Data, Datum, Press};
use openwarband_script::{Dealing, GoodsKind, Handed, PeopleKind, Pressed};
use openwarband_words::Words;
use party::Party;

/// The names of their files, which are the names of the buttons that open them as well.
const NAMES: [&str; 9] = [
    "character",
    "inventory",
    "party",
    "divisions",
    "notes",
    "escape",
    "save_game",
    "question",
    "address",
];

/// What their buttons do, besides opening them.
pub(crate) const PRESSES: &[&str] = &[
    "character",
    "inventory",
    "party",
    "notes",
    "note_before",
    "note_after",
    "turn_page",
    "save",
    "save_as",
    "save_and_leave",
    "leave",
    "name_save",
    "keep_save",
    "drop_save",
    "raise_attribute",
    "raise_skill",
    "raise_proficiency",
    "reset",
    "next_hero",
    "previous_hero",
    "say_yes",
    "say_no",
    "move_up",
    "move_down",
    "promote",
    "talk_to",
    "go_over",
    "divisions",
    "close",
    "classify",
    "rename_class",
    "show_upgrades",
    "bag",
    "theirs",
    "own_0",
    "own_1",
    "own_2",
    "own_3",
    "own_4",
    "own_5",
    "own_6",
    "own_7",
    "own_8",
    "own_9",
    "their_0",
    "their_1",
    "their_2",
    "their_3",
    "their_4",
    "their_5",
    "their_6",
    "their_7",
    "their_8",
];

/// Operations with which scripts open them.
const ASKS: [&str; 4] = [
    "change_screen_view_character",
    "change_screen_notes",
    "change_screen_options",
    "change_screen_controls",
];

/// Keys that open them, by `gk_` in `header_triggers.py`.
const KEYS: [(i64, &str); 4] =
    [(43, "character"), (INVENTORY, "inventory"), (PARTY, "party"), (46, "notes")];
const INVENTORY: i64 = 44;
const PARTY: i64 = 45;

/// The key that saves at once.
const QUICK_SAVE: i64 = 48;

/// The window of a character, by the number that `wse_window_opened` has for it, and who has opened it.
const CHARACTER: i64 = 11;
const OWN: i64 = 0;
const VIEWED: i64 = 1;

/// The number of the key that closes them, as scripts have it.
const ESCAPE: i64 = 0x01;
/// The one that says yes to a question.
pub(crate) const ENTER: i64 = 0x1c;
/// Keys that are held for more at once, the left and the right one.
const CONTROL: [i64; 2] = [0x1d, 0x9d];
const SHIFT: [i64; 2] = [0x2a, 0x36];
const ALT: [i64; 2] = [0x38, 0xb8];

pub(crate) fn is_asked_for(operation: &str) -> bool {
    ASKS.contains(&operation)
}

/// Windows that lie over each other. Only the last one is seen.
#[derive(Debug, Default)]
pub(crate) struct Windows {
    open: Vec<Open>,
}

#[derive(Debug)]
struct Open {
    window: Window,
    /// It lies over a menu or a talk, which goes on behind it.
    goes_back: bool,
    /// What its page is given, until something has happened to it.
    shown: Option<Data>,
}

#[derive(Debug)]
enum Window {
    Character(Box<Character>),
    /// These two are open for as long as [`openwarband_script::Machine::dealing`] says so.
    Goods(Goods),
    Party(Party),
    Notes(Notes),
    Escape,
    Save(Save),
    /// The same as behind the main menu.
    Options,
    /// What a script asks with `question_box`.
    Question,
    Address(address::Question),
}

/// Whether a window stays open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Then {
    Stays,
    Closes,
}

impl Window {
    fn name(&self) -> &'static str {
        match self {
            Self::Character(_) => "character",
            Self::Goods(_) => "inventory",
            Self::Party(_) => "party",
            Self::Notes(_) => "notes",
            Self::Escape => "escape",
            Self::Save(_) => "save_game",
            Self::Options => "options",
            Self::Question => "question",
            Self::Address(_) => "address",
        }
    }

    fn data(&mut self, module: &mut Module) -> Data {
        match self {
            Self::Character(own) => own.data(module),
            Self::Goods(own) => own.data(module),
            Self::Party(own) => own.data(module),
            Self::Notes(own) => own.data(module),
            Self::Escape => Escape::data(module),
            Self::Save(own) => own.data(module),
            Self::Options => Data::new(),
            Self::Question => question::data_of(module),
            Self::Address(own) => own.data(module.clock, module.window()),
        }
    }

    /// Whether it is the one of what is dealt with now.
    fn is_about(&self, dealing: &Dealing) -> bool {
        match (self, dealing) {
            (Self::Goods(own), Dealing::Goods(goods)) => own.is_about(goods),
            (Self::Party(own), Dealing::People(people)) => own.is_about(people),
            _ => false,
        }
    }

    fn is_dealing(&self) -> bool {
        matches!(self, Self::Goods(_) | Self::Party(_))
    }

    /// Does what a button says. Nothing if it is none of this window.
    fn press(&mut self, module: &mut Module, press: &Press, touch: Touch) -> Option<Then> {
        match self {
            Self::Character(own) => own.press(module, press),
            Self::Goods(own) => own.press(module, press),
            Self::Party(own) => own.press(module, press),
            Self::Notes(own) => own.press(module, press),
            Self::Escape => Escape::press(module, press),
            Self::Save(own) => own.press(module, press),
            Self::Question => question::press(module, press),
            Self::Address(own) => own.press(module, press, touch),
            Self::Options => {
                matches!(press.name.as_str(), "done" | "close").then_some(Then::Closes)
            }
        }
    }
}

fn data<const COUNT: usize>(all: [(&str, Datum); COUNT]) -> Data {
    all.map(|(name, datum)| (name.to_owned(), datum)).into()
}

fn number(number: i64) -> Datum {
    Datum::Number(number as f64)
}

fn flag(on: bool) -> Datum {
    number(on.into())
}

fn text(text: impl Into<String>) -> Datum {
    Datum::Text(text.into())
}

impl Module {
    /// The words of the game in the language of the player.
    pub(crate) fn word(&self, name: &str, usual: &str) -> String {
        self.machine.words.text(name).unwrap_or(usual).to_owned()
    }

    pub(crate) fn has_window(&self) -> bool {
        !self.windows.open.is_empty()
    }

    fn open_window(&mut self, window: Window, goes_back: bool) {
        self.windows.open.push(Open { window, goes_back, shown: None });
        self.hold();
    }

    /// Lets everything else wait for the windows that the machine does not know of.
    fn hold(&mut self) {
        self.machine.holds = self.windows.open.iter().any(|open| !open.window.is_dealing());
    }

    /// Shows the window of what the player deals with, and closes it when that is over.
    fn follow_dealing(&mut self) {
        let dealing = self.machine.dealing();
        let is_old = |open: &Open| {
            open.window.is_dealing() && !dealing.is_some_and(|now| open.window.is_about(now))
        };
        self.windows.open.retain(|open| !is_old(open));
        if self.windows.open.iter().any(|open| open.window.is_dealing()) {
            return;
        }
        let window = match dealing {
            Some(Dealing::Goods(goods)) => Window::Goods(Goods::new(goods)),
            Some(Dealing::People(people)) => Window::Party(Party::new(people)),
            None => return,
        };
        self.windows.open.push(Open { window, goes_back: false, shown: None });
    }

    /// Whether the uppermost window is the one of things, and waits for an answer.
    pub(crate) fn asks_about_goods(&self) -> bool {
        let last = self.windows.open.last().map(|open| &open.window);
        matches!(last, Some(Window::Goods(_))) && goods::asked(self).is_some()
    }

    /// Opens a window by the name of its button. False if there is none, or if something else has to be answered first.
    pub(crate) fn open_by_name(&mut self, name: &str) -> bool {
        if !NAMES.contains(&name) {
            return false;
        }
        if self.is_free() {
            self.open_own(name, false);
        }
        true
    }

    /// Opens one of the windows that the player has keys for.
    fn open_own(&mut self, name: &str, goes_back: bool) {
        let opened = match name {
            "inventory" => self.machine.open_goods(GoodsKind::Own, 0),
            "party" => self.machine.open_people(PeopleKind::Own, 0),
            _ => {
                let window = match name {
                    "notes" => Some(Window::Notes(Notes::default())),
                    "character" => self.character(OWN),
                    _ => None,
                };
                window.into_iter().for_each(|window| self.open_window(window, goes_back));
                Ok(())
            }
        };
        self.say_why(opened);
        self.follow_dealing();
    }

    /// Tells the player why something cannot be done.
    fn say_why<T>(&mut self, done: Result<T, Words>) {
        self.said.extend(done.err().map(|why| why.to_string()));
    }

    /// The window with the player in it, unless the module shows something else for it.
    fn character(&mut self, kind: i64) -> Option<Window> {
        let player = self.machine.state.campaign.player_troop;
        let may = self.machine.may_open(CHARACTER, kind, player);
        let own = Character::of_player(self).filter(|_| may);
        own.map(Box::new).map(Window::Character)
    }

    /// Opens the window that a script has asked for, see [`is_asked_for`].
    pub(crate) fn open_by_script(&mut self, operation: &str, values: &[Handed]) {
        let window = match operation {
            "change_screen_notes" => Some(Window::Notes(Notes::at(self, values))),
            // The keys stand on the page of the options.
            "change_screen_options" | "change_screen_controls" => Some(Window::Options),
            _ => self.character(VIEWED),
        };
        window.into_iter().for_each(|window| self.open_window(window, true));
    }

    /// Lets the player make his character, if anybody shows him the window for that.
    pub(crate) fn make_character(&mut self) -> bool {
        if self.shelf.is_none() {
            return false;
        }
        if !self.has_window()
            && let Some(own) = Character::made(self)
        {
            self.open_window(Window::Character(Box::new(own)), false);
        }
        self.has_window()
    }

    /// Does what the player has pressed on the uppermost window. False if the press is none of its own.
    pub(crate) fn press_window(&mut self, press: &Press, touch: Touch) -> bool {
        self.follow_dealing();
        let Some(mut open) = self.windows.open.pop() else { return false };
        let at = self.windows.open.len();
        let then = open.window.press(self, press, touch);
        // Somebody may wear something else now.
        self.machine.look_anew();
        if then == Some(Then::Closes) {
            self.close(open);
        } else {
            // One that it has opened lies over it.
            self.windows.open.insert(at, open);
        }
        self.follow_dealing();
        then.is_some()
    }

    fn close(&mut self, open: Open) {
        self.hold();
        if open.goes_back {
            self.machine.back();
        }
    }

    /// Does what the keys say that the player has pressed.
    pub(crate) fn hear_windows(&mut self) {
        self.follow_dealing();
        if self.has_window() {
            let clicked = |key: i64| self.machine.keys.clicked.contains(&key);
            let last = self.windows.open.last().map(|open| &open.window);
            let asks = matches!(last, Some(Window::Question | Window::Address(_)))
                || self.asks_about_goods();
            let name = match (clicked(ESCAPE), asks && clicked(ENTER)) {
                (true, _) => Some("close"),
                (false, true) => Some("say_yes"),
                _ => None,
            };
            if let Some(name) = name {
                let press = Press { name: name.to_owned(), line: None, value: 0.0 };
                self.press_window(
                    &press,
                    Touch { hand: self.entered.unwrap_or(Hand::Tool), since: self.clock },
                );
            }
        } else if self.machine.mission.is_some() {
            if self.machine.state.campaign.shown.talk.is_some() || self.presents() {
                return;
            }
            if self.machine.keys.clicks(INVENTORY) {
                self.machine.tell_key(Pressed::Inventory);
            } else if self.machine.keys.clicks(PARTY) && self.others.is_none() {
                let opened = self.machine.show_party_in_scene();
                self.say_why(opened);
            }
            self.follow_dealing();
        } else if self.on_map() {
            if self.machine.keys.clicked.contains(&ESCAPE) && self.is_free() {
                return self.open_window(Window::Escape, false);
            }
            if self.machine.keys.clicks(QUICK_SAVE) && self.is_free() {
                self.keep_game("quick", &self.title_of("quick"));
            }
            let pressed = KEYS.iter().find(|(key, _)| self.machine.keys.clicks(*key));
            let Some((_, name)) = pressed else { return };
            // Some menus have windows over them, and go on behind them.
            if self.machine.menu_lets_keys_through() {
                self.open_own(name, true);
            } else {
                self.open_by_name(name);
            }
        }
    }

    /// A picture begins, and the player has seen the one before it.
    pub(crate) fn begin_picture(&mut self) {
        let last = self.windows.open.len().saturating_sub(1);
        for (at, open) in self.windows.open.iter_mut().enumerate() {
            if let Window::Address(own) = &mut open.window {
                own.begin_picture(self.clock, at == last);
            }
        }
    }

    /// Asks the player what a script wants to know of him, one question after the other.
    pub(crate) fn ask_player(&mut self) {
        // Without anything that shows it, nobody could answer.
        let Some(shelf) = self.shelf.as_ref().filter(|_| !self.has_window()) else { return };
        let window = match self.machine.question() {
            Some(_) => Some(Window::Question),
            // With the letters of a module, he could not know what he reads.
            None if shelf.own_font().is_none() || !address::can_be_read(self.window()) => None,
            None => self.wishes.next().map(address::Question::new).map(Window::Address),
        };
        window.into_iter().for_each(|window| self.open_window(window, false));
    }

    /// Shows the uppermost window.
    pub(crate) fn show_windows(&mut self) {
        self.follow_dealing();
        if std::mem::take(&mut self.machine.has_managed) {
            self.machine.look_anew();
            self.touch_windows();
        }
        let mut last = self.windows.open.pop();
        if let Some(open) = &mut last {
            // It changes by itself, once he has had time to see it.
            if matches!(open.window, Window::Address(_)) {
                open.shown = None;
            }
            let shown = open.shown.take().unwrap_or_else(|| open.window.data(self));
            open.shown = Some(shown);
        }
        let is_last = last.as_ref().is_some_and(|open| matches!(open.window, Window::Goods(_)));
        let asked = goods::asked(self).filter(|_| is_last);
        let question = asked.map(|asks| goods::question(self, asks));
        let divisions = match last.as_ref().map(|open| &open.window) {
            Some(Window::Party(own)) => own.divisions(self),
            _ => None,
        };
        // A presentation that a script shows over the window of the party takes its place.
        let is_hidden = self.machine.dealing().is_some() && self.presents();
        for name in NAMES {
            let open = last.as_ref().filter(|open| open.window.name() == name && !is_hidden);
            let shown = open.and_then(|open| open.shown.as_ref());
            let over = match name {
                "question" => question.as_ref(),
                "divisions" => divisions.as_ref().filter(|_| !is_hidden),
                _ => None,
            };
            self.machine.show_screen(name, shown.or(over));
        }
        self.windows.open.extend(last);
    }

    /// Whether the options lie over the game.
    pub(crate) fn shows_options(&self) -> bool {
        self.windows.open.last().is_some_and(|open| matches!(open.window, Window::Options))
    }

    /// The name that a saved game has, or that of the player for a new one.
    fn title_of(&self, slot: &str) -> String {
        let saved = self.saved_games().into_iter().find(|own| own.slot == slot);
        let campaign = &self.machine.state.campaign;
        let player = usize::try_from(campaign.player_troop).ok();
        let player = player.and_then(|at| campaign.troops.get(at)).map(|own| own.name.clone());
        saved.map(|own| own.title).or(player).unwrap_or_default().trim().to_owned()
    }

    /// Saves the game, and tells the player so or why not.
    fn keep_game(&mut self, slot: &str, title: &str) -> bool {
        let done = self.save_game(slot, title);
        match &done {
            Ok(()) => {
                self.slot = Some(slot.to_owned());
                let said = self.word("ui_game_saved_successfully", "Game saved successfully.");
                self.said.push(said);
            }
            Err(why) => self.said.push(why.to_string()),
        }
        done.is_ok()
    }

    /// The player has done something, so the windows are looked at anew.
    pub(crate) fn touch_windows(&mut self) {
        self.windows.open.iter_mut().for_each(|open| open.shown = None);
    }
}
