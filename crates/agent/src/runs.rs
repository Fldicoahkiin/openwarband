//! Keeping what was done, doing it again, and finding where two runs part.

use crate::{Desk, Done, Engine, Failure, Going, Task, object, seconds, words};
use openwarband_play::{Play, Posed, Recording, Ticks};
use openwarband_version::VERSION;
use openwarband_words::{Words, say};
use serde_json::{Map, Value, json};
use std::time::{Duration, Instant};

/// Time for a hidden run before the window gets its turn again.
const SLICE: Duration = Duration::from_millis(20);
/// Two hours.
const MOST_STEPS: u64 = 2 * 3600 * 60;

/// Steps of a recording. One that does not say so goes to its last event.
fn length(recording: &Recording) -> u64 {
    let events = recording.events.last().map_or(0, |event| event.step());
    let changed = recording.changed.last().map_or(0, |changed| changed.step);
    if recording.results.is_empty() { events.max(changed) } else { recording.results.len() as u64 }
}

fn failed(error: anyhow::Error) -> Failure {
    Failure::new(
        "not_started",
        Words::same(format!("{error:#}")),
        say!("tell the player", "告诉玩家"),
    )
}

/// A run that nobody sees, as fast as it goes.
struct Hidden {
    play: Play,
    recording: Recording,
    /// Steps to run.
    count: u64,
    /// Lengths of the frames that are left.
    frames: std::vec::IntoIter<Ticks>,
}

impl Hidden {
    fn new(engine: &mut dyn Engine, recording: Recording, count: u64) -> Result<Self, Failure> {
        let mut play = engine.fresh(recording.settings.clone()).map_err(failed)?;
        play.replay(&recording);
        let frames = recording.frames.clone().into_iter();
        Ok(Self { play, recording, count, frames })
    }

    /// Runs for a while. True at the end.
    fn go_on(&mut self) -> bool {
        let start = Instant::now();
        while self.play.clock().steps() < self.count {
            if start.elapsed() > SLICE {
                return false;
            }
            self.play.frame(self.frames.next().unwrap_or(Ticks::STEP));
        }
        true
    }
}

/// The number of the first step in which two lists differ, as far as both go.
fn parting(a: &[u64], b: &[u64]) -> Option<u64> {
    a.iter().zip(b).position(|(a, b)| a != b).map(|i| i as u64 + 1)
}

/// The first step whose input or settings differ.
fn input_parting(a: &Recording, b: &Recording) -> Option<u64> {
    if a.settings != b.settings {
        return Some(1);
    }
    let first = |a: Option<u64>, b: Option<u64>| a.into_iter().chain(b).min();
    let events = (0..).find_map(|i| match (a.events.get(i), b.events.get(i)) {
        (None, None) => Some(None),
        (a, b) if a == b => None,
        (a, b) => Some(first(a.map(|e| e.step()), b.map(|e| e.step()))),
    });
    let changed = (0..).find_map(|i| match (a.changed.get(i), b.changed.get(i)) {
        (None, None) => Some(None),
        (a, b) if a == b => None,
        (a, b) => Some(first(a.map(|c| c.step), b.map(|c| c.step))),
    });
    first(events.flatten(), changed.flatten())
}

/// Plays a recording and goes on from its end.
struct Again {
    name: String,
    run: Option<Hidden>,
}

impl Task for Again {
    fn next(&mut self, desk: &mut Desk, engine: &mut dyn Engine) -> Going {
        let Some(run) = &mut self.run else { return Going::Over(Ok(Map::new())) };
        if !run.go_on() {
            return Going::Again;
        }
        let Some(Hidden { mut play, recording, count, .. }) = self.run.take() else {
            return Going::Over(Ok(Map::new()));
        };
        play.end_replay();
        let results = play.recording().map(|recording| recording.results);
        let parts = parting(&results.unwrap_or_default(), &recording.results);
        let mut told = object(json!({
            "steps": count,
            "seconds": seconds(count),
            "same": parts.is_none() && !recording.results.is_empty(),
        }));
        if let Some(step) = parts {
            told.insert("parts_at".into(), step.into());
        } else if recording.results.is_empty() {
            let note = say!(
                "this recording does not hold what came of it",
                "这份录制里没有记下当时的结果"
            );
            told.insert("note".into(), note.pick(desk.language).into());
        }
        // What was written while it ran is about steps that are over.
        play.plugins.log();
        let problems = play.plugins.problems();
        if let Some(problem) = problems.first() {
            told.insert("problems".into(), problems.len().into());
            told.insert("first_problem".into(), problem.to_string().into());
        }
        if let Err(error) = engine.adopt(play) {
            return Going::Over(Err(failed(error)));
        }
        desk.seen.clear();
        let name = &self.name;
        desk.log.add(
            count,
            "plugin",
            "",
            say!("the game was started again and played {name}", "游戏重新开始，重放了 {name}")
                .pick(desk.language),
        );
        Going::Over(Ok(told))
    }
}

/// Runs two recordings up to the step at which they part, one after the other.
struct Compare {
    runs: [Hidden; 2],
    step: u64,
    told: Map<String, Value>,
}

impl Compare {
    /// The first bone that is not the same in both.
    fn bone(&self) -> Option<Value> {
        const PARTS: [&str; 10] =
            ["x", "y", "z", "turn x", "turn y", "turn z", "turn w", "size x", "size y", "size z"];
        let of = |i: usize| -> Vec<Posed> {
            let world = self.runs[i].play.plugins.world();
            let poses = world.poses.iter().flatten().filter(|pose| pose.step == self.step);
            poses.cloned().collect()
        };
        let (a, b) = (of(0), of(1));
        for (a, b) in a.iter().zip(&b) {
            let same = |i: &usize| a.values[*i].to_bits() == b.values[*i].to_bits();
            let Some(i) = (0..a.values.len().min(b.values.len())).find(|i| !same(i)) else {
                continue;
            };
            let world = self.runs[0].play.plugins.world();
            let names = world.body(a.body).map(|body| &body.figure.names);
            let name = names.and_then(|names| names.get(i / 10)).cloned();
            return Some(json!({
                "name": name, "part": PARTS[i % 10], "one": a.values[i], "other": b.values[i],
            }));
        }
        None
    }
}

impl Task for Compare {
    fn next(&mut self, _: &mut Desk, _: &mut dyn Engine) -> Going {
        for run in &mut self.runs {
            // Only the last poses are of interest.
            if run.play.clock().steps() < self.step {
                run.play.plugins.world_mut().poses = Some(vec![]);
            }
            if !run.go_on() {
                return Going::Again;
            }
        }
        if let Some(bone) = self.bone() {
            self.told.insert("bone".into(), bone);
        }
        Going::Over(Ok(std::mem::take(&mut self.told)))
    }
}

impl Desk {
    fn recorded(&self, name: &str) -> Result<Recording, Failure> {
        let recording = Recording::parse(&self.recordings.load(name)?).map_err(|error| {
            let why = say!("{name}: {error}", "{name}：{error}");
            Failure::new("damaged_file", why, say!("take another one", "换一份"))
        })?;
        if length(&recording) > MOST_STEPS {
            let why = say!("{name} is longer than two hours", "{name} 超过两个小时");
            return Err(Failure::new("too_long", why, say!("take a shorter one", "换短一些的")));
        }
        Ok(recording)
    }

    pub fn recording(
        &mut self,
        engine: &mut dyn Engine,
        arguments: &Map<String, Value>,
    ) -> Result<Box<dyn Task>, Done> {
        let name = || {
            words(arguments, "name").ok_or_else(|| {
                let why = say!("this needs a name", "这里要有名称");
                Err(Failure::new("bad_argument", why, say!("give name", "写上 name")))
            })
        };
        let present = |engine: &mut dyn Engine| {
            engine.play().recording().ok_or_else(|| {
                let why = say!("this game is not recorded", "这一局没有录制");
                Err(Failure::new("not_recorded", why, say!("play one instead", "改为重放一份录制")))
            })
        };
        match words(arguments, "action").unwrap_or_default() {
            "list" => Err(Ok(object(json!({ "names": self.recordings.names() })))),
            "save" => {
                let recording = Recording { engine: VERSION.into(), ..present(engine)? };
                self.recordings.save(name()?, &recording.text()).map_err(Err)?;
                let steps = recording.results.len() as u64;
                Err(Ok(object(json!({ "steps": steps, "seconds": seconds(steps) }))))
            }
            "play" => {
                let name = name()?;
                let recording = self.recorded(name).map_err(Err)?;
                let count = length(&recording);
                let run = Hidden::new(engine, recording, count).map_err(Err)?;
                Ok(Box::new(Again { name: name.to_owned(), run: Some(run) }))
            }
            _ => {
                let one = self.recorded(name()?).map_err(Err)?;
                let other = match words(arguments, "other") {
                    Some(other) => self.recorded(other).map_err(Err)?,
                    None => present(engine)?,
                };
                let parts = parting(&one.results, &other.results);
                let lengths = [&one, &other].map(|recording| recording.results.len());
                let mut told = object(json!({
                    "same": parts.is_none() && lengths[0] == lengths[1] && lengths[0] > 0,
                    "steps": lengths,
                }));
                let input = input_parting(&one, &other);
                told.extend(input.map(|step| ("input_parts_at".to_owned(), step.into())));
                let Some(step) = parts else { return Err(Ok(told)) };
                told.insert("parts_at".into(), step.into());
                let runs = [
                    Hidden::new(engine, one, step).map_err(Err)?,
                    Hidden::new(engine, other, step).map_err(Err)?,
                ];
                Ok(Box::new(Compare { runs, step, told }))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_part_at_the_first_step_that_differs() {
        assert_eq!(parting(&[1, 2, 3], &[1, 2, 3, 4]), None);
        assert_eq!(parting(&[1, 2, 3], &[1, 5, 3]), Some(2));
        let parse = |events: &str| {
            Recording::parse(&format!("{{\"version\": 1, \"events\": [{events}]}}")).unwrap()
        };
        let one = parse(r#"{"step": 3, "at": 0, "key": "w", "down": true}"#);
        let two = parse(
            r#"{"step": 3, "at": 0, "key": "w", "down": true}, {"step": 9, "at": 0, "key": "a", "down": true}"#,
        );
        assert_eq!(input_parting(&one, &one), None);
        assert_eq!(input_parting(&one, &two), Some(9));
    }
}
