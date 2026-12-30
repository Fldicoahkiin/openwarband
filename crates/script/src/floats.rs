//! Operations with the registers for numbers with digits behind the point, by the source of WSE 4.8.5.

use crate::{
    expression::{Names, evaluate, number_length},
    machine::{Does, Given, Machine},
    state::State,
};
use openwarband_words::say;

/// What counts as no difference between two numbers.
const SAME: f64 = f64::EPSILON;

/// The number at the beginning of a text, or 0.
pub(crate) fn leading(text: &str) -> f64 {
    let text = text.trim_start();
    text[..number_length(text)].parse().unwrap_or(0.0)
}

impl Machine {
    fn float(&mut self, given: Given, at: usize) -> f32 {
        let number = self.get(given, at);
        let found = usize::try_from(number).ok().and_then(|at| self.state.floats.get(at).copied());
        found.unwrap_or_else(|| {
            self.wrong(say!("there is no register fp{number}", "没有 fp{number} 这个浮点寄存器"));
            0.0
        })
    }

    fn put_float(&mut self, given: Given, at: usize, value: f32) -> bool {
        let number = self.get(given, at);
        match usize::try_from(number).ok().and_then(|at| self.state.floats.get_mut(at)) {
            Some(place) => *place = value,
            None => self
                .wrong(say!("there is no register fp{number}", "没有 fp{number} 这个浮点寄存器")),
        }
        true
    }

    pub(crate) fn float_text(&mut self, given: Given, at: usize, digits: usize) -> String {
        format!("{:.digits$}", self.float(given, at))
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
    let value = function(m.float(v, 1));
    m.put_float(v, 0, value)
}

fn of_two(m: &mut Machine, v: Given, function: fn(f32, f32) -> f32) -> bool {
    let value = function(m.float(v, 1), m.float(v, 2));
    m.put_float(v, 0, value)
}

/// The first number without the second one.
fn difference(m: &mut Machine, v: Given) -> f64 {
    f64::from(m.float(v, 0)) - f64::from(m.float(v, 1))
}

fn from_position(m: &mut Machine, v: Given, part: usize) -> bool {
    let value = m.position(v, 1).place[part];
    m.put_float(v, 0, value)
}

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    ("fld", |m, v| {
        let value = m.real(v, 1) as f32;
        m.put_float(v, 0, value)
    }),
    ("fld_str", |m, v| {
        let value = leading(&m.text(v, 1)) as f32;
        m.put_float(v, 0, value)
    }),
    ("fld_pos_x", |m, v| from_position(m, v, 0)),
    ("fld_pos_y", |m, v| from_position(m, v, 1)),
    ("fld_pos_z", |m, v| from_position(m, v, 2)),
    ("fst", |m, v| {
        let value = m.float(v, 1);
        m.put_real(v, 0, f64::from(value))
    }),
    ("fcpy", |m, v| of_one(m, v, |value| value)),
    ("feq", |m, v| difference(m, v).abs() <= SAME),
    ("fgt", |m, v| difference(m, v) > 0.0),
    ("flt", |m, v| difference(m, v) < 0.0),
    ("fge", |m, v| difference(m, v) >= -SAME),
    ("fle", |m, v| difference(m, v) <= SAME),
    ("fadd", |m, v| of_two(m, v, |a, b| a + b)),
    ("fsub", |m, v| of_two(m, v, |a, b| a - b)),
    ("fmul", |m, v| of_two(m, v, |a, b| a * b)),
    ("fdiv", |m, v| of_two(m, v, |a, b| a / b)),
    ("fmin", |m, v| of_two(m, v, f32::min)),
    ("fmax", |m, v| of_two(m, v, f32::max)),
    ("fclamp", |m, v| {
        let (value, one, other) = (m.float(v, 1), m.float(v, 2), m.float(v, 3));
        m.put_float(v, 0, value.max(one.min(other)).min(one.max(other)))
    }),
    ("fsqrt", |m, v| of_one(m, v, f32::sqrt)),
    ("fabs", |m, v| of_one(m, v, f32::abs)),
    ("fceil", |m, v| of_one(m, v, f32::ceil)),
    ("ffloor", |m, v| of_one(m, v, f32::floor)),
    ("fexp", |m, v| of_one(m, v, f32::exp)),
    ("fpow", |m, v| of_two(m, v, f32::powf)),
    ("fln", |m, v| of_one(m, v, f32::ln)),
    ("flog", |m, v| {
        let base = if v.count > 2 { m.get(v, 2) as f32 } else { 10.0 };
        let value = m.float(v, 1).log10() / base.log10();
        m.put_float(v, 0, value)
    }),
    ("fmod", |m, v| of_two(m, v, |a, b| a % b)),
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
        let formula = m.short_text(v, 0);
        // Reading it takes about as long as an operation for each letter.
        m.spend(formula.len() * 64);
        if let Err(why) = evaluate(&formula, &mut m.state) {
            m.wrong(why);
        }
        true
    }),
];
