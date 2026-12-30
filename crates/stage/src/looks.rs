//! What surfaces look like at a point, for those who ask without drawing: the material that is seen
//! there, and its colour around the point as the renderer takes it, before any light.

use crate::{
    ground::Soils,
    place::Static,
    resources::{MeshContent, Sphere},
};
use glam::{Affine3A, Mat3A, Vec2, Vec3};
use openwarband_render::{
    Alpha, Cover, Image, Material, MaterialId, PixelFormat, TextureId, TextureUse, Vertex,
};
use std::{cell::OnceCell, collections::HashMap, sync::Arc};

/// Pixels along the edge of what is kept of a texture. Those that hold many things next to each other
/// need some for each of them.
const EDGE: u32 = 256;
/// Metres between the nine places around a point whose colours come together.
const STEP: f32 = 0.3;
/// What is seen may lie this many metres above what people walk on: a rug, or a blanket on a bed.
const ABOVE: f32 = 0.15;
/// Metres from a point within which its surface is looked for. The bodies that people walk on follow
/// what is seen only roughly.
const REACH: [f32; 2] = [0.3, 1.5];
/// How much nearer a surface has to be that faces another way, in metres.
const ASIDE: f32 = 0.3;

fn linear(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn stored(light: f32) -> f32 {
    if light <= 0.003_130_8 { light * 12.92 } else { 1.055 * light.powf(1.0 / 2.4) - 0.055 }
}

/// The small levels of a texture, down to a single pixel.
#[derive(Clone, Debug)]
pub struct Small {
    image: Image,
    usage: TextureUse,
}

/// An image with a quarter of the pixels, each the average of what it covers.
fn halved(size: [u32; 2], pixels: &[[f32; 4]]) -> ([u32; 2], Vec<[f32; 4]>) {
    let half = size.map(|edge| (edge / 2).max(1));
    let pixel = |x: u32, y: u32| {
        let sum = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(dx, dy)| {
            let (x, y) = ((2 * x + dx).min(size[0] - 1), (2 * y + dy).min(size[1] - 1));
            pixels[(y * size[0] + x) as usize]
        });
        std::array::from_fn(|c| sum.iter().map(|pixel| pixel[c]).sum::<f32>() / 4.0)
    };
    let places = (0..half[1]).flat_map(|y| (0..half[0]).map(move |x| (x, y)));
    (half, places.map(|(x, y)| pixel(x, y)).collect())
}

impl Small {
    pub fn new(image: &Image, usage: TextureUse) -> Self {
        let whole = image.size[0].max(image.size[1]).ilog2() as usize + 1;
        if image.levels.len() >= whole {
            return Self { image: image.smaller_than(EDGE), usage };
        }
        // Files without small levels get them here. Light is added up, not the numbers for it.
        let (to_light, from_light) = match usage {
            TextureUse::Color => (linear as fn(f32) -> f32, stored as fn(f32) -> f32),
            TextureUse::Data => (f32::from as fn(f32) -> f32, f32::from as fn(f32) -> f32),
        };
        let bytes = |pixels: &[[f32; 4]]| {
            let byte = |value: f32| (value * 255.0).round() as u8;
            let pixel = |&[r, g, b, a]: &[f32; 4]| {
                let [r, g, b] = [r, g, b].map(|c| byte(from_light(c)));
                [r, g, b, byte(a)]
            };
            pixels.iter().flat_map(pixel).collect::<Vec<u8>>()
        };
        let last = image.levels.len() - 1;
        let mut size = image.level_size(last);
        let places = (0..size[1]).flat_map(|y| (0..size[0]).map(move |x| (x, y)));
        let light = |(x, y)| {
            let [r, g, b, a] = image.pixel(last, x, y);
            [to_light(r), to_light(g), to_light(b), a]
        };
        let mut pixels: Vec<_> = places.map(light).collect();
        while size.iter().any(|edge| *edge > EDGE) {
            (size, pixels) = halved(size, &pixels);
        }
        let mut levels = vec![bytes(&pixels)];
        let largest = size;
        while size != [1, 1] {
            (size, pixels) = halved(size, &pixels);
            levels.push(bytes(&pixels));
        }
        Self { image: Image { size: largest, format: PixelFormat::Rgba8, levels }, usage }
    }

    /// The colour around a place, over this share of the texture's width, and how much is covered.
    fn at(&self, uv: Vec2, share: f32, holes: bool) -> ([f32; 3], f32) {
        // Smaller levels mix what is there with what is not. So holes are looked at closely.
        let fits = |&n: &usize| holes || share * self.image.level_size(n)[0] as f32 <= 1.0;
        let last = self.image.levels.len() - 1;
        let level = (0..last).find(fits).unwrap_or(last);
        let size = self.image.level_size(level);
        let [(x, u), (y, v)] = [0, 1].map(|axis| {
            let edge = size[axis] as f32;
            let place = uv[axis].rem_euclid(1.0) * edge - 0.5;
            let low = place.floor();
            let index = |n: f32| (n.rem_euclid(edge) as u32).min(size[axis] - 1);
            ([index(low), index(low + 1.0)], place - low)
        });
        let mut sum = [0.0; 4];
        for (row, v) in y.into_iter().zip([1.0 - v, v]) {
            for (column, u) in x.into_iter().zip([1.0 - u, u]) {
                let [r, g, b, a] = self.image.pixel(level, column, row);
                let color = match self.usage {
                    TextureUse::Color => [r, g, b].map(linear),
                    TextureUse::Data => [r, g, b],
                };
                let covered = u * v * if holes { a } else { 1.0 };
                (0..3).for_each(|c| sum[c] += covered * color[c]);
                sum[3] += covered;
            }
        }
        ([0, 1, 2].map(|c| sum[c] / sum[3].max(1e-4)), sum[3])
    }
}

/// What the loader keeps of a texture.
#[derive(Clone, Debug)]
pub enum Kept {
    Small(Small),
    /// The whole, as RGBA. In a mask of the ground each pixel belongs to a corner.
    Pixels {
        size: [u32; 2],
        pixels: Vec<u8>,
    },
}

impl Kept {
    /// Shares of the three surfaces of a cover at a place, as the renderer mixes them.
    fn mask(&self, uv: Vec2) -> [f32; 3] {
        let Self::Pixels { size, pixels } = self else { return [0.0; 3] };
        let place = uv * Vec2::new(size[0] as f32, size[1] as f32) - 0.5;
        let low = place.floor();
        let part = place - low;
        let pixel = |dx: f32, dy: f32| {
            let within = |n: f32, edge: u32| n.clamp(0.0, edge as f32 - 1.0) as usize;
            let (x, y) = (within(low.x + dx, size[0]), within(low.y + dy, size[1]));
            let at = (y * size[0] as usize + x) * 4;
            [0, 1, 2].map(|c| f32::from(pixels.get(at + c).copied().unwrap_or(0)) / 255.0)
        };
        let corners = [pixel(0.0, 0.0), pixel(1.0, 0.0), pixel(0.0, 1.0), pixel(1.0, 1.0)];
        [0, 1, 2].map(|c| {
            let along = |a: usize| corners[a][c] + (corners[a + 1][c] - corners[a][c]) * part.x;
            along(0) + (along(2) - along(0)) * part.y
        })
    }
}

/// Triangles of a mesh, sorted into boxes.
#[derive(Debug, Default)]
struct Tree {
    boxes: Vec<Branch>,
    order: Vec<u32>,
}

#[derive(Debug)]
struct Branch {
    low: Vec3,
    high: Vec3,
    /// The first of its triangles in `order`. Without any, the second of the two boxes in it, and the
    /// first one follows right after this.
    from: u32,
    count: u32,
}

impl Tree {
    fn new(mesh: &MeshContent) -> Self {
        let corners = |t: u32| {
            let at = t as usize * 3;
            [0, 1, 2].map(|n| Vec3::from(mesh.vertices[mesh.indices[at + n] as usize].position))
        };
        let count = (mesh.indices.len() / 3) as u32;
        let middles: Vec<Vec3> =
            (0..count).map(|t| corners(t).iter().sum::<Vec3>() / 3.0).collect();
        let mut tree = Self { boxes: vec![], order: (0..count).collect() };
        // Triangles from and to, and the box whose second part they are.
        let mut open = vec![(0, count as usize, None)];
        while let Some((from, to, parent)) = open.pop() {
            let at = tree.boxes.len();
            if let Some(parent) = parent {
                let parent: &mut Branch = &mut tree.boxes[parent];
                parent.from = at as u32;
            }
            let part = &mut tree.order[from..to];
            let start = (Vec3::INFINITY, Vec3::NEG_INFINITY);
            let points = part.iter().flat_map(|t| corners(*t));
            let (low, high) = points.fold(start, |(a, b), p| (a.min(p), b.max(p)));
            if part.len() <= 8 {
                let count = part.len() as u32;
                tree.boxes.push(Branch { low, high, from: from as u32, count });
                continue;
            }
            let axis = (high - low).max_position();
            let half = part.len() / 2;
            part.select_nth_unstable_by(half, |a, b| {
                let along = |t: &u32| middles[*t as usize][axis];
                along(a).total_cmp(&along(b)).then(a.cmp(b))
            });
            tree.boxes.push(Branch { low, high, from: 0, count: 0 });
            open.push((from + half, to, Some(at)));
            open.push((from, from + half, None));
        }
        tree
    }

    /// Calls `each` with the triangles whose boxes touch this one.
    fn near(&self, low: Vec3, high: Vec3, mut each: impl FnMut(u32)) {
        let mut open = vec![0];
        while let Some(at) = open.pop() {
            let Some(branch) = self.boxes.get(at) else { continue };
            if branch.low.cmpgt(high).any() || branch.high.cmplt(low).any() {
                continue;
            }
            let from = branch.from as usize;
            if branch.count == 0 {
                open.extend([from, at + 1]);
            } else {
                self.order[from..from + branch.count as usize].iter().for_each(|t| each(*t));
            }
        }
    }
}

/// Shares of the corners at the point of a triangle that is nearest to another point.
///
/// Ericson, "Real-Time Collision Detection", 2005, section 5.1.5.
fn nearest([a, b, c]: [Vec3; 3], p: Vec3) -> [f32; 3] {
    let (ab, ac) = (b - a, c - a);
    let (d1, d2) = (ab.dot(p - a), ac.dot(p - a));
    if d1 <= 0.0 && d2 <= 0.0 {
        return [1.0, 0.0, 0.0];
    }
    let (d3, d4) = (ab.dot(p - b), ac.dot(p - b));
    if d3 >= 0.0 && d4 <= d3 {
        return [0.0, 1.0, 0.0];
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return [1.0 - v, v, 0.0];
    }
    let (d5, d6) = (ab.dot(p - c), ac.dot(p - c));
    if d6 >= 0.0 && d5 <= d6 {
        return [0.0, 0.0, 1.0];
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return [1.0 - w, 0.0, w];
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 >= d3 && d5 >= d6 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return [0.0, 1.0 - w, w];
    }
    let whole = va + vb + vc;
    if whole == 0.0 {
        return [1.0, 0.0, 0.0];
    }
    let (v, w) = (vb / whole, vc / whole);
    [1.0 - v - w, v, w]
}

/// How far one has to go this way from a point to a triangle, less than nothing if it lies the other
/// way, and the shares of the corners there. Möller and Trumbore, 1997.
fn straight([a, b, c]: [Vec3; 3], point: Vec3, way: Vec3) -> Option<(f32, [f32; 3])> {
    let (ab, ac, from) = (b - a, c - a, point - a);
    let turn = 1.0 / ab.dot(way.cross(ac));
    let u = from.dot(way.cross(ac)) * turn;
    let v = way.dot(from.cross(ab)) * turn;
    let within = turn.is_finite() && u >= 0.0 && v >= 0.0 && u + v <= 1.0;
    within.then(|| (ac.dot(from.cross(ab)) * turn, [1.0 - u - v, u, v]))
}

struct Shape {
    content: Arc<MeshContent>,
    /// Made when somebody first asks near it.
    tree: OnceCell<Tree>,
}

/// A mesh in its place.
struct Thing {
    place: Affine3A,
    back: Affine3A,
    middle: Vec3,
    radius: f32,
    shape: usize,
    material: usize,
}

impl Thing {
    fn new(place: Affine3A, sphere: Sphere, shape: usize, material: MaterialId) -> Self {
        let Mat3A { x_axis, y_axis, z_axis } = place.matrix3;
        let largest = x_axis.length().max(y_axis.length()).max(z_axis.length());
        Self {
            place,
            back: place.inverse(),
            middle: place.transform_point3(sphere.center),
            radius: sphere.radius * largest,
            shape,
            material: material.0 as usize,
        }
    }
}

/// Edge of the squares into which a place is divided, in metres. Around a point, only the things in its
/// square are looked at.
const SQUARE: f32 = 8.0;
/// Things that reach further than this, such as the hills around a place, are near everywhere.
const LARGE: f32 = 100.0;

/// The surfaces of a place that can be touched.
#[derive(Default)]
pub struct Looks {
    things: Vec<Thing>,
    /// Positions in `things` of what may be near a point in a square, in the order of the scene.
    squares: HashMap<[i32; 2], Vec<u32>>,
    large: Vec<u32>,
    shapes: Vec<Shape>,
    /// With their names. Handles in them are positions in `textures`.
    materials: Vec<(String, Material)>,
    textures: Vec<Option<Kept>>,
    soils: Soils,
}

impl std::fmt::Debug for Looks {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Looks of {} things in {} shapes", self.things.len(), self.shapes.len())
    }
}

/// What a surface looks like around a point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// Position of its material in [`Looks::names`]. On the ground, that is the kind of ground.
    pub material: usize,
    /// Linear, from 0 to 1, without any light.
    pub color: [f32; 3],
}

/// A triangle in its place.
struct Triangle<'l> {
    /// Where it is from, and the position of that among those that were asked.
    looks: &'l Looks,
    part: usize,
    /// 0 if it covers by itself, and 1 if it does by its alpha.
    kind: usize,
    thing: &'l Thing,
    corners: [&'l Vertex; 3],
    places: [Vec3; 3],
}

/// A point on a triangle.
struct Found<'l> {
    /// Metres from where somebody asks to that point, against the way that the surface faces.
    above: f32,
    triangle: &'l Triangle<'l>,
    /// Shares of the corners at the point.
    shares: [f32; 3],
}

/// The best of what covers by itself, and the best of what covers by its alpha.
fn best<'l>(
    triangles: &'l [Triangle],
    point: Vec3,
    normal: Vec3,
    reach: f32,
    beside: bool,
) -> [Option<Found<'l>>; 2] {
    let mut best: [Option<(f32, Found)>; 2] = [None, None];
    for triangle in triangles {
        let places = triangle.places;
        let (score, above, shares) = match straight(places, point, normal) {
            // The upper one of two hides the other.
            Some((above, shares)) if (0.0..=ABOVE).contains(&above) => (-above, above, shares),
            Some((above, shares)) if above.abs() <= reach => (above.abs(), above, shares),
            Some(_) => continue,
            None if !beside => continue,
            None => {
                let shares = nearest(places, point);
                let way = (0..3).map(|n| places[n] * shares[n]).sum::<Vec3>() - point;
                if way.length() > reach {
                    continue;
                }
                let above = way.dot(normal);
                let aside = (way - normal * above).length();
                (way.length() + aside + ASIDE, above, shares)
            }
        };
        let [a, b, c] = places;
        let faces = (b - a).cross(c - a).normalize_or_zero().dot(normal).abs();
        let score = score + ASIDE * (1.0 - faces);
        // The first one stays if another is as good, so the order of the scene decides.
        let best = &mut best[triangle.kind];
        if best.as_ref().is_none_or(|best| score < best.0) {
            *best = Some((score, Found { above, triangle, shares }));
        }
    }
    best.map(|best| best.map(|(_, found)| found))
}

/// What is seen at a point that faces about this way, where several looks are together, and in which of
/// them. Each has its place in the world. What people walk on and bump into are simple bodies, and what
/// is seen may lie a little away from them.
pub fn seen_at(parts: &[(&Looks, Affine3A)], point: Vec3, normal: Vec3) -> Option<(usize, Look)> {
    let around = |reach: f32| {
        let mut triangles = vec![];
        for (part, (looks, place)) in parts.iter().enumerate() {
            looks.near((part, *place), point, reach, &mut triangles);
        }
        triangles
    };
    let mut near = REACH.iter().map(|reach| (*reach, around(*reach + STEP)));
    let (triangles, (part, material, color, covers)) = near.find_map(|(reach, triangles)| {
        let seen = seen(&triangles, point, normal, reach, true)?;
        Some((triangles, seen))
    })?;
    let side = normal.any_orthonormal_vector() * STEP;
    let other = normal.cross(side);
    let ways =
        [side, -side, other, -other, side + other, side - other, other - side, -side - other];
    let around =
        ways.iter().filter_map(|way| seen(&triangles, point + *way, normal, REACH[0], false));
    // Where leaves leave a hole, there is nothing to add.
    let start = (color.map(|c| c * covers), covers);
    let (sum, whole) = around.fold(start, |(sum, whole), (_, _, color, covers)| {
        ([0, 1, 2].map(|c| sum[c] + color[c] * covers), whole + covers)
    });
    let (looks, place) = parts[part];
    let known = (!looks.materials[material].0.is_empty()).then_some(material);
    let there = || looks.soil(place.inverse().transform_point3(point).truncate());
    let material = known.or_else(there)?;
    Some((part, Look { material, color: sum.map(|c| c / whole.max(1e-4)) }))
}

/// Where the triangle is from that is seen on a line through a point, or `beside` it, with its material,
/// the colour, and how much of it is covered.
fn seen(
    triangles: &[Triangle],
    point: Vec3,
    normal: Vec3,
    reach: f32,
    beside: bool,
) -> Option<(usize, usize, [f32; 3], f32)> {
    let [below, over] = best(triangles, point, normal, reach, beside);
    let color = |found: &Found| found.triangle.looks.color(found);
    // Earth on a floor, or a shadow that is painted there, covers what it lies on by its alpha.
    let (found, color, covers) = match (below, over) {
        (Some(below), Some(over)) if over.above >= below.above - 1e-3 => {
            let [[r, g, b, covers], [x, y, z, alpha]] = [&below, &over].map(color);
            let color = [(r, x), (g, y), (b, z)].map(|(a, b)| a + (b - a) * alpha);
            (if alpha < 0.5 { below } else { over }, color, covers.max(alpha))
        }
        (Some(one), _) | (None, Some(one)) => {
            let [r, g, b, covers] = color(&one);
            (one, [r, g, b], covers)
        }
        (None, None) => return None,
    };
    Some((found.triangle.part, found.triangle.thing.material, color, covers))
}

impl Looks {
    /// `meshes`, `spheres`, `materials` and `textures` are those that handles in `statics` name.
    pub(crate) fn new(
        statics: &[Static],
        meshes: &[Option<Arc<MeshContent>>],
        spheres: &[Sphere],
        materials: Vec<(String, Material)>,
        textures: Vec<Option<Kept>>,
        soils: Soils,
    ) -> Self {
        let mut looks = Self { materials, textures, soils, ..Self::default() };
        let mut shapes = vec![None; meshes.len()];
        for object in statics.iter().filter(|object| object.solid) {
            let Some((_, parts)) = object.levels.first() else { continue };
            for &(mesh, material) in parts {
                let mesh = mesh.0 as usize;
                let Some(content) = &meshes[mesh] else { continue };
                let shape = *shapes[mesh].get_or_insert_with(|| {
                    let content = content.clone();
                    looks.shapes.push(Shape { content, tree: OnceCell::new() });
                    looks.shapes.len() - 1
                });
                looks.things.push(Thing::new(object.place, spheres[mesh], shape, material));
            }
        }
        looks.divide();
        looks
    }

    fn divide(&mut self) {
        let far = REACH[1] + STEP;
        for (n, thing) in (0..).zip(&self.things) {
            if thing.radius > LARGE {
                self.large.push(n);
                continue;
            }
            let [low, high] = [-1.0, 1.0].map(|way| {
                let at = thing.middle.truncate() + way * (thing.radius + far);
                (at / SQUARE).floor().as_ivec2()
            });
            for y in low.y..=high.y {
                (low.x..=high.x).for_each(|x| self.squares.entry([x, y]).or_default().push(n));
            }
        }
    }

    /// Things that no place of the game has: meshes with a position in `materials` each. Handles in
    /// those are positions in `images`, which are colours.
    pub fn of(
        meshes: Vec<(MeshContent, usize)>,
        materials: Vec<(String, Material)>,
        images: &[Option<Image>],
    ) -> Self {
        let kept = |image: &Image| Kept::Small(Small::new(image, TextureUse::Color));
        let textures = images.iter().map(|image| image.as_ref().map(kept)).collect();
        let mut looks = Self { materials, textures, ..Self::default() };
        for (shape, (content, material)) in meshes.into_iter().enumerate() {
            let (sphere, material) = (content.sphere(), MaterialId(material as u32));
            looks.things.push(Thing::new(Affine3A::IDENTITY, sphere, shape, material));
            looks.shapes.push(Shape { content: Arc::new(content), tree: OnceCell::new() });
        }
        looks.divide();
        looks
    }

    /// Triangles without a texture, in the colours of their corners.
    pub fn plain(name: &str, vertices: &[Vertex]) -> Self {
        let indices = (0..vertices.len() as u32).collect();
        let content = MeshContent { vertices: vertices.to_vec(), indices };
        Self::of(vec![(content, 0)], vec![(name.to_owned(), Material::default())], &[])
    }

    /// Names of materials and of kinds of ground.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.materials.iter().map(|(name, _)| name).chain(&self.soils.names).map(String::as_str)
    }

    /// The kind of ground at a place, whatever stands on it. Its position in `names`.
    pub fn soil(&self, place: Vec2) -> Option<usize> {
        Some(self.materials.len() + self.soils.at(place)?)
    }

    /// The surface at a point that faces about this way.
    pub fn at(&self, point: Vec3, normal: Vec3) -> Option<Look> {
        seen_at(&[(self, Affine3A::IDENTITY)], point, normal).map(|(_, look)| look)
    }

    /// Adds the triangles around a point of the world, where this is the part with a number at a place.
    fn near<'l>(
        &'l self,
        (part, home): (usize, Affine3A),
        point: Vec3,
        reach: f32,
        out: &mut Vec<Triangle<'l>>,
    ) {
        let point = home.inverse().transform_point3(point);
        let square = (point.truncate() / SQUARE).floor().as_ivec2();
        let there = self.squares.get(&square.to_array()).into_iter().flatten();
        for &n in self.large.iter().chain(there) {
            let thing = &self.things[n as usize];
            if thing.middle.distance_squared(point) > (thing.radius + reach).powi(2) {
                continue;
            }
            let kind = match self.materials[thing.material].1.alpha {
                Alpha::Opaque | Alpha::Mask(_) => 0,
                Alpha::Blend => 1,
                // Light and shade are no surface.
                Alpha::Add | Alpha::Multiply => continue,
            };
            let shape = &self.shapes[thing.shape];
            let mesh = &shape.content;
            let middle = thing.back.transform_point3(point);
            let Mat3A { x_axis, y_axis, z_axis } = thing.back.matrix3;
            let half = Vec3::from((x_axis.abs() + y_axis.abs() + z_axis.abs()) * reach);
            let tree = shape.tree.get_or_init(|| Tree::new(mesh));
            let place = home * thing.place;
            tree.near(middle - half, middle + half, |t| {
                let at = t as usize * 3;
                let corners = [0, 1, 2].map(|n| &mesh.vertices[mesh.indices[at + n] as usize]);
                let places = corners.map(|v| place.transform_point3(v.position.into()));
                out.push(Triangle { looks: self, part, kind, thing, corners, places });
            });
        }
    }

    /// As `texels` in `scene.wgsl`, over as much of the texture as lies between two of the places that
    /// are looked at. Alpha comes last.
    fn color(&self, found: &Found) -> [f32; 4] {
        let Found { triangle: Triangle { thing, corners, places, .. }, shares, .. } = found;
        let (_, material) = &self.materials[thing.material];
        let [a, b, c] = corners.map(|corner| Vec2::from(corner.uv));
        let uv = a * shares[0] + b * shares[1] + c * shares[2];
        let area = (places[1] - places[0]).cross(places[2] - places[0]).length();
        let width = ((b - a).perp_dot(c - a).abs() / area.max(1e-6)).sqrt() * STEP;
        let holes = matches!(material.alpha, Alpha::Mask(_) | Alpha::Blend);
        let texture = |id: TextureId, repeat: f32| match self.textures.get(id.0 as usize) {
            Some(Some(Kept::Small(small))) => small.at(uv * repeat, width * repeat, holes),
            _ => ([1.0; 3], 1.0),
        };
        let whole = ([1.0; 3], 1.0);
        let (base, covered) = material.base_color.map_or(whole, |id| texture(id, 1.0));
        let mut color = [0, 1, 2].map(|c| base[c] * material.color[c]);
        if let Some(Cover { mask, mask_scale, mask_offset, surfaces, encoded }) = material.cover {
            let at = uv * Vec2::from(mask_scale) + Vec2::from(mask_offset);
            let kept = self.textures.get(mask.0 as usize).and_then(Option::as_ref);
            let shares = kept.map_or([0.0; 3], |kept| kept.mask(at));
            for (surface, share) in surfaces.iter().zip(shares) {
                let Some(surface) = surface else { continue };
                let (over, _) = texture(surface.base_color, surface.repeat);
                color = [0, 1, 2].map(|c| {
                    let over = over[c] * surface.color[c];
                    if encoded {
                        (color[c].sqrt() + (over.sqrt() - color[c].sqrt()) * share).powi(2)
                    } else {
                        color[c] + (over - color[c]) * share
                    }
                });
            }
        }
        let corner = |n: usize| corners[n].color.map(|byte| f32::from(byte) / 255.0);
        let painted = |c: usize| (0..3).map(|n| linear(corner(n)[c]) * shares[n]).sum::<f32>();
        // As it is for who does not look along it.
        let straight = material.by_angle.map_or(1.0, |by| by.straight);
        let [r, g, b] = [0, 1, 2].map(|c| (color[c] * painted(c) * straight).clamp(0.0, 1.0));
        let alpha: f32 = (0..3).map(|n| corner(n)[3] * shares[n]).sum();
        let alpha = if holes { covered * alpha * material.color[3] } else { 1.0 };
        [r, g, b, alpha.clamp(0.0, 1.0)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resources::vertex;
    use openwarband_render::{CoverSurface, MeshId};

    fn image(edge: u32, pixel: impl Fn(u32) -> [u8; 4]) -> Small {
        let pixels = (0..edge * edge).flat_map(|n| pixel(n % edge)).collect();
        let image = Image { size: [edge; 2], format: PixelFormat::Rgba8, levels: vec![pixels] };
        Small::new(&image, TextureUse::Color)
    }

    /// Red on the left half and blue on the right one.
    fn halves() -> Small {
        image(64, |x| if x < 32 { [255, 0, 0, 255] } else { [0, 0, 255, 255] })
    }

    /// A square of 8 metres in the plane Z, whose texture repeats every 4 metres.
    fn looks(
        place: Affine3A,
        material: Material,
        textures: Vec<Small>,
        mask: Option<Kept>,
    ) -> Looks {
        let corner = |[x, y]: [f32; 2]| vertex(Vec3::new(x, y, 0.0), Vec3::Z, [x / 4.0, y / 4.0]);
        let vertices = [[0.0, 0.0], [8.0, 0.0], [8.0, 8.0], [0.0, 8.0]].map(corner).to_vec();
        let mesh = MeshContent { vertices, indices: vec![0, 1, 2, 0, 2, 3] };
        let sphere = mesh.sphere();
        let mut textures: Vec<_> = textures.into_iter().map(|t| Some(Kept::Small(t))).collect();
        textures.push(mask);
        let object = Static::plain(place, vec![(MeshId(0), MaterialId(0))]);
        let materials = vec![("floor".into(), material)];
        let meshes = [Some(Arc::new(mesh))];
        Looks::new(&[object], &meshes, &[sphere], materials, textures, Soils::default())
    }

    fn textured() -> Material {
        Material { base_color: Some(TextureId(0)), ..Material::default() }
    }

    fn check(look: Option<Look>, color: [f32; 3]) {
        let look = look.expect("a surface");
        // What lies a little further away counts as well.
        let near = (0..3).all(|c| (look.color[c] - color[c]).abs() < 0.05);
        assert!(near, "{:?} and not {color:?}", look.color);
    }

    #[test]
    fn a_texture_shows_where_it_lies() {
        let material = Material { color: [0.5; 4], ..textured() };
        let looks = looks(Affine3A::IDENTITY, material, vec![halves()], None);
        let at = |x: f32| looks.at(Vec3::new(x, 1.5, 0.05), Vec3::Z);
        check(at(1.0), [0.5, 0.0, 0.0]);
        check(at(3.0), [0.0, 0.0, 0.5]);
        // After one more repeat, and where both halves meet.
        check(at(7.0), [0.0, 0.0, 0.5]);
        check(at(2.0), [0.25, 0.0, 0.25]);
        assert_eq!(looks.at(Vec3::new(1.0, 1.0, 1.6), Vec3::Z), None);
    }

    #[test]
    fn a_thing_takes_its_surface_along() {
        // Twice as large and upright: its X goes up, and it faces -X.
        let turn = Mat3A::from_cols(Vec3::Z.into(), Vec3::Y.into(), (-Vec3::X).into());
        let place = Affine3A { matrix3: turn * 2.0, translation: Vec3::new(50.0, 0.0, 0.0).into() };
        let looks = looks(place, textured(), vec![halves()], None);
        check(looks.at(Vec3::new(49.9, 3.0, 2.0), -Vec3::X), [1.0, 0.0, 0.0]);
        check(looks.at(Vec3::new(49.9, 3.0, 6.0), -Vec3::X), [0.0, 0.0, 1.0]);
    }

    #[test]
    fn covers_lie_over_what_is_below_as_their_mask_says() {
        let surface = |id: u32| CoverSurface {
            base_color: TextureId(id),
            normal: None,
            color: [1.0; 3],
            repeat: 1.0,
        };
        // Its corners lie at 0 and 8 metres: nothing, the first, nothing, and both.
        let mask = [[0, 0, 0, 255], [255, 0, 0, 255], [0, 0, 0, 255], [255, 255, 0, 255]];
        let cover = Cover {
            mask: TextureId(3),
            mask_scale: [0.25; 2],
            mask_offset: [0.25; 2],
            surfaces: [Some(surface(1)), Some(surface(2)), None],
            encoded: false,
        };
        let material = Material { cover: Some(cover), ..textured() };
        let mask = Kept::Pixels { size: [2, 2], pixels: mask.concat() };
        let [white, black] = [255, 0].map(|value| image(1, |_| [value, value, value, 255]));
        let textures = vec![white, halves(), black];
        let looks = looks(Affine3A::IDENTITY, material, textures, Some(mask));
        let at = |x: f32, y: f32| looks.at(Vec3::new(x, y, 0.0), Vec3::Z);
        check(at(0.0, 0.0), [1.0; 3]);
        check(at(8.0, 8.0), [0.0; 3]);
        // Half of the first, where its own halves meet.
        check(at(4.0, 0.0), [0.75, 0.5, 0.75]);
    }

    #[test]
    fn small_things_do_not_mix_with_others_on_their_texture() {
        // A table of 30 centimetres with a red top on a blue floor. Both share one texture.
        let corner = |x: f32, y: f32, z: f32, u: f32| {
            vertex(Vec3::new(x, y, z), Vec3::Z, [0.25 + u, 0.25 + (x + y) * 0.1])
        };
        let square = |low: f32, high: f32, z: f32, u: f32| {
            [[low, low], [high, low], [high, high], [low, high]].map(|[x, y]| corner(x, y, z, u))
        };
        let mut vertices = [square(-0.15, 0.15, 0.4, 0.0), square(-3.0, 3.0, 0.0, 0.5)].concat();
        // The texture runs along with each of them.
        vertices.iter_mut().for_each(|v| v.uv[0] += v.position[0] * 0.05);
        let mesh = MeshContent { vertices, indices: vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7] };
        let sphere = mesh.sphere();
        let object = Static::plain(Affine3A::IDENTITY, vec![(MeshId(0), MaterialId(0))]);
        let looks = Looks::new(
            &[object],
            &[Some(Arc::new(mesh))],
            &[sphere],
            vec![("objects".into(), textured())],
            vec![Some(Kept::Small(halves()))],
            Soils::default(),
        );
        check(looks.at(Vec3::new(0.0, 0.0, 0.4), Vec3::Z), [1.0, 0.0, 0.0]);
        check(looks.at(Vec3::new(1.0, 1.0, 0.0), Vec3::Z), [0.0, 0.0, 1.0]);
    }

    #[test]
    fn what_lies_on_a_floor_covers_it_by_its_alpha() {
        // Red over blue, a centimetre above it, thin at X 0 and thick at X 8.
        let layer = |z: f32, u: f32, alpha: [u8; 2]| {
            let corners = [[0.0, 0.0], [8.0, 0.0], [8.0, 8.0], [0.0, 8.0]];
            let vertices = corners.map(|[x, y]| {
                let mut v = vertex(Vec3::new(x, y, z), Vec3::Z, [u + x / 100.0, y / 100.0]);
                v.color[3] = alpha[usize::from(x > 0.0)];
                v
            });
            MeshContent { vertices: vertices.to_vec(), indices: vec![0, 1, 2, 0, 2, 3] }
        };
        let meshes = [layer(0.0, 0.7, [255; 2]), layer(0.01, 0.2, [0, 255])];
        let spheres = meshes.each_ref().map(MeshContent::sphere);
        let objects =
            [0, 1].map(|n| Static::plain(Affine3A::IDENTITY, vec![(MeshId(n), MaterialId(n))]));
        let earth = Material { alpha: Alpha::Blend, ..textured() };
        let looks = Looks::new(
            &objects,
            &meshes.map(|mesh| Some(Arc::new(mesh))),
            &spheres,
            vec![("floor".into(), textured()), ("earth".into(), earth)],
            vec![Some(Kept::Small(halves()))],
            Soils::default(),
        );
        let at = |x: f32| looks.at(Vec3::new(x, 4.0, 0.0), Vec3::Z);
        check(at(2.0), [0.25, 0.0, 0.75]);
        check(at(6.0), [0.75, 0.0, 0.25]);
        assert_eq!([at(2.0), at(6.0)].map(|look| look.unwrap().material), [0, 1]);
    }

    #[test]
    fn a_slab_on_a_meadow_hides_it_wherever_it_lies() {
        let square = |edge: f32, color: [u8; 4]| {
            let corners = [[-edge, -edge], [edge, -edge], [edge, edge], [-edge, edge]];
            let vertices = corners
                .map(|[x, y]| Vertex { color, ..vertex(Vec3::new(x, y, 0.0), Vec3::Z, [0.0; 2]) });
            MeshContent { vertices: vertices.to_vec(), indices: vec![0, 1, 2, 0, 2, 3] }
        };
        let of = |name: &str, content| {
            Looks::of(vec![(content, 0)], vec![(name.to_owned(), Material::default())], &[])
        };
        let meadow = of("meadow", square(50.0, [0, 255, 0, 255]));
        let slab = of("slab", square(1.0, [255, 0, 0, 255]));
        // Far from the middle of the meadow, turned by an eighth, and five centimetres high.
        let place = Affine3A::from_rotation_translation(
            glam::Quat::from_rotation_z(0.785),
            Vec3::new(30.0, -20.0, 0.05),
        );
        let parts = [(&meadow, Affine3A::IDENTITY), (&slab, place)];
        let at = |x: f32, y: f32| seen_at(&parts, Vec3::new(x, y, 0.0), Vec3::Z).unwrap();
        // Its corners reach further than its edges.
        let [middle, corner, beside] = [at(30.0, -20.0), at(31.3, -20.0), at(31.3, -21.3)];
        assert_eq!([middle.0, corner.0, beside.0], [1, 1, 0]);
        assert_eq!([middle.1.color, beside.1.color], [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]);
        // What is there without the slab.
        assert!(slab.at(Vec3::new(30.0, -20.0, 0.0), Vec3::Z).is_none());
    }

    #[test]
    fn what_lies_below_comes_before_a_frame_to_the_side() {
        // The boards of a bed, and its edge 15 centimetres from the middle and 20 higher.
        let square = |low: [f32; 2], high: [f32; 2], z: f32| {
            let corners = [low, [high[0], low[1]], high, [low[0], high[1]]];
            let corner = |[x, y]: [f32; 2]| vertex(Vec3::new(x, y, z), Vec3::Z, [x, y]);
            MeshContent { vertices: corners.map(corner).to_vec(), indices: vec![0, 1, 2, 0, 2, 3] }
        };
        let meshes = [square([-0.5, -1.0], [0.5, 1.0], 0.3), square([0.15, -1.0], [0.3, 1.0], 0.5)];
        let spheres = meshes.each_ref().map(MeshContent::sphere);
        let objects =
            [0, 1].map(|n| Static::plain(Affine3A::IDENTITY, vec![(MeshId(n), MaterialId(n))]));
        let material = |name: &str| (name.to_owned(), Material::default());
        let looks = Looks::new(
            &objects,
            &meshes.map(|mesh| Some(Arc::new(mesh))),
            &spheres,
            vec![material("boards"), material("edge")],
            vec![],
            Soils::default(),
        );
        let at = |x: f32, z: f32| looks.at(Vec3::new(x, 0.0, z), Vec3::Z).unwrap().material;
        assert_eq!([at(0.0, 0.5), at(0.2, 0.5)], [0, 1]);
        // The edge hides the boards also from somebody who lies a little lower.
        assert_eq!(at(0.2, 0.4), 1);
        // Beyond both, the nearer one is there.
        assert_eq!(at(0.6, 0.35), 0);
    }

    #[test]
    fn leaves_have_the_colour_of_what_covers() {
        // A quarter is green, and the rest is black and clear.
        let leaves = image(16, |x| if x % 4 == 0 { [0, 255, 0, 255] } else { [0; 4] });
        let place = Vec3::new(3.0, 3.0, 0.0);
        let color = |material| {
            let looks = looks(Affine3A::IDENTITY, material, vec![leaves.clone()], None);
            looks.at(place, Vec3::Z)
        };
        check(color(Material { alpha: Alpha::Mask(0.5), ..textured() }), [0.0, 1.0, 0.0]);
        check(color(textured()), [0.0, 0.25, 0.0]);
    }
}
