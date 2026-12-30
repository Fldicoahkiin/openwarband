//! The operations that scripts are made of: numbers, names, and what they take.

use std::{collections::HashMap, sync::LazyLock};

/// A value that an operation takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parameter {
    pub name: &'static str,
    /// The operation writes it.
    pub written: bool,
    pub optional: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Operation {
    /// As it stands in the files of a module, without flags.
    pub code: u32,
    pub name: &'static str,
    /// It is a condition, or can fail for another reason.
    pub fails: bool,
    /// WSE2 has added it.
    pub added: bool,
    pub takes: Vec<Parameter>,
}

fn read(line: &'static str) -> Option<Operation> {
    let mut words = line.split(' ');
    let code = words.next()?.parse().ok()?;
    let (name, marks) = (words.next()?, words.next()?);
    let parameter = |word: &'static str| {
        let (word, optional) = word.strip_suffix('?').map_or((word, false), |word| (word, true));
        let (name, written) = word.strip_prefix('=').map_or((word, false), |word| (word, true));
        Parameter { name, written, optional }
    };
    Some(Operation {
        code,
        name,
        fails: marks.contains('f'),
        added: marks.contains('w'),
        takes: words.map(parameter).collect(),
    })
}

static OPERATIONS: LazyLock<Vec<Operation>> =
    LazyLock::new(|| include_str!("operations.txt").lines().filter_map(read).collect());

static BY_CODE: LazyLock<HashMap<u32, usize>> = LazyLock::new(|| {
    OPERATIONS.iter().enumerate().map(|(at, operation)| (operation.code, at)).collect()
});

/// All operations that are known, whether the engine can do them or not.
pub fn operations() -> &'static [Operation] {
    &OPERATIONS
}

/// The place of an operation in the list of all of them.
pub(crate) fn place(code: u32) -> Option<usize> {
    BY_CODE.get(&code).copied()
}

pub fn operation(code: u32) -> Option<&'static Operation> {
    place(code).map(|at| &OPERATIONS[at])
}

static BY_NAME: LazyLock<HashMap<&str, usize>> = LazyLock::new(|| {
    OPERATIONS.iter().zip(0..).map(|(operation, at)| (operation.name, at)).collect()
});

/// The same by its name.
pub(crate) fn place_of(name: &str) -> Option<usize> {
    BY_NAME.get(name).copied()
}

pub fn named(name: &str) -> Option<&'static Operation> {
    place_of(name).map(|at| &OPERATIONS[at])
}

/// The numbers of those that have to do with the order in which others run.
pub(crate) mod code {
    pub const CALL: u32 = 1;
    pub const END: u32 = 3;
    pub const TRY: u32 = 4;
    pub const ELSE: u32 = 5;
    pub const FOR_RANGE: u32 = 6;
    pub const FOR_RANGE_BACK: u32 = 7;
    pub const BREAK: u32 = 8;
    pub const CONTINUE: u32 = 9;
    pub const FOR_PARTIES: u32 = 11;
    pub const FOR_AGENTS: u32 = 12;
    pub const FOR_PROPS: u32 = 16;
    pub const FOR_PLAYERS: u32 = 17;
    pub const FOR_KEYS: u32 = 18;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_says_what_operations_take() {
        assert!(operations().len() > 1500);
        let get = named("troop_get_slot").unwrap();
        assert_eq!((get.code, get.fails, get.added), (520, false, false));
        let names: Vec<_> = get.takes.iter().map(|taken| (taken.name, taken.written)).collect();
        assert_eq!(names, [("destination", true), ("troop_id", false), ("slot_no", false)]);
        assert!(operation(2311).unwrap().fails);
        assert!(operation(5108).unwrap().added);
        assert!(operation(1675).unwrap().takes[2].optional);
    }
}
