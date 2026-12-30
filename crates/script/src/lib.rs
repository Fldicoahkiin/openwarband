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

mod answers;
mod campaign;
mod hooks;
mod machine;
mod map;
mod numbers;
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
mod text;
mod triggers;
mod troops;
mod words;

pub use answers::Answers;
pub use campaign::{
    AT_HAND, About, Campaign, Data, Faction, Item, Names, Party, Quest, Stack, Template, Thing,
    Troop,
};
pub use hooks::{Enter, HookId, Operate, OperationHook, ScriptHook, TriggerHook};
pub use machine::{Event, Handed, Machine, Missing, Stopped, Texts};
pub use map::{Ground, Map};
pub use operation::{Operation, Parameter, named, operation, operations};
pub use outside::{Keys, Options};
pub use parameters::{PARAMETERS, Rules};
pub use program::{Part, Program};
pub use state::{Kind, Position, Slots, State};
pub use triggers::Place;

/// What the engine can do.
const OPERATIONS: [&[(&str, machine::Does)]; 10] = [
    numbers::OPERATIONS,
    outside::OPERATIONS,
    parties::OPERATIONS,
    places::OPERATIONS,
    realms::OPERATIONS,
    screens::OPERATIONS,
    slots::OPERATIONS,
    triggers::OPERATIONS,
    troops::OPERATIONS,
    words::OPERATIONS,
];
