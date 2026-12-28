//! Numbers of an effect that may follow a value of it, or the age of a particle.

/// Points of a curve.
pub const MOST_POINTS: usize = 32;

/// Straight lines between points, and the same beyond the first and the last. The first numbers of
/// the points grow.
#[derive(Clone, Debug, PartialEq)]
pub struct Curve<T>(pub Vec<(f32, T)>);

pub trait Between: Copy {
    fn between(a: Self, b: Self, share: f32) -> Self;
}

impl Between for f32 {
    fn between(a: Self, b: Self, share: f32) -> Self {
        a + (b - a) * share
    }
}

impl<const N: usize> Between for [f32; N] {
    fn between(a: Self, b: Self, share: f32) -> Self {
        std::array::from_fn(|i| f32::between(a[i], b[i], share))
    }
}

impl<T: Between> Curve<T> {
    pub fn at(&self, x: f32) -> Option<T> {
        let next = self.0.partition_point(|(place, _)| *place <= x);
        let before = next.checked_sub(1).and_then(|n| self.0.get(n));
        Some(match (before, self.0.get(next)) {
            (Some(a), Some(b)) => T::between(a.1, b.1, (x - a.0) / (b.0 - a.0)),
            (Some(one), None) | (None, Some(one)) => one.1,
            (None, None) => return None,
        })
    }
}

/// A number, or one that follows a value of the effect.
#[derive(Clone, Debug, PartialEq)]
pub enum Amount<T = f32> {
    Fixed(T),
    Along { take: usize, curve: Curve<T> },
}

impl<T: Between + Default> Amount<T> {
    pub fn at(&self, takes: &[f32]) -> T {
        match self {
            Self::Fixed(number) => *number,
            Self::Along { take, curve } => {
                let x = takes.get(*take).copied().unwrap_or_default();
                curve.at(x).unwrap_or_default()
            }
        }
    }
}

/// The least and the most of something that differs from one particle to the next.
pub type Span = Amount<[f32; 2]>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_curve_goes_straight_between_its_points_and_stays_beyond_them() {
        let curve = Curve(vec![(8.0, 0.74), (15.0, 0.96), (40.0, 1.43)]);
        let at = |x| curve.at(x).unwrap();
        assert_eq!((at(0.0), at(8.0), at(40.0), at(250.0)), (0.74, 0.74, 1.43, 1.43));
        assert!((at(27.5) - (0.96 + 1.43) / 2.0).abs() < 1e-6);
    }
}
