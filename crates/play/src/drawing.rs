//! Triangles that a script writes anew for every picture.

use serde::Serialize;

/// How triangles go over what is behind them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Blend {
    /// Covers it by alpha.
    Mix,
    /// Adds light to it.
    Add,
    /// Lies on the ground or a wall and covers it by alpha.
    Mark,
}

impl Blend {
    pub const NAMES: [(&'static str, Self); 3] =
        [("mix", Self::Mix), ("add", Self::Add), ("mark", Self::Mark)];
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub position: [f32; 3],
    /// sRGB, with linear alpha.
    pub color: [f32; 4],
}

/// Three points make a triangle.
#[derive(Clone, Debug, PartialEq)]
pub struct Batch {
    pub blend: Blend,
    pub points: Vec<Point>,
}

/// Points that one drawing may hold.
pub const MOST_POINTS: usize = 250_000;

/// What one script draws into one picture.
#[derive(Clone, Debug, Default)]
pub struct Drawing {
    batches: Vec<Batch>,
    /// The call from the engine during which it was written.
    call: u64,
}

impl Drawing {
    /// Numbers of a point: place, colour, alpha.
    pub const NUMBERS: usize = 7;

    pub fn batches(&self) -> &[Batch] {
        &self.batches
    }

    pub fn clear(&mut self) {
        self.batches.clear();
    }

    /// Adds triangles to those of the same call and puts those of an earlier one away: of several
    /// steps before a picture, the last one counts. The error is what is wrong with them.
    pub fn add(&mut self, call: u64, values: &[f64], blend: Blend) -> Result<(), String> {
        if self.call != call {
            self.call = call;
            self.batches.clear();
        }
        let new = values.len() / Self::NUMBERS;
        let held: usize = self.batches.iter().map(|b| b.points.len()).sum();
        if held + new > MOST_POINTS {
            return Err(format!("{} corners in all; {MOST_POINTS} are the most", held + new));
        }
        if new == 0 {
            return Ok(());
        }
        // Neighbours with the same blending are one batch.
        let points = match self.batches.last_mut() {
            Some(last) if last.blend == blend => &mut last.points,
            _ => {
                self.batches.push(Batch { blend, points: Vec::with_capacity(new) });
                &mut self.batches.last_mut().expect("just added").points
            }
        };
        points.extend(values.as_chunks::<{ Self::NUMBERS }>().0.iter().map(|v| {
            let [x, y, z, r, g, b, a] = v.map(|v| v as f32);
            Point { position: [x, y, z], color: [r, g, b, a] }
        }));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TRIANGLE: [f64; 21] = [0.5; 21];

    #[test]
    fn calls_within_a_step_add_up_and_the_next_step_starts_again() {
        let mut drawing = Drawing::default();
        drawing.add(1, &TRIANGLE, Blend::Mix).unwrap();
        drawing.add(1, &TRIANGLE, Blend::Mix).unwrap();
        drawing.add(1, &TRIANGLE, Blend::Add).unwrap();
        let sizes: Vec<_> = drawing.batches().iter().map(|b| (b.blend, b.points.len())).collect();
        assert_eq!(sizes, [(Blend::Mix, 6), (Blend::Add, 3)]);
        drawing.add(2, &TRIANGLE, Blend::Mark).unwrap();
        assert_eq!(drawing.batches().len(), 1);
        drawing.add(3, &[], Blend::Mark).unwrap();
        assert!(drawing.batches().is_empty());
    }

    #[test]
    fn a_drawing_without_end_is_refused() {
        let mut drawing = Drawing::default();
        let many = vec![0.0; 21 * 50_000];
        assert!(drawing.add(1, &many, Blend::Mix).is_ok());
        assert!(drawing.add(1, &many, Blend::Mix).unwrap_err().contains("250000"));
    }
}
