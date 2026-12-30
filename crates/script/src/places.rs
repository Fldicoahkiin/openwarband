//! Operations with places and directions.

use crate::{
    machine::{Does, Given, Machine},
    state::Position,
};

type Vector = [f32; 3];

fn dot(a: Vector, b: Vector) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// `a` with so much of `b`.
fn with(a: Vector, b: Vector, much: f32) -> Vector {
    [0, 1, 2].map(|i| a[i] + b[i] * much)
}

impl Position {
    /// A direction or a way of this place as the world sees it.
    fn outward(&self, way: Vector) -> Vector {
        let [right, front, up] = self.axes;
        with(with(with([0.0; 3], right, way[0]), front, way[1]), up, way[2])
    }

    fn inward(&self, way: Vector) -> Vector {
        self.axes.map(|axis| dot(axis, way))
    }

    /// Turns by radians around an axis, counter-clockwise when it points at the eye.
    fn turn(&mut self, axis: Vector, angle: f32) {
        let (sin, cos) = angle.sin_cos();
        let cross = |a: Vector, b: Vector| {
            [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
        };
        self.axes = self.axes.map(|way| {
            let along = dot(axis, way) * (1.0 - cos);
            with(with(way.map(|v| v * cos), cross(axis, way), sin), axis, along)
        });
    }
}

impl Machine {
    /// The place in the register that a value names. One that is not there is where the world begins.
    pub(crate) fn position(&self, given: Given, at: usize) -> Position {
        let register = usize::try_from(self.get(given, at)).unwrap_or(usize::MAX);
        self.state.positions.get(register).copied().unwrap_or_default()
    }

    pub(crate) fn put_position(&mut self, given: Given, at: usize, position: Position) -> bool {
        let register = usize::try_from(self.get(given, at)).unwrap_or(usize::MAX);
        if let Some(place) = self.state.positions.get_mut(register) {
            *place = position;
        }
        true
    }
}

/// Moves by hundredths, whatever the multiplier is.
fn go(m: &mut Machine, v: Given, axis: usize) -> bool {
    let (mut position, by) = (m.position(v, 0), m.get(v, 1) as f32 / 100.0);
    let way = if m.get(v, 2) != 0 { Position::default().axes[axis] } else { position.axes[axis] };
    position.place = with(position.place, way, by);
    m.put_position(v, 0, position)
}

fn turn(m: &mut Machine, v: Given, axis: usize, unit: f32) -> bool {
    let (mut position, angle) = (m.position(v, 0), m.get(v, 1) as f32 / unit);
    let around =
        if m.get(v, 2) != 0 { Position::default().axes[axis] } else { position.axes[axis] };
    position.turn(around, angle.to_radians());
    m.put_position(v, 0, position)
}

fn part(m: &mut Machine, v: Given, axis: usize) -> bool {
    let value = m.position(v, 1).place[axis];
    m.put_real(v, 0, f64::from(value))
}

fn put_part(m: &mut Machine, v: Given, axis: usize) -> bool {
    let mut position = m.position(v, 0);
    position.place[axis] = m.real(v, 1) as f32;
    m.put_position(v, 0, position)
}

/// The way from the second place to the first one.
fn between(m: &Machine, v: Given) -> Vector {
    with(m.position(v, 1).place, m.position(v, 2).place, -1.0)
}

fn squared(m: &mut Machine, v: Given, unit: f32) -> bool {
    let way = between(m, v).map(|v| v * unit);
    m.put(v, 0, dot(way, way) as i64);
    true
}

pub(crate) const OPERATIONS: &[(u32, Does)] = &[
    (700, |m, v| m.put_position(v, 0, m.position(v, 1))),
    (701, |m, v| m.put_position(v, 0, Position::default())),
    (710, |m, v| {
        let way = between(m, v);
        m.put(v, 0, (dot(way, way).sqrt() * 100.0) as i64);
        true
    }),
    (711, |m, v| {
        let way = between(m, v);
        m.put(v, 0, dot(way, way).sqrt() as i64);
        true
    }),
    (712, |m, v| squared(m, v, 100.0)),
    (713, |m, v| squared(m, v, 1.0)),
    (714, |m, v| {
        let (a, b) = (m.position(v, 0), m.position(v, 1));
        dot(with(a.place, b.place, -1.0), b.axes[1]) < 0.0
    }),
    (716, |m, v| {
        let (parent, child) = (m.position(v, 1), m.position(v, 2));
        let place = with(parent.place, parent.outward(child.place), 1.0);
        let axes = child.axes.map(|axis| parent.outward(axis));
        m.put_position(v, 0, Position { place, axes })
    }),
    (717, |m, v| {
        let (parent, child) = (m.position(v, 1), m.position(v, 2));
        let place = parent.inward(with(child.place, parent.place, -1.0));
        let axes = child.axes.map(|axis| parent.inward(axis));
        m.put_position(v, 0, Position { place, axes })
    }),
    (718, |m, v| {
        let axes = m.position(v, 1).axes;
        m.put_position(v, 0, Position { axes, ..m.position(v, 0) })
    }),
    (719, |m, v| {
        let place = m.position(v, 1).place;
        m.put_position(v, 0, Position { place, ..m.position(v, 0) })
    }),
    (720, |m, v| go(m, v, 0)),
    (721, |m, v| go(m, v, 1)),
    (722, |m, v| go(m, v, 2)),
    (723, |m, v| turn(m, v, 0, 1.0)),
    (724, |m, v| turn(m, v, 1, 1.0)),
    (725, |m, v| turn(m, v, 2, 1.0)),
    (726, |m, v| part(m, v, 0)),
    (727, |m, v| part(m, v, 1)),
    (728, |m, v| part(m, v, 2)),
    (729, |m, v| put_part(m, v, 0)),
    (730, |m, v| put_part(m, v, 1)),
    (731, |m, v| put_part(m, v, 2)),
    (734, |m, v| turn(m, v, 2, m.state.multiplier as f32)),
    (738, |m, v| turn(m, v, 0, m.state.multiplier as f32)),
    (739, |m, v| turn(m, v, 1, m.state.multiplier as f32)),
];
