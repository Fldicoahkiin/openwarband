//! What the start-up scripts of props say about light.
//!
//! A prop such as `spr_light` is nothing but a script that adds a light. The scripts are lists of
//! operations with the numbers of `header_operations.py` in the public module system. This runs the
//! few that decide on lights and particles, and says which others it met.

use crate::{Result, tables::Words};
use std::collections::HashMap;

/// `ti_on_scene_prop_init`
const START: f32 = -40.0;
/// Set on an operation whose outcome counts the other way around.
const NEGATED: u64 = 0x8000_0000;
/// The upper 8 bits of a number say what it stands for.
const KIND: u32 = 56;
const REGISTER: u64 = 1;
const VARIABLE: u64 = 17;
/// Operations that one prop runs. The longest scripts of the game have some dozens.
const MOST_RUN: usize = 10_000;
/// Different operations that are listed as not understood.
const MOST_UNKNOWN: usize = 100;

#[derive(Clone, Debug, PartialEq)]
struct Operation {
    code: u64,
    values: Vec<u64>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Trigger {
    interval: f32,
    operations: Vec<Operation>,
}

impl Trigger {
    pub fn parse(words: &mut Words) -> Result<Self> {
        let interval = words.number()?;
        let operation = |words: &mut Words| {
            let code = words.number()?;
            let count: usize = words.number()?;
            // Negative numbers are written as they are.
            let value = |words: &mut Words| words.number::<i128>().map(|v| v as u64);
            let values = (0..count).map(|_| value(words)).collect::<Result<_>>()?;
            Ok(Operation { code, values })
        };
        let count: usize = words.number()?;
        let operations = (0..count).map(|_| operation(words)).collect::<Result<_>>()?;
        Ok(Self { interval, operations })
    }
}

/// A light that a prop adds to the scene.
#[derive(Clone, Debug, PartialEq)]
pub struct PropLight {
    /// The light that a white surface shows a metre away from it.
    pub color: [f32; 3],
    /// Metres from the prop, along the axes of the prop.
    pub offset: [f32; 3],
    /// Share by which it flickers, from 0 to 1.
    pub flicker: f32,
}

/// What came out of a prop's start-up script.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Started {
    pub lights: Vec<PropLight>,
    /// Particle systems by their number, with the place of each.
    pub particles: Vec<(u32, [f32; 3])>,
    /// Operations that nothing here understands.
    pub unknown: Vec<u64>,
    /// How many operations it had.
    pub operations: usize,
}

struct Machine {
    values: HashMap<u64, i64>,
    /// Numbers in scripts are whole. This many of them make one.
    unit: f32,
    scale: [f32; 3],
    hour: i64,
    color: [f32; 3],
    offset: [f32; 3],
    out: Started,
}

impl Machine {
    fn get(&self, value: u64) -> i64 {
        match value >> KIND {
            REGISTER | VARIABLE => self.values.get(&value).copied().unwrap_or(0),
            _ => value.cast_signed(),
        }
    }

    /// Runs an operation. Conditions return whether they hold.
    fn run(&mut self, code: u64, values: &[u64]) -> Option<bool> {
        let number = |machine: &Self, i: usize| values.get(i).map_or(0, |&v| machine.get(v));
        let place = values.first().copied().unwrap_or(0);
        let triple = |machine: &Self| [0, 1, 2].map(|i| number(machine, i) as f32);
        match code {
            // assign
            2133 => _ = self.values.insert(place, number(self, 1)),
            // val_add, val_sub, val_mul, val_div, and store_ for each of them
            2105..=2108 | 2120..=2123 => {
                let first = if code < 2120 { 0 } else { 1 };
                let (a, b) = (number(self, first), number(self, first + 1));
                let result = match code {
                    2105 | 2120 => a.wrapping_add(b),
                    2106 | 2121 => a.wrapping_sub(b),
                    2107 | 2122 => a.wrapping_mul(b),
                    _ => a.checked_div(b).unwrap_or(0),
                };
                self.values.insert(place, result);
            }
            // set_fixed_point_multiplier
            2124 => self.unit = number(self, 0).max(1) as f32,
            // position_get_scale_x, _y and _z. The only position in these scripts is the prop's.
            735..=737 => {
                let scale = self.scale[code as usize - 735];
                self.values.insert(place, (scale * self.unit) as i64);
            }
            // store_time_of_day
            2271 => _ = self.values.insert(place, self.hour),
            // is_currently_night
            2273 => return Some(!(5..21).contains(&self.hour)),
            // ge, eq, gt, is_between
            30 => return Some(number(self, 0) >= number(self, 1)),
            31 => return Some(number(self, 0) == number(self, 1)),
            32 => return Some(number(self, 0) > number(self, 1)),
            33 => return Some((number(self, 1)..number(self, 2)).contains(&number(self, 0))),
            // set_current_color counts in hundredths. The module system calls 255 a whole, but lamps of 255
            // shine with 2.55 in the shaders, as pictures of rooms show.
            1950 => self.color = triple(self).map(|v| v / 100.0),
            // set_position_delta, in centimetres
            1955 => self.offset = triple(self).map(|v| v / 100.0),
            // add_point_light, add_point_light_to_entity
            1960 | 1961 => self.out.lights.push(PropLight {
                color: self.color,
                offset: self.offset,
                flicker: (number(self, 0) as f32 / 100.0).clamp(0.0, 1.0),
            }),
            // particle_system_add_new
            1965 => self.out.particles.push(((place & 0xffff_ffff) as u32, self.offset)),
            // store_trigger_param_1, prop_instance_get_scale, get_trigger_object_position: the prop
            // that the script belongs to is the only one there is.
            2071 | 1852 | 702 => {}
            // Sounds, bursts of particles, moves of a position for them, hit points, and banners.
            600 | 700 | 721 | 722 | 1968 | 1969 | 1814 | 1982 | 521 => {}
            _ if self.out.unknown.len() >= MOST_UNKNOWN || self.out.unknown.contains(&code) => {}
            _ => self.out.unknown.push(code),
        }
        None
    }
}

/// Runs a prop's start-up script at an hour of the day.
pub(crate) fn start(triggers: &[Trigger], scale: [f32; 3], hour: u32) -> Started {
    let mut machine = Machine {
        values: HashMap::new(),
        unit: 100.0,
        scale,
        hour: i64::from(hour),
        color: [1.0; 3],
        offset: [0.0; 3],
        out: Started::default(),
    };
    for trigger in triggers.iter().filter(|trigger| trigger.interval == START) {
        machine.offset = [0.0; 3];
        // For each open block, whether what follows runs, and whether an else would still run.
        let mut blocks: Vec<(bool, bool)> = vec![(true, false)];
        for Operation { code, values } in &trigger.operations {
            if machine.out.operations == MOST_RUN {
                return machine.out;
            }
            machine.out.operations += 1;
            let runs = blocks.last().is_some_and(|block| block.0);
            match code {
                // try_begin
                4 => blocks.push((runs, runs)),
                // else_try
                5 => {
                    if let Some(block) = blocks.last_mut() {
                        *block = (block.1 && !block.0, block.1 && !block.0);
                    }
                }
                // try_end
                3 if blocks.len() > 1 => _ = blocks.pop(),
                _ if runs => {
                    let holds = machine.run(code & !NEGATED, values);
                    if holds == Some(code & NEGATED != 0)
                        && let Some(block) = blocks.last_mut()
                    {
                        block.0 = false;
                    }
                }
                _ => {}
            }
        }
    }
    machine.out
}

#[cfg(test)]
mod tests {
    use super::*;

    const V: u64 = VARIABLE << KIND;

    fn started(text: &str, scale: f32, hour: u32) -> Started {
        let trigger = Trigger::parse(&mut Words::new(text)).unwrap();
        start(&[trigger], [scale; 3], hour)
    }

    /// A light whose red is the scale of its prop, after a condition about the night.
    fn lamp(condition: u64) -> String {
        format!(
            "-40.0 7 {condition} 1 0 2124 1 100 735 2 {V} 5 2122 3 {V} 255 {V} 2108 2 {V} 100 \
             1950 3 {V} 0 0 1961 2 10 30"
        )
    }

    #[test]
    fn a_light_is_as_bright_as_its_prop_is_large() {
        let started = started(&lamp(2273), 2.0, 23);
        assert_eq!(started.lights[0].color, [5.1, 0.0, 0.0]);
        assert_eq!(started.lights[0].flicker, 0.1);
    }

    #[test]
    fn a_light_for_the_night_is_off_at_noon() {
        assert_eq!(started(&lamp(2273), 1.0, 12).lights, []);
        assert_eq!(started(&lamp(2273 | NEGATED), 1.0, 12).lights.len(), 1);
    }

    #[test]
    fn one_branch_of_a_block_runs() {
        // One metre at noon, or else two.
        let text = format!(
            "-40.0 8 2271 1 {V} 4 0 31 2 {V} 12 1955 3 100 0 0 5 0 1955 3 200 0 0 3 0 1961 2 0 0"
        );
        assert_eq!(started(&text, 1.0, 12).lights[0].offset, [1.0, 0.0, 0.0]);
        assert_eq!(started(&text, 1.0, 13).lights[0].offset, [2.0, 0.0, 0.0]);
    }

    #[test]
    fn operations_nobody_understands_are_named() {
        assert_eq!(started("-40.0 1 9999 0", 1.0, 12).unknown, [9999]);
    }
}
