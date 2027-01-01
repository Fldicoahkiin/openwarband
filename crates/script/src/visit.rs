//! What the player does in a mission besides fighting: he talks to people, leaves, and answers what he is asked.

use crate::{
    machine::{Does, Event, Handed, Machine},
    talks::Asked,
    triggers::Place,
};
use openwarband_mission::{AgentId, Kind};

/// `ti_` in `header_triggers.py`.
const TAB_PRESSED: i64 = -21;
const QUESTION_ANSWERED: i64 = -8;
/// The state in which a talk begins, by `dialog_states.txt`.
const START: i64 = 0;

/// Something that the player has to answer with yes or no.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Question {
    pub text: String,
    /// What stands on the two buttons, or nothing for the usual words.
    pub yes: String,
    pub no: String,
}

impl Machine {
    /// Begins a talk with somebody in the mission. False if he does not talk, or nobody may now.
    pub fn talk_to(&mut self, agent: AgentId) -> bool {
        let talks = self.state.campaign.shown.talk.is_some();
        let Some(mission) = self.mission.as_ref().filter(|own| own.can_talk && !talks) else {
            return false;
        };
        let agents = &mission.agents;
        let Some(agent) = agents.find(agent as i64) else { return false };
        let is_person = agents.kinds[agent] == Kind::Human && agents.is_alive(agent);
        let is_enemy = mission.player.is_some_and(|own| mission.relation(own, agent) < 0);
        let origin = agents.origins[agent];
        if !is_person || is_enemy || origin.troop < 0 {
            return false;
        }
        let asked =
            Asked { troop: origin.troop, dna: origin.dna.into(), state: START, on_map: false };
        self.state.campaign.shown.ask_talk(asked);
        self.settle();
        self.state.campaign.shown.talk.is_some()
    }

    /// The player wants to leave the mission. Its triggers say what comes of that: it is over if they give 1 as
    /// their result.
    pub fn leave_mission(&mut self) {
        let Some(template) = self.mission.as_ref().map(|mission| mission.template) else { return };
        let result = self.event(Place::Mission(template), TAB_PRESSED, &[]);
        if result == Some(1)
            && let Some(mission) = &mut self.mission
        {
            mission.ends = Some(mission.time);
        }
    }

    /// What the player has to answer now.
    pub fn question(&self) -> Option<&Question> {
        self.question.as_ref()
    }

    pub fn answer_question(&mut self, yes: bool) {
        if self.question.take().is_none() {
            return;
        }
        let place = self.mission.as_ref().map_or(Place::Map, |own| Place::Mission(own.template));
        self.event(place, QUESTION_ANSWERED, &[i64::from(!yes)]);
        self.settle();
    }
}

pub(crate) const OPERATIONS: &[(&str, Does)] = &[("question_box", |m, v| {
    let Some(text) = m.known_text(v, 0).filter(|_| m.question.is_none()) else { return true };
    // Without words for the answers, they are those of the game.
    let mut answer = |at: usize, usual: &str| match at < v.count && m.raw(v, at) > 0 {
        true => m.text(v, at),
        false => m.words.text(usual).unwrap_or_default().to_owned(),
    };
    let question = Question { text, yes: answer(1, "ui_yes"), no: answer(2, "ui_no") };
    let words = [&question.text, &question.yes, &question.no].map(|own| Handed::Text(own.clone()));
    let bytes = question.text.len() + question.yes.len() + question.no.len();
    m.question = Some(question);
    m.tell(Event::Asked { operation: "question_box", values: words.into() }, bytes)
})];
