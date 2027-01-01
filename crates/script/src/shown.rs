//! What the player has in front of him: a menu, a talk, or a party that he has met. Scripts only ask for these.
//! They come once the present script is through.

use crate::{
    machine::{Does, Given, Machine},
    menus::{MadeMenu, Menu, MenuKind},
    redirects::Front,
    state::Kind,
    tableaus::TableauKind,
    talks::{Asked, LineKind, Talk},
    triggers::Place,
};
use openwarband_words::{Words, say};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Menus, talks and encounters that may lead straight to each other.
const MOST_IN_A_ROW: usize = 256;

/// Bytes that all choices of a menu, or all answers in a talk, have together.
pub(crate) const MOST_CHOICES: usize = 1 << 22;

pub(crate) fn too_many() -> Words {
    say!(
        "there are more choices than the player could ever read, and the last ones are left out",
        "选项多得玩家看不完，后面的没有列出"
    )
}

/// `ti_on_party_encounter` in `header_triggers.py`.
const ENCOUNTER: i64 = -6;

/// Menus that the engine opens itself, by their places in the table.
const FIRST_MENU: i64 = 0;
const MENU_BEHIND_CHARACTER: i64 = 1;

/// How far the player has come in making a character.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Making {
    /// The campaign goes on, or has not begun yet.
    #[default]
    Done,
    /// The first menus ask who the player was.
    Menus,
    /// Whoever shows the game lets the player choose a name, a face and skills, and then calls
    /// [`Machine::character_is_made`].
    Character,
}

/// So many campaigns have another [`crate::Campaign::seed`].
const SEEDS: i64 = 1 << 15;

/// Parties that the player has met on the map.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Met {
    /// -1 if there is none.
    pub party: i64,
    /// Whoever that one fights with, or -1.
    pub other: i64,
    /// The party has come after the player.
    pub attacks: bool,
    /// 0 if the player fights those who defend themselves, and 1 for those who attack.
    pub enemy: i64,
}

impl Default for Met {
    fn default() -> Self {
        Self { party: -1, other: -1, attacks: false, enemy: 0 }
    }
}

/// What opens as soon as the present script is through.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Coming {
    /// Another menu, or none at all.
    menu: Option<Option<i64>>,
    talk: Option<Asked>,
    /// The number of a party to meet, and whether it attacks.
    party: Option<(i64, bool)>,
    mission: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shown {
    pub menu: Option<Menu>,
    /// It lies over the menu.
    pub talk: Option<Talk>,
    pub met: Met,
    pub making: Making,
    pub(crate) coming: Coming,
    /// The menu that a script has named with `jump_to_menu`. It opens as soon as menus are looked at again, also behind
    /// a window or a battle that the same script has asked for later.
    pub(crate) next_menu: Option<i64>,
    /// A script has said that the encounter is over, so no menu comes behind the window that is open.
    pub(crate) leaves: bool,
    /// The presentation that runs with the present menu, and not instead of it.
    #[serde(skip)]
    pub(crate) beside_menu: Option<i64>,
    /// Menus that scripts have made, and what they have added to those of the module. They last until the module is
    /// closed, whatever campaign is played, and are in no saved game.
    #[serde(skip)]
    pub(crate) made: BTreeMap<i64, MadeMenu>,
    /// What they take of the memory.
    #[serde(skip)]
    pub(crate) made_bytes: usize,
    /// The player has put a battle together, and there is no campaign around it.
    pub(crate) is_custom: bool,
    /// Losses in the present mission are real ones.
    pub battle_counts: bool,
    /// The party in which soldiers are for hire.
    pub mercenaries_from: i64,
}

/// Menus and lines of talks as the module has them.
#[derive(Default)]
pub(crate) struct Tables {
    pub menus: Vec<MenuKind>,
    pub lines: Vec<LineKind>,
    pub tableaus: Vec<TableauKind>,
}

impl Machine {
    /// Begins a new campaign: with the script `game_start`, and then the first menu, if the module has them.
    pub fn begin(&mut self) {
        // Another engine that has kept a record has done this in its own way.
        if self.answers.is_none() {
            self.prepare_troops();
        }
        self.state.campaign.shown.is_custom = false;
        self.state.campaign.seed = self.state.random_between(0, SEEDS);
        self.state.draw_looks();
        if let Some(script) = self.program().named("game_start") {
            self.run(script, &[]);
        }
        if !self.tables.menus.is_empty() {
            self.state.campaign.shown.making = Making::Menus;
            self.jump(Some(FIRST_MENU));
        }
        self.settle();
    }

    /// Makes ready for a battle that the player puts together: everybody puts on what he has, and the script
    /// `game_quick_start` runs if the module has it.
    pub fn quick_start(&mut self) {
        if self.answers.is_none() {
            self.prepare_troops();
        }
        self.state.campaign.shown.is_custom = true;
        self.state.campaign.seed = self.state.random_between(0, SEEDS);
        if let Some(script) = self.program().named("game_quick_start") {
            self.run(script, &[]);
        }
    }

    /// The player has made a character, so the campaign begins. He puts on the best that he has got so far.
    pub fn character_is_made(&mut self) {
        self.state.campaign.shown.making = Making::Done;
        self.equip(self.state.campaign.player_troop);
        self.tell_module("game_reset_player_party_name", &[]);
        if self.tables.menus.len() > 1 {
            self.jump(Some(MENU_BEHIND_CHARACTER));
        }
        self.settle();
    }

    /// Whether the player has to decide something before time goes on.
    pub fn waits_for_player(&self) -> bool {
        let shown = &self.state.campaign.shown;
        self.holds
            || self.dealing.is_some()
            || shown.menu.is_some()
            || shown.talk.is_some()
            || shown.coming.mission
            || shown.making != Making::Done
    }

    /// Whether a script has sent the player into a scene, see [`crate::Next`]. Whoever runs scenes calls
    /// [`Self::back`] when it is over.
    pub fn take_mission(&mut self) -> bool {
        std::mem::take(&mut self.state.campaign.shown.coming.mission)
    }

    /// A scene, or a screen that lay over the menu, is over. The menu that was asked for meanwhile opens, or
    /// the present one opens anew. A talk goes on.
    pub fn back(&mut self) {
        let talk = self.state.campaign.shown.talk.as_mut();
        if talk.is_some_and(|talk| std::mem::take(&mut talk.waits)) {
            self.proceed();
        }
        // A scene that was broken off did not come to its end.
        if self.mission.is_none() {
            self.give_back();
        }
        self.open_anew();
        self.settle();
    }

    /// Asks for the menu that a script has named last, or for the present one once more.
    pub(crate) fn open_anew(&mut self) {
        let shown = &mut self.state.campaign.shown;
        if shown.coming.menu.is_none() {
            let present = shown.menu.as_ref().map(|menu| menu.number);
            shown.coming.menu = shown.next_menu.take().or(present).map(Some);
        }
    }

    /// Whether a menu opens behind the window that closes now.
    pub(crate) fn has_menu_to_come(&self) -> bool {
        let shown = &self.state.campaign.shown;
        match shown.coming.menu {
            Some(menu) => menu.is_some(),
            None => shown.next_menu.is_some() || shown.menu.is_some() && !shown.leaves,
        }
    }

    /// Asks for another menu, or for none.
    pub(crate) fn jump(&mut self, menu: Option<i64>) {
        let shown = &mut self.state.campaign.shown;
        (shown.coming.menu, shown.next_menu) = (Some(menu), None);
    }

    /// Whether a script has asked for something that takes the place of the present menu.
    pub(crate) fn leads_on(&self) -> bool {
        self.state.campaign.shown.coming != Coming::default() || self.redirects(Front::Menu)
    }

    /// Whether a presentation has taken the place of the map or of the menu, or is about to. One that runs beside the
    /// menu has not.
    pub(crate) fn has_full_screen(&self) -> bool {
        self.mission.is_none()
            && self.screens.presents_beside(self.state.campaign.shown.beside_menu)
    }

    /// Closes the presentation that runs beside the menu.
    fn end_beside_menu(&mut self) {
        if let Some(beside) = self.state.campaign.shown.beside_menu.take() {
            self.screens.close(beside);
        }
    }

    /// Does what scripts have asked for.
    pub fn settle(&mut self) {
        for _ in 0..MOST_IN_A_ROW {
            let shown = &mut self.state.campaign.shown;
            if shown.coming.mission {
                return;
            }
            if let Some(asked) = shown.coming.talk.take() {
                self.talk(asked);
                continue;
            }
            if self.redirect() {
                continue;
            }
            let shown = &mut self.state.campaign.shown;
            if shown.talk.is_some() || self.dealing.is_some() {
                // Everything else has time until that is over.
                return;
            } else if let Some((party, attacks)) = shown.coming.party.take() {
                let other = self.opponent(party);
                let shown = &mut self.state.campaign.shown;
                shown.met = Met { party, other, attacks, ..Met::default() };
                self.weigh_sides();
                self.event(Place::Map, ENCOUNTER, &[]);
                if let Some(script) = self.program().named("game_event_party_encounter") {
                    self.run(script, &[party, other]);
                }
            } else if self.has_full_screen() {
                // A menu opens behind it, and not below.
                return;
            } else if let Some(menu) = self.state.campaign.shown.coming.menu.take() {
                self.end_beside_menu();
                let shown = &mut self.state.campaign.shown;
                shown.menu = None;
                match menu {
                    Some(menu) => self.open_menu(menu),
                    None if shown.making == Making::Menus => {
                        shown.making = Making::Character;
                        self.give_first_points();
                        return;
                    }
                    None => {}
                }
            } else {
                return;
            }
        }
        self.state.campaign.shown.coming = Coming::default();
        self.redirects.clear();
        self.complain(say!(
            "menus and talks lead to each other without an end",
            "菜单和对话一直互相跳转，停不下来"
        ));
    }
}

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    // The menu is known from here on, whatever becomes of the request.
    ("jump_to_menu", |m, v| {
        m.state.campaign.shown.next_menu = Some(m.get(v, 0));
        m.ask_to_open("jump_to_menu", v)
    }),
    ("start_encounter", |m, v| {
        if m.has(Kind::Party, v, 0) {
            m.bring_together(m.get(v, 1), m.get(v, 0));
        }
        true
    }),
    ("leave_encounter", |m, _| {
        m.weigh_sides();
        let shown = &mut m.state.campaign.shown;
        (shown.met, shown.leaves) = (Met::default(), true);
        true
    }),
    ("set_encountered_party", |m, v| {
        m.state.campaign.shown.met.party = m.get(v, 0);
        true
    }),
    ("store_encountered_party", |m, v| {
        m.put(v, 0, m.state.campaign.shown.met.party);
        true
    }),
    ("store_encountered_party2", |m, v| {
        m.put(v, 0, m.state.campaign.shown.met.other);
        true
    }),
    ("encountered_party_is_attacker", |m, _| m.state.campaign.shown.met.attacks),
    ("entering_town", |m, v| m.enters(m.get(v, 0))),
    ("select_enemy", |m, v| {
        m.state.campaign.shown.met.enemy = m.get(v, 0);
        m.weigh_sides();
        true
    }),
    ("set_passage_menu", |m, v| {
        m.state.campaign.next.passages = Some(m.get(v, 0));
        true
    }),
    ("set_party_battle_mode", |m, _| {
        m.state.campaign.shown.battle_counts = true;
        true
    }),
    ("finish_party_battle_mode", |m, _| {
        m.state.campaign.shown.battle_counts = false;
        true
    }),
    ("set_mercenary_source_party", |m, v| {
        m.state.campaign.shown.mercenaries_from = m.get(v, 0);
        true
    }),
];

impl Shown {
    pub(crate) fn encounter(&mut self, party: i64, attacks: bool) {
        self.coming.party = Some((party, attacks));
    }

    /// Sends the player into the mission that is next.
    pub(crate) fn ask_mission(&mut self) {
        self.coming.mission = true;
    }

    pub(crate) fn ask_talk(&mut self, asked: Asked) {
        self.coming.talk = Some(asked);
    }
}

/// The value of an operation that may be left out.
pub(crate) fn or(m: &Machine, v: Given, at: usize, otherwise: i64) -> i64 {
    if at < v.count { m.get(v, at) } else { otherwise }
}
