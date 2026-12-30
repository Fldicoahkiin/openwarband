//! Runs the scripts of a module by the rules of the original.
//!
//! ```
//! use openwarband_module::Block;
//! use openwarband_script::{Machine, Program, State, Texts};
//!
//! // Adds 2 to register 0 three times.
//! let mut block = Block::default();
//! let (local, register) = (17 << 56, 1 << 56);
//! block.push(6, [local, 0, 3]);
//! block.push(2105, [register, 2]);
//! block.push(3, []);
//! let mut program = Program::default();
//! let part = program.add("thrice", &block);
//! let mut machine = Machine::new(program, Texts::default(), State::default());
//! assert!(machine.run(part, &[]));
//! assert_eq!(machine.state.registers[0], 6);
//! ```

mod agents;
mod answers;
mod battle;
mod campaign;
mod containers;
mod expression;
mod files;
mod floats;
mod hooks;
mod machine;
mod map;
mod md5;
mod numbers;
mod objects;
mod operation;
mod outside;
mod parameters;
mod parties;
mod places;
mod program;
mod realms;
mod save;
mod screens;
mod slots;
mod state;
mod steps;
mod strings;
mod teams;
mod text;
mod triggers;
mod troops;
mod words;

pub use answers::Answers;
pub use battle::{Record, Stage, Template as MissionTemplate};
pub use campaign::{
    AT_HAND, About, Campaign, Data, Faction, Item, Names, Party, Quest, Skill, Stack, Template,
    Thing, Troop,
};
pub use hooks::{Enter, HookId, Operate, OperationHook, ScriptHook, TriggerHook};
pub use machine::{Called, Event, Handed, Machine, Missing, Mistake, Stopped, Texts};
pub use map::{Ground, Map};
pub use operation::{Operation, Parameter, named, operation, operations};
pub use outside::{Keys, Options};
pub use parameters::{PARAMETERS, Rules};
pub use program::{Part, Program};
pub use state::{Kind, Position, Slots, State};
pub use triggers::{Happened, Place};

/// What the engine can do.
const OPERATIONS: [&[(&str, machine::Does)]; 16] = [
    agents::OPERATIONS,
    agents::FACTORS.as_flattened(),
    containers::OPERATIONS,
    floats::OPERATIONS,
    numbers::OPERATIONS,
    outside::OPERATIONS,
    parties::OPERATIONS,
    places::OPERATIONS,
    realms::OPERATIONS,
    screens::OPERATIONS,
    slots::OPERATIONS,
    strings::OPERATIONS,
    teams::OPERATIONS,
    triggers::OPERATIONS,
    troops::OPERATIONS,
    words::OPERATIONS,
];

/// Whether an operation belongs to a battle or a visit, so that it does something only while one goes on.
pub fn is_of_missions(name: &str) -> bool {
    let all = [agents::OPERATIONS, agents::FACTORS.as_flattened(), teams::OPERATIONS];
    name == "try_for_agents" || all.into_iter().flatten().any(|(own, _)| *own == name)
}

/// Loops over things that the engine has. The functions give the thing behind the last one, or the first one.
/// Whatever they pick from, such as people near a place, they read from the values of the loop. The flag says
/// whether the first of these values is the variable for the number of the thing.
const LOOPS: &[(&str, bool, machine::Next)] = &[
    ("try_for_parties", true, |m, _, last| m.state.campaign.party_after(last)),
    ("try_for_agents", true, teams::EACH_AGENT),
    ("try_for_dict_keys", false, containers::next_key),
];
