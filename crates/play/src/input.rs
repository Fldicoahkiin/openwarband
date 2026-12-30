//! Keys, buttons, sticks and the mouse as one list of events, each with its moment.

use crate::{Choice, Error, Result, Ticks};
use openwarband_words::{Words, say};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    path::Path,
};

/// A key, a button, or something that moves, by its name in [`KEYS`] or [`MOVING`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct Key(&'static str);

/// What can be down or up. Keys are named after their place on an American keyboard, so that they
/// stay together under the hand on any other.
#[rustfmt::skip]
pub const KEYS: &[&str] = &[
    "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p", "q", "r", "s",
    "t", "u", "v", "w", "x", "y", "z", "0", "1", "2", "3", "4", "5", "6", "7", "8", "9",
    "f1", "f2", "f3", "f4", "f5", "f6", "f7", "f8", "f9", "f10", "f11", "f12",
    "space", "enter", "escape", "tab", "backspace", "insert", "delete", "home", "end", "page_up",
    "page_down", "left", "right", "up", "down", "left_shift", "right_shift", "left_ctrl",
    "right_ctrl", "left_alt", "right_alt", "left_meta", "right_meta", "caps_lock", "minus",
    "equals", "left_bracket", "right_bracket", "backslash", "semicolon", "quote", "backquote",
    "comma", "period", "slash", "num_0", "num_1", "num_2", "num_3", "num_4", "num_5", "num_6",
    "num_7", "num_8", "num_9", "num_add", "num_subtract", "num_multiply", "num_divide",
    "num_decimal", "num_enter",
    "mouse_left", "mouse_right", "mouse_middle", "mouse_4", "mouse_5",
    "pad_a", "pad_b", "pad_x", "pad_y", "pad_left_shoulder", "pad_right_shoulder",
    "pad_left_trigger", "pad_right_trigger", "pad_back", "pad_start", "pad_guide",
    "pad_left_thumb", "pad_right_thumb", "pad_up", "pad_down", "pad_left", "pad_right",
];

/// What has two numbers. `mouse` and `wheel` say how far they moved, the others where they are.
///
/// `window` is its width and height in points. `pointer` is where the pointer is in it, 1000 from left to right and
/// 750 from below, and `letter` one that was written, by its number in Unicode, or 8 to take the last one back.
/// These two only come while a screen is open that wants them.
pub const MOVING: &[&str] = &[
    "mouse",
    "wheel",
    "stick_left",
    "stick_right",
    "trigger_left",
    "trigger_right",
    "window",
    "pointer",
    "letter",
];

impl Key {
    pub fn named(name: &str) -> Option<Self> {
        KEYS.iter().chain(MOVING).find(|k| **k == name).map(|k| Self(k))
    }

    pub fn name(self) -> &'static str {
        self.0
    }

    fn adds_up(self) -> bool {
        matches!(self.0, "mouse" | "wheel")
    }

    /// It comes back to rest when the player lets go of everything.
    fn rests(self) -> bool {
        !matches!(self.0, "window" | "pointer")
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    Down,
    Up,
    /// Up, but not by the player: the window has lost the keyboard, or a menu has opened.
    Lost,
    /// For the mouse, counts of its sensor to the right and down, whatever the pointer does. For the
    /// wheel, notches to the right and up. For sticks, from -1 to 1 to the right and up. For
    /// triggers, from 0 to 1 and then nothing.
    Move([f64; 2]),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Event {
    pub time: Ticks,
    pub key: Key,
    pub change: Change,
}

/// Collects events and hands them to the steps in which they happened.
#[derive(Clone, Debug, Default)]
pub struct Input {
    held: BTreeSet<Key>,
    /// Sticks and triggers that are not at rest.
    away: BTreeMap<Key, [f64; 2]>,
    waiting: VecDeque<Event>,
    /// Up to here, everything has been handed out.
    done: Ticks,
}

impl Input {
    /// Events may come from several threads and a little out of order. One that comes too late for
    /// the moment it belongs to counts for the first moment that is left.
    fn push(&mut self, event: Event) {
        let event = Event { time: event.time.max(self.done), ..event };
        let at = self.waiting.partition_point(|e| e.time <= event.time);
        self.waiting.insert(at, event);
    }

    /// A key that repeats while it is held is one press.
    pub fn press(&mut self, key: Key, time: Ticks) {
        if self.held.insert(key) {
            self.push(Event { time, key, change: Change::Down });
        }
    }

    pub fn release(&mut self, key: Key, time: Ticks) {
        if self.held.remove(&key) {
            self.push(Event { time, key, change: Change::Up });
        }
    }

    pub fn moved(&mut self, key: Key, by: [f64; 2], time: Ticks) {
        if !by.iter().all(|v| v.is_finite()) {
            return;
        }
        // The same letter can come twice.
        if !key.adds_up() && key.0 != "letter" {
            let before = self.away.insert(key, by).unwrap_or_default();
            if by == [0.0; 2] {
                self.away.remove(&key);
            }
            if by == before {
                return;
            }
        }
        self.push(Event { time, key, change: Change::Move(by) });
    }

    /// Lets go of everything, for a window that loses the keyboard and for a menu that opens.
    pub fn let_go(&mut self, time: Ticks) {
        for key in std::mem::take(&mut self.held) {
            self.push(Event { time, key, change: Change::Lost });
        }
        for key in
            self.away.extract_if(.., |key, _| key.rests()).map(|(key, _)| key).collect::<Vec<_>>()
        {
            self.push(Event { time, key, change: Change::Move([0.0; 2]) });
        }
    }

    pub fn held(&self) -> impl Iterator<Item = Key> {
        self.held.iter().copied()
    }

    /// What has happened already and belongs to this step or an earlier one.
    pub(crate) fn waiting_for(&self, step: u64) -> impl Iterator<Item = Event> {
        self.waiting.iter().take_while(move |event| event.step() <= step).copied()
    }

    /// Bytes of the events that wait.
    pub(crate) fn bytes(&self) -> usize {
        self.waiting.capacity() * size_of::<Event>()
    }

    /// Takes what happened during a step.
    pub fn take(&mut self, step: u64) -> Vec<Event> {
        let end = Ticks(Ticks::of_step(step).0 + Ticks::STEP.0);
        let count = self.waiting.partition_point(|e| e.time < end);
        self.done = self.done.max(end);
        self.waiting.drain(..count).collect()
    }

    /// How far the mouse has moved since the last call, up to and including `now`.
    pub fn mouse(&mut self, now: Ticks) -> [f64; 2] {
        // A recording that is played has all that is still to come behind that.
        let past = self.waiting.iter().take_while(|e| e.time <= now);
        let moved = past.filter(|e| e.time >= self.done).filter_map(|e| match e.change {
            Change::Move(by) if e.key.0 == "mouse" => Some(by),
            _ => None,
        });
        let sum = moved.fold([0.0; 2], |sum, by| [sum[0] + by[0], sum[1] + by[1]]);
        self.done = Ticks(now.0 + 1);
        sum
    }
}

/// Puts movements together that have nothing between them, at the time of the last. A mouse can
/// report thousands of times a second.
pub fn merged(events: &[Event]) -> Vec<Event> {
    let mut list: Vec<Event> = Vec::with_capacity(events.len().min(16));
    for event in events {
        if let (Some(last), Change::Move(by)) = (list.last_mut(), event.change)
            && last.key == event.key
            && event.key.0 != "letter"
            && let Change::Move(before) = last.change
        {
            let sum = [before[0] + by[0], before[1] + by[1]];
            last.change = Change::Move(if event.key.adds_up() { sum } else { by });
            last.time = event.time;
            continue;
        }
        list.push(*event);
    }
    list
}

/// Values of settings, by plugin and by key.
pub type Settings = BTreeMap<String, BTreeMap<String, Choice>>;

/// A setting that got another value while the game ran, before this step.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Changed {
    pub step: u64,
    pub plugin: String,
    pub setting: String,
    pub value: Choice,
}

/// Input and the lengths of frames, to be played again.
///
/// Events are kept by the step they belong to and not by the clock on the wall, so a recording means
/// the same at any number of frames a second.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Recording {
    /// Which version of the engine made it, if it says so.
    pub engine: String,
    pub events: Vec<Event>,
    /// May be left out: a recording plays with frames of any length.
    pub frames: Vec<Ticks>,
    /// Settings that did not have their default at the start.
    pub settings: Settings,
    pub changed: Vec<Changed>,
    /// One number for what came out of each step, see [`crate::World::result`]. Two runs were the
    /// same for as long as these are.
    pub results: Vec<u64>,
}

#[derive(Serialize, Deserialize)]
struct RecordingFile {
    version: u32,
    #[serde(default)]
    engine: String,
    events: Vec<EventLine>,
    #[serde(default)]
    frames: Vec<f64>,
    #[serde(default)]
    settings: Settings,
    #[serde(default)]
    changed: Vec<Changed>,
    /// Sixteen digits for each step.
    #[serde(default)]
    results: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct EventLine {
    step: u64,
    /// Seconds since the start of the step.
    at: f64,
    key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    down: Option<bool>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    lost: bool,
    #[serde(default, rename = "move", skip_serializing_if = "Option::is_none")]
    by: Option<[f64; 2]>,
}

impl Event {
    pub fn step(&self) -> u64 {
        self.time.0 / Ticks::STEP.0 + 1
    }

    /// Seconds since the start of its step.
    pub fn at(&self) -> f64 {
        Ticks(self.time.0 % Ticks::STEP.0).seconds()
    }
}

impl Recording {
    /// Bytes that it takes, without the texts in it.
    pub(crate) fn bytes(&self) -> usize {
        self.events.capacity() * size_of::<Event>()
            + self.frames.capacity() * size_of::<Ticks>()
            + self.changed.capacity() * size_of::<Changed>()
            + self.results.capacity() * size_of::<u64>()
    }

    pub fn write(&self, path: &Path) -> Result<()> {
        std::fs::write(path, self.text()).map_err(|e| Error::file(path, e))
    }

    /// What [`Self::parse`] reads.
    pub fn text(&self) -> String {
        let line = |event: &Event| {
            let (down, by) = match event.change {
                Change::Down => (Some(true), None),
                Change::Up | Change::Lost => (Some(false), None),
                Change::Move(by) => (None, Some(by)),
            };
            let key = event.key.name().to_owned();
            let lost = event.change == Change::Lost;
            EventLine { step: event.step(), at: event.at(), key, down, lost, by }
        };
        let engine = match self.engine.as_str() {
            "" => String::new(),
            engine => format!(" \"engine\": {},", json(&engine)),
        };
        // One event in a line, for people and for `diff`.
        let events: Vec<String> = self.events.iter().map(|e| json(&line(e))).collect();
        let frames: Vec<f64> = self.frames.iter().map(|f| f.seconds()).collect();
        let results: String = self.results.iter().map(|r| format!("{r:016x}")).collect();
        format!(
            "{{\"version\": 1,{engine} \"events\": [\n{}\n], \"settings\": {}, \"changed\": {}, \"frames\": {}, \"results\": {}}}\n",
            events.join(",\n"),
            json(&self.settings),
            json(&self.changed),
            json(&frames),
            json(&results)
        )
    }

    pub fn read(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).map_err(|e| Error::file(path, e))?;
        Self::parse(&text).map_err(|e| Error::Input(format!("{}: {e}", path.display())))
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let file: RecordingFile = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if file.version != 1 {
            let version = file.version;
            let why = say!(
                "version {version} of a recording; this program reads 1",
                "这份录制是版本 {version}，这个程序读版本 1"
            );
            return Err(why.to_string());
        }
        let mut events = vec![];
        for (i, line) in file.events.iter().enumerate() {
            let number = i + 1;
            let wrong = |what: Words| {
                say!("event {number}: {what}", "第 {number} 个事件：{what}", what = what)
                    .to_string()
            };
            let name = &line.key;
            let key = Key::named(name)
                .ok_or_else(|| wrong(say!("there is no key named {name}", "没有叫 {name} 的键")))?;
            let change = match (line.down, line.by) {
                (Some(true), None) => Change::Down,
                (Some(false), None) if line.lost => Change::Lost,
                (Some(false), None) => Change::Up,
                (None, Some(by)) => Change::Move(by),
                _ => {
                    return Err(wrong(say!(
                        "it needs either \"down\" or \"move\"",
                        "\"down\" 和 \"move\" 要写其中一个"
                    )));
                }
            };
            let step = Ticks::STEP.seconds();
            if line.step == 0 || line.step > 1 << 40 || !(0.0..step).contains(&line.at) {
                return Err(wrong(say!(
                    "\"step\" counts from 1 and \"at\" is from 0 to 1/60",
                    "\"step\" 从 1 数起，\"at\" 在 0 到 1/60 之间"
                )));
            }
            let time = Ticks(Ticks::of_step(line.step).0 + Ticks::from_seconds(line.at).0);
            events.push(Event { time, key, change });
        }
        events.sort_by_key(|e| e.time);
        if !file.changed.is_sorted_by_key(|changed| changed.step) {
            let why = say!(
                "\"changed\" has to be in the order of the steps",
                "\"changed\" 要按步的先后排列"
            );
            return Err(why.to_string());
        }
        let digits = file.results.as_bytes().chunks(16).map(|sixteen| {
            let text = std::str::from_utf8(sixteen).ok().filter(|text| text.len() == 16)?;
            u64::from_str_radix(text, 16).ok()
        });
        let results = digits
            .collect::<Option<_>>()
            .ok_or_else(|| say!("\"results\" is damaged", "\"results\" 损坏了").to_string())?;
        let frames = file.frames.into_iter().map(Ticks::from_seconds).collect();
        let (settings, changed) = (file.settings, file.changed);
        Ok(Self { engine: file.engine, events, frames, settings, changed, results })
    }

    /// Everything of it, ready for the steps.
    pub fn input(&self) -> Input {
        let mut input =
            Input { waiting: self.events.iter().copied().collect(), ..Input::default() };
        // What is held when all of it is over.
        for Event { key, change, .. } in &self.events {
            match change {
                Change::Down => _ = input.held.insert(*key),
                Change::Up | Change::Lost => _ = input.held.remove(key),
                Change::Move(_) if key.adds_up() || key.0 == "letter" => {}
                Change::Move([0.0, 0.0]) => _ = input.away.remove(key),
                Change::Move(to) => _ = input.away.insert(*key, *to),
            }
        }
        input
    }
}

fn json(value: &impl Serialize) -> String {
    serde_json::to_string(value).expect("numbers and names can always be written")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(name: &str) -> Key {
        Key::named(name).unwrap()
    }

    fn at(seconds: f64) -> Ticks {
        Ticks::from_seconds(seconds)
    }

    #[test]
    fn a_tap_shorter_than_a_step_keeps_both_ends() {
        let mut input = Input::default();
        input.press(key("space"), at(0.005));
        input.release(key("space"), at(0.009));
        let events = input.take(1);
        assert_eq!(events.iter().map(|e| e.change).collect::<Vec<_>>(), [Change::Down, Change::Up]);
        assert!((events[0].at() - 0.005).abs() < 1e-8 && (events[1].at() - 0.009).abs() < 1e-8);
        assert!(input.take(2).is_empty());
    }

    #[test]
    fn events_go_to_the_step_they_happened_in() {
        let mut input = Input::default();
        input.press(key("a"), at(0.020));
        input.press(key("b"), at(0.010));
        assert_eq!(input.take(1)[0].key, key("b"));
        assert_eq!(input.take(2)[0].key, key("a"));
    }

    #[test]
    fn an_event_that_comes_late_is_not_lost() {
        let mut input = Input::default();
        input.take(1);
        input.press(key("a"), at(0.010));
        let events = input.take(2);
        assert_eq!((events.len(), events[0].at()), (1, 0.0));
    }

    #[test]
    fn a_held_key_that_repeats_is_one_press() {
        let mut input = Input::default();
        for i in 0..5 {
            input.press(key("w"), at(0.001 * f64::from(i)));
        }
        assert_eq!(input.take(1).len(), 1);
    }

    #[test]
    fn losing_the_keyboard_lets_go_of_everything() {
        let mut input = Input::default();
        input.press(key("w"), at(0.001));
        input.press(key("mouse_left"), at(0.002));
        input.moved(key("stick_left"), [0.5, 0.0], at(0.003));
        input.let_go(at(0.020));
        input.release(key("w"), at(0.021));
        input.take(1);
        let events = input.take(2);
        let up: Vec<_> =
            events.iter().filter(|e| e.change == Change::Lost).map(|e| e.key.name()).collect();
        assert_eq!(up, ["mouse_left", "w"]);
        assert_eq!(events.last().unwrap().change, Change::Move([0.0; 2]));
        assert_eq!(events.len(), 3);
    }

    #[test]
    fn movements_add_up_until_something_else_happens() {
        let mut input = Input::default();
        for i in 0..8 {
            input.moved(key("mouse"), [1.0, -2.0], at(0.001 * f64::from(i)));
        }
        input.press(key("mouse_left"), at(0.0065));
        let changes: Vec<_> = merged(&input.take(1)).iter().map(|e| e.change).collect();
        assert_eq!(changes, [Change::Move([7.0, -14.0]), Change::Down, Change::Move([1.0, -2.0])]);
    }

    #[test]
    fn every_movement_of_the_mouse_is_told_to_one_picture() {
        let mut input = Input::default();
        let mut step = 0;
        let mut sum = 0.0;
        // Reports every 0.9 ms, pictures every 4 ms, and some reports come after their picture.
        for picture in 1..=100u32 {
            let now = at(0.004 * f64::from(picture));
            for i in 0..4500 {
                let time = 0.0009 * f64::from(i);
                if time > 0.004 * f64::from(picture - 1) - 0.0005
                    && time <= 0.004 * f64::from(picture) - 0.0005
                {
                    input.moved(key("mouse"), [1.0, 0.0], at(time));
                }
            }
            sum += input.mouse(now)[0];
            while Ticks::of_step(step + 2) <= now {
                step += 1;
                input.take(step);
            }
        }
        assert_eq!(sum, 444.0);
    }

    #[test]
    fn a_recording_is_the_same_after_writing_and_reading() {
        let mut recording = Recording::default();
        for i in 0..200u64 {
            let time = Ticks(i * 7_777_777 + i * i % 977);
            let change = match i % 4 {
                0 => Change::Down,
                1 => Change::Up,
                2 => Change::Lost,
                _ => Change::Move([i as f64 / 3.0, -0.1]),
            };
            let key = key(if i % 4 == 3 { "mouse" } else { "space" });
            recording.events.push(Event { time, key, change });
            recording.frames.push(Ticks(i * 123_457));
            recording.results.push(i.wrapping_mul(0x9e37_79b9_7f4a_7c15));
            let (plugin, setting) = ("walker".to_owned(), "speed".to_owned());
            let value = Choice::Number((i as f64).sqrt() / 7.0);
            recording.changed.push(Changed { step: i, plugin, setting, value });
        }
        let values = BTreeMap::from([("name".to_owned(), Choice::Text("步\"\n".to_owned()))]);
        recording.settings.insert("walker".to_owned(), values);
        let path =
            std::env::temp_dir().join(format!("openwarband-recording-{}.json", std::process::id()));
        recording.write(&path).unwrap();
        assert_eq!(Recording::read(&path).unwrap(), recording);
    }

    #[test]
    fn a_damaged_recording_says_what_is_wrong() {
        let parse = |events: &str| {
            Recording::parse(&format!("{{\"version\": 1, \"events\": [{events}]}}")).unwrap_err()
        };
        assert!(parse(r#"{"step": 1, "at": 0, "key": "spaec", "down": true}"#).contains("spaec"));
        assert!(parse(r#"{"step": 1, "at": 0.5, "key": "a", "down": true}"#).contains("1/60"));
        assert!(parse(r#"{"step": 1, "at": 0, "key": "a"}"#).contains("event 1"));
        let results = r#"{"version": 1, "events": [], "results": "0123456789abcdef0"}"#;
        assert!(Recording::parse(results).unwrap_err().contains("results"));
    }
}
