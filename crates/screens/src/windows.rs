//! The windows that the engine shows by itself: the main menu, game menus and talks. They are screens like those
//! of a module, and lie under them.
//!
//! No file of the game says where their parts are. The numbers were read from pictures of the running original.

use crate::{Aim, Color, Flags, Happened, Kind, Opened, Place, Screen, Screens, What};

/// The numbers of these screens. Presentations count from 0.
const FIRST: i64 = -1;
const MENU: i64 = -2;
const TALK: i64 = -3;

const CENTERED: u32 = Flags::CENTER.0 | Flags::HANGS.0;
/// Letters of the main menu: usually, where nothing can be chosen, and while the pointer is over them. The last is
/// for game menus.
const INK: Color = [0.12, 0.06, 0.04, 1.0];
const GREY: Color = [0.45, 0.4, 0.33, 1.0];
const GOLD: Color = [1.0, 0.86, 0.0, 1.0];
const BRIGHT_GREEN: Color = [0.35, 1.0, 0.32, 1.0];
/// The name of who speaks, and what is said.
const NAME: Color = [0.04, 0.1, 0.28, 1.0];
const SAID: Color = [0.2, 0.067, 0.0, 1.0];
const HINT: Color = [0.97, 0.9, 0.65, 1.0];

/// From one choice of a menu to the next, and where the first and the last one stand.
const STEP: f32 = 40.0;
const FIRST_CHOICE: f32 = 235.0;
const LAST_CHOICE: f32 = 35.0;

/// What the player decides in a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decided {
    /// A line of the main menu, of a game menu, or of what can be said, from 0.
    First(usize),
    Choice(usize),
    Answer(usize),
    /// There is nothing to answer, and the talk goes on.
    GoOn,
}

/// A game menu.
#[derive(Clone, Copy, Debug, Default)]
pub struct MenuPage<'a> {
    pub text: &'a str,
    /// Red, green and blue.
    pub color: Option<u32>,
    /// The mesh behind it: a number of the module, or a name in the files.
    pub background: Option<i64>,
    pub picture: Option<&'a str>,
    pub choices: &'a [&'a str],
}

/// A line of a talk.
#[derive(Clone, Copy, Debug, Default)]
pub struct TalkPage<'a> {
    pub name: &'a str,
    pub text: &'a str,
    pub answers: &'a [&'a str],
    /// How to go on, where there is nothing to answer.
    pub hint: &'a str,
}

fn rgb(number: u32) -> Color {
    let [_, r, g, b] = number.to_be_bytes();
    [r, g, b, 255].map(|n| f32::from(n) / 255.0)
}

/// A window under construction. Parts beyond what a screen can hold are left out.
struct Window(Screen);

impl Window {
    fn new(number: i64, background: i64) -> Self {
        // It stays under what is opened later.
        Self(Screen::new(Opened { presentation: number, flags: 2, background }))
    }

    fn part(&mut self, kind: Kind, text: &str, [at, scale]: [Place; 2]) -> i64 {
        let Ok(number) = self.0.create(kind, text) else { return -1 };
        if let Some(part) = self.0.part_mut(number) {
            part.set(Aim::At(at));
            part.set(Aim::Scale(scale));
        }
        number
    }

    /// Letters in a colour, and in another one while the pointer is over them.
    fn letters(&mut self, number: i64, color: Color, hover: Option<Color>) {
        if let Some(part) = self.0.part_mut(number) {
            (part.color, part.hover) = (Some(color), hover);
        }
    }

    /// A text that hangs from the upper edge of its room. With `CENTERED` its middle is at the place.
    fn hangs(&mut self, text: &str, flags: u32, [at, size]: [Place; 2], scale: f32, color: Color) {
        let kind = Kind::Text(Flags(flags | Flags::HANGS.0));
        let number = self.part(kind, text, [at, [scale; 2]]);
        if let Some(part) = self.0.part_mut(number) {
            (part.size, part.color) = (Some(size), Some(color));
        }
    }
}

/// The main menu. `lines` are what can be chosen, from above, and whether it can be.
fn first(lines: &[(&str, bool)]) -> Screen {
    let mut window = Window::new(FIRST, 0);
    (window.0.dark, window.0.shape) = (true, Some(16.0 / 9.0));
    window.part(Kind::Named, "main_menu_nord", [[0.0; 2], [1.0, 0.75]]);
    for (n, (line, enabled)) in (0..).zip(lines) {
        let at = [138.8, 470.2 - STEP * n as f32];
        let button = window.part(Kind::Button(Flags::CENTER), line, [at, [1.1, 1.5]]);
        window.letters(button, if *enabled { INK } else { GREY }, Some(GOLD));
        if let Some(part) = window.0.part_mut(button) {
            part.enabled = *enabled;
        }
    }
    window.0
}

fn menu(page: MenuPage) -> Screen {
    let mut window = Window::new(MENU, page.background.unwrap_or(0));
    window.0.dark = true;
    if page.background.is_none() {
        window.part(Kind::Named, page.picture.unwrap_or("load_window"), [[0.0; 2], [1.0; 2]]);
    }
    let black = [0.0, 0.0, 0.0, 1.0];
    let color = page.color.map_or(black, rgb);
    window.hangs(page.text, CENTERED, [[330.4, 283.6], [647.0, 405.0]], 1.2, color);
    let count = page.choices.len();
    let highest = LAST_CHOICE + STEP * count.saturating_sub(1) as f32;
    for (n, choice) in (0..).zip(page.choices) {
        let at = [328.3, FIRST_CHOICE.max(highest) - STEP * n as f32];
        let button = window.part(Kind::Button(Flags::CENTER), choice, [at, [1.2; 2]]);
        window.letters(button, color, Some(BRIGHT_GREEN));
    }
    window.0
}

fn talk(page: TalkPage) -> Screen {
    let mut window = Window::new(TALK, 0);
    window.part(Kind::Named, "conversation_window", [[0.0; 2], [1.0, 750.0 / 700.0]]);
    window.hangs(page.name, Flags::LEFT.0, [[350.0, 655.8], [600.0, 40.0]], 1.3, NAME);
    window.hangs(page.text, CENTERED, [[643.4, 298.1], [600.0, 342.0]], 1.2, SAID);
    for (n, answer) in (0..).zip(page.answers) {
        let at = [19.7, 239.9 - 40.9 * n as f32];
        window.part(Kind::Answer, answer, [at, [1.0; 2]]);
    }
    if page.answers.is_empty() {
        let hint = window.part(Kind::Text(Flags::RIGHT), page.hint, [[931.2, 20.6], [1.3; 2]]);
        window.letters(hint, HINT, None);
    }
    window.0
}

impl Screens {
    /// Puts a window of the engine under all presentations, or takes it away. What does not change stays as
    /// the player has left it.
    fn window(&mut self, number: i64, window: Option<Screen>) {
        let at = self.open.iter().position(|screen| screen.presentation == number);
        match (at, window) {
            (Some(at), Some(window)) if !window.is_like(&self.open[at]) => self.open[at] = window,
            (Some(at), None) => drop(self.open.remove(at)),
            (None, Some(window)) => {
                // A talk lies over a menu, and both under everything else.
                let below = self.open.iter().filter(|screen| screen.presentation < 0).count();
                self.open.insert(below, window);
            }
            _ => return,
        }
        self.active = None;
    }

    pub fn show_first(&mut self, lines: Option<&[(&str, bool)]>) {
        self.window(FIRST, lines.map(first));
    }

    pub fn show_menu(&mut self, page: Option<MenuPage>) {
        self.window(MENU, page.map(menu));
    }

    pub fn show_talk(&mut self, page: Option<TalkPage>) {
        self.window(TALK, page.map(talk));
    }

    /// What the player has decided with something that has happened, if it belongs to a window of the engine.
    /// Otherwise it is one for a presentation.
    pub fn decided(&self, happened: &Happened) -> Option<Decided> {
        let screen = self.open.iter().find(|s| s.presentation == happened.presentation)?;
        // Choices are controls, and count among themselves.
        let number = || {
            let before = screen.parts().iter().take(usize::try_from(happened.part).ok()?);
            Some(before.filter(|part| part.kind.is_control()).count())
        };
        match (happened.presentation, happened.what) {
            (FIRST, What::Change(_)) => number().map(Decided::First),
            (MENU, What::Change(_)) => number().map(Decided::Choice),
            (TALK, What::Change(_)) => number().map(Decided::Answer),
            (TALK, What::Press(0)) if !screen.parts().iter().any(|p| p.kind.is_control()) => {
                Some(Decided::GoOn)
            }
            _ => None,
        }
    }
}
