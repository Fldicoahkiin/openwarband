//! Operations with the registers for numbers with digits behind the point, by the source of WSE 4.8.5.

use crate::{
    expression::{Names, evaluate, number_length},
    machine::{Does, Given, MOST_NAME, Machine},
    state::State,
    text::within,
};
use openwarband_words::say;

/// What counts as no difference between two numbers, however large they are.
const SAME: f64 = f32::EPSILON as f64;

/// The number at the beginning of a text, or 0.
pub(crate) fn leading(text: &str) -> f64 {
    let text = text.trim_start();
    text[..number_length(text)].parse().unwrap_or(0.0)
}

impl Machine {
    fn float_register(&mut self, given: Given, at: usize) -> Option<&mut f32> {
        let number = self.get(given, at);
        let register = usize::try_from(number).ok().filter(|at| *at < self.state.floats.len());
        if register.is_none() {
            self.wrong(say!("there is no register fp{number}", "没有 fp{number} 这个浮点寄存器"));
        }
        self.state.floats.get_mut(register?)
    }

    /// What is in the registers that some values name, or nothing if one of them is not there.
    fn floats<const N: usize>(&mut self, given: Given, at: [usize; N]) -> Option<[f32; N]> {
        let mut found = [0.0; N];
        for (found, at) in found.iter_mut().zip(at) {
            *found = *self.float_register(given, at)?;
        }
        Some(found)
    }

    fn put_float(&mut self, given: Given, at: usize, value: f32) -> bool {
        self.float_register(given, at).into_iter().for_each(|place| *place = value);
        true
    }

    pub(crate) fn float_text(&mut self, given: Given, at: usize, digits: usize) -> Option<String> {
        self.floats(given, [at]).map(|[value]| format!("{value:.digits$}"))
    }
}

/// `pos12x` and `pos12fx`: the register, the axis if it is one, and which of the three numbers.
fn part_of_position(name: &str) -> Option<(usize, Option<usize>, usize)> {
    let rest = name.strip_prefix("pos")?;
    let digits = rest.find(|c: char| !c.is_ascii_digit())?;
    let (axis, part) = match &rest.as_bytes()[digits..] {
        [part] => (None, part),
        [axis, part] => (Some(b"sfu".iter().position(|name| name == axis)?), part),
        _ => return None,
    };
    let part = b"xyz".iter().position(|name| name == part)?;
    Some((rest[..digits].parse().ok()?, axis, part))
}

fn float_register(name: &str) -> Option<usize> {
    name.strip_prefix("fp")?.parse().ok()
}

impl Names for State {
    fn get(&self, name: &str) -> Option<f32> {
        if let Some(at) = float_register(name) {
            return self.floats.get(at).copied();
        }
        let (register, axis, part) = part_of_position(name)?;
        let position = self.positions.get(register)?;
        Some(axis.map_or(position.place, |axis| position.axes[axis])[part])
    }

    fn set(&mut self, name: &str, value: f32) -> bool {
        if let Some(place) = float_register(name).and_then(|at| self.floats.get_mut(at)) {
            *place = value;
            return true;
        }
        let Some((register, axis, part)) = part_of_position(name) else { return false };
        let Some(position) = self.positions.get_mut(register) else { return false };
        // A place is always somewhere.
        if value.is_finite() {
            match axis {
                None => position.place[part] = value,
                Some(axis) => position.axes[axis][part] = value,
            }
        }
        true
    }
}

fn of_one(m: &mut Machine, v: Given, function: fn(f32) -> f32) -> bool {
    m.floats(v, [1]).is_none_or(|[value]| m.put_float(v, 0, function(value)))
}

fn of_two(m: &mut Machine, v: Given, function: fn(f32, f32) -> f32) -> bool {
    m.floats(v, [1, 2]).is_none_or(|[a, b]| m.put_float(v, 0, function(a, b)))
}

/// The same with a second number that divides.
fn divided(m: &mut Machine, v: Given, function: fn(f32, f32) -> f32) -> bool {
    let Some([value, by]) = m.floats(v, [1, 2]) else { return true };
    if by == 0.0 {
        m.wrong(say!("a number cannot be divided by 0", "不能除以 0"));
        return true;
    }
    m.put_float(v, 0, function(value, by))
}

/// Asks about the first number without the second one. Without one of the registers the condition holds.
fn difference(m: &mut Machine, v: Given, holds: fn(f64) -> bool) -> bool {
    m.floats(v, [0, 1]).is_none_or(|[a, b]| holds(f64::from(a) - f64::from(b)))
}

fn from_position(m: &mut Machine, v: Given, part: usize) -> bool {
    m.known_positions(v, [1]).is_none_or(|[own]| m.put_float(v, 0, own.place[part]))
}

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    ("fld", |m, v| {
        let value = m.real(v, 1) as f32;
        m.put_float(v, 0, value)
    }),
    ("fld_str", |m, v| {
        m.known_text(v, 1).is_none_or(|text| m.put_float(v, 0, leading(&text) as f32))
    }),
    ("fld_pos_x", |m, v| from_position(m, v, 0)),
    ("fld_pos_y", |m, v| from_position(m, v, 1)),
    ("fld_pos_z", |m, v| from_position(m, v, 2)),
    ("fst", |m, v| m.floats(v, [1]).is_none_or(|[value]| m.put_real(v, 0, f64::from(value)))),
    ("fcpy", |m, v| of_one(m, v, |value| value)),
    ("feq", |m, v| difference(m, v, |more| more.abs() <= SAME)),
    ("fgt", |m, v| difference(m, v, |more| more > 0.0)),
    ("flt", |m, v| difference(m, v, |more| more < 0.0)),
    ("fge", |m, v| difference(m, v, |more| more >= -SAME)),
    ("fle", |m, v| difference(m, v, |more| more <= SAME)),
    ("fadd", |m, v| of_two(m, v, |a, b| a + b)),
    ("fsub", |m, v| of_two(m, v, |a, b| a - b)),
    ("fmul", |m, v| of_two(m, v, |a, b| a * b)),
    ("fdiv", |m, v| divided(m, v, |a, b| a / b)),
    ("fmin", |m, v| of_two(m, v, f32::min)),
    ("fmax", |m, v| of_two(m, v, f32::max)),
    ("fclamp", |m, v| {
        let found = m.floats(v, [1, 2, 3]);
        found.is_none_or(|[value, one, other]| {
            m.put_float(v, 0, value.max(one.min(other)).min(one.max(other)))
        })
    }),
    ("fsqrt", |m, v| of_one(m, v, f32::sqrt)),
    ("fabs", |m, v| of_one(m, v, f32::abs)),
    ("fceil", |m, v| of_one(m, v, f32::ceil)),
    ("ffloor", |m, v| of_one(m, v, f32::floor)),
    ("fexp", |m, v| of_one(m, v, f32::exp)),
    ("fpow", |m, v| of_two(m, v, f32::powf)),
    ("fln", |m, v| of_one(m, v, f32::ln)),
    ("flog", |m, v| {
        let base = if v.count > 2 { m.get(v, 2) } else { 10 };
        let Some([value]) = m.floats(v, [1]) else { return true };
        if base < 2 {
            m.wrong(say!("there is no logarithm to the base {base}", "对数的底不能是 {base}"));
            return true;
        }
        m.put_float(v, 0, value.log10() / (base as f32).log10())
    }),
    ("fmod", |m, v| divided(m, v, |a, b| a % b)),
    ("fsin", |m, v| of_one(m, v, f32::sin)),
    ("fcos", |m, v| of_one(m, v, f32::cos)),
    ("ftan", |m, v| of_one(m, v, f32::tan)),
    ("fsinh", |m, v| of_one(m, v, f32::sinh)),
    ("fcosh", |m, v| of_one(m, v, f32::cosh)),
    ("ftanh", |m, v| of_one(m, v, f32::tanh)),
    ("fasin", |m, v| of_one(m, v, f32::asin)),
    ("facos", |m, v| of_one(m, v, f32::acos)),
    ("fatan", |m, v| of_one(m, v, f32::atan)),
    ("fatan2", |m, v| of_two(m, v, f32::atan2)),
    ("feval", |m, v| {
        let Some(formula) = m.known_text(v, 0) else { return true };
        let formula = within(&formula, MOST_NAME);
        // Reading it takes about as long as an operation for each letter.
        m.spend(formula.len() * 64);
        if let Err(why) = evaluate(formula, &mut m.state) {
            m.wrong(why);
        }
        true
    }),
];
