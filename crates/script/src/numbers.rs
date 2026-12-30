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

    /// Stores a number with digits behind the point, as so many units. One that is none is not stored.
    pub(crate) fn put_real(&mut self, given: Given, at: usize, value: f64) -> bool {
        let units = (value * self.state.multiplier as f64).round();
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

pub(crate) const OPERATIONS: &[(u32, Does)] = &[
    (30, |m, v| m.get(v, 0) >= m.get(v, 1)),
    (31, |m, v| m.get(v, 0) == m.get(v, 1)),
    (32, |m, v| m.get(v, 0) > m.get(v, 1)),
    (33, |m, v| (m.get(v, 1)..m.get(v, 2)).contains(&m.get(v, 0))),
    (2100, |m, v| change(m, v, |a, b| a.checked_shl(b as u32).unwrap_or(0))),
    (2101, |m, v| change(m, v, |a, b| a.checked_shr(b as u32).unwrap_or(0))),
    (2105, |m, v| change(m, v, i64::wrapping_add)),
    (2106, |m, v| change(m, v, i64::wrapping_sub)),
    (2107, |m, v| change(m, v, i64::wrapping_mul)),
    (2108, |m, v| change(m, v, divided)),
    (2109, |m, v| {
        let (a, b) = (m.get(v, 0), m.get(v, 1));
        remainder(m, v, a, b)
    }),
    (2110, |m, v| change(m, v, i64::min)),
    (2111, |m, v| change(m, v, i64::max)),
    (2112, |m, v| {
        let (low, high) = (m.get(v, 1), m.get(v, 2));
        m.put(v, 0, m.get(v, 0).min(high.wrapping_sub(1)).max(low));
        true
    }),
    (2113, |m, v| change(m, v, |a, _| a.wrapping_abs())),
    (2114, |m, v| change(m, v, |a, b| a | b)),
    (2115, |m, v| change(m, v, |a, b| a & b)),
    (2116, |m, v| store(m, v, |a, b| a | b)),
    (2117, |m, v| store(m, v, |a, b| a & b)),
    (2119, |m, v| {
        let (a, b) = (m.get(v, 1), m.get(v, 2));
        remainder(m, v, a, b)
    }),
    (2120, |m, v| store(m, v, i64::wrapping_add)),
    (2121, |m, v| store(m, v, i64::wrapping_sub)),
    (2122, |m, v| store(m, v, i64::wrapping_mul)),
    (2123, |m, v| store(m, v, divided)),
    (2124, |m, v| {
        // It divides, so it cannot be 0.
        m.state.multiplier = match m.get(v, 0) {
            0 => m.state.multiplier,
            multiplier => multiplier,
        };
        true
    }),
    (2125, |m, v| of_real(m, v, f64::sqrt)),
    (2126, |m, v| {
        let value = m.real(v, 1).powf(m.real(v, 2));
        m.put_real(v, 0, value)
    }),
    (2127, |m, v| of_real(m, v, |a| a.to_radians().sin())),
    (2128, |m, v| of_real(m, v, |a| a.to_radians().cos())),
    (2129, |m, v| of_real(m, v, |a| a.to_radians().tan())),
    (2130, |m, v| {
        m.put(v, 0, m.get(v, 0).wrapping_mul(m.state.multiplier));
        true
    }),
    (2131, |m, v| {
        m.put(v, 0, divided(m.get(v, 0), m.state.multiplier));
        true
    }),
    (2133, |m, v| {
        m.put(v, 0, m.get(v, 1));
        true
    }),
    (2135, |m, v| {
        let below = m.get(v, 1);
        let drawn = m.state.random_between(0, below);
        m.put(v, 0, drawn);
        true
    }),
    (2136, |m, v| {
        let (low, high) = (m.get(v, 1), m.get(v, 2));
        let drawn = m.state.random_between(low, high);
        m.put(v, 0, drawn);
        true
    }),
    (2140, |m, v| of_real(m, v, |a| a.asin().to_degrees())),
    (2141, |m, v| of_real(m, v, |a| a.acos().to_degrees())),
    (2142, |m, v| of_real(m, v, |a| a.atan().to_degrees())),
    (2143, |m, v| {
        let value = m.real(v, 1).atan2(m.real(v, 2)).to_degrees();
        m.put_real(v, 0, value)
    }),
    (21, |m, v| {
        if let Some(value) = m.parameter(1) {
            m.put(v, 0, value);
        }
        true
    }),
    (22, |m, v| {
        if let Some(value) = m.parameter(2) {
            m.put(v, 0, value);
        }
        true
    }),
    (23, |m, v| {
        // One that was not given leaves the variable as it is.
        if let Some(value) = m.parameter(m.get(v, 1)) {
            m.put(v, 0, value);
        }
        true
    }),
];
