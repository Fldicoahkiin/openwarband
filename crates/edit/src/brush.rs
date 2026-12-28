//! Parts of the ground that a command works on.

use glam::Vec2;

/// Everything that is near a spot or a path.
#[derive(Clone, Debug, PartialEq)]
pub struct Area {
    pub shape: Shape,
    /// Metres from the spot, or from the middle of the path to its sides.
    pub radius: f32,
    /// The part of the radius over which it fades out, from 0 to 1.
    pub soft: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Spot([f32; 2]),
    /// Straight from one point to the next.
    Path(Vec<[f32; 2]>),
}

impl Area {
    fn points(&self) -> &[[f32; 2]] {
        match &self.shape {
            Shape::Spot(spot) => std::slice::from_ref(spot),
            Shape::Path(points) => points,
        }
    }

    pub(crate) fn numbers(&self) -> impl Iterator<Item = f32> {
        self.points().iter().flatten().copied().chain([self.radius, self.soft])
    }

    fn distance(&self, place: Vec2) -> f32 {
        let points = self.points();
        let to = |from: Vec2, to: Vec2| {
            let way = to - from;
            let share = (place - from).dot(way) / way.length_squared().max(1e-12);
            place.distance(from + way * share.clamp(0.0, 1.0))
        };
        let first = points.first().map_or(f32::INFINITY, |point| place.distance((*point).into()));
        let sides = points.windows(2).map(|pair| to(pair[0].into(), pair[1].into()));
        sides.fold(first, f32::min)
    }

    /// How much of the change a place gets, from 0 to 1.
    pub fn weight(&self, place: Vec2) -> f32 {
        let far = self.distance(place);
        let inner = self.radius * (1.0 - self.soft);
        if far <= inner {
            return 1.0;
        }
        if far >= self.radius {
            return 0.0;
        }
        // Level at both ends, so that raised ground has no edge.
        let t = (self.radius - far) / (self.radius - inner);
        t * t * (3.0 - 2.0 * t)
    }

    /// Corners of a grid that may get a part of it: from the lowest up to before the highest.
    pub(crate) fn corners(&self, cell: f32, [columns, rows]: [usize; 2]) -> [[usize; 2]; 2] {
        let points = || self.points().iter().map(|point| Vec2::from(*point));
        let low = points().fold(Vec2::INFINITY, Vec2::min) - self.radius;
        let high = points().fold(Vec2::NEG_INFINITY, Vec2::max) + self.radius;
        let range = |low: f32, high: f32, count: usize| {
            let first = (low / cell).ceil().clamp(0.0, count as f32) as usize;
            let after = ((high / cell).floor() + 1.0).clamp(first as f32, count as f32) as usize;
            [first, after]
        };
        let ([x0, x1], [y0, y1]) = (range(low.x, high.x, columns), range(low.y, high.y, rows));
        [[x0, y0], [x1, y1]]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_as_wide_everywhere_and_fades_at_its_sides() {
        let shape = Shape::Path(vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]]);
        let path = Area { shape, radius: 2.0, soft: 0.5 };
        let at = |x: f32, y: f32| path.weight(Vec2::new(x, y));
        assert_eq!(
            [at(5.0, 0.9), at(11.0, 5.0), at(5.0, 2.0), at(-3.0, 0.0)],
            [1.0, 1.0, 0.0, 0.0]
        );
        assert!((at(5.0, 1.5) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn only_corners_near_the_area_are_looked_at() {
        let spot = |x: f32, y: f32| Area { shape: Shape::Spot([x, y]), radius: 3.0, soft: 0.0 };
        assert_eq!(spot(10.0, 10.0).corners(2.0, [50, 50]), [[4, 4], [7, 7]]);
        assert_eq!(spot(0.0, 0.0).corners(2.0, [50, 50]), [[0, 0], [2, 2]]);
        // Far away there are none.
        assert_eq!(spot(1e6, -1e6).corners(2.0, [50, 50]), [[50, 0], [50, 0]]);
    }
}
