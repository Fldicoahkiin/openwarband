//! Files with a setting on each line, such as `module.ini`.

use crate::value::Text;
use openwarband_table::{By, Origin, Parameters, Problem};
use openwarband_words::say;
use std::ops::Range;

/// What stands on a line.
#[derive(Clone, Debug, PartialEq)]
enum Line {
    /// Nothing, or something for people.
    Silent,
    /// `[name]`
    Section(Range<usize>),
    /// `name = value`, with a remark behind it or without.
    Setting { name: Range<usize>, value: Range<usize> },
    /// Nothing that is known. The game passes over it.
    Odd,
}

/// What the original takes for settings that a module does not write into its `module.ini`. For all others that is what
/// Native writes.
const UNWRITTEN: [(&str, f64); 16] = [
    ("time_multiplier", 0.15),
    ("map_min_x", -50.0),
    ("map_max_x", 50.0),
    ("map_min_y", -50.0),
    ("map_max_y", 50.0),
    ("map_sea_direction", 0.0),
    ("map_sea_wave_rotation", 0.0),
    ("map_sea_speed_x", 0.0),
    ("map_sea_speed_y", 0.0),
    ("map_river_direction", 0.0),
    ("map_river_speed_x", 0.0),
    ("map_river_speed_y", 0.0),
    ("map_tree_types", 0.0),
    ("map_snow_tree_types", 0.0),
    ("map_steppe_tree_types", 0.0),
    ("map_desert_tree_types", 0.0),
];

/// Two settings that can be written in two ways.
const SPELLINGS: [[&str; 2]; 2] = [
    ["crush_through_treshold", "crush_through_threshold"],
    ["damage_interrupt_attack_threshold", "damage_interrupt_attack_treshold"],
];

/// The other way to write the name of a setting, if there is one. A module that has both means the first one.
pub fn other_spelling(name: &str) -> Option<&'static str> {
    SPELLINGS.iter().find(|[usual, _]| *usual == name).map(|[_, other]| *other)
}

/// A file with a setting on each line. Whatever was not changed is written as it was.
#[derive(Clone, Debug)]
pub struct Settings {
    /// Each line with what ends it.
    lines: Vec<(Vec<u8>, Line)>,
}

fn trim(text: &[u8], within: Range<usize>) -> Range<usize> {
    let inside = &text[within.clone()];
    let start = within.start + inside.len() - inside.trim_ascii_start().len();
    start..(start + inside.trim_ascii().len())
}

fn understand(text: &[u8]) -> Line {
    // A remark begins with one of these. They do not occur in values.
    let end = text.iter().position(|b| matches!(b, b'#' | b';')).unwrap_or(text.len());
    let end = text.windows(2).position(|two| two == b"//").map_or(end, |remark| end.min(remark));
    let all = trim(text, 0..end);
    let inside = &text[all.clone()];
    if inside.is_empty() {
        return Line::Silent;
    }
    if inside.starts_with(b"[") && inside.ends_with(b"]") {
        return Line::Section(trim(text, all.start + 1..all.end - 1));
    }
    match inside.iter().position(|b| *b == b'=') {
        Some(at) if at > 0 => Line::Setting {
            name: trim(text, all.start..all.start + at),
            value: trim(text, all.start + at + 1..all.end),
        },
        _ => Line::Odd,
    }
}

impl Settings {
    pub fn read(bytes: &[u8]) -> Self {
        let lines = bytes.split_inclusive(|b| *b == b'\n');
        Self { lines: lines.map(|line| (line.to_vec(), understand(line))).collect() }
    }

    /// The name and the value of every setting, in the order of the file. Some names, such as
    /// `load_resource`, occur many times.
    pub fn iter(&self) -> impl Iterator<Item = (Text, Text)> {
        self.lines.iter().filter_map(|(text, line)| match line {
            Line::Setting { name, value } => {
                Some((Text(text[name.clone()].into()), Text(text[value.clone()].into())))
            }
            _ => None,
        })
    }

    /// The same with the section in front that each of them stands in. Those before the first section have an empty one.
    pub fn in_sections(&self) -> impl Iterator<Item = [Text; 3]> {
        let mut section = Text::default();
        self.lines.iter().filter_map(move |(text, line)| match line {
            Line::Section(name) => {
                section = Text(text[name.clone()].into());
                None
            }
            Line::Setting { name, value } => {
                let [name, value] = [name, value].map(|part| Text(text[part.clone()].into()));
                Some([section.clone(), name, value])
            }
            Line::Odd | Line::Silent => None,
        })
    }

    /// The value of a setting. If it is there more than once, the last one counts.
    pub fn get(&self, name: &str) -> Option<Text> {
        self.iter().filter(|(known, _)| known.is(name)).last().map(|(_, value)| value)
    }

    /// Gives the parameters that come from this file the values that a module has written there. What is no
    /// number is told and changes nothing.
    pub fn tune(&self, file: &str, module: &str, parameters: &mut Parameters) -> Vec<Problem> {
        let known: Vec<_> = (parameters.iter())
            .filter_map(|present| match present.parameter.origin {
                Origin::File(own, name) if own == file => {
                    Some((present.parameter.name.clone(), name))
                }
                _ => None,
            })
            .collect();
        let mut problems = vec![];
        for (parameter, name) in known {
            let written = self.last(name).or_else(|| self.last(other_spelling(name)?));
            let Some((line, text)) = written else {
                if let Some((_, value)) = UNWRITTEN.iter().find(|(known, _)| *known == name) {
                    // It is within the limits of the parameter.
                    let _ = parameters.set(By::Module(module.into()), &parameter, *value);
                }
                continue;
            };
            let number = text.show().parse::<f64>().ok().filter(|number| number.is_finite());
            let given = number.ok_or_else(|| {
                say!("{name} is {text:?}, which is no number", "{name} 是 {text:?}，不是数字")
            });
            let by = By::Module(module.into());
            if let Err(what) = given.and_then(|number| parameters.set(by, &parameter, number)) {
                let hint = say!("Write a number, such as 1.0.", "写一个数字，例如 1.0。");
                problems.push(Problem {
                    file: file.into(),
                    line: line as u32,
                    what: what.to_string(),
                    hint: hint.to_string(),
                });
            }
        }
        problems
    }

    /// The value that counts for a setting, and the line that it is on, counted from 1.
    fn last(&self, name: &str) -> Option<(usize, Text)> {
        self.lines.iter().enumerate().rev().find_map(|(n, (text, line))| match line {
            Line::Setting { name: own, value } if text[own.clone()] == *name.as_bytes() => {
                Some((n + 1, Text(text[value.clone()].into())))
            }
            _ => None,
        })
    }

    /// Changes the value of a setting where it stands, or adds a line for it at the end.
    pub fn set(&mut self, name: &str, value: &str) {
        let is_it = |(text, line): &&mut (Vec<u8>, Line)| matches!(line, Line::Setting { name: known, .. } if text[known.clone()] == *name.as_bytes());
        if let Some((text, line)) = self.lines.iter_mut().rev().find(is_it) {
            if let Line::Setting { value: place, .. } = line {
                text.splice(place.clone(), value.bytes());
            }
            *line = understand(text);
            return;
        }
        self.add(name, value);
    }

    /// Adds a line at the end.
    fn add(&mut self, name: &str, value: &str) {
        let windows = self.lines.first().is_some_and(|(text, _)| text.ends_with(b"\r\n"));
        let end = if windows { "\r\n" } else { "\n" };
        if let Some((text, _)) = self.lines.last_mut()
            && !text.ends_with(b"\n")
        {
            text.extend(end.bytes());
        }
        let text = format!("{name} = {value}{end}").into_bytes();
        let line = understand(&text);
        self.lines.push((text, line));
    }

    /// Adds a line for a setting in front of the first one that has one of these names, or at the end.
    pub fn insert(&mut self, before: &[&str], name: &str, value: &str) {
        let is_it = |(text, line): &(Vec<u8>, Line)| matches!(line, Line::Setting { name: own, .. } if before.iter().any(|name| text[own.clone()] == *name.as_bytes()));
        let Some(at) = self.lines.iter().position(is_it) else { return self.add(name, value) };
        self.add(name, value);
        let line = self.lines.pop().expect("it was just added");
        self.lines.insert(at, line);
    }

    /// Lines, counted from 1, that are neither a setting nor a remark nor the name of a section.
    pub fn odd(&self) -> impl Iterator<Item = usize> {
        let odd = |(at, (_, line)): (usize, &(_, Line))| (*line == Line::Odd).then_some(at + 1);
        self.lines.iter().enumerate().filter_map(odd)
    }

    pub fn write(&self) -> Vec<u8> {
        self.lines.iter().flat_map(|(text, _)| text).copied().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_changes_and_all_around_it_stays() {
        let text = "# hills\r\nmap_min_x   = -180\r\nmap_sea_direction = -40 #foam\r\n\r\n[EDIT]\r\nload_resource = a\r\nload_resource = b\r\nwhat is this\r\n";
        let mut settings = Settings::read(text.as_bytes());
        assert_eq!(settings.write(), text.as_bytes());
        assert_eq!(settings.get("map_sea_direction"), Some("-40".into()));
        assert_eq!(settings.iter().filter(|(name, _)| name.is("load_resource")).count(), 2);
        assert_eq!(settings.odd().collect::<Vec<_>>(), [8]);
        settings.set("map_sea_direction", "25");
        settings.set("num_hints", "12");
        let changed = text.replace("-40 #foam", "25 #foam") + "num_hints = 12\r\n";
        assert_eq!(String::from_utf8(settings.write()).unwrap(), changed);
    }

    #[test]
    fn a_line_comes_in_front_of_those_that_are_like_it() {
        let text = "a = 1\nload_resource = b\nload_resource = c\nlast = 1";
        let mut settings = Settings::read(text.as_bytes());
        settings.insert(&["load_resource", "other"], "load_mod_resource", "mine");
        settings.insert(&["nothing"], "more", "2");
        let written = String::from_utf8(settings.write()).unwrap();
        let wanted = "a = 1\nload_mod_resource = mine\nload_resource = b\nload_resource = c\nlast = 1\nmore = 2\n";
        assert_eq!(written, wanted);
    }

    #[test]
    fn a_module_gives_the_parameters_that_come_from_its_file() {
        use openwarband_table::Parameter;
        static LIST: [Parameter; 4] = [
            Parameter::number(
                "a.soak",
                0.8,
                [0.0, 10.0],
                Origin::File("module.ini", "soak"),
                || say!("Soaks.", "吸收。"),
            ),
            Parameter::number(
                "a.power",
                2.0,
                [0.0, 10.0],
                Origin::File("module.ini", "power"),
                || say!("Power.", "次方。"),
            ),
            Parameter::number(
                "a.other",
                1.0,
                [0.0, 10.0],
                Origin::File("other.ini", "soak"),
                || say!("Other.", "别的。"),
            ),
            Parameter::number("a.own", 1.0, [0.0, 10.0], Origin::Engine, || {
                say!("Own.", "自己的。")
            }),
        ];
        let mut parameters = Parameters::of(&LIST);
        let settings =
            Settings::read(b"soak = 0.3\r\nsoak = 0.5 # the last one counts\r\npower = much\r\n");
        let problems = settings.tune("module.ini", "Mine", &mut parameters);
        let values = ["a.soak", "a.power", "a.other", "a.own"].map(|name| parameters.value(name));
        assert_eq!(values, [0.5, 2.0, 1.0, 1.0]);
        assert_eq!(problems.len(), 1);
        assert_eq!((problems[0].file.as_str(), problems[0].line), ("module.ini", 3));
        assert!(problems[0].what.contains("power"), "{}", problems[0].what);
    }

    #[test]
    fn a_setting_may_be_written_in_two_ways() {
        use openwarband_table::Parameter;
        static LIST: [Parameter; 1] = [Parameter::number(
            "a.crush",
            2.4,
            [0.0, 10.0],
            Origin::File("module.ini", "crush_through_treshold"),
            || say!("Crush.", "打穿。"),
        )];
        let tuned = |text: &[u8]| {
            let mut parameters = Parameters::of(&LIST);
            assert!(Settings::read(text).tune("module.ini", "Mine", &mut parameters).is_empty());
            parameters.value("a.crush")
        };
        let [one, other] = ["crush_through_treshold = 3\n", "crush_through_threshold = 4\n"];
        assert_eq!([tuned(one.as_bytes()), tuned(other.as_bytes())], [3.0, 4.0]);
        // The usual one counts if both are there.
        assert_eq!(tuned([one, other].concat().as_bytes()), 3.0);
    }

    /// Native writes 0.25, and the program itself has 0.15.
    #[test]
    fn what_a_module_does_not_write_is_as_in_the_program_and_not_as_in_native() {
        use openwarband_table::Parameter;
        static LIST: [Parameter; 1] = [Parameter::number(
            "a.hours",
            0.25,
            [0.0, 10.0],
            Origin::File("module.ini", "time_multiplier"),
            || say!("Hours.", "小时。"),
        )];
        let tuned = |text: &[u8]| {
            let mut parameters = Parameters::of(&LIST);
            assert!(Settings::read(text).tune("module.ini", "Mine", &mut parameters).is_empty());
            parameters.value("a.hours")
        };
        assert_eq!([tuned(b"time_multiplier = 0.3\n"), tuned(b"other = 1\n")], [0.3, 0.15]);
    }
}
