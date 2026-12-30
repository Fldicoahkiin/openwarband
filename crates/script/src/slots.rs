//! Operations with slots: numbers that a module keeps with every troop, party and so on.
//!
//! The four groups have the same order, so the kind follows from the number of the operation.

use crate::{
    machine::{Does, Given, Machine},
    state::Kind,
};

fn set(machine: &mut Machine, given: Given, kind: Kind) -> bool {
    let (thing, slot, value) =
        (machine.get(given, 0), machine.get(given, 1), machine.get(given, 2));
    machine.state.slots_mut(kind).set(thing, slot, value);
    true
}

/// A slot of something that is not there is 0.
fn get(machine: &mut Machine, given: Given, kind: Kind) -> bool {
    let value = machine.state.slots(kind).get(machine.get(given, 1), machine.get(given, 2));
    machine.put(given, 0, value);
    true
}

fn compare(machine: &Machine, given: Given, kind: Kind) -> std::cmp::Ordering {
    let value = machine.state.slots(kind).get(machine.get(given, 0), machine.get(given, 1));
    value.cmp(&machine.get(given, 2))
}

macro_rules! slots {
    ($($at:literal $kind:ident),*) => {
        &[$(
            (500 + $at, |m, v| set(m, v, Kind::$kind)),
            (520 + $at, |m, v| get(m, v, Kind::$kind)),
            (540 + $at, |m, v| compare(m, v, Kind::$kind).is_eq()),
            (560 + $at, |m, v| compare(m, v, Kind::$kind).is_ge()),
        )*]
    };
}

pub(crate) const OPERATIONS: &[(u32, Does)] = slots!(
    0 Troop, 1 Party, 2 Faction, 3 Scene, 4 Template, 5 Agent, 6 Quest, 7 Item, 8 Player, 9 Team, 10 Prop
);
