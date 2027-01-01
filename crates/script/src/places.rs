//! Operations with places and directions.

use crate::{
    machine::{Does, Given, Machine},
    state::Position,
};
use openwarband_words::say;

type Vector = [f32; 3];

fn dot(a: Vector, b: Vector) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// `a` with so much of `b`.
fn with(a: Vector, b: Vector, much: f32) -> Vector {
    [0, 1, 2].map(|i| a[i] + b[i] * much)
}

fn cross(a: Vector, b: Vector) -> Vector {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn length(a: Vector) -> f32 {
    dot(a, a).sqrt()
}

/// The same way, one metre long. Nothing has no way.
fn unit(a: Vector) -> Vector {
    let length = length(a);
    if length > 0.0 { a.map(|part| part / length) } else { a }
}

impl Position {
    /// The place, and the ways to the front and up: all that files and dictionaries keep.
    pub(crate) fn nine(&self) -> [f32; 9] {
        let [_, front, up] = self.axes;
        let mut nine = [0.0; 9];
        nine.iter_mut().zip([self.place, front, up].as_flattened()).for_each(|(to, from)| {
            *to = *from;
        });
        nine
    }

    /// The same from nine numbers. The axes become one metre long, and stand upright on each other.
    pub(crate) fn of_nine(nine: [f32; 9]) -> Self {
        let three = |at: usize| [nine[at], nine[at + 1], nine[at + 2]];
        let front = unit(three(3));
        let right = unit(cross(front, three(6)));
        Self { place: three(0), axes: [right, front, cross(right, front)] }
    }

    /// As it stands in a dictionary: the nine numbers with six digits behind the point.
    pub(crate) fn written(&self) -> String {
        self.nine().map(|number| format!("{number:.6}")).join(",")
    }

    pub(crate) fn read(text: &str) -> Option<Self> {
        let mut numbers = text.split(',').map(|word| word.trim().parse::<f32>().ok());
        let mut nine = [0.0; 9];
        for number in &mut nine {
            *number = numbers.next()?.filter(|number| number.is_finite())?;
        }
        numbers.next().is_none().then(|| Self::of_nine(nine))
    }

    /// A direction or a way of this place as the world sees it.
    fn outward(&self, way: Vector) -> Vector {
        let [right, front, up] = self.axes;
        with(with(with([0.0; 3], right, way[0]), front, way[1]), up, way[2])
    }

    /// A place that is given from this one, as the world has it.
    pub(crate) fn with(&self, other: &Self) -> Self {
        let place = with(self.place, self.outward(other.place), 1.0);
        Self { place, axes: other.axes.map(|axis| self.outward(axis)) }
    }

    fn inward(&self, way: Vector) -> Vector {
        self.axes.map(|axis| dot(axis, way))
    }

    /// Turns by radians around an axis, counter-clockwise when it points at the eye.
    fn turn(&mut self, axis: Vector, angle: f32) {
        let (sin, cos) = angle.sin_cos();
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

    /// The places in the registers that some values name. If one of them is not there, that is written down, and
    /// there is no answer.
    pub(crate) fn known_positions<const N: usize>(
        &mut self,
        given: Given,
        at: [usize; N],
    ) -> Option<[Position; N]> {
        for at in at {
            let number = self.get(given, at);
            if usize::try_from(number).is_ok_and(|at| at < self.state.positions.len()) {
                continue;
            }
            self.wrong(say!("there is no register pos{number}", "没有 pos{number} 这个位置寄存器"));
            return None;
        }
        Some(at.map(|at| self.position(given, at)))
    }

    pub(crate) fn put_position(&mut self, given: Given, at: usize, position: Position) -> bool {
        let number = self.get(given, at);
        let register = usize::try_from(number).unwrap_or(usize::MAX);
        if register >= self.state.positions.len() {
            self.wrong(say!("there is no register pos{number}", "没有 pos{number} 这个位置寄存器"));
        }
        let numbers = position.axes.iter().flatten().chain(&position.place);
        // Moving further and further ends where there are no numbers any more. It stays there.
        let is_somewhere = numbers.copied().all(f32::is_finite);
        if let Some(place) = self.state.positions.get_mut(register).filter(|_| is_somewhere) {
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

/// The nearest whole number, and the lower one if two are as near.
pub(crate) fn rounded(units: f32) -> i64 {
    (f64::from(units) - 0.5).ceil() as i64
}

fn part(m: &mut Machine, v: Given, axis: usize) -> bool {
    // Places are numbers of 32 bits, and so is what comes out of this.
    let units = m.position(v, 1).place[axis] * m.state.multiplier as f32;
    if units.is_finite() {
        m.put(v, 0, rounded(units));
    }
    true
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
    let way = between(m, v);
    m.put(v, 0, (dot(way, way) * unit) as i64);
    true
}

/// How far a direction is turned from another one, in whole degrees from 0 up to below 360.
fn turned(m: &mut Machine, v: Given, across: f32, along: f32) -> bool {
    let angle = f64::from(across).atan2(f64::from(along)).to_degrees().rem_euclid(360.0);
    // A quarter must not become 89 because of the last digit.
    m.put(v, 0, (angle + 1e-3) as i64 % 360);
    true
}

/// How long an axis is.
fn scale(m: &mut Machine, v: Given, axis: usize) -> bool {
    let value = length(m.position(v, 1).axes[axis]);
    m.put_real(v, 0, value.into())
}

fn put_scale(m: &mut Machine, v: Given, axis: usize) -> bool {
    let (mut position, size) = (m.position(v, 0), m.real(v, 1) as f32);
    // One that has become nothing has lost its way.
    let way = match unit(position.axes[axis]) {
        [0.0, 0.0, 0.0] => Position::default().axes[axis],
        way => way,
    };
    position.axes[axis] = way.map(|part| part * size);
    m.put_position(v, 0, position)
}

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    ("copy_position", |m, v| m.put_position(v, 0, m.position(v, 1))),
    ("init_position", |m, v| m.put_position(v, 0, Position::default())),
    ("get_distance_between_positions", |m, v| {
        let way = between(m, v);
        m.put(v, 0, (dot(way, way).sqrt() * 100.0) as i64);
        true
    }),
    ("get_distance_between_positions_in_meters", |m, v| {
        let way = between(m, v);
        m.put(v, 0, dot(way, way).sqrt() as i64);
        true
    }),
    ("get_sq_distance_between_positions", |m, v| squared(m, v, 100.0)),
    ("get_sq_distance_between_positions_in_meters", |m, v| squared(m, v, 1.0)),
    ("position_is_behind_position", |m, v| {
        let (a, b) = (m.position(v, 0), m.position(v, 1));
        dot(with(a.place, b.place, -1.0), b.axes[1]) < 0.0
    }),
    ("position_transform_position_to_parent", |m, v| {
        let (parent, child) = (m.position(v, 1), m.position(v, 2));
        m.put_position(v, 0, parent.with(&child))
    }),
    ("position_transform_position_to_local", |m, v| {
        let (parent, child) = (m.position(v, 1), m.position(v, 2));
        let place = parent.inward(with(child.place, parent.place, -1.0));
        let axes = child.axes.map(|axis| parent.inward(axis));
        m.put_position(v, 0, Position { place, axes })
    }),
    ("position_copy_rotation", |m, v| {
        let axes = m.position(v, 1).axes;
        m.put_position(v, 0, Position { axes, ..m.position(v, 0) })
    }),
    ("position_copy_origin", |m, v| {
        let place = m.position(v, 1).place;
        m.put_position(v, 0, Position { place, ..m.position(v, 0) })
    }),
    ("position_move_x", |m, v| go(m, v, 0)),
    ("position_move_y", |m, v| go(m, v, 1)),
    ("position_move_z", |m, v| go(m, v, 2)),
    ("position_rotate_x", |m, v| turn(m, v, 0, 1.0)),
    ("position_rotate_y", |m, v| turn(m, v, 1, 1.0)),
    ("position_rotate_z", |m, v| turn(m, v, 2, 1.0)),
    ("position_get_x", |m, v| part(m, v, 0)),
    ("position_get_y", |m, v| part(m, v, 1)),
    ("position_get_z", |m, v| part(m, v, 2)),
    ("position_set_x", |m, v| put_part(m, v, 0)),
    ("position_set_y", |m, v| put_part(m, v, 1)),
    ("position_set_z", |m, v| put_part(m, v, 2)),
    ("position_rotate_z_floating", |m, v| turn(m, v, 2, m.state.multiplier as f32)),
    ("position_rotate_x_floating", |m, v| turn(m, v, 0, m.state.multiplier as f32)),
    ("position_rotate_y_floating", |m, v| turn(m, v, 1, m.state.multiplier as f32)),
    ("position_get_rotation_around_z", |m, v| {
        let [right, ..] = m.position(v, 1).axes;
        turned(m, v, right[1], right[0])
    }),
    ("position_get_rotation_around_x", |m, v| {
        let [_, front, up] = m.position(v, 1).axes;
        turned(m, v, unit(front)[2], unit(up)[2])
    }),
    ("position_get_rotation_around_y", |m, v| {
        let [right, _, up] = m.position(v, 1).axes;
        turned(m, v, -unit(right)[2], unit(up)[2])
    }),
    // From the first one to the second one, to the left, from -180 to 180.
    ("get_angle_between_positions", |m, v| {
        let [one, other] = [1, 2].map(|at| {
            let [right, ..] = m.position(v, at).axes;
            f64::from(right[1]).atan2(right[0].into()).to_degrees()
        });
        let angle = (other - one).rem_euclid(360.0);
        m.put_real(v, 0, if angle > 180.0 { angle - 360.0 } else { angle })
    }),
    ("get_sq_distance_between_position_heights", |m, v| {
        let [.., height] = between(m, v);
        m.put(v, 0, (height * height * 100.0) as i64);
        true
    }),
    ("position_get_scale_x", |m, v| scale(m, v, 0)),
    ("position_get_scale_y", |m, v| scale(m, v, 1)),
    ("position_get_scale_z", |m, v| scale(m, v, 2)),
    ("position_set_scale_x", |m, v| put_scale(m, v, 0)),
    ("position_set_scale_y", |m, v| put_scale(m, v, 1)),
    ("position_set_scale_z", |m, v| put_scale(m, v, 2)),
    // It gives how far the place is away, and brings it to one metre in the same direction.
    ("position_normalize_origin", |m, v| {
        let mut position = m.position(v, 1);
        let far = length(position.place);
        position.place = unit(position.place);
        m.put_position(v, 1, position);
        m.put_real(v, 0, far.into())
    }),
    ("position_get_length", |m, v| {
        let found = m.known_positions(v, [1]);
        found.is_none_or(|[own]| m.put_real(v, 0, length(own.place).into()))
    }),
    // It looks from the first one to the second one.
    ("position_get_vector_to_position", |m, v| {
        let Some([_, from, to]) = m.known_positions(v, [1, 2, 3]) else { return true };
        let (from, to) = (from.place, to.place);
        let way = with(to, from, -1.0);
        let mut position = Position { place: from, ..Position::default() };
        position.turn(position.axes[2], -way[0].atan2(way[1]));
        position.turn(position.axes[0], way[2].atan2(way[0].hypot(way[1])));
        m.put_position(v, 1, position);
        m.put_real(v, 0, length(way).into())
    }),
    ("get_dot_product_of_positions", |m, v| {
        let found = m.known_positions(v, [1, 2]);
        found.is_none_or(|[a, b]| m.put_real(v, 0, dot(a.place, b.place).into()))
    }),
    ("get_cross_product_of_positions", |m, v| {
        let Some([to, a, b]) = m.known_positions(v, [0, 1, 2]) else { return true };
        m.put_position(v, 0, Position { place: cross(a.place, b.place), ..to })
    }),
];
