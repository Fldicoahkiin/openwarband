//! Menus, their choices, and what happens when the player takes one.

use crate::{
    campaign::{whole, words},
    machine::{Does, Given, Machine},
    program::{Part, Program},
    shown::or,
    state::Position,
    text::within,
};
use openwarband_module::{Row, Table};
use openwarband_words::say;
use serde::{Deserialize, Serialize};

/// Menus that scripts may make, options of one menu, and bytes of a text in it.
const MOST_MADE: usize = 1 << 12;
const MOST_OPTIONS: usize = 1 << 10;
const MOST_TEXT: usize = 1 << 14;

/// The menu that is open.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Menu {
    pub number: i64,
    /// By `header_game_menus.py`.
    pub flags: i64,
    /// Red, green and blue of the text, if the module has chosen them.
    pub color: Option<u32>,
    pub text: String,
    /// The name of the picture behind it, from the table.
    pub picture: Option<String>,
    /// The number of the mesh behind it, if a script has chosen one.
    pub background: Option<i64>,
    pub tableau: Option<Tableau>,
    /// What the player can choose, from above.
    pub choices: Vec<Choice>,
}

/// Something drawn by a tableau material.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Tableau {
    pub material: i64,
    pub value: i64,
    /// Where it is on the menu. The height is its size.
    pub place: Position,
}

/// Something that the player can choose in a menu.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choice {
    /// Its place among all options of the menu, also those that are not shown.
    pub number: usize,
    pub text: String,
    /// What the passage into it is called in the scene of a town, or nothing.
    pub door: String,
}

pub(crate) struct MenuKind {
    flags: i64,
    text: String,
    picture: Option<String>,
    opens: Option<Part>,
    options: Vec<OptionKind>,
}

struct OptionKind {
    condition: Option<Part>,
    text: String,
    consequence: Option<Part>,
    door: String,
}

/// Operations of a table, or nothing if there are none.
pub(crate) fn part(
    program: &mut Program,
    row: &Row,
    field: &str,
    name: impl FnOnce() -> String,
) -> Option<Part> {
    let block = row.block(field).filter(|block| !block.is_empty())?;
    Some(program.add(&name(), block))
}

pub(crate) fn read(program: &mut Program, table: &Table) -> Vec<MenuKind> {
    let id = |row: &Row| row.text("id").map(|id| id.show().into_owned()).unwrap_or_default();
    let menu = |row: &Row| {
        let menu = id(row);
        let picture = row.text("mesh").map(|mesh| mesh.show().into_owned());
        let opens = part(program, row, "do", || menu.clone());
        let options = row.rows("options").iter().map(|row| {
            let option = id(row);
            OptionKind {
                condition: part(program, row, "if", || format!("{menu}, condition of {option}")),
                text: words(row, "text"),
                consequence: part(program, row, "do", || format!("{menu}, {option}")),
                door: words(row, "door"),
            }
        });
        MenuKind {
            flags: whole(row, "flags"),
            text: words(row, "text"),
            picture: picture.filter(|name| name != "none"),
            opens,
            options: options.collect(),
        }
    };
    table.rows("menus").iter().map(menu).collect()
}

/// A menu that a script has made, or what it has done to one of the module.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MadeMenu {
    text: String,
    picture: String,
    flags: i64,
    /// Runs when it opens, or -1.
    script: i64,
    value: i64,
    /// The options that the module gives it are gone.
    cleared: bool,
    options: Vec<MadeOption>,
}

impl Default for MadeMenu {
    fn default() -> Self {
        let (text, picture, options) = Default::default();
        Self { text, picture, flags: 0, script: -1, value: 0, cleared: false, options }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct MadeOption {
    text: String,
    condition: i64,
    consequence: i64,
    value: i64,
}

impl Machine {
    /// Runs a script by its number for a menu that was made. None is as good as one that does not fail.
    fn run_made(&mut self, script: i64, menu: i64, value: i64) -> bool {
        if script < 0 {
            return true;
        }
        let part = usize::try_from(script).ok().and_then(|script| self.program().script(script));
        part.is_some_and(|part| self.run(part, &[menu, value]))
    }

    fn run_part(&mut self, part: Option<Part>) -> bool {
        part.is_none_or(|part| self.run(part, &[]))
    }

    /// Opens a menu: its operations run, and then the condition of each option.
    pub(crate) fn open_menu(&mut self, number: i64) {
        let tables = self.tables.clone();
        let kind = usize::try_from(number).ok().and_then(|at| tables.menus.get(at));
        let made = self.state.campaign.shown.made.get(&number).cloned();
        if kind.is_none() && made.is_none() {
            return self.complain(say!("there is no menu {number}", "没有编号是 {number} 的菜单"));
        }
        let made = made.unwrap_or_default();
        let flags = kind.map_or(made.flags, |kind| kind.flags);
        let picture = match kind {
            Some(kind) => kind.picture.clone(),
            None => Some(made.picture.clone()).filter(|name| !name.is_empty()),
        };
        let color = u32::try_from(flags >> 32 & 0xffff_ffff).ok().filter(|color| *color != 0);
        // The first byte says how much of it there is, and it is always all.
        let color = color.map(|color| color & 0xff_ffff);
        let menu = Menu { number, flags: flags & 0xffff_ffff, color, picture, ..Menu::default() };
        self.state.campaign.shown.menu = Some(menu);
        match kind {
            Some(kind) => self.run_part(kind.opens),
            None => self.run_made(made.script, number, made.value),
        };
        // It may lead on at once. Then nobody sees its options.
        if self.leads_on() {
            return;
        }
        let text = self.fill(kind.map_or(&made.text, |kind| &kind.text));
        let mut choices = vec![];
        let own = kind.filter(|_| !made.cleared).map_or(&[][..], |kind| &kind.options);
        for (number, option) in own.iter().enumerate() {
            if self.run_part(option.condition) {
                let text = self.fill(&option.text);
                let door = if option.door == "." { String::new() } else { self.fill(&option.door) };
                choices.push(Choice { number, text, door });
            }
        }
        for (at, option) in made.options.iter().enumerate() {
            if self.run_made(option.condition, number, option.value) {
                let text = self.fill(&option.text);
                let number = own.len() + at;
                choices.push(Choice { number, text, door: String::new() });
            }
        }
        if let Some(menu) = &mut self.state.campaign.shown.menu {
            (menu.text, menu.choices) = (text, choices);
        }
    }

    /// Takes a choice of the open menu, by its place in [`Menu::choices`]. False if there is none.
    pub fn choose(&mut self, choice: usize) -> bool {
        let shown = &self.state.campaign.shown;
        let menu = shown.menu.as_ref().filter(|_| shown.talk.is_none());
        let Some((menu, choice)) =
            menu.and_then(|menu| Some((menu.number, menu.choices.get(choice)?.number)))
        else {
            return false;
        };
        let tables = self.tables.clone();
        let kind = usize::try_from(menu).ok().and_then(|at| tables.menus.get(at));
        let made = self.state.campaign.shown.made.get(&menu);
        let own = kind.filter(|_| made.is_none_or(|made| !made.cleared));
        let own = own.map_or(&[][..], |kind| &kind.options);
        if let Some(option) = own.get(choice) {
            self.run_part(option.consequence);
        } else if let Some(option) = made.and_then(|made| made.options.get(choice - own.len())) {
            self.run_made(option.consequence, menu, option.value);
        }
        self.settle();
        true
    }
}

fn made(m: &mut Machine, v: Given, at: usize) -> Option<&mut MadeMenu> {
    let number = m.get(v, at);
    let own = usize::try_from(number).is_ok_and(|number| number < m.tables.menus.len());
    if own {
        return Some(m.state.campaign.shown.made.entry(number).or_default());
    }
    if !m.state.campaign.shown.made.contains_key(&number) {
        m.wrong(say!("there is no menu {number}", "没有编号是 {number} 的菜单"));
    }
    m.state.campaign.shown.made.get_mut(&number)
}

fn line(m: &mut Machine, v: Given, at: usize) -> String {
    within(&m.text(v, at), MOST_TEXT).to_owned()
}

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    ("set_background_mesh", |m, v| {
        let mesh = m.get(v, 0);
        if let Some(menu) = &mut m.state.campaign.shown.menu {
            menu.background = Some(mesh);
        }
        true
    }),
    ("set_game_menu_tableau_mesh", |m, v| {
        let (material, value, place) = (m.get(v, 0), m.get(v, 1), m.position(v, 2));
        if let Some(menu) = &mut m.state.campaign.shown.menu {
            menu.tableau = Some(Tableau { material, value, place });
        }
        true
    }),
    // Conditions have taken its place, and it does nothing any more.
    ("disable_menu_option", |_, _| true),
    ("menu_create_new", |m, v| {
        let (text, picture) = (line(m, v, 1), m.short_text(v, 2));
        let (flags, script, value) = (m.get(v, 3), or(m, v, 4, -1), m.get(v, 5));
        let own = m.tables.menus.len() as i64;
        let made = &mut m.state.campaign.shown.made;
        let number = made.keys().next_back().map_or(own, |last| own.max(last + 1));
        if made.len() >= MOST_MADE {
            return m.stop_for(say!(
                "scripts have made more than {MOST_MADE} menus",
                "脚本建了超过 {MOST_MADE} 个菜单"
            ));
        }
        let menu = MadeMenu { text, picture, flags, script, value, ..MadeMenu::default() };
        made.insert(number, menu);
        m.put(v, 0, number);
        true
    }),
    ("menu_add_item", |m, v| {
        let (text, value) = (line(m, v, 1), m.get(v, 4));
        let (condition, consequence) = (or(m, v, 2, -1), or(m, v, 3, -1));
        let Some(menu) = made(m, v, 0) else { return true };
        if menu.options.len() >= MOST_OPTIONS {
            return m.stop_for(say!(
                "a menu has more than {MOST_OPTIONS} options",
                "一个菜单有超过 {MOST_OPTIONS} 个选项"
            ));
        }
        menu.options.push(MadeOption { text, condition, consequence, value });
        true
    }),
    ("menu_clear_items", |m, v| {
        if let Some(menu) = made(m, v, 0) {
            (menu.cleared, menu.options) = (true, vec![]);
        }
        true
    }),
    ("menu_clear_generated", |m, _| {
        let own = m.tables.menus.len() as i64;
        m.state.campaign.shown.made.retain(|number, _| *number < own);
        true
    }),
];
