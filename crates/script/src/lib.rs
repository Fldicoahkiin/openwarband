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

mod machine;
mod numbers;
mod operation;
mod places;
mod program;
mod slots;
mod state;
mod text;
mod words;

pub use machine::{Event, Handed, Machine, Missing, Stopped, Texts};
pub use operation::{Operation, Parameter, named, operation, operations};
pub use program::{Part, Program};
pub use state::{Kind, Position, Slots, State};

/// What the engine can do.
const OPERATIONS: [&[(u32, machine::Does)]; 4] =
    [numbers::OPERATIONS, places::OPERATIONS, slots::OPERATIONS, words::OPERATIONS];
