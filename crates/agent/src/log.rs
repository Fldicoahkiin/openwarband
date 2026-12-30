//! What has happened, by number.

use openwarband_play::{Host, Line, Problem, Status};
use serde_json::{Value, json};
use std::collections::{BTreeMap, VecDeque};

/// Events that are kept.
const MOST: usize = 10_000;
/// Letters of a text that are told.
const LONGEST: usize = 600;

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub number: u64,
    pub step: u64,
    pub kind: &'static str,
    pub plugin: String,
    pub text: String,
}

impl Event {
    pub fn told(&self) -> Value {
        let Self { number, step, kind, plugin, text } = self;
        json!({ "number": number, "step": step, "kind": kind, "plugin": plugin, "text": text })
    }
}

#[derive(Default)]
pub struct Log {
    events: VecDeque<Event>,
    last: u64,
    /// How each plugin was when it was last looked at.
    plugins: BTreeMap<String, &'static str>,
}

/// How a plugin is, in one word.
pub fn state(status: &Status) -> &'static str {
    match status {
        Status::Running => "runs",
        Status::Off => "off",
        Status::Refused(_) => "refused",
        Status::Stopped(_) => "stopped",
    }
}

impl Log {
    pub fn last(&self) -> u64 {
        self.last
    }

    pub fn add(&mut self, step: u64, kind: &'static str, plugin: &str, text: &str) {
        self.last += 1;
        if self.events.len() == MOST {
            self.events.pop_front();
        }
        let mut short: String = text.chars().take(LONGEST).collect();
        if short.len() < text.len() {
            short.push('…');
        }
        let (number, plugin) = (self.last, plugin.to_owned());
        self.events.push_back(Event { number, step, kind, plugin, text: short });
    }

    /// Takes in what plugins have written and what went wrong, and whether one of them began or
    /// ended.
    pub fn hear(&mut self, step: u64, host: &Host, lines: &[Line], problems: &[Problem]) {
        for line in lines {
            self.add(step, "log", &line.plugin, &line.text);
        }
        for problem in problems {
            self.add(step, "problem", &problem.plugin, &problem.to_string());
        }
        let now: BTreeMap<String, &'static str> =
            host.plugins().map(|plugin| (plugin.id.to_owned(), state(plugin.status))).collect();
        if now == self.plugins {
            return;
        }
        for (id, state) in &now {
            if self.plugins.get(id) != Some(state) {
                self.add(step, "plugin", id, state);
            }
        }
        let gone: Vec<String> =
            self.plugins.keys().filter(|id| !now.contains_key(*id)).cloned().collect();
        gone.iter().for_each(|id| self.add(step, "plugin", id, "gone"));
        self.plugins = now;
    }

    /// The first event after this number that is of one of these kinds and has the text in it.
    pub fn find(&self, after: u64, kinds: &[&str], text: &str) -> Option<&Event> {
        self.after(after).find(|e| kinds.contains(&e.kind) && e.text.contains(text))
    }

    pub fn after(&self, number: u64) -> impl DoubleEndedIterator<Item = &Event> {
        let at = self.events.partition_point(|event| event.number <= number);
        self.events.range(at..)
    }

    /// Events after this number that are not kept any more.
    pub fn lost(&self, after: u64) -> u64 {
        let first = self.events.front().map_or(self.last + 1, |event| event.number);
        first.saturating_sub(after + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_events_go_and_are_counted() {
        let mut log = Log::default();
        for i in 0..MOST as u64 + 5 {
            log.add(i, "log", "a", &i.to_string());
        }
        assert_eq!((log.last(), log.lost(0), log.lost(3), log.lost(5)), (10_005, 5, 2, 0));
        assert_eq!(log.after(10_003).map(|e| e.number).collect::<Vec<_>>(), [10_004, 10_005]);
        assert_eq!(log.find(0, &["log"], "10001").unwrap().number, 10_002);
        assert!(log.find(0, &["problem"], "").is_none());
    }

    #[test]
    fn long_texts_are_cut_between_letters() {
        let mut log = Log::default();
        log.add(1, "log", "a", &"走".repeat(LONGEST + 1));
        assert_eq!(log.after(0).next().unwrap().text.chars().count(), LONGEST + 1);
    }
}
