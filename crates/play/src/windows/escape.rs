//! What the player opens with Escape, and the window where he saves his game.

use super::{Then, Window, data, flag, number, text};
use crate::{Module, SavedGame};
use openwarband_screens::{Data, Datum, Press};

/// Places for saved games that are always shown, and how many are in a row.
const PLACES: usize = 9;
const ROW: usize = 3;

/// Behind the names of presses that cannot be used now, so that nobody takes them.
const OFF: &str = "_";

#[derive(Debug)]
pub(super) struct Escape;

/// Why the present game cannot be saved, or nothing.
fn unsaved(module: &Module) -> bool {
    module.saves.is_none() || !module.is_campaign()
}

impl Escape {
    pub fn data(module: &Module) -> Data {
        data([("off", text(if unsaved(module) { OFF } else { "" }))])
    }

    pub fn press(module: &mut Module, press: &Press) -> Option<Then> {
        match press.name.as_str() {
            "done" | "close" => Some(Then::Closes),
            "options" => {
                module.open_window(Window::Options, false);
                Some(Then::Stays)
            }
            // What has no place yet gets one.
            "save" | "save_and_leave" | "save_as" if !unsaved(module) => {
                let leaves = press.name == "save_and_leave";
                match module.slot.clone().filter(|_| press.name != "save_as") {
                    Some(slot) => {
                        let title = module.title_of(&slot);
                        if module.keep_game(&slot, &title) && leaves {
                            module.leave_campaign();
                        }
                    }
                    None => module.open_window(Window::Save(Save::new(module, leaves)), false),
                }
                Some(Then::Stays)
            }
            "leave" => {
                module.leave_campaign();
                Some(Then::Closes)
            }
            _ => None,
        }
    }
}

#[derive(Debug)]
pub(super) struct Save {
    saved: Vec<SavedGame>,
    /// The player leaves the game behind that.
    leaves: bool,
    trouble: String,
}

impl Save {
    pub fn new(module: &Module, leaves: bool) -> Self {
        Self { saved: module.saved_games(), leaves, trouble: String::new() }
    }

    /// The names of all places. Those without a game stand behind the others.
    fn places(&self) -> Vec<String> {
        let mut places: Vec<_> = self.saved.iter().map(|own| own.slot.clone()).collect();
        // One row is always free.
        let wanted = (places.len() + 1).next_multiple_of(ROW).max(PLACES);
        let free = (1..).map(|number| format!("save {number}"));
        let used = places.clone();
        let free = free.filter(|name| !used.contains(name));
        places.extend(free.take(wanted - used.len()));
        places
    }

    fn state(module: &Module, name: &str) -> String {
        let machine = &module.machine;
        match machine.screens.state(&machine.pages, "save_game", name) {
            Some(Datum::Text(text)) => text.clone(),
            _ => String::new(),
        }
    }

    pub fn data(&self, module: &Module) -> Data {
        let chosen = Self::state(module, "chosen");
        let line = |slot: &String| {
            let mut line = data([("slot", text(slot.clone()))]);
            match self.saved.iter().find(|own| own.slot == *slot) {
                Some(own) => {
                    line.extend(own.told());
                    line.extend(data([("used", flag(true))]));
                }
                None => line.extend(data([("used", flag(false))])),
            }
            line
        };
        let saves = self.places().iter().map(line).collect();
        let used = self.saved.iter().find(|own| own.slot == chosen);
        let player = module.machine.state.campaign.player_troop as usize;
        let name = module.machine.state.campaign.troops.get(player).map(|own| own.name.clone());
        let name = used.map(|own| own.title.clone()).or(name).unwrap_or_default();
        let mut all = data([
            ("saves", Datum::Lines(saves)),
            ("trouble", text(self.trouble.clone())),
            ("off", text(if chosen.is_empty() { OFF } else { "" })),
            ("undeletable", text(if used.is_none() { OFF } else { "" })),
        ]);
        // What the player writes for one place does not appear at another.
        all.insert(format!("name {chosen}"), text(name.trim()));
        all
    }

    pub fn press(&mut self, module: &mut Module, press: &Press) -> Option<Then> {
        let chosen = Self::state(module, "chosen");
        let asks = |module: &mut Module, asks: &str| {
            let machine = &mut *module.machine;
            machine.screens.turn(&machine.pages, "save_game", data([("asks", text(asks))]));
        };
        match press.name.as_str() {
            "name_save" => asks(module, "name"),
            "keep_save" => {
                let shown = self.data(module);
                let key = format!("name {chosen}");
                let written =
                    match module.machine.screens.state(&module.machine.pages, "save_game", &key) {
                        Some(Datum::Text(written)) => Some(written.clone()),
                        _ => None,
                    };
                let title = written.or_else(|| match shown.get(&key) {
                    Some(Datum::Text(name)) => Some(name.clone()),
                    _ => None,
                });
                asks(module, "");
                if module.keep_game(&chosen, title.unwrap_or_default().trim()) {
                    if self.leaves {
                        module.leave_campaign();
                    }
                    return Some(Then::Closes);
                }
                self.trouble = module.said.pop().unwrap_or_default();
            }
            "drop_save" => {
                self.trouble = module
                    .delete_game(&chosen)
                    .err()
                    .map(|why| why.to_string())
                    .unwrap_or_default();
                self.saved = module.saved_games();
            }
            // First the question is answered.
            "close" if Self::state(module, "asks") == "name" => asks(module, ""),
            "done" | "close" => return Some(Then::Closes),
            _ => return None,
        }
        Some(Then::Stays)
    }
}

impl SavedGame {
    /// What a list of saved games is given about this one.
    pub(crate) fn told(&self) -> Data {
        let hours = self.hours.max(0.0);
        let minutes = (hours.fract() * 60.0) as u32;
        data([
            ("slot", text(self.slot.clone())),
            ("title", text(self.title.clone())),
            ("day", number((hours / 24.0).floor() as i64 + 1)),
            ("time", text(format!("{}:{minutes:02}", hours as u64 % 24))),
        ])
    }
}
