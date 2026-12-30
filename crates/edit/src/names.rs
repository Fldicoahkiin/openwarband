//! What the tables of a module have, by name.

use crate::{Problem, Result, What};
use openwarband_assets::{Library, Object, ObjectKind};
use openwarband_words::say;

/// The names that can be put into a scene of a module, in the order of its tables.
#[derive(Clone, Debug, Default)]
pub struct Names {
    pub props: Vec<String>,
    pub items: Vec<String>,
    pub plants: Vec<String>,
    /// Kinds of ground.
    pub grounds: Vec<String>,
}

/// Something that the tables have.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Known<'a> {
    pub kind: ObjectKind,
    pub name: &'a str,
    /// Its position in the table.
    pub number: u32,
}

/// How far two names are apart: letters that have to be put in, taken out or changed.
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut corner = std::mem::replace(&mut row[0], i + 1);
        for (j, y) in b.iter().enumerate() {
            let changed = corner + usize::from(x != *y);
            corner = row[j + 1];
            row[j + 1] = changed.min(corner + 1).min(row[j] + 1);
        }
    }
    row[b.len()]
}

impl Names {
    pub fn new(library: &Library) -> Self {
        Self {
            props: library.props.iter().map(|prop| prop.name.clone()).collect(),
            items: library.items.iter().map(|item| item.id.clone()).collect(),
            plants: library.plants.iter().map(|plant| plant.name.clone()).collect(),
            grounds: library.grounds.iter().map(|ground| ground.name.clone()).collect(),
        }
    }

    fn table(&self, kind: ObjectKind) -> &[String] {
        match kind {
            ObjectKind::Prop => &self.props,
            ObjectKind::Item => &self.items,
            ObjectKind::Plant => &self.plants,
            ObjectKind::Entry | ObjectKind::Passage | ObjectKind::Unused => &[],
        }
    }

    pub fn find(&self, kind: ObjectKind, name: &str) -> Option<Known<'_>> {
        let table = self.table(kind);
        let number = table.iter().position(|known| known.eq_ignore_ascii_case(name))?;
        Some(Known { kind, name: &table[number], number: number as u32 })
    }

    /// Everything that can be put into a scene by its name.
    pub fn all(&self) -> impl Iterator<Item = Known<'_>> {
        [ObjectKind::Prop, ObjectKind::Item, ObjectKind::Plant].into_iter().flat_map(|kind| {
            let names = self.table(kind).iter().enumerate();
            names.map(move |(i, name)| Known { kind, name, number: i as u32 })
        })
    }

    /// Something that has a name and no kind.
    pub fn any(&self, name: &str) -> Option<Known<'_>> {
        let kinds = [ObjectKind::Prop, ObjectKind::Item, ObjectKind::Plant];
        kinds.into_iter().find_map(|kind| self.find(kind, name))
    }

    /// Kind, name and number of what is to be put into a scene.
    pub fn resolve(&self, what: &What) -> Result<(ObjectKind, String, u32)> {
        match what {
            What::Entry(_) => Ok((ObjectKind::Entry, String::new(), 0)),
            What::Passage(_) => Ok((ObjectKind::Passage, String::new(), 0)),
            // Whoever names the kind may want something that the tables do not have.
            What::Named(Some(kind), name) => {
                let number = self.find(*kind, name).map_or(0, |known| known.number);
                Ok((*kind, name.clone(), number))
            }
            What::Named(None, name) => match self.any(name) {
                Some(known) => Ok((known.kind, known.name.to_owned(), known.number)),
                None => Err(self.unknown(name)),
            },
        }
    }

    /// What an object is, so that [`Self::resolve`] gives the same again.
    pub fn what(&self, object: &Object) -> What {
        match object.kind {
            ObjectKind::Entry => What::Entry(object.entry),
            ObjectKind::Passage => What::Passage(object.variation),
            kind => {
                let known = self.any(&object.name);
                let plain = known.is_some_and(|k| k.kind == kind && k.name == object.name);
                What::Named((!plain).then_some(kind), object.name.clone())
            }
        }
    }

    fn unknown(&self, name: &str) -> Problem {
        let tables = [&self.props, &self.items, &self.plants];
        let close = close(name, tables.into_iter().flatten());
        Problem::new(
            "unknown_name",
            say!(
                "there is no prop, item or plant named {name}",
                "没有叫 {name} 的物件、物品或植物"
            ),
            match close.is_empty() {
                false => say!("did you mean {close}?", "是不是 {close}？"),
                true => say!(
                    "look for a part of its name in the tables of the module",
                    "用名称的一部分在模组的表里找"
                ),
            },
        )
    }

    /// The number of a kind of ground, with its name as the table has it.
    pub fn ground(&self, name: &str) -> Result<(u32, &str)> {
        let found = self.grounds.iter().position(|known| known.eq_ignore_ascii_case(name));
        let number = found.ok_or_else(|| {
            let known = self.grounds.join(", ");
            Problem::new(
                "unknown_ground",
                say!("there is no kind of ground named {name}", "没有叫 {name} 的地面"),
                say!("there are {known}", "有的是 {known}"),
            )
        })?;
        Ok((number as u32, &self.grounds[number]))
    }
}

/// Up to three names that somebody may have meant.
fn close<'a>(name: &str, names: impl Iterator<Item = &'a String>) -> String {
    let wanted = name.to_ascii_lowercase();
    let mut found: Vec<(usize, &String)> = names
        .filter_map(|known| {
            let other = known.to_ascii_lowercase();
            let part = other.contains(&wanted) || wanted.contains(&other);
            let far = distance(&wanted, &other);
            (part || far <= 1 + wanted.len() / 4).then_some((far, known))
        })
        .collect();
    found.sort();
    found.iter().take(3).map(|(_, name)| name.as_str()).collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> Names {
        let list = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
        Names {
            props: list(&["spr_barrel", "spr_barrel_b", "spr_tent"]),
            items: list(&["itm_axe"]),
            plants: list(&["oak"]),
            grounds: list(&["turf", "path"]),
        }
    }

    #[test]
    fn a_name_is_enough_to_know_the_kind_and_the_number() {
        let resolve = |name: &str| names().resolve(&What::Named(None, name.into())).unwrap();
        assert_eq!(resolve("SPR_Tent"), (ObjectKind::Prop, "spr_tent".into(), 2));
        assert_eq!(resolve("oak"), (ObjectKind::Plant, "oak".into(), 0));
    }

    #[test]
    fn an_unknown_name_brings_up_those_that_are_close() {
        let error = |name: &str| names().resolve(&What::Named(None, name.into())).unwrap_err();
        assert!(error("spr_barel").help().en.contains("spr_barrel"), "{}", error("spr_barel"));
        assert!(error("tent").help().zh.contains("spr_tent"));
        assert!(error("xyz").help().en.contains("look for"));
        assert_eq!([distance("abc", "abc"), distance("abc", "axc"), distance("", "ab")], [0, 1, 2]);
    }
}
