//! A place to try things out, for plugins that bring no ground: a floor with squares of a metre, a
//! ramp, stairs, blocks and a wall.

use glam::Vec3;
use openwarband_render::Vertex;

pub struct Yard {
    /// Three make a triangle.
    pub vertices: Vec<Vertex>,
}

impl Default for Yard {
    fn default() -> Self {
        Self::new()
    }
}

impl Yard {
    fn face(&mut self, corners: [Vec3; 4], color: [u8; 3]) {
        let [a, b, c, d] = corners;
        let normal = (b - a).cross(c - a).normalize_or(Vec3::Z).to_array();
        self.vertices.extend([a, b, c, a, c, d].map(|position| Vertex {
            position: position.into(),
            normal,
            tangent: [0.0; 4],
            uv: [0.0; 2],
            color: [color[0], color[1], color[2], 255],
            joints: [0; 4],
            weights: [0.0; 4],
        }));
    }

    /// From one corner to the other. `rise` lifts the far side of the top.
    fn block(&mut self, low: Vec3, high: Vec3, rise: f32, color: [u8; 3]) {
        let at = |x: f32, y: f32, z: f32| Vec3::new(x, y, z);
        let far = high.z + rise;
        let [a, b, c, d] = [(low.x, low.y), (high.x, low.y), (high.x, high.y), (low.x, high.y)];
        let top =
            [at(a.0, a.1, high.z), at(b.0, b.1, high.z), at(c.0, c.1, far), at(d.0, d.1, far)];
        self.face(top, color);
        let dark = color.map(|c| (f32::from(c) * 0.82) as u8);
        for i in 0..4 {
            let (p, q) = (top[i], top[(i + 1) % 4]);
            self.face([p.with_z(low.z), q.with_z(low.z), q, p], dark);
        }
    }

    pub fn new() -> Self {
        let mut yard = Self { vertices: vec![] };
        for x in -30..30i32 {
            for y in -30..30i32 {
                let shade = match (x.rem_euclid(5) == 0 || y.rem_euclid(5) == 0, (x + y) % 2 == 0) {
                    (true, _) => [118, 122, 126],
                    (_, true) => [152, 156, 158],
                    _ => [140, 144, 146],
                };
                let (x, y) = (x as f32, y as f32);
                let at = |dx: f32, dy: f32| Vec3::new(x + dx, y + dy, 0.0);
                yard.face([at(0.0, 0.0), at(1.0, 0.0), at(1.0, 1.0), at(0.0, 1.0)], shade);
            }
        }
        let place = Vec3::new;
        // A ramp that rises 2 metres in 6, up to a platform.
        yard.block(place(4.0, 4.0, 0.0), place(7.0, 10.0, 0.0), 2.0, [196, 150, 96]);
        yard.block(place(4.0, 10.0, 0.0), place(10.0, 14.0, 2.0), 0.0, [196, 150, 96]);
        // Stairs to the same platform.
        for i in 0..10u8 {
            let y = 7.0 + 0.3 * f32::from(i);
            let height = 0.2 * f32::from(i + 1);
            yard.block(place(7.5, y, 0.0), place(10.0, y + 0.3, height), 0.0, [110, 142, 170]);
        }
        for (x, y, size, height) in [
            (-4.0, 5.0, 1.0, 0.5),
            (-6.0, 6.0, 1.5, 1.0),
            (-8.5, 8.0, 2.0, 1.6),
            (-3.0, 11.0, 1.2, 0.3),
        ] {
            yard.block(place(x, y, 0.0), place(x + size, y + size, height), 0.0, [168, 92, 78]);
        }
        yard.block(place(-14.0, 18.0, 0.0), place(14.0, 18.6, 3.5), 0.0, [128, 132, 120]);
        yard
    }

    /// Other triangles, each kind in a colour of its own.
    pub fn plain(corners: &[Vec3], kinds: &[u32]) -> Self {
        let mut yard = Self { vertices: Vec::with_capacity(corners.len()) };
        for ([a, b, c], kind) in corners.as_chunks::<3>().0.iter().zip(kinds) {
            // Muted colours that go round the circle in steps of the golden angle.
            let turn = *kind as f32 * 2.4;
            let color = [0.0, 2.1, 4.2].map(|at| (150.0 + 45.0 * (turn + at).cos()) as u8);
            let normal = (*b - *a).cross(*c - *a).normalize_or(Vec3::Z).to_array();
            yard.vertices.extend([a, b, c].map(|position| Vertex {
                position: position.to_array(),
                normal,
                tangent: [0.0; 4],
                uv: [0.0; 2],
                color: [color[0], color[1], color[2], 255],
                joints: [0; 4],
                weights: [0.0; 4],
            }));
        }
        yard
    }

    pub fn corners(&self) -> Vec<Vec3> {
        self.vertices.iter().map(|v| v.position.into()).collect()
    }
}
