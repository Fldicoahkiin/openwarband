//! Where scripts send the player. An operation such as `change_screen_trade` opens nothing by itself: it is put behind
//! the others that have been asked for, and the screen that is open looks at the last one. Each screen knows only some
//! of them. What it does with the others is its own way: a menu stops answering, a scene throws them away, and the map
//! keeps them.

use crate::{
    dealing::{Dealing, GoodsKind, PeopleKind, TEMP_TROOP},
    machine::{Does, Event, Given, Handed, Machine},
    talks::{Asked, START},
};
use openwarband_words::{Words, say};

/// A screen that looks at what has been asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Front {
    Menu,
    Talk,
    /// A presentation that lies over the map or a menu.
    Presentation,
    Map,
    Scene,
    /// The window of the party.
    People,
}

/// Something that has been asked for.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Redirect {
    operation: &'static str,
    values: Vec<i64>,
    /// A plugin or a tool has asked for it, and no script. It is carried out whatever is open.
    from_outside: bool,
}

/// More than this wait at a time only on the map, where nobody knows them. The oldest ones go.
const MOST_WAITING: usize = 64;

/// Which operations each screen knows, in the order of [`Front`].
#[rustfmt::skip]
const KNOWN: [(&str, [bool; 6]); 19] = {
    const Y: bool = true;
    const N: bool = false;
    [
        ("change_screen_return",              [Y, Y, N, N, N, N]),
        ("change_screen_loot",                [Y, Y, N, N, N, N]),
        ("change_screen_equip_other",         [Y, Y, Y, N, N, N]),
        ("change_screen_trade",               [Y, Y, Y, N, N, N]),
        ("change_screen_exchange_members",    [Y, Y, N, N, N, N]),
        ("change_screen_give_members",        [Y, Y, N, N, N, N]),
        ("change_screen_exchange_with_party", [Y, N, N, N, N, N]),
        ("change_screen_trade_prisoners",     [N, Y, N, N, N, N]),
        ("change_screen_buy_mercenaries",     [N, Y, N, N, N, N]),
        ("change_screen_view_character",      [N, Y, Y, N, N, N]),
        ("change_screen_training",            [N, Y, Y, N, N, N]),
        ("change_screen_mission",             [Y, N, Y, N, N, N]),
        ("change_screen_map_conversation",    [Y, N, Y, N, N, N]),
        ("start_presentation",                [Y, N, Y, Y, Y, Y]),
        ("change_screen_notes",               [Y, Y, Y, Y, N, N]),
        ("jump_to_menu",                      [Y, N, Y, Y, N, N]),
        ("change_screen_map",                 [Y, N, N, N, Y, N]),
        ("change_screen_controls",            [N, N, Y, N, Y, N]),
        ("change_screen_options",             [N, N, Y, N, Y, N]),
    ]
};

/// Those for which whoever shows the game has the window.
pub(crate) const TOLD: [&str; 5] = [
    "change_screen_view_character",
    "change_screen_training",
    "change_screen_notes",
    "change_screen_controls",
    "change_screen_options",
];

impl Redirect {
    fn is_known_to(&self, front: Front) -> bool {
        let known = KNOWN.iter().find(|(name, _)| *name == self.operation);
        self.from_outside || known.is_some_and(|(_, fronts)| fronts[front as usize])
    }

    fn value(&self, at: usize) -> Option<i64> {
        self.values.get(at).copied()
    }
}

impl Machine {
    /// The screen that looks at what has been asked for now. None while something else lies over all of them.
    pub(crate) fn front(&self) -> Option<Front> {
        let shown = &self.state.campaign.shown;
        let has_presentation = self.has_full_screen();
        Some(match &self.dealing {
            Some(Dealing::People(_)) => Front::People,
            Some(Dealing::Goods(_)) => return None,
            None if self.holds => return None,
            None if shown.talk.is_some() => Front::Talk,
            None if self.mission.is_some() => Front::Scene,
            // One that is still to open has not run yet.
            None if has_presentation && !self.screens.has_open_presentation() => return None,
            None if has_presentation => Front::Presentation,
            None if shown.menu.is_some() => Front::Menu,
            None => Front::Map,
        })
    }

    /// Whether the last thing that was asked for is something that this screen carries out.
    pub(crate) fn redirects(&self, front: Front) -> bool {
        self.redirects.last().is_some_and(|last| last.is_known_to(front))
    }

    /// Whether nothing lies over the menu that is open, and the same for a talk.
    pub fn is_menu_seen(&self) -> bool {
        self.front() == Some(Front::Menu)
    }

    pub fn is_talk_seen(&self) -> bool {
        self.front() == Some(Front::Talk)
    }

    /// Whether the open menu does not answer any more, see [`Self::is_menu_seen`]. A window of the player or a saved
    /// game leads out of it.
    pub fn is_menu_stuck(&self) -> bool {
        self.is_menu_seen() && !self.has_menu_in_front()
    }

    /// Whether the player can choose in the menu: nothing lies over it, and no script has asked for something that no
    /// menu knows. Then it does not answer any more until it is made anew.
    pub(crate) fn has_menu_in_front(&self) -> bool {
        self.front() == Some(Front::Menu) && self.redirects.is_empty()
    }

    /// Carries out what the open screen finds last among the things that were asked for. False if there is nothing
    /// for it.
    pub(crate) fn redirect(&mut self) -> bool {
        let Some(front) = self.front() else { return false };
        if matches!(front, Front::Scene | Front::People) {
            while self.redirects.last().is_some_and(|last| !last.is_known_to(front)) {
                self.redirects.pop();
            }
        }
        if !self.redirects(front) {
            return false;
        }
        let Some(asked) = self.redirects.pop() else { return false };
        // The map and presentations keep the others for later.
        if matches!(front, Front::Menu | Front::Talk) {
            self.redirects.clear();
        }
        if let Err(why) = self.open_for(&asked, front) {
            self.complain(why);
        }
        true
    }

    fn open_for(&mut self, asked: &Redirect, front: Front) -> Result<(), Words> {
        let shown = &self.state.campaign.shown;
        let partner = shown.talk.as_ref().map(|talk| talk.with.troop);
        let (met, mercenaries) = (shown.met.party, shown.mercenaries_from);
        // Without a troop, it is about whoever the player talks to.
        let about = asked.value(0).or(partner).unwrap_or(TEMP_TROOP);
        match asked.operation {
            "change_screen_return" => match &mut self.mission {
                Some(mission) => mission.ends = Some(mission.time),
                None if front == Front::Talk => self.end_talk(),
                None => self.jump(None),
            },
            "change_screen_map" => {
                if let Some(mission) = &mut self.mission {
                    mission.ends = Some(mission.time);
                }
                self.jump(None);
            }
            // It opens once the scene is over.
            "jump_to_menu" if front == Front::Scene => {}
            "jump_to_menu" => {
                self.screens.close_presentations();
                self.open_anew();
            }
            "change_screen_mission" => {
                self.screens.close_presentations();
                self.state.campaign.shown.ask_mission();
            }
            "change_screen_map_conversation" => {
                self.screens.close_presentations();
                let (troop, dna) = (about, asked.value(1).unwrap_or(0));
                let asked = Asked { troop, dna, state: START, on_map: true };
                self.state.campaign.shown.ask_talk(asked);
            }
            "start_presentation" => self.screens.ask(asked.value(0).unwrap_or(0))?,
            "change_screen_loot" => {
                self.open_goods(GoodsKind::Loot, asked.value(0).unwrap_or(TEMP_TROOP))?;
            }
            "change_screen_trade" => {
                if front == Front::Talk {
                    self.undress(about);
                }
                self.open_goods(GoodsKind::Trade, about)?;
            }
            "change_screen_equip_other" => self.open_goods(GoodsKind::Companion, about)?,
            "change_screen_exchange_members" => {
                let kind = match asked.value(0).unwrap_or(0) {
                    0 => PeopleKind::Exchange,
                    _ => PeopleKind::ExchangeLeaders,
                };
                self.open_people(kind, asked.value(1).unwrap_or(met))?;
            }
            "change_screen_give_members" => {
                self.open_people(PeopleKind::Give, asked.value(0).unwrap_or(met))?;
            }
            "change_screen_exchange_with_party" => {
                self.open_people(PeopleKind::ExchangeWithParty, asked.value(0).unwrap_or(0))?;
            }
            "change_screen_trade_prisoners" => self.open_people(PeopleKind::SellPrisoners, 0)?,
            "change_screen_buy_mercenaries" => self.open_people(PeopleKind::Hire, mercenaries)?,
            // Whoever shows the game has these windows.
            operation => {
                debug_assert!(TOLD.contains(&operation), "{operation}");
                let values = asked.values.iter().copied().map(Handed::Number).collect();
                if !self.tell(Event::Asked { operation, values }, 0) {
                    return Err(self.take_reason());
                }
            }
        }
        Ok(())
    }

    /// Another campaign is played from here on, and nothing of the one before is open.
    pub(crate) fn forget_windows(&mut self) {
        self.redirects.clear();
        self.dealing = None;
    }

    /// Puts something behind all that has been asked for.
    pub(crate) fn ask_to_open(&mut self, operation: &'static str, given: Given) -> bool {
        let values = (0..given.count).map(|at| self.get(given, at)).collect();
        if self.redirects.len() >= MOST_WAITING {
            self.redirects.remove(0);
        }
        self.redirects.push(Redirect { operation, values, from_outside: self.is_called });
        true
    }

    /// The chest that belongs to an entry point of the present scene opens. Without one, it is the window for what the
    /// player throws away.
    pub fn open_chest(&mut self, entry: i64) -> Result<(), Words> {
        if self.mission.is_none() {
            return Err(say!("there is no scene", "现在没有场景"));
        }
        match self.chest_of(entry) {
            Some(troop) => self.open_goods(GoodsKind::Chest, troop),
            None => self.open_goods(GoodsKind::Own, 0),
        }
    }

    /// The troop that keeps what lies in the chest of an entry point of the present scene.
    pub fn chest_of(&self, entry: i64) -> Option<i64> {
        let scene = usize::try_from(self.mission.as_ref()?.scene).ok()?;
        self.data().chests.get(scene)?.get(usize::try_from(entry).ok()?).copied()
    }
}

/// The operations of [`KNOWN`]. Each of them only says its name.
macro_rules! asks {
    ($($name:literal)*) => { &[$(($name, |m, v| m.ask_to_open($name, v)),)*] };
}

pub(crate) const OPERATIONS: &[(&str, Does)] = asks! {
    "change_screen_return"
    "change_screen_loot"
    "change_screen_equip_other"
    "change_screen_trade"
    "change_screen_exchange_members"
    "change_screen_give_members"
    "change_screen_exchange_with_party"
    "change_screen_trade_prisoners"
    "change_screen_buy_mercenaries"
    "change_screen_view_character"
    "change_screen_training"
    "change_screen_mission"
    "change_screen_map_conversation"
    "start_presentation"
    "change_screen_notes"
    "change_screen_map"
    "change_screen_controls"
    "change_screen_options"
};

#[cfg(test)]
mod tests {
    use super::*;

    /// As the table of the original has it, one row for each operation.
    #[test]
    fn every_operation_that_opens_something_is_known_somewhere() {
        for (name, fronts) in KNOWN {
            assert!(fronts.contains(&true), "{name}");
        }
        for (name, _) in OPERATIONS {
            assert!(KNOWN.iter().any(|(known, _)| known == name), "{name}");
        }
    }
}
