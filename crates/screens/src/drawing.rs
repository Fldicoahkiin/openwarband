//! From screens to flat pieces, in the order in which they cover each other.
//!
//! As in the original, what lies over what is first a matter of materials: each has an order, and texts come
//! last of all. Only among the same order do parts lie as they were made.

use crate::{Breaks, Flags, Font, Kind, Label, Letter, Part, Place, Screen, Screens};

/// A corner of a flat mesh. Its place is in parts of the screen's width.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ShapeCorner {
    pub place: [f32; 3],
    pub uv: [f32; 2],
    pub color: [u8; 4],
}

/// How a picture goes over what is behind it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Blending {
    /// By its alpha.
    #[default]
    Over,
    /// By the alpha of its colour alone.
    Solid,
    /// It is added.
    Light,
    /// What is behind it is multiplied with it.
    Shade,
}

/// A flat mesh, or a part of one with a material of its own.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shape {
    /// Three for each triangle.
    pub corners: Vec<ShapeCorner>,
    /// A number by which whoever gave the shape knows its picture.
    pub picture: u32,
    pub blending: Blending,
    /// The order of its material, from -8 to 7. Lower ones are drawn first.
    pub order: i8,
}

/// What screens need from the files of the game.
pub trait Shelf {
    fn font(&self) -> &Font;
    /// The parts of a mesh by its number in the module. None if there is no such mesh.
    fn mesh(&self, number: i64) -> &[Shape];
    /// The same by the name that it has in the files.
    fn named(&self, name: &str) -> &[Shape];
}

/// Four corners, one after the other around the piece. Two of them fall together in a triangle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Quad {
    /// In points of the window, from its upper left corner.
    pub places: [[f32; 2]; 4],
    pub uvs: [[f32; 2]; 4],
    pub colors: [[u8; 4]; 4],
}

/// What a quad shows a part of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paint {
    /// The picture of the font, plain or with a rim around the letters.
    Letters,
    RimmedLetters,
    /// The picture of a shape.
    Picture(u32, Blending),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawn {
    pub quads: Vec<Quad>,
    /// What the quads are painted with, and how many of them follow each other.
    pub runs: Vec<(Paint, u32)>,
}

/// Texts lie over every material.
const TEXTS: i32 = 100;
/// Colours of meshes are taken for light, and texts for numbers as the screen gets them. White comes out as
/// 252 of 255.
const WHITE: f32 = 0.97;
const GAMMA: f32 = 2.2;
/// The rim reaches so many points of the picture beyond a letter.
const RIM: f32 = 7.0;

/// Left, lower, right and upper edge, in units of the screen.
type Edges = [f32; 4];

const EVERYWHERE: Edges = [f32::NEG_INFINITY, f32::NEG_INFINITY, f32::INFINITY, f32::INFINITY];

fn within(a: Edges, b: Edges) -> Edges {
    [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])]
}

/// Quads that belong together.
struct Piece {
    order: i32,
    paint: Paint,
    first: usize,
    count: usize,
}

struct Drawing<'s> {
    shelf: &'s dyn Shelf,
    /// Points of the window for a unit, and its height.
    points: Place,
    height: f32,
    quads: Vec<Quad>,
    pieces: Vec<Piece>,
}

/// A corner on its way: place in units, place in the picture, colour from 0 to 1.
type Corner = ([f32; 2], [f32; 2], [f32; 4]);

/// Cuts a flat piece at an edge. `beyond` says how far a corner lies on the wrong side.
fn cut(corners: &[Corner], beyond: impl Fn([f32; 2]) -> f32) -> Vec<Corner> {
    fn mix<const N: usize>(a: [f32; N], b: [f32; N], t: f32) -> [f32; N] {
        std::array::from_fn(|n| a[n] + (b[n] - a[n]) * t)
    }
    let mut out = Vec::with_capacity(corners.len() + 1);
    for (n, a) in corners.iter().enumerate() {
        let b = &corners[(n + 1) % corners.len()];
        let (from, to) = (beyond(a.0), beyond(b.0));
        if from <= 0.0 {
            out.push(*a);
        }
        if (from <= 0.0) != (to <= 0.0) {
            let t = from / (from - to);
            out.push((mix(a.0, b.0, t), mix(a.1, b.1, t), mix(a.2, b.2, t)));
        }
    }
    out
}

impl Drawing<'_> {
    /// Adds a flat piece, as much of it as lies within the edges.
    fn quad(&mut self, corners: [Corner; 4], edges: Edges) {
        let inside = corners.iter().all(|([x, y], ..)| {
            (edges[0]..=edges[2]).contains(x) && (edges[1]..=edges[3]).contains(y)
        });
        if inside {
            return self.push(corners);
        }
        let mut left = corners.to_vec();
        left.dedup_by(|a, b| a.0 == b.0);
        for (side, edge) in edges.into_iter().enumerate().filter(|(_, edge)| edge.is_finite()) {
            left = cut(&left, |place| match side {
                0 => edge - place[0],
                1 => edge - place[1],
                2 => place[0] - edge,
                _ => place[1] - edge,
            });
        }
        // What is left has at most eight corners, which are a fan of quads.
        for n in (1..left.len().saturating_sub(1)).step_by(2) {
            let last = if n + 2 < left.len() { n + 2 } else { n + 1 };
            self.push([left[0], left[n], left[n + 1], left[last]]);
        }
    }

    fn push(&mut self, corners: [Corner; 4]) {
        // Scripts can move and stretch things to where there are no numbers any more.
        if !corners.iter().all(|([x, y], ..)| (x * self.points[0] + y * self.points[1]).is_finite())
        {
            return;
        }
        // Direct3D 9, which the original runs on, has the middle of a point where others have its corner.
        let place =
            |[x, y]: [f32; 2]| [x * self.points[0] + 0.5, self.height - y * self.points[1] + 0.5];
        self.quads.push(Quad {
            places: corners.map(|corner| place(corner.0)),
            uvs: corners.map(|corner| corner.1),
            colors: corners.map(|c| c.2.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)),
        });
    }

    /// Everything that was added since `first` is one piece.
    fn piece(&mut self, order: i32, paint: Paint, first: usize) {
        let count = self.quads.len() - first;
        if count > 0 {
            self.pieces.push(Piece { order, paint, first, count });
        }
    }

    fn text(&mut self, label: &Label, [r, g, b]: [f32; 3], alpha: f32, edges: Edges) {
        let shelf = self.shelf;
        let (font, laid) = (shelf.font(), label.lay(shelf.font()));
        let rim = label.flags.has(Flags::RIM);
        let edges = match label.size.filter(|_| label.flags.scrolls()) {
            Some([w, h]) => {
                let [x, y] = label.at;
                within(edges, [x, y, x + w, y + h])
            }
            // Nothing is seen left of where the text begins, even if a letter reaches there.
            None => within(edges, [laid.begins, EVERYWHERE[1], EVERYWHERE[2], EVERYWHERE[3]]),
        };
        let first = self.quads.len();
        let more = font.reach(if rim { RIM } else { 0.0 });
        for (Letter { area: [l, t, r_, b_], .. }, [x, y]) in &laid.letters {
            let (l, t, r_, b_) = (l - more[0], t - more[1], r_ + more[2], b_ + more[3]);
            let [across, up] = laid.point;
            let (x, y) = (x - more[0] * across, y + more[1] * up);
            let (x2, y2) = (x + (r_ - l) * across, y - (b_ - t) * up);
            let uv = |u: f32, v: f32| [u / font.picture[0], v / font.picture[1]];
            let color = [r, g, b, alpha];
            let corners = [
                ([x, y], uv(l, t), color),
                ([x2, y], uv(r_, t), color),
                ([x2, y2], uv(r_, b_), color),
                ([x, y2], uv(l, b_), color),
            ];
            self.quad(corners, edges);
        }
        self.piece(TEXTS, if rim { Paint::RimmedLetters } else { Paint::Letters }, first);
    }

    fn shape(&mut self, shape: &Shape, part: &Part, at: Place, alpha: f32, edges: Edges) {
        let [r, g, b, _] = part.color.unwrap_or([1.0; 4]);
        let place = |[x, y, z]: [f32; 3]| {
            let [x, y] = part.turn.map_or([x, y], |axes| {
                [0, 1].map(|n| axes[0][n] * x + axes[1][n] * y + axes[2][n] * z)
            });
            [at[0] + x * 1000.0 * part.scale[0], at[1] + y * 1000.0 * part.scale[1]]
        };
        let shown =
            |own: u8, light: f32| (f32::from(own) / 255.0 * light * WHITE).powf(1.0 / GAMMA);
        let first = self.quads.len();
        for corners in shape.corners.as_chunks::<3>().0 {
            let [a, b_, c] = corners.map(|corner| {
                let [cr, cg, cb, ca] = corner.color;
                let color =
                    [shown(cr, r), shown(cg, g), shown(cb, b), f32::from(ca) / 255.0 * alpha];
                (place(corner.place), corner.uv, color)
            });
            self.quad([a, b_, c, c], edges);
        }
        self.piece(i32::from(shape.order), Paint::Picture(shape.picture, shape.blending), first);
    }

    fn screen(&mut self, screen: &Screen) {
        let shelf = self.shelf;
        if screen.background > 0 {
            let part = Part::new(Kind::Mesh(screen.background));
            for shape in shelf.mesh(screen.background) {
                self.shape(shape, &part, [0.0; 2], 1.0, EVERYWHERE);
            }
        }
        // Where each part lies, and what it is seen within. A part comes after the one that it lies in.
        let mut rooms: Vec<Option<(Place, Edges)>> = Vec::with_capacity(screen.parts().len());
        let scrolled = scrolled(screen, shelf);
        for (number, part) in screen.parts().iter().enumerate() {
            let around = match part.inside {
                Some(n) => rooms.get(n as usize).copied().flatten(),
                None => Some(([0.0; 2], EVERYWHERE)),
            };
            let Some((from, edges)) = around.filter(|_| part.shown) else {
                rooms.push(None);
                continue;
            };
            let at = [from[0] + part.at[0], from[1] + part.at[1]];
            let room = part.size.map_or(EVERYWHERE, |[w, h]| [at[0], at[1], at[0] + w, at[1] + h]);
            rooms.push(Some(([at[0], at[1] + scrolled[number]], within(edges, room))));
            let alpha = part.alpha;
            match part.kind {
                Kind::Text(flags) | Kind::Button(flags) => {
                    let label = Label {
                        text: &part.text,
                        flags,
                        at,
                        scale: part.scale,
                        size: part.size,
                        breaks: Breaks::Spaces,
                    };
                    let color = part.color.map_or([0.0; 3], |[r, g, b, _]| [r, g, b]);
                    self.text(&label, color, alpha, edges);
                }
                Kind::Mesh(mesh) => {
                    for shape in shelf.mesh(mesh) {
                        self.shape(shape, part, at, alpha, edges);
                    }
                }
                _ => {}
            }
        }
    }
}

/// How far what lies in each part is moved up: what is higher than its room begins at the top.
fn scrolled(screen: &Screen, shelf: &dyn Shelf) -> Vec<f32> {
    let mut tops = vec![0.0f32; screen.parts().len()];
    for part in screen.parts().iter().filter(|part| part.shown) {
        let high = match part.kind {
            Kind::Mesh(mesh) => top(shelf.mesh(mesh)),
            Kind::Text(_) | Kind::Button(_) => 20.0,
            _ => 40.0,
        };
        if let Some(top) = part.inside.and_then(|n| tops.get_mut(n as usize)) {
            *top = top.max(part.at[1] + high * part.scale[1]);
        }
    }
    let moved = |(part, top): (&Part, f32)| {
        let high = part.size.map_or(f32::INFINITY, |size| size[1]);
        if top > high { high - top + part.scrolled[1] } else { 0.0 }
    };
    screen.parts().iter().zip(tops).map(moved).collect()
}

/// How high a mesh is above its place, in units.
fn top(shapes: &[Shape]) -> f32 {
    let corners = shapes.iter().flat_map(|shape| &shape.corners);
    corners.fold(0.0, |high, corner| corner.place[1].max(high)) * 1000.0
}

/// Everything that is open, for a window of this size in points.
pub fn draw(screens: &Screens, shelf: &dyn Shelf, [width, height]: [f32; 2]) -> Drawn {
    let mut out = Drawn::default();
    for screen in screens.screens() {
        let points = [width / 1000.0, height / 750.0];
        let mut drawing = Drawing { shelf, points, height, quads: vec![], pieces: vec![] };
        drawing.screen(screen);
        // Sorting keeps the order of those that are equal.
        drawing.pieces.sort_by_key(|piece| piece.order);
        for piece in &drawing.pieces {
            out.quads.extend(&drawing.quads[piece.first..piece.first + piece.count]);
            match out.runs.last_mut() {
                Some((paint, count)) if *paint == piece.paint => *count += piece.count as u32,
                _ => out.runs.push((piece.paint, piece.count as u32)),
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Aim, Opened};

    struct Few {
        font: Font,
        shapes: Vec<Shape>,
    }

    impl Shelf for Few {
        fn font(&self) -> &Font {
            &self.font
        }

        fn mesh(&self, number: i64) -> &[Shape] {
            let number = usize::try_from(number).ok();
            number.and_then(|n| self.shapes.get(n)).map_or(&[], std::slice::from_ref)
        }

        fn named(&self, _: &str) -> &[Shape] {
            &[]
        }
    }

    /// Squares of 20 units, whose materials have the orders 2, 1 and 3, and letters that fill 10 points.
    fn few() -> Few {
        let square = |picture, order| {
            let corner = |[x, y]: [f32; 2]| ShapeCorner {
                place: [x * 0.02, y * 0.02, 0.0],
                uv: [x, 1.0 - y],
                color: [255; 4],
            };
            let corners = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
            Shape {
                corners: corners.map(corner).to_vec(),
                picture,
                blending: Blending::Over,
                order,
            }
        };
        let font = "<FontData width=\"100\" height=\"100\" font_size=\"20\">\
            <character code=\"65\" u=\"10\" v=\"20\" w=\"20\" h=\"30\" yadjust=\"10\" postshift=\"10\" />";
        Few {
            font: Font::read(font).unwrap(),
            shapes: vec![square(0, 2), square(1, 1), square(2, 3)],
        }
    }

    fn drawn(make: impl FnOnce(&mut Screen)) -> Drawn {
        let mut screens = Screens::default();
        screens.open(Opened { background: -1, ..Opened::default() }).unwrap();
        make(screens.active().unwrap());
        draw(&screens, &few(), [1000.0, 750.0])
    }

    /// Left, top, right and bottom of what the quads cover.
    fn covers(quads: &[Quad]) -> [f32; 4] {
        let places = quads.iter().flat_map(|quad| quad.places);
        places.fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |[l, t, r, b], [x, y]| {
            [l.min(x), t.min(y), r.max(x), b.max(y)]
        })
    }

    #[test]
    fn materials_decide_what_lies_over_what_and_texts_lie_on_top() {
        let made = drawn(|screen| {
            screen.create(Kind::Text(Flags(0)), "A").unwrap();
            for mesh in [2, 0, 1, 0] {
                screen.create(Kind::Mesh(mesh), "").unwrap();
            }
        });
        let paints: Vec<_> = made.runs.iter().map(|(paint, count)| (*paint, *count)).collect();
        let picture = |number| Paint::Picture(number, Blending::Over);
        assert_eq!(
            paints,
            [(picture(1), 2), (picture(0), 4), (picture(2), 2), (Paint::Letters, 1)]
        );
    }

    #[test]
    fn a_mesh_lies_at_its_place_and_its_colour_counts_as_light() {
        let made = drawn(|screen| {
            let mesh = screen.create(Kind::Mesh(0), "").unwrap();
            let part = screen.part_mut(mesh).unwrap();
            part.set(Aim::At([500.0, 375.0]));
            part.set(Aim::Scale([2.0, 1.0]));
            part.set(Aim::Color([64.0 / 255.0, 128.0 / 255.0, 192.0 / 255.0]));
            part.set(Aim::Alpha(0.5));
        });
        assert_eq!(covers(&made.quads), [500.5, 355.5, 540.5, 375.5]);
        // The greys that these numbers had in the original.
        let [r, g, b, a] = made.quads[0].colors[0].map(i32::from);
        assert!(
            [r - 134, g - 184, b - 221].iter().all(|d| d.abs() <= 1) && a == 128,
            "{r} {g} {b}"
        );
    }

    #[test]
    fn a_letter_shows_its_area_of_the_picture() {
        let made = drawn(|screen| {
            screen.create(Kind::Text(Flags(0)), "AA").unwrap();
        });
        // It begins at 5 units and stands 6.4 above the place. A point of the font is a unit here.
        let [l, t, r, b] = covers(&made.quads[..1]);
        let wanted = [5.5, 750.0 - 16.4 + 0.5, 15.5, 750.0 - 6.4 + 0.5];
        assert!(
            [l, t, r, b].iter().zip(wanted).all(|(a, b)| (a - b).abs() < 0.01),
            "{l} {t} {r} {b}"
        );
        let near = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).abs() + (a[1] - b[1]).abs() < 1e-6;
        assert!(near(made.quads[0].uvs[0], [0.1, 0.2]) && near(made.quads[0].uvs[2], [0.2, 0.3]));
        assert_eq!(made.quads[0].colors, [[0, 0, 0, 255]; 4]);
    }

    #[test]
    fn what_is_too_large_for_numbers_is_left_out() {
        let made = drawn(|screen| {
            for scale in [f32::MAX, 1.0] {
                let mesh = screen.create(Kind::Mesh(0), "").unwrap();
                screen.part_mut(mesh).unwrap().set(Aim::Scale([scale; 2]));
            }
        });
        assert_eq!(covers(&made.quads), [0.5, 730.5, 20.5, 750.5]);
    }

    #[test]
    fn what_lies_in_a_container_counts_from_it_and_is_cut_at_its_edge() {
        let made = drawn(|screen| {
            let container = screen.create(Kind::Text(Flags::SCROLLS), "").unwrap();
            let part = screen.part_mut(container).unwrap();
            part.set(Aim::At([100.0, 200.0]));
            part.size = Some([50.0, 30.0]);
            screen.fill(container);
            let mesh = screen.create(Kind::Mesh(0), "").unwrap();
            // It reaches 5 units beyond the right edge.
            screen.part_mut(mesh).unwrap().set(Aim::At([35.0, 0.0]));
        });
        assert_eq!(covers(&made.quads), [135.5, 530.5, 150.5, 550.5]);
        let right = made.quads.iter().flat_map(|quad| quad.places.iter().zip(quad.uvs));
        let u = right.filter(|(place, _)| place[0] == 150.5).map(|(_, uv)| uv[0]);
        assert!(u.into_iter().all(|u| (u - 0.75).abs() < 1e-5));
    }

    #[test]
    fn what_is_higher_than_its_container_begins_at_the_top() {
        let made = drawn(|screen| {
            let container = screen.create(Kind::Text(Flags::SCROLLS), "").unwrap();
            screen.part_mut(container).unwrap().size = Some([500.0, 300.0]);
            screen.fill(container);
            for y in [0.0, 400.0] {
                let mesh = screen.create(Kind::Mesh(0), "").unwrap();
                screen.part_mut(mesh).unwrap().set(Aim::At([0.0, y]));
            }
        });
        // The upper one ends at the upper edge, and the lower one is not seen.
        assert_eq!(covers(&made.quads), [0.5, 450.5, 20.5, 470.5]);
    }
}
