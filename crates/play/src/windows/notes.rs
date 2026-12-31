//! The window of the notes: the log, what has been said, quests, and what the player knows about people and places.

use super::{Then, data, flag, number, text};
use crate::Module;
use openwarband_screens::{Data, Datum, Press};
use openwarband_script::{About, Handed};

const NAME: &str = "notes";

/// Paragraphs that a note can have.
const PARAGRAPHS: i64 = 16;
/// Lines of the page with recent messages.
const RECENT: usize = 60;
/// Pages that the player can go back to.
const MOST_VISITED: usize = 100;

/// The colour of what can be pressed, and of what is chosen.
const LINK: i64 = 0x0000ff;
const CHOSEN: i64 = 0x000000;

/// The pages by their names in the state of the window, what they are about, and their headings.
const PAGES: [(&str, About, &str, &str); 5] = [
    ("quests", About::Quest, "ui_quests", "Notes"),
    ("concepts", About::Info, "ui_info_pages", "Game Concepts"),
    ("people", About::Troop, "ui_troops2", "Characters"),
    ("places", About::Party, "ui_locations", "Locations"),
    ("factions", About::Faction, "ui_factions", "Factions"),
];

/// A page and what is chosen there, by its number.
type Place = (String, String);

#[derive(Debug, Default)]
pub(super) struct Notes {
    visited: Vec<Place>,
    /// Which of them is seen.
    at: usize,
}

fn state(module: &Module, name: &str) -> String {
    let machine = &module.machine;
    match machine.screens.state(&machine.pages, NAME, name) {
        Some(Datum::Text(text)) => text.clone(),
        _ => String::new(),
    }
}

/// Turns the window to a page.
fn turn(module: &mut Module, (page, chosen): &Place) {
    let machine = &mut *module.machine;
    let place = data([("page", text(page.clone())), ("chosen", text(chosen.clone()))]);
    machine.screens.turn(&machine.pages, NAME, place);
}

/// What the player can read about, by number and name.
fn known(module: &Module, about: About) -> Vec<(usize, String)> {
    let campaign = &module.machine.state.campaign;
    let known: Vec<_> = match about {
        About::Troop => {
            let troops = campaign.troops.iter().enumerate();
            troops.filter(|(_, own)| own.known).map(|(at, own)| (at, own.name.clone())).collect()
        }
        About::Party => {
            let parties = campaign.parties.iter().enumerate();
            parties.filter(|(_, own)| own.known).map(|(at, own)| (at, own.name.clone())).collect()
        }
        About::Faction => {
            let factions = campaign.factions.iter().enumerate();
            factions.filter(|(_, own)| own.known).map(|(at, own)| (at, own.name.clone())).collect()
        }
        About::Quest => {
            let quests = campaign.quests.iter().enumerate();
            let known = quests.filter(|(_, own)| own.active || own.known);
            return known.map(|(at, own)| (at, own.title.clone())).collect();
        }
        About::Info => {
            let pages = module.machine.data().pages.iter().cloned();
            return pages.enumerate().filter(|(_, title)| !title.is_empty()).collect();
        }
    };
    let mut known = known;
    known.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
    known
}

impl Notes {
    /// Opens it at what a script says: 1 for troops, 2 for factions, 3 for parties, 4 for quests and 5 for the pages
    /// about other things, and a number.
    pub fn at(module: &mut Module, values: &[Handed]) -> Self {
        let number = |at: usize| match values.get(at) {
            Some(Handed::Number(number)) => *number,
            _ => 0,
        };
        let page = match number(0) {
            1 => "people",
            2 => "factions",
            3 => "places",
            5 => "concepts",
            _ => "quests",
        };
        let place = (page.to_owned(), number(1).to_string());
        turn(module, &place);
        Self { visited: vec![place], at: 0 }
    }

    /// Remembers where the player has come to.
    fn visit(&mut self, place: Place) {
        if self.visited.get(self.at) == Some(&place) {
            return;
        }
        self.visited.truncate(self.at + 1);
        self.visited.push(place);
        if self.visited.len() > MOST_VISITED {
            self.visited.remove(0);
        }
        self.at = self.visited.len() - 1;
    }

    pub fn data(&mut self, module: &mut Module) -> Data {
        let mut place = (state(module, "page"), state(module, "chosen"));
        if place.0.is_empty() {
            place.0 = "quests".to_owned();
        }
        let log = &module.machine.state.campaign.log;
        let line = |own: &openwarband_script::Line| {
            let colour = own.color.map_or(0, i64::from);
            data([("text", text(own.text.clone())), ("colour", number(colour))])
        };
        let lines = match &*place.0 {
            "log" => log.iter().map(line).collect(),
            "messages" => {
                let said = module.recent.iter().rev().take(RECENT).rev();
                let line = |own: &crate::module::Said| {
                    let colour = own.color.map_or(0, i64::from);
                    data([("text", text(own.text.clone())), ("colour", number(colour))])
                };
                said.map(line).collect()
            }
            _ => vec![],
        };
        let page = PAGES.iter().find(|(name, ..)| *name == place.0);
        let mut all = data([
            ("is_log", flag(page.is_none())),
            ("lines", Datum::Lines(lines)),
            ("high", number(0)),
        ]);
        let Some((_, about, heading, usual)) = page else { return all };
        self.visit(place.clone());
        let known = known(module, *about);
        let keys = known.iter().map(|(at, name)| {
            let is_chosen = place.1 == at.to_string();
            data([
                ("key", text(at.to_string())),
                ("text", text(name.clone())),
                ("colour", number(if is_chosen { CHOSEN } else { LINK })),
            ])
        });
        all.extend(data([
            ("heading", text(module.word(heading, usual))),
            ("keys", Datum::Lines(keys.collect())),
            ("no_back", text(if self.at == 0 { "_" } else { "" })),
            ("no_forward", text(if self.at + 1 >= self.visited.len() { "_" } else { "" })),
        ]));
        let chosen = place.1.parse::<usize>().ok();
        let Some((at, name)) = known.iter().find(|(at, _)| Some(*at) == chosen) else {
            let asks =
                module.word("ui_click_button_to_view_note", "Click on a link to view the notes");
            all.extend(data([("text", text(asks))]));
            return all;
        };
        let which = *at as i64;
        let notes = (0..PARAGRAPHS).filter_map(|number| module.machine.note(*about, which, number));
        let mut said: Vec<String> = notes.collect();
        if *about == About::Quest {
            said.insert(0, module.machine.state.campaign.quests[*at].text.clone());
        }
        all.extend(data([("title", text(name.clone())), ("text", text(said.join("^")))]));
        let picture = module.machine.state.campaign.notes.picture(*about, which);
        if let Some((tableau, size)) =
            picture.zip(picture.and_then(|own| module.machine.size_of(own)))
        {
            let [wide, high] = size.map(|edge| Datum::Number(edge.into()));
            let own = [("tableau", number(tableau)), ("value", number(which))];
            all.extend(data(own));
            all.extend(data([("wide", wide), ("high", high)]));
        }
        all
    }

    pub fn press(&mut self, module: &mut Module, press: &Press) -> Option<Then> {
        let to = match press.name.as_str() {
            "note_before" => self.at.checked_sub(1)?,
            "note_after" => self.at + 1,
            // The page has turned by itself.
            "turn_page" => return Some(Then::Stays),
            "done" | "close" => return Some(Then::Closes),
            _ => return None,
        };
        if let Some(place) = self.visited.get(to) {
            self.at = to;
            turn(module, place);
        }
        Some(Then::Stays)
    }
}
