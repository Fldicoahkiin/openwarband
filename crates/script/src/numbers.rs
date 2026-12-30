//! Operations with numbers.

use crate::machine::{Does, Given, Machine};

/// What the original gives for a division by 0, whatever is divided.
const DIVIDED_BY_NOTHING: i64 = 40_000_000;

fn divided(a: i64, b: i64) -> i64 {
    if b == 0 { DIVIDED_BY_NOTHING } else { a.wrapping_div(b) }
}

/// Applies a function to the variable and a value.
fn change(machine: &mut Machine, given: Given, with: fn(i64, i64) -> i64) -> bool {
    let (old, by) = (machine.get(given, 0), machine.get(given, 1));
    machine.put(given, 0, with(old, by));
    true
}

/// Stores what comes of two values.
fn store(machine: &mut Machine, given: Given, of: fn(i64, i64) -> i64) -> bool {
    let (a, b) = (machine.get(given, 1), machine.get(given, 2));
    machine.put(given, 0, of(a, b));
    true
}

/// Stores what comes of two values, or leaves the variable as it is.
fn remainder(machine: &mut Machine, given: Given, a: i64, b: i64) -> bool {
    if b != 0 {
        machine.put(given, 0, a.wrapping_rem(b));
    }
    true
}

impl Machine {
    pub(crate) fn real(&self, given: Given, at: usize) -> f64 {
        self.get(given, at) as f64 / self.state.multiplier as f64
    }

    /// Stores a number with digits behind the point, as so many units: the nearest, and the lower one from
    /// right between two. One that is no number is not stored.
    pub(crate) fn put_real(&mut self, given: Given, at: usize, value: f64) -> bool {
        let units = (value * self.state.multiplier as f64 - 0.5).ceil();
        if units.is_finite() {
            self.put(given, at, units as i64);
        }
        true
    }
}

fn of_real(machine: &mut Machine, given: Given, function: fn(f64) -> f64) -> bool {
    let value = function(machine.real(given, 1));
    machine.put_real(given, 0, value)
}

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    ("ge", |m, v| m.get(v, 0) >= m.get(v, 1)),
    ("eq", |m, v| m.get(v, 0) == m.get(v, 1)),
    ("gt", |m, v| m.get(v, 0) > m.get(v, 1)),
    ("is_between", |m, v| (m.get(v, 1)..m.get(v, 2)).contains(&m.get(v, 0))),
    ("val_lshift", |m, v| change(m, v, |a, b| a.checked_shl(b as u32).unwrap_or(0))),
    ("val_rshift", |m, v| change(m, v, |a, b| a.checked_shr(b as u32).unwrap_or(0))),
    ("val_add", |m, v| change(m, v, i64::wrapping_add)),
    ("val_sub", |m, v| change(m, v, i64::wrapping_sub)),
    ("val_mul", |m, v| change(m, v, i64::wrapping_mul)),
    ("val_div", |m, v| change(m, v, divided)),
    ("val_mod", |m, v| {
        let (a, b) = (m.get(v, 0), m.get(v, 1));
        remainder(m, v, a, b)
    }),
    ("val_min", |m, v| change(m, v, i64::min)),
    ("val_max", |m, v| change(m, v, i64::max)),
    ("val_clamp", |m, v| {
        let (low, high) = (m.get(v, 1), m.get(v, 2));
        m.put(v, 0, m.get(v, 0).min(high.wrapping_sub(1)).max(low));
        true
    }),
    ("val_abs", |m, v| change(m, v, |a, _| a.wrapping_abs())),
    ("val_or", |m, v| change(m, v, |a, b| a | b)),
    ("val_and", |m, v| change(m, v, |a, b| a & b)),
    ("store_or", |m, v| store(m, v, |a, b| a | b)),
    ("store_and", |m, v| store(m, v, |a, b| a & b)),
    ("store_mod", |m, v| {
        let (a, b) = (m.get(v, 1), m.get(v, 2));
        remainder(m, v, a, b)
    }),
    ("store_add", |m, v| store(m, v, i64::wrapping_add)),
    ("store_sub", |m, v| store(m, v, i64::wrapping_sub)),
    ("store_mul", |m, v| store(m, v, i64::wrapping_mul)),
    ("store_div", |m, v| store(m, v, divided)),
    ("set_fixed_point_multiplier", |m, v| {
        // It divides, so it cannot be 0.
        m.state.multiplier = match m.get(v, 0) {
            0 => m.state.multiplier,
            multiplier => multiplier,
        };
        true
    }),
    ("store_sqrt", |m, v| of_real(m, v, f64::sqrt)),
    ("store_pow", |m, v| {
        let value = m.real(v, 1).powf(m.real(v, 2));
        m.put_real(v, 0, value)
    }),
    ("store_sin", |m, v| of_real(m, v, |a| a.to_radians().sin())),
    ("store_cos", |m, v| of_real(m, v, |a| a.to_radians().cos())),
    ("store_tan", |m, v| of_real(m, v, |a| a.to_radians().tan())),
    ("convert_to_fixed_point", |m, v| {
        m.put(v, 0, m.get(v, 0).wrapping_mul(m.state.multiplier));
        true
    }),
    ("convert_from_fixed_point", |m, v| {
        m.put(v, 0, divided(m.get(v, 0), m.state.multiplier));
        true
    }),
    ("assign", |m, v| {
        m.put(v, 0, m.get(v, 1));
        true
    }),
    ("store_random", |m, v| {
        let below = m.get(v, 1);
        let drawn = m.state.random_between(0, below);
        m.put(v, 0, drawn);
        true
    }),
    ("store_random_in_range", |m, v| {
        let (low, high) = (m.get(v, 1), m.get(v, 2));
        let drawn = m.state.random_between(low, high);
        m.put(v, 0, drawn);
        true
    }),
    ("store_asin", |m, v| of_real(m, v, |a| a.asin().to_degrees())),
    ("store_acos", |m, v| of_real(m, v, |a| a.acos().to_degrees())),
    ("store_atan", |m, v| of_real(m, v, |a| a.atan().to_degrees())),
    ("store_atan2", |m, v| {
        let value = m.real(v, 1).atan2(m.real(v, 2)).to_degrees();
        m.put_real(v, 0, value)
    }),
    ("store_script_param_1", |m, v| {
        if let Some(value) = m.parameter(1) {
            m.put(v, 0, value);
        }
        true
    }),
    ("store_script_param_2", |m, v| {
        if let Some(value) = m.parameter(2) {
            m.put(v, 0, value);
        }
        true
    }),
    ("store_script_param", |m, v| {
        // One that was not given leaves the variable as it is.
        if let Some(value) = m.parameter(m.get(v, 1)) {
            m.put(v, 0, value);
        }
        true
    }),
];
