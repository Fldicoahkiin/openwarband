//! What somebody has painted on the ground of a scene.

use crate::{Corner, Dice, Terrain};

/// Values for the corners of a ground. It can be of another size than the ground it is laid on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Paint {
    pub columns: usize,
    pub rows: usize,
    /// Metres that every corner is raised by, along X first.
    pub heights: Vec<f32>,
    /// Red, green, blue and alpha that the ground is multiplied with.
    pub colors: Vec<[u8; 4]>,
    /// How much there is of a kind of ground. A later one lies over the earlier ones.
    pub kinds: Vec<(u16, Vec<u8>)>,
}

/// Lays the paint on the ground, corner on corner from the first one. What reaches beyond the ground is left
/// out, and what the paint does not reach stays as it is.
pub fn paint(ground: &mut Terrain, _: &mut Dice) {
    let Some(paint) = ground.paint.clone() else { return };
    let mut each = |count: usize, change: &mut dyn FnMut(&mut Corner, usize)| {
        for (n, (x, y)) in
            (0..paint.rows).flat_map(|y| (0..paint.columns).map(move |x| (x, y))).enumerate()
        {
            if n < count && x < ground.columns && y < ground.rows {
                change(ground.corner_mut(x, y), n);
            }
        }
    };
    each(paint.heights.len(), &mut |corner, n| corner.height += paint.heights[n]);
    each(paint.colors.len(), &mut |corner, n| corner.color = paint.colors[n]);
}
