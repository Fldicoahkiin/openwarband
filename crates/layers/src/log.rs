//! Who has changed what.

use serde::Serialize;
use std::collections::BTreeMap;

/// What a plugin has done to something.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    /// It has this value now.
    Set(String),
    /// It is there now, made after something else or from nothing.
    New(Option<String>),
    Removed,
    /// A row that was put into a list, or taken out of it.
    Added(String),
    Dropped(String),
    /// Operations before or behind those that are there.
    Before(usize),
    After(usize),
}

/// One change, and where the plugin says so.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Change {
    /// What was changed, such as `itm_long_sword.value`.
    pub path: String,
    /// The thing or the file that the path begins with. Names can have dots in them.
    #[serde(skip)]
    pub thing: String,
    pub plugin: String,
    /// The file with the name of the plugin in front, and the line.
    pub file: String,
    pub line: u32,
    pub effect: Effect,
}

/// Several plugins that do not want the same.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Conflict {
    pub path: String,
    /// All that was said about it, in the order in which it was done.
    pub changes: Vec<Change>,
    /// Whose word counts.
    pub counts: String,
}

/// Whether a path is the same as another one, or something within it.
pub fn within(path: &str, outer: &str) -> bool {
    path.strip_prefix(outer).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

/// Where plugins contradict each other.
pub fn conflicts(changes: &[Change]) -> Vec<Conflict> {
    /// What has been done so far, by the path and, for lists, by the row that came or went.
    type Done<'a> = BTreeMap<(&'a str, &'a str), Vec<&'a Change>>;
    let mut done = Done::new();
    let mut found: BTreeMap<&str, Vec<&Change>> = BTreeMap::new();
    for second in changes {
        let path = &*second.path;
        let row = match &second.effect {
            Effect::Added(row) | Effect::Dropped(row) => row,
            _ => "",
        };
        let mut against: Vec<&Change> = vec![];
        // Nothing within something that is gone counts.
        let ends = path.match_indices('.').map(|(at, _)| at).chain([path.len()]);
        for end in ends.filter(|end| *end >= second.thing.len().min(path.len())) {
            if second.effect == Effect::Removed {
                break;
            }
            let outer = done.get(&(&path[..end], "")).into_iter().flatten();
            against.extend(outer.filter(|first| first.effect == Effect::Removed));
        }
        match &second.effect {
            // The whole of something replaces all that was done within it.
            Effect::Set(_) | Effect::Removed => {
                let inside =
                    done.range((path, "")..).take_while(|((own, _), _)| own.starts_with(path));
                let inside = inside.filter(|((own, _), _)| within(own, path));
                against.extend(inside.flat_map(|(_, changes)| changes).filter(|first| {
                    first.effect != second.effect && first.effect != Effect::Removed
                }));
            }
            Effect::Added(_) | Effect::Dropped(_) => {
                let same = done.get(&(path, row)).into_iter().flatten();
                against.extend(same.filter(|first| {
                    matches!(first.effect, Effect::Added(_))
                        != matches!(second.effect, Effect::Added(_))
                }));
            }
            _ => {}
        }
        for first in against.into_iter().filter(|first| first.plugin != second.plugin) {
            // The narrower of the two says what it is about.
            let narrow = if first.path.len() > path.len() { &*first.path } else { path };
            let all = found.entry(narrow).or_default();
            for change in [first, second] {
                if !all.contains(&change) {
                    all.push(change);
                }
            }
        }
        done.entry((path, row)).or_default().push(second);
    }
    let conflict = |(path, changes): (&str, Vec<&Change>)| {
        let gone = changes.iter().find(|change| change.effect == Effect::Removed);
        let counts = gone.or(changes.last()).map(|change| change.plugin.clone());
        Conflict {
            path: path.to_owned(),
            changes: changes.into_iter().cloned().collect(),
            counts: counts.unwrap_or_default(),
        }
    };
    found.into_iter().map(conflict).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(plugin: &str, path: &str, effect: Effect) -> Change {
        let thing = path.split('.').next().unwrap().to_owned();
        Change {
            path: path.into(),
            thing,
            plugin: plugin.into(),
            file: String::new(),
            line: 1,
            effect,
        }
    }

    fn set(plugin: &str, path: &str, value: &str) -> Change {
        change(plugin, path, Effect::Set(value.into()))
    }

    fn told(changes: &[Change]) -> Vec<(String, String)> {
        conflicts(changes).into_iter().map(|c| (c.path, c.counts)).collect()
    }

    #[test]
    fn only_those_who_want_something_else_contradict_each_other() {
        let same = [set("a", "itm_x.value", "5"), set("b", "itm_x.value", "5")];
        assert_eq!(told(&same), []);
        let other = [set("a", "itm_x.value", "5"), set("b", "itm_x.weight", "5")];
        assert_eq!(told(&other), []);
        let both = [set("a", "itm_x.value", "5"), set("b", "itm_x.value", "6")];
        assert_eq!(told(&both), [("itm_x.value".into(), "b".into())]);
        assert_eq!(told(&[set("a", "itm_x.value", "5"), set("a", "itm_x.value", "6")]), []);
        // One name is the start of the other.
        let near = [set("a", "itm_x.value", "5"), set("b", "itm_x.val", "6")];
        assert_eq!(told(&near), []);
    }

    #[test]
    fn a_whole_replaces_what_was_done_within_it_and_not_the_other_way_round() {
        let front = change("a", "script_x.run", Effect::Before(2));
        let whole = set("b", "script_x.run", "3 operations");
        assert_eq!(told(&[front.clone(), whole.clone()]), [("script_x.run".into(), "b".into())]);
        assert_eq!(told(&[whole, front]), []);
        let skill = set("a", "trp_x.skills.skl_riding", "4");
        let skills = set("b", "trp_x.skills", "6 rows");
        let found = told(&[skill, skills]);
        assert_eq!(found, [("trp_x.skills.skl_riding".into(), "b".into())]);
    }

    #[test]
    fn nothing_counts_about_something_that_was_taken_away() {
        let gone = change("a", "itm_x", Effect::Removed);
        let value = set("b", "itm_x.value", "5");
        for changes in [[gone.clone(), value.clone()], [value, gone.clone()]] {
            assert_eq!(told(&changes), [("itm_x.value".into(), "a".into())]);
        }
        assert_eq!(told(&[gone.clone(), Change { plugin: "b".into(), ..gone }]), []);
    }

    #[test]
    fn a_row_that_one_adds_and_another_takes_out_is_a_conflict() {
        let add = change("a", "trp_x.items", Effect::Added("itm_a".into()));
        let drop = change("b", "trp_x.items", Effect::Dropped("itm_a".into()));
        assert_eq!(told(&[add.clone(), drop]), [("trp_x.items".into(), "b".into())]);
        let other = change("b", "trp_x.items", Effect::Dropped("itm_b".into()));
        assert_eq!(told(&[add, other]), []);
    }
}
