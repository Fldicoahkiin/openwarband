//! The terrain code of a scene: a line of digits that says how its ground is made.

use crate::{FEWEST_SQUARES, MOST_SQUARES};
use std::{fmt, str::FromStr};

/// The six numbers of a terrain code. All of it can be read and changed by name.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Code(pub [u32; 6]);

/// Kinds of country, by the numbers of `header_terrain_types.py`.
pub mod region {
    pub const MOUNTAIN: u32 = 1;
    pub const STEPPE: u32 = 2;
    pub const PLAIN: u32 = 3;
    pub const SNOW: u32 = 4;
    pub const DESERT: u32 = 5;
    pub const STEPPE_FOREST: u32 = 10;
    pub const FOREST: u32 = 11;
    pub const SNOW_FOREST: u32 = 12;
    pub const DESERT_FOREST: u32 = 13;
}

/// How a ground is divided.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    /// Metres along the side of a square.
    pub cell: f32,
    /// Corners along X and Y.
    pub columns: usize,
    pub rows: usize,
}

impl Code {
    pub fn grid(&self) -> Grid {
        let cell = self.coarseness() as f32 + 2.0;
        let corners =
            |metres: u32| ((metres as f32 / cell) as usize).clamp(FEWEST_SQUARES, MOST_SQUARES) + 1;
        Grid { cell, columns: corners(self.width()), rows: corners(self.length()) }
    }
}

/// A line that is no terrain code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoCode;

impl fmt::Display for NoCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a terrain code has hexadecimal digits, and at most 48 of them")
    }
}

impl std::error::Error for NoCode {}

impl FromStr for Code {
    type Err = NoCode;

    /// With or without the 0x. The last eight digits are the first number, and what is missing at the
    /// beginning is 0.
    fn from_str(text: &str) -> Result<Self, NoCode> {
        let digits = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")).unwrap_or(text);
        if digits.len() > 48 || !digits.bytes().all(|digit| digit.is_ascii_hexdigit()) {
            return Err(NoCode);
        }
        let mut numbers = [0; 6];
        for (number, eight) in numbers.iter_mut().zip(digits.as_bytes().rchunks(8)) {
            *number = eight.iter().fold(0, |sum, digit| {
                sum << 4 | char::from(*digit).to_digit(16).unwrap_or_default()
            });
        }
        Ok(Self(numbers))
    }
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("0x")?;
        self.0.iter().rev().try_for_each(|number| write!(f, "{number:08x}"))
    }
}

/// Some bits of one of the numbers.
macro_rules! fields {
    ($($(#[$about:meta])* $get:ident, $set:ident: $number:literal, $from:literal, $bits:literal;)*) => {
        impl Code {
            $(
                $(#[$about])*
                pub fn $get(&self) -> u32 {
                    self.0[$number] >> $from & ((1 << $bits) - 1)
                }

                /// Sets it, or the most that there is room for.
                pub fn $set(&mut self, value: u32) {
                    let most = (1 << $bits) - 1;
                    self.0[$number] &= !(most << $from);
                    self.0[$number] |= value.min(most) << $from;
                }
            )*
        }
    };
}

fields! {
    /// Random numbers for hills and kinds of ground begin with this one,
    seed, set_seed: 0, 0, 31;
    /// those for the river and everything after it with this one,
    river_seed, set_river_seed: 1, 0, 31;
    /// and those for plants with this one.
    plant_seed, set_plant_seed: 2, 0, 31;
    /// The river is 2.3 metres deep, and not 1.3.
    deep_water, set_deep_water: 1, 31, 1;
    /// Metres along X and along Y.
    width, set_width: 3, 0, 10;
    length, set_length: 3, 10, 10;
    /// The original keeps it for its editor.
    shade_occluded, set_shade_occluded: 3, 30, 1;
    river, set_river: 3, 31, 1;
    /// How much of the ground is level, in hundredths.
    valley, set_valley: 4, 0, 7;
    /// How high hills are, in hundredths.
    hill_height, set_hill_height: 4, 7, 7;
    /// How many small hills there are.
    ruggedness, set_ruggedness: 4, 14, 7;
    /// How densely plants grow, in hundredths.
    vegetation, set_vegetation: 4, 21, 7;
    /// The kind of country, see [`region`].
    region, set_region: 4, 28, 4;
    /// Metres along the side of a square, less 2. See [`Code::grid`].
    coarseness, set_coarseness: 5, 0, 2;
    /// No grass grows.
    bare, set_bare: 5, 2, 2;
    /// Which other plants grow there than usual in such a country, or 0. Only WSE2 has them.
    variant, set_variant: 5, 24, 7;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_says_what_it_is_made_of() {
        // That of the first village of Native.
        let text = "0x0000000030081763000589620000338e00004f2c00005cfb";
        let code: Code = text.parse().unwrap();
        assert_eq!((code.region(), code.vegetation(), code.ruggedness()), (region::PLAIN, 0, 32));
        assert_eq!((code.hill_height(), code.valley()), (46, 99));
        assert_eq!([code.seed(), code.river_seed(), code.plant_seed()], [0x5cfb, 0x4f2c, 0x338e]);
        assert_eq!((code.width(), code.length(), code.river()), (0x162, 0x162, 0));
        assert_eq!(code.to_string(), text);
        // The tables leave out zeros at the beginning.
        assert_eq!("30081763000589620000338e00004f2c00005cfb".parse(), Ok(code));
    }

    #[test]
    fn a_part_that_is_set_leaves_the_others() {
        let mut code = Code([u32::MAX; 6]);
        code.set_valley(5);
        code.set_width(5000);
        assert_eq!((code.valley(), code.hill_height(), code.width()), (5, 127, 1023));
        assert_eq!(code.0[4], u32::MAX - 127 + 5);
    }

    #[test]
    fn what_is_no_code_is_refused() {
        for text in ["0xg", "héé", &"0".repeat(49)] {
            assert_eq!(text.parse::<Code>(), Err(NoCode), "{text}");
        }
        assert_eq!("".parse(), Ok(Code::default()));
    }
}
