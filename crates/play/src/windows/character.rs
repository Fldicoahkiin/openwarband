//! The window of the character: of the player, or of somebody who goes with him.

use super::{Then, data, flag, number, text};
use crate::Module;
use openwarband_screens::{Data, Datum, Press};
use openwarband_script::{Ability, Troop};

/// `sf_inactive` in `header_skills.py`.
const INACTIVE_SKILL: i64 = 0x100;
const BASE_ATTRIBUTE: i64 = 0xf;

/// Strength, agility, intelligence and charisma, by their names in the language files.
const ATTRIBUTES: [(&str, &str, &str); 4] = [
    ("ui_str", "STR", "ui_explanation_strength"),
    ("ui_agi", "AGI", "ui_explanation_agility"),
    ("ui_int", "INT", "ui_explanation_intelligence"),
    ("ui_cha", "CHA", "ui_explanation_charisma"),
];

const PROFICIENCIES: [(&str, &str, &str); 7] = [
    ("ui_one_handed_weapons", "One Handed Weapons", "ui_explanation_one_handed_weapon"),
    ("ui_two_handed_weapons", "Two Handed Weapons", "ui_explanation_two_handed_weapon"),
    ("ui_polearms", "Polearms", "ui_explanation_polearm"),
    ("ui_archery", "Archery", "ui_explanation_archery"),
    ("ui_crossbows", "Crossbows", "ui_explanation_crossbow"),
    ("ui_throwing", "Throwing", "ui_explanation_throwing"),
    ("ui_firearms", "Firearms", "ui_explanation_firearms"),
];
const FIREARMS: usize = 6;

#[derive(Debug)]
pub(super) struct Character {
    troop: i64,
    /// As it was when the window was opened.
    before: Troop,
    /// The player makes his character, and the campaign begins behind that.
    making: bool,
    /// The skills in the order in which they are shown.
    skills: Vec<usize>,
}

/// The heroes that go with the player, and he himself.
fn heroes(module: &Module) -> Vec<i64> {
    let campaign = &module.machine.state.campaign;
    let party = usize::try_from(campaign.main_party).ok().and_then(|at| campaign.parties.get(at));
    let members = party.into_iter().flat_map(|party| &party.members).map(|stack| stack.troop);
    let is_hero = |troop: &i64| troop_of(module, *troop).is_some_and(Troop::is_hero);
    let mut heroes = vec![campaign.player_troop];
    heroes.extend(members.filter(|troop| *troop != campaign.player_troop && is_hero(troop)));
    heroes
}

fn troop_of(module: &Module, troop: i64) -> Option<&Troop> {
    module.machine.state.campaign.troops.get(usize::try_from(troop).ok()?)
}

/// What a line is called in the state of the page.
fn key(ability: Ability) -> String {
    match ability {
        Ability::Attribute(at) => format!("attribute {at}"),
        Ability::Skill(at) => format!("skill {at}"),
        Ability::Proficiency(at) => format!("proficiency {at}"),
    }
}

impl Character {
    fn of(module: &Module, troop: i64) -> Option<Self> {
        let skills = module.machine.data().skills.iter().enumerate();
        // The last ones of the table come first.
        let skills = skills.rev().filter(|(_, skill)| skill.flags & INACTIVE_SKILL == 0);
        let skills = skills.map(|(at, _)| at).collect();
        Some(Self { troop, before: troop_of(module, troop)?.clone(), making: false, skills })
    }

    pub fn of_player(module: &Module) -> Option<Self> {
        Self::of(module, module.machine.state.campaign.player_troop)
    }

    /// The one that the player makes before the campaign begins.
    pub fn made(module: &Module) -> Option<Self> {
        Some(Self { making: true, ..Self::of_player(module)? })
    }

    /// A line for something that points are spent on.
    fn line(&self, module: &Module, ability: Ability, name: String, value: i64) -> Data {
        let may = module.machine.may_raise(self.troop, ability);
        data([
            ("key", text(key(ability))),
            ("text", text(name)),
            ("value", number(value)),
            ("can", flag(may.is_ok())),
        ])
    }

    /// Something of the state of the page, such as the name that the player has written for himself.
    fn state(module: &Module, name: &str) -> String {
        let machine = &module.machine;
        match machine.screens.state(&machine.pages, "character", name) {
            Some(Datum::Text(text)) => text.trim().to_owned(),
            _ => String::new(),
        }
    }

    /// What stands at the right about the line that the player has chosen.
    fn about(&self, module: &mut Module) -> Data {
        let chosen = Self::state(module, "chosen");
        let skills = self.skills.iter().map(|at| Ability::Skill(*at));
        let attributes = (0..ATTRIBUTES.len()).map(Ability::Attribute);
        let all =
            attributes.chain(skills).chain((0..PROFICIENCIES.len()).map(Ability::Proficiency));
        let Some(ability) = all.into_iter().find(|ability| key(*ability) == chosen) else {
            return data([("about_is_skill", flag(false))]);
        };
        // Only a limit is worth a word. That there are no points left is seen.
        let why = module.machine.limit_on(self.troop, ability).err();
        let why = why.map(|why| format!("({why})")).unwrap_or_default();
        let explained = |module: &Module, (name, usual, about): (&str, &str, &str), named: bool| {
            let about = module.word(about, "");
            if named { format!("{}: {about}", module.word(name, usual).trim_end()) } else { about }
        };
        match ability {
            Ability::Attribute(at) => data([
                ("about_is_skill", flag(false)),
                ("about", text(explained(module, ATTRIBUTES[at], false))),
                ("why", text(why)),
            ]),
            Ability::Proficiency(at) => data([
                ("about_is_skill", flag(false)),
                ("about", text(explained(module, PROFICIENCIES[at], true))),
                ("why", text(why)),
            ]),
            Ability::Skill(at) => {
                let level = module.machine.skill_of(self.troop, at as i64);
                let skill = &module.machine.data().skills[at];
                let (name, about) = (skill.name.trim_end(), &skill.text);
                let base = ATTRIBUTES[(skill.flags & BASE_ATTRIBUTE) as usize % ATTRIBUTES.len()];
                data([
                    ("about_is_skill", flag(true)),
                    ("about", text(format!("{name}: {about}"))),
                    ("about_level", number(level)),
                    ("about_base", text(module.word(base.0, base.1))),
                    ("why", text(why)),
                ])
            }
        }
    }

    /// The player is through with it: he has a name, and nothing is left to spend on attributes and skills.
    fn is_ready(&self, module: &Module, own: &Troop) -> bool {
        let can_learn =
            |at: &usize| module.machine.may_raise(self.troop, Ability::Skill(*at)).is_ok();
        let is_named = !Self::state(module, "name").is_empty();
        !self.making || is_named && own.points[0] == 0 && !self.skills.iter().any(can_learn)
    }

    pub fn data(&mut self, module: &mut Module) -> Data {
        let Some(own) = troop_of(module, self.troop).cloned() else { return Data::new() };
        let rules = module.machine.rules;
        let attributes = ATTRIBUTES.iter().zip(&own.attributes).enumerate();
        let attributes = attributes.map(|(at, (names, value))| {
            self.line(module, Ability::Attribute(at), module.word(names.0, names.1), *value)
        });
        let attributes = attributes.collect();
        let has_firearms = module.machine.data().settings.get("display_wp_firearms");
        let has_firearms = has_firearms.is_some_and(|value| value.trim() != "0");
        let proficiencies = PROFICIENCIES.iter().zip(&own.proficiencies).enumerate();
        let proficiencies = proficiencies.filter(|(at, _)| *at != FIREARMS || has_firearms);
        let proficiencies = proficiencies.map(|(at, (names, value))| {
            self.line(module, Ability::Proficiency(at), module.word(names.0, names.1), *value)
        });
        let proficiencies = proficiencies.collect();
        let mut skills = vec![];
        for at in self.skills.clone() {
            let value = module.machine.skill_of(self.troop, at as i64);
            let name = module.machine.data().skills[at].name.clone();
            skills.push(self.line(module, Ability::Skill(at), name, value));
        }
        // The module works them out anew each time.
        let is_seen = Self::state(module, "chosen") == "statistics";
        let statistics = if is_seen { module.machine.statistics() } else { vec![] }.into_iter();
        let statistics = statistics.map(|line| data([("text", text(line))])).collect();
        let most_health = own.most_health(&rules);
        let mut all = data([
            ("person", number(self.troop)),
            ("troop_name", text(own.name.clone())),
            ("making", flag(self.making)),
            ("ready", flag(self.is_ready(module, &own))),
            ("changed", flag(own != self.before)),
            ("others", flag(!self.making && heroes(module).len() > 1)),
            ("level", number(own.level)),
            ("health", number(most_health * (100 - own.hurt).max(0) / 100)),
            ("most_health", number(most_health)),
            ("experience", number(own.experience)),
            ("next_level", number(rules.boundary(own.level + 1))),
            ("attribute_points", number(own.points[0])),
            ("skill_points", number(own.points[1])),
            ("weapon_points", number(own.points[2])),
            ("attributes", Datum::Lines(attributes)),
            ("skills", Datum::Lines(skills)),
            ("proficiencies", Datum::Lines(proficiencies)),
            ("statistics", Datum::Lines(statistics)),
        ]);
        all.extend(self.about(module));
        all
    }

    pub fn press(&mut self, module: &mut Module, press: &Press) -> Option<Then> {
        let line = press.line.unwrap_or(usize::MAX);
        let ability = match press.name.as_str() {
            "raise_attribute" => Ability::Attribute(line),
            "raise_skill" => Ability::Skill(*self.skills.get(line)?),
            "raise_proficiency" => Ability::Proficiency(line),
            "reset" => {
                let troops = &mut module.machine.state.campaign.troops;
                let own = usize::try_from(self.troop).ok().and_then(|at| troops.get_mut(at));
                own.into_iter().for_each(|own| *own = self.before.clone());
                return Some(Then::Stays);
            }
            "next_hero" | "previous_hero" if !self.making => {
                let heroes = heroes(module);
                let at = heroes.iter().position(|troop| *troop == self.troop).unwrap_or(0);
                let step = if press.name == "next_hero" { 1 } else { heroes.len() - 1 };
                if let Some(next) = Self::of(module, heroes[(at + step) % heroes.len()]) {
                    *self = next;
                }
                return Some(Then::Stays);
            }
            "done" | "close" if self.making => {
                let own = troop_of(module, self.troop)?;
                if !self.is_ready(module, own) {
                    return Some(Then::Stays);
                }
                let name = Self::state(module, "name");
                module.machine.name_player(&name);
                module.machine.character_is_made();
                return Some(Then::Closes);
            }
            "done" | "close" => return Some(Then::Closes),
            _ => return None,
        };
        if let Err(why) = module.machine.raise(self.troop, ability) {
            module.said.push(why.to_string());
        }
        Some(Then::Stays)
    }
}
