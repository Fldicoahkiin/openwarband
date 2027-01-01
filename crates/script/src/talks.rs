//! Talks: who says what, what the player can answer, and what follows.

use crate::{
    campaign::{About, Note, whole, words},
    machine::{Does, Given, Machine},
    menus::part,
    program::{Part, Program},
    redirects::Front,
    shown::{MOST_CHOICES, or, too_many},
};
use openwarband_module::Table;
use openwarband_words::say;
use serde::{Deserialize, Serialize};

/// States in which talks begin or end. They are the first ones in the list of every module.
pub(crate) const START: i64 = 0;
const EVENT_TRIGGERED: i64 = 5;
const CLOSE: i64 = 6;
/// Talks with people of the player's party, which its window begins.
pub(crate) const MEMBER_CHAT: i64 = 13;
pub(crate) const PRISONER_CHAT: i64 = 14;

/// A line that anybody can say.
const ANYONE: i64 = 0xfff;

/// Lines that may follow each other without the player.
const MOST_IN_A_ROW: usize = 1000;

/// Answers that the player may have at once.
const MOST_ANSWERS: usize = 4096;

/// Somebody who talks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Speaker {
    pub troop: i64,
    /// Where he stands in the mission, or -1.
    pub agent: i64,
}

impl Default for Speaker {
    fn default() -> Self {
        Self { troop: -1, agent: -1 }
    }
}

/// The talk that goes on.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Talk {
    /// Whom the player talks to.
    pub with: Speaker,
    /// What the face of an ordinary soldier is drawn from.
    pub dna: i64,
    /// It has begun on the map or in a menu, and not in a scene.
    pub on_map: bool,
    /// Who has said the present line.
    pub speaker: Speaker,
    pub text: String,
    /// The number of the line in the table, and the name of its sound.
    pub line: i64,
    pub voice: Option<String>,
    /// What the player can say. If there is nothing, a click goes on, see [`Machine::proceed`].
    pub answers: Vec<Answer>,
    /// The state of the talk, by `dialog_states.txt`.
    pub state: i64,
    /// What the player has said has opened a window, and the talk goes on when that is closed.
    pub(crate) waits: bool,
}

impl Talk {
    /// The next click ends it.
    pub fn is_ending(&self) -> bool {
        self.state == CLOSE
    }
}

/// Something that the player can say.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Answer {
    /// The number of the line in the table.
    pub line: usize,
    pub text: String,
    /// What it is about, if there is one for every troop, party and so on.
    pub about: i64,
}

/// A talk that a script has asked for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asked {
    pub troop: i64,
    pub dna: i64,
    pub state: i64,
    pub on_map: bool,
}

pub(crate) struct LineKind {
    who: i64,
    state: i64,
    condition: Option<Part>,
    text: String,
    next: i64,
    consequence: Option<Part>,
    voice: Option<String>,
}

impl LineKind {
    fn is_of_player(&self) -> bool {
        self.who & 0x1_0000 != 0
    }

    /// It is not shown: only what it does counts.
    fn goes_on(&self) -> bool {
        self.who & 0x4_0000 != 0
    }

    /// A third person who says it.
    fn other(&self) -> Option<i64> {
        Some(self.who >> 20).filter(|troop| *troop != 0)
    }
}

pub(crate) fn read(program: &mut Program, table: &Table) -> Vec<LineKind> {
    let lines = table.rows("lines").iter().map(|row| {
        let id = row.text("id").map(|id| id.show().into_owned()).unwrap_or_default();
        let voice = row.text("voice").map(|voice| voice.show().into_owned());
        let text = words(row, "text");
        LineKind {
            who: whole(row, "speaker"),
            state: whole(row, "state"),
            condition: part(program, row, "if", || format!("{id}, condition")),
            text: if text == "NO TEXT" { String::new() } else { text },
            next: whole(row, "next_state"),
            consequence: part(program, row, "do", || id.clone()),
            voice: voice.filter(|voice| voice != "NO_VOICEOVER"),
        }
    });
    lines.collect()
}

impl Machine {
    /// Begins a talk.
    pub(crate) fn talk(&mut self, asked: Asked) {
        let Asked { troop, dna, state, on_map } = asked;
        let agent = if on_map { None } else { self.agent_of(troop) };
        let with = Speaker { troop, agent: agent.unwrap_or(-1) };
        let talk = Talk { with, dna, on_map, speaker: with, state, ..Talk::default() };
        self.state.campaign.shown.talk = Some(talk);
        self.say_next();
    }

    /// Whether a line belongs to the present talk, whoever says it.
    fn fits(&self, line: &LineKind, talk: &Talk) -> bool {
        let partner = line.who & ANYONE;
        if line.state != talk.state {
            false
        } else if line.who & 0x2_0000 != 0 {
            let party = self.state.campaign.party(self.state.campaign.shown.met.party);
            party.is_some_and(|party| party.template == partner)
        } else {
            partner == ANYONE || partner == talk.with.troop
        }
    }

    /// The first line that somebody else says now, or what the player can say.
    fn say_next(&mut self) {
        let tables = self.tables.clone();
        for _ in 0..MOST_IN_A_ROW {
            let Some(talk) = self.state.campaign.shown.talk.clone() else { return };
            if talk.is_ending() {
                return self.end_talk();
            }
            let found = tables.lines.iter().enumerate().find(|(_, line)| {
                !line.is_of_player() && self.fits(line, &talk) && self.holds(line.condition)
            });
            let Some((number, line)) = found else {
                // Nobody answers, so the player goes on, or it is over.
                self.offer(&talk);
                if self.state.campaign.shown.talk.as_ref().is_some_and(|t| t.answers.is_empty()) {
                    let state = talk.state;
                    self.complain(say!(
                        "nobody has a line for state {state} of this talk",
                        "这段对话到了状态 {state}，没有人接得下去"
                    ));
                    self.end_talk();
                }
                return;
            };
            let text = self.fill(&line.text);
            if let Some(talk) = &mut self.state.campaign.shown.talk {
                talk.speaker = match line.other() {
                    Some(troop) => Speaker { troop, agent: -1 },
                    None => talk.with,
                };
                (talk.text, talk.line) = (text, number as i64);
                (talk.voice, talk.state) = (line.voice.clone(), line.next);
                talk.answers.clear();
            }
            // Whatever was asked for before this sentence is forgotten.
            self.redirects.clear();
            self.holds(line.consequence);
            if line.goes_on() {
                continue;
            }
            if let Some(talk) = self.state.campaign.shown.talk.clone() {
                self.offer(&talk);
            }
            return;
        }
        self.complain(say!(
            "the lines of this talk follow each other without an end",
            "这段对话的句子一直互相接下去，停不下来"
        ));
        self.end_talk();
    }

    fn holds(&mut self, part: Option<Part>) -> bool {
        part.is_none_or(|part| self.run(part, &[]))
    }

    /// Finds everything that the player can say in the present state.
    fn offer(&mut self, talk: &Talk) {
        if talk.is_ending() {
            return;
        }
        let tables = self.tables.clone();
        let (mut answers, mut bytes) = (vec![], 0);
        for (number, line) in tables.lines.iter().enumerate() {
            if !line.is_of_player() || !self.fits(line, talk) {
                continue;
            }
            let campaign = &self.state.campaign;
            let count = match line.who >> 12 & 7 {
                0 => 1,
                1 => campaign.factions.len(),
                2 => campaign.parties.len(),
                3 => campaign.troops.len(),
                4 => 100,
                _ => 1000,
            };
            let of_parties = line.who >> 12 & 7 == 2;
            for about in 0..count as i64 {
                if of_parties && self.state.campaign.party(about).is_none() {
                    continue;
                }
                self.repeated = about;
                if !self.holds(line.condition) {
                    continue;
                }
                let text = self.fill(&line.text);
                bytes += text.len();
                if answers.len() >= MOST_ANSWERS || bytes > MOST_CHOICES {
                    self.complain(too_many());
                    return self.put_answers(answers);
                }
                answers.push(Answer { line: number, text, about });
            }
        }
        self.put_answers(answers);
    }

    fn put_answers(&mut self, answers: Vec<Answer>) {
        if let Some(talk) = &mut self.state.campaign.shown.talk {
            talk.answers = answers;
        }
    }

    /// Ends the talk. Whatever lay below looks again at what has become of things, but only once the caller
    /// settles that: a menu that opens here could begin the next talk within this one, and so on without end.
    pub(crate) fn end_talk(&mut self) {
        self.state.campaign.shown.talk = None;
        self.open_anew();
    }

    /// Goes on with a talk in which the player has nothing to say. False if there is none.
    pub fn proceed(&mut self) -> bool {
        let talk = self.state.campaign.shown.talk.as_ref();
        if !talk.is_some_and(|talk| talk.answers.is_empty()) {
            return false;
        }
        self.state.campaign.shown.talk.iter_mut().for_each(|talk| talk.waits = false);
        self.say_next();
        self.settle();
        true
    }

    /// Goes on by itself if a script wants that and the player has nothing to choose.
    pub(crate) fn go_on_by_itself(&mut self) {
        if !self.goes_on {
            return;
        }
        let answers = self.state.campaign.shown.talk.as_ref().map(|talk| talk.answers.len());
        self.goes_on = matches!(answers, Some(2..));
        match answers {
            Some(0) => _ = self.proceed(),
            Some(1) => _ = self.answer(0),
            _ => {}
        }
    }

    /// The player says something, by its place in [`Talk::answers`]. False if there is no such answer.
    pub fn answer(&mut self, answer: usize) -> bool {
        let Some(talk) = &mut self.state.campaign.shown.talk else { return false };
        let Some(answer) = talk.answers.get(answer).cloned() else { return false };
        let tables = self.tables.clone();
        let Some(line) = tables.lines.get(answer.line) else { return false };
        talk.answers.clear();
        (talk.text, talk.line, talk.voice) = (answer.text, answer.line as i64, line.voice.clone());
        (talk.speaker, talk.state) = (Speaker { troop: 0, agent: -1 }, line.next);
        self.repeated = answer.about;
        self.redirects.clear();
        self.holds(line.consequence);
        if self.redirects(Front::Talk) {
            // The window lies over what he has just said.
            self.state.campaign.shown.talk.iter_mut().for_each(|talk| talk.waits = true);
        } else {
            self.say_next();
        }
        self.settle();
        true
    }
}

fn ask(m: &mut Machine, v: Given, state: i64, on_map: bool) -> bool {
    let asked = Asked { troop: m.get(v, 0), dna: m.get(v, 1), state, on_map };
    m.state.campaign.shown.ask_talk(asked);
    true
}

/// Keeps what was said last as a note.
fn note(m: &mut Machine, v: Given, about: About) -> bool {
    let (which, number) = (m.get(v, 0), m.get(v, 1));
    if !m.has_page(about, which) {
        return true;
    }
    let hours = (m.get(v, 2) != 0).then_some(m.state.campaign.hours);
    let text = m.state.campaign.shown.talk.as_ref().map_or("", |talk| &talk.text).to_owned();
    m.keep_note(about, which, number, Note { text, hours })
}

fn change(m: &mut Machine, how: impl FnOnce(&mut Talk)) -> bool {
    if let Some(talk) = &mut m.state.campaign.shown.talk {
        how(talk);
    }
    true
}

fn with(m: &Machine) -> Speaker {
    m.state.campaign.shown.talk.as_ref().map_or_else(Speaker::default, |talk| talk.with)
}

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    // It happens once the script is over, and waits as long as there is something to choose.
    ("conversation_screen_auto_update_choice", |m, _| {
        m.goes_on |= m.state.campaign.shown.talk.is_some();
        true
    }),
    ("conversation_screen_is_active", |m, _| m.state.campaign.shown.talk.is_some()),
    ("in_meta_mission", |m, _| {
        m.state.campaign.shown.talk.as_ref().is_some_and(|talk| talk.on_map)
    }),
    ("start_map_conversation", |m, v| {
        let state = if m.get(v, 2) != 0 { m.get(v, 3) } else { EVENT_TRIGGERED };
        ask(m, v, state, true)
    }),
    ("start_mission_conversation", |m, v| ask(m, v, START, false)),
    ("store_repeat_object", |m, v| {
        m.put(v, 0, m.repeated);
        true
    }),
    ("store_conversation_agent", |m, v| {
        m.put(v, 0, with(m).agent);
        true
    }),
    ("store_conversation_troop", |m, v| {
        m.put(v, 0, with(m).troop);
        true
    }),
    ("store_partner_faction", |m, v| {
        let faction = m.state.campaign.troop(with(m).troop).map_or(-1, |troop| troop.faction);
        m.put(v, 0, faction);
        true
    }),
    ("set_conversation_speaker_troop", |m, v| {
        let speaker = Speaker { troop: m.get(v, 0), agent: -1 };
        change(m, |talk| talk.speaker = speaker)
    }),
    ("set_conversation_speaker_agent", |m, v| {
        let agent = m.get(v, 0);
        let troop = m.troop_of(agent).unwrap_or(-1);
        change(m, |talk| talk.speaker = Speaker { troop, agent })
    }),
    ("add_troop_note_from_dialog", |m, v| note(m, v, About::Troop)),
    ("add_faction_note_from_dialog", |m, v| note(m, v, About::Faction)),
    ("add_party_note_from_dialog", |m, v| note(m, v, About::Party)),
    ("add_quest_note_from_dialog", |m, v| note(m, v, About::Quest)),
    ("add_info_page_note_from_dialog", |m, v| note(m, v, About::Info)),
    ("hero_can_join", |m, v| m.room(or(m, v, 0, 0), false) > 0),
    ("hero_can_join_as_prisoner", |m, v| m.room(or(m, v, 0, 0), true) > 0),
    ("troops_can_join", |m, v| m.room(0, false) >= m.get(v, 0)),
    ("troops_can_join_as_prisoner", |m, v| m.room(0, true) >= m.get(v, 0)),
];
