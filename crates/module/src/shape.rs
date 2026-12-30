//! What a table and its rows can have.

use crate::layout::{Count, Part};

pub use crate::layout::Kind;

/// How many rows a list has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    /// Any number of them.
    Free,
    Always(usize),
    /// As many as another list of the table.
    Like(&'static str),
}

#[derive(Clone, Copy, Debug)]
pub enum What {
    Value(Kind),
    Rows(Shape, Size),
}

/// The fields and lists of a table or of the rows of a list, by their names in the [layout](crate::layout()).
#[derive(Clone, Copy, Debug)]
pub struct Shape(pub(crate) &'static [Part]);

impl Shape {
    /// All of them in the order of the file, also those that only some rows have.
    pub fn all(self) -> Vec<(&'static str, What)> {
        let mut all: Vec<(&'static str, What)> = vec![];
        let mut add = |name, what| {
            if !all.iter().any(|(known, _)| *known == name) {
                all.push((name, what));
            }
        };
        for part in self.0 {
            match part {
                Part::Field(name, kind) => add(name, What::Value(*kind)),
                Part::List { name, count, row } => {
                    let size = match count {
                        Count::Told | Count::ToTheEnd => Size::Free,
                        Count::Always(count) => Size::Always(*count),
                        Count::LikeOther(other) => Size::Like(other),
                    };
                    add(name, What::Rows(Self(row), size));
                }
                Part::If { then, .. } => {
                    Self(then).all().into_iter().for_each(|(name, what)| add(name, what));
                }
                Part::Space(_) | Part::Fixed(_) | Part::HowMany(_) => {}
            }
        }
        all
    }

    pub fn get(self, name: &str) -> Option<(&'static str, What)> {
        self.all().into_iter().find(|(known, _)| *known == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read;

    #[test]
    fn a_shape_has_the_fields_that_only_some_rows_have() {
        let text = "partytemplatesfile version 1\n1\npt_none none 2 0 1 7 -1 -1 -1 -1 -1 -1 \n";
        let table = read("party_templates.txt", text.into()).unwrap();
        let Some((_, What::Rows(template, Size::Free))) = table.shape().get("templates") else {
            panic!("{:?}", table.shape())
        };
        let Some((_, What::Rows(member, Size::Always(6)))) = template.get("members") else {
            panic!("{template:?}")
        };
        let names: Vec<_> = member.all().into_iter().map(|(name, _)| name).collect();
        assert_eq!(names, ["troop", "least", "most", "flags"]);
    }
}
