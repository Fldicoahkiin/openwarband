//! Operations with slots: numbers that a module keeps with every troop, party and so on.

use crate::{
    machine::{Does, Given, Machine},
    state::Kind,
};
use openwarband_words::say;

fn set(machine: &mut Machine, given: Given, kind: Kind) -> bool {
    let (thing, slot, value) =
        (machine.get(given, 0), machine.get(given, 1), machine.get(given, 2));
    // Slots are made up to the one that is written.
    let more = machine.state.slots(kind).lacks(thing, slot, value);
    if machine.claim(&[more], size_of::<i64>()).is_none() {
        return false;
    }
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

/// Slots that a thing can have by the numbers of WSE.
const SLOTS: i64 = 1 << 20;

fn is_above(machine: &mut Machine, given: Given, kind: Kind) -> bool {
    let thing = machine.get(given, 0);
    let things = machine.state.slots(kind).things();
    if !usize::try_from(thing).is_ok_and(|thing| thing < things) {
        if kind != Kind::Team {
            let (en, zh) = kind.names();
            machine.wrong(say!("there is no {en} {thing}", "没有编号是 {thing} 的{zh}"));
        }
        return false;
    }
    (0..SLOTS).contains(&machine.get(given, 1)) && compare(machine, given, kind).is_gt()
}

macro_rules! slots {
    ($($name:literal $kind:ident),*) => {
        &[$(
            (concat!($name, "_set_slot"), |m, v| set(m, v, Kind::$kind)),
            (concat!($name, "_get_slot"), |m, v| get(m, v, Kind::$kind)),
            (concat!($name, "_slot_eq"), |m, v| compare(m, v, Kind::$kind).is_eq()),
            (concat!($name, "_slot_ge"), |m, v| compare(m, v, Kind::$kind).is_ge()),
            (concat!($name, "_slot_gt"), |m, v| is_above(m, v, Kind::$kind)),
        )*]
    };
}

pub(crate) const OPERATIONS: &[(&str, Does)] = slots!(
    "troop" Troop,
    "party" Party,
    "faction" Faction,
    "scene" Scene,
    "party_template" Template,
    "agent" Agent,
    "quest" Quest,
    "item" Item,
    "player" Player,
    "team" Team,
    "scene_prop" Prop
);
