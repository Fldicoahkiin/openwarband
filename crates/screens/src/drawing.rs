//! From screens to flat pieces, in the order in which they cover each other.
//!
//! As in the original, what lies over what is first a matter of materials: each has an order, and texts come
//! last of all. Only among the same order do parts lie as they were made.

use crate::{
    Breaks, Color, Controls, Flags, Font, Kind, Label, Letter, Part, Place, Screen, Screens, Spot,
    Zone,
    controls::{self, Mesh},
    text::MARGIN,
};
use std::{collections::BTreeMap, rc::Rc};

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
pub trait Shelf: std::fmt::Debug {
    fn font(&self) -> &Font;
    /// The letters of the game itself, whatever a module has in their place. None if the game has none.
    fn own_font(&self) -> Option<&Font>;
    /// The parts of a mesh by its number in the module. None if there is no such mesh.
    fn mesh(&self, number: i64) -> Rc<[Shape]>;
    /// The same by the name that it has in the files.
    fn named(&self, name: &str) -> Rc<[Shape]>;
    /// How a material goes over what is behind it, and its order.
    fn material(&self, name: &str) -> (Blending, i8);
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
    /// The picture of [`Shelf::own_font`].
    OwnLetters,
    /// The picture of a shape.
    Picture(u32, Blending),
    /// A tableau with its value.
    Tableau((i64, i64), Blending),
    /// Nothing but the colour.
    Plain,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawn {
    pub quads: Vec<Quad>,
    /// What the quads are painted with, and how many of them follow each other.
    pub runs: Vec<(Paint, u32)>,
    /// Where each part lies, and what can be touched. Later ones lie over earlier ones.
    pub spots: Vec<Spot>,
}

/// Texts lie over every material.
const TEXTS: i32 = 100;
/// An item lies in its place, whatever that is made of.
const ITEMS: i8 = 50;
/// Colours of meshes are taken for light, and texts for numbers as the screen gets them. White comes out as
/// 252 of 255.
const WHITE: f32 = 0.97;
const GAMMA: f32 = 2.2;
/// What lies over everything else, texts included.
const RAISED: i32 = 1000;
/// How far the middle of letters is above the place of their text, for each part of the size.
const SMALLER: f32 = 12.5;
/// The axes of a mesh that lies on its left side.
const LYING: [[f32; 3]; 3] = [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
/// The rim reaches so many points of the picture beyond a letter.
const RIM: f32 = 7.0;

/// Left, lower, right and upper edge, in units of the screen.
type Edges = [f32; 4];

const EVERYWHERE: Edges = [f32::NEG_INFINITY, f32::NEG_INFINITY, f32::INFINITY, f32::INFINITY];

const NOWHERE: Edges = [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];

/// Units from the pointer up to the upper edge of what is told about the thing under it.
const TOLD_ABOVE: f32 = 27.0;

fn around_both(a: Edges, b: Edges) -> Edges {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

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

/// Parts that have something behind them.
struct Backed {
    pieces: usize,
    quads: usize,
    /// The room that they take.
    area: Edges,
    /// Where the middle of its upper edge is to be.
    top: Option<Place>,
}

struct Drawing<'s> {
    shelf: &'s dyn Shelf,
    controls: &'s Controls,
    font: &'s Font,
    /// The letters are those of the game itself.
    own: bool,
    /// Points of the window for a unit, and where the lower left corner of the screen is, counted from the upper
    /// left one of the window.
    points: Place,
    corner: Place,
    /// Where the pointer is on the screen.
    pointer: Place,
    quads: Vec<Quad>,
    pieces: Vec<Piece>,
    /// With their orders.
    spots: Vec<(i32, Spot)>,
    /// The pointer is over the part that is drawn.
    over: bool,
    /// How much is seen of the piece of a control that is drawn.
    seen: f32,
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
        let ([across, up], [left, lower]) = (self.points, self.corner);
        let place = |[x, y]: [f32; 2]| [left + x * across + 0.5, lower - y * up + 0.5];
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

    /// Remembers where something can be touched, if any of it is seen.
    fn spot(&mut self, order: i32, mut spot: Spot, edges: Edges) {
        spot.edges = within(spot.edges, edges);
        let [left, lower, right, upper] = spot.edges;
        if left < right && lower < upper {
            self.spots.push((order, spot));
        }
    }

    /// Sets a text, and gives the room that it takes. `up` is how far it was scrolled.
    fn text(&mut self, label: &Label, up: f32, color: Color, edges: Edges) -> Edges {
        let (font, laid) = (self.font, label.lay(self.font));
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
            let [across, high] = laid.point;
            let (x, y) = (x - more[0] * across, y + more[1] * high + up);
            let (x2, y2) = (x + (r_ - l) * across, y - (b_ - t) * high);
            let uv = |u: f32, v: f32| [u / font.picture[0], v / font.picture[1]];
            let corners = [
                ([x, y], uv(l, t), color),
                ([x2, y], uv(r_, t), color),
                ([x2, y2], uv(r_, b_), color),
                ([x, y2], uv(l, b_), color),
            ];
            self.quad(corners, edges);
        }
        let paint = match (self.own, rim) {
            (true, _) => Paint::OwnLetters,
            (false, true) => Paint::RimmedLetters,
            (false, false) => Paint::Letters,
        };
        self.piece(TEXTS, paint, first);
        within(laid.area, edges)
    }

    /// Draws a mesh at a place, stretched as said and turned as its part is.
    fn shape(
        &mut self,
        shape: &Shape,
        part: &Part,
        [at, scale]: [Place; 2],
        turn: Option<[[f32; 3]; 3]>,
        edges: Edges,
        paint: Paint,
    ) {
        let color = part.hover.filter(|_| self.over).or(part.color);
        let ([r, g, b, _], alpha) = (color.unwrap_or([1.0; 4]), part.alpha * self.seen);
        let place = |[x, y, z]: [f32; 3]| {
            let [x, y] = turn.map_or([x, y], |axes| {
                [0, 1].map(|n| axes[0][n] * x + axes[1][n] * y + axes[2][n] * z)
            });
            [at[0] + x * 1000.0 * scale[0], at[1] + y * 1000.0 * scale[1]]
        };
        // The colours of its corners are numbers already.
        let light = [r, g, b].map(|light| (light * WHITE).powf(1.0 / GAMMA));
        let shown = |own: u8, n: usize| f32::from(own) / 255.0 * light[n];
        let first = self.quads.len();
        let mut faces: Vec<_> = shape.corners.as_chunks::<3>().0.iter().collect();
        if let Some(axes) = turn {
            // What is nearer to the eye goes over the rest.
            let near = |corners: &[ShapeCorner; 3]| {
                let of = |[x, y, z]: [f32; 3]| axes[0][2] * x + axes[1][2] * y + axes[2][2] * z;
                corners.iter().map(|corner| of(corner.place)).sum::<f32>()
            };
            faces.sort_by(|a, b| near(a).total_cmp(&near(b)));
        }
        for corners in faces {
            let [a, b_, c] = corners.map(|corner| {
                let [cr, cg, cb, ca] = corner.color;
                let color =
                    [shown(cr, 0), shown(cg, 1), shown(cb, 2), f32::from(ca) / 255.0 * alpha];
                (place(corner.place), corner.uv, color)
            });
            self.quad([a, b_, c, c], edges);
        }
        self.piece(i32::from(shape.order), paint, first);
    }

    /// Draws a mesh, and gives the room that it takes.
    fn shapes(&self, mesh: &Mesh) -> Rc<[Shape]> {
        match mesh {
            Mesh::Number(number) => self.shelf.mesh(*number),
            Mesh::Named(name) => self.shelf.named(name),
        }
    }

    fn mesh(&mut self, mesh: Mesh, part: &Part, place: [Place; 2], edges: Edges) -> Edges {
        self.turned(mesh, part, place, part.turn, edges)
    }

    fn turned(
        &mut self,
        mesh: Mesh,
        part: &Part,
        place: [Place; 2],
        turn: Option<[[f32; 3]; 3]>,
        edges: Edges,
    ) -> Edges {
        let shapes = self.shapes(&mesh);
        let first = self.quads.len();
        for shape in shapes.iter() {
            let paint = Paint::Picture(shape.picture, shape.blending);
            self.shape(shape, part, place, turn, edges, paint);
        }
        self.covered(first)
    }

    /// Draws a tableau on a mesh, or on the one that belongs to it if there is none.
    fn tableau(
        &mut self,
        screens: &Screens,
        (mesh, key): (i64, (i64, i64)),
        part: &Part,
        at: Place,
        edges: Edges,
    ) -> Edges {
        let Some(painting) = screens.paintings.get(&key) else { return [0.0; 4] };
        let (blending, order) = self.shelf.material(&painting.material);
        let order = if painting.is_item() { ITEMS } else { order };
        let first = self.quads.len();
        let mut shapes = self.shelf.mesh(mesh);
        if mesh < 0 {
            let [low, high] = painting.corners.map(|corner| corner.map(|n| n / 1000.0));
            let corner =
                |x: f32, y: f32, uv| ShapeCorner { place: [x, y, 0.0], uv, color: [255; 4] };
            let a = corner(low[0], low[1], [0.0, 1.0]);
            let b = corner(high[0], low[1], [1.0, 1.0]);
            let c = corner(high[0], high[1], [1.0, 0.0]);
            let d = corner(low[0], high[1], [0.0, 0.0]);
            shapes =
                [Shape { corners: vec![a, b, c, a, c, d], picture: 0, blending, order }].into();
        }
        for shape in shapes.iter() {
            let paint = Paint::Tableau(key, blending);
            self.shape(shape, part, [at, part.scale], part.turn, edges, paint);
        }
        self.covered(first)
    }

    /// The room of everything that was added since `first`.
    fn covered(&self, first: usize) -> Edges {
        let none = NOWHERE;
        let places = self.quads[first..].iter().flat_map(|quad| quad.places);
        places.fold(none, |[l, b, r, t], [x, y]| {
            let x = (x - 0.5 - self.corner[0]) / self.points[0];
            let y = (self.corner[1] + 0.5 - y) / self.points[1];
            [l.min(x), b.min(y), r.max(x), t.max(y)]
        })
    }

    fn screen(&mut self, screens: &Screens, screen: &Screen) {
        let shelf = self.shelf;
        if screen.background > 0 {
            let part = Part::new(Kind::Mesh(screen.background));
            let mesh = Mesh::Number(screen.background);
            self.mesh(mesh, &part, [[0.0; 2], [1.0; 2]], EVERYWHERE);
        }
        // Where each part lies, and what it is seen within. A part comes after the one that it lies in.
        let mut rooms: Vec<Option<(Place, Edges)>> = Vec::with_capacity(screen.parts().len());
        let tops = tops(screen, shelf, self.font);
        // Where the texts end that others make room for.
        let mut ends = BTreeMap::new();
        // The parts that lie in the present plate, and the last one with something to tell under the pointer.
        let mut held = vec![false; screen.parts().len()];
        let mut backed: Option<Backed> = None;
        let mut told = None;
        for (number, part) in (0..).zip(screen.parts()) {
            let is_held = part.inside.is_some_and(|n| held.get(n as usize) == Some(&true));
            held[number as usize] = is_held || part.kind == Kind::Plate;
            if !is_held && let Some(own) = backed.take() {
                self.back(own);
            }
            let around = match part.inside {
                Some(n) => rooms.get(n as usize).copied().flatten(),
                None => Some(([0.0; 2], EVERYWHERE)),
            };
            let Some((from, edges)) = around.filter(|_| part.shown) else {
                rooms.push(None);
                continue;
            };
            let mut at = [from[0] + part.at[0], from[1] + part.at[1]];
            if part.follows {
                at = [self.pointer[0] + part.at[0], self.pointer[1] + part.at[1]];
            }
            if let Some(below) = part.below
                && let Some(end) = ends.get(&below.part)
            {
                at[1] += (end - UNDER_TEXT - below.top).clamp(-below.most.max(0.0), 0.0);
            }
            let presentation = screen.presentation;
            if !part.tooltip.is_empty() && screens.is_under([presentation, i64::from(number)]) {
                told = Some(part.tooltip.as_str());
            }
            if part.kind == Kind::Plate {
                rooms.push(Some(([0.0; 2], edges)));
                if !part.follows {
                    rooms[number as usize] = Some((at, edges));
                }
                backed = Some(self.begin(part.follows.then_some(at)));
                continue;
            }
            let spot = |zone, edges| Spot {
                presentation,
                part: number,
                zone,
                edges,
                at,
                unit: [1.0; 2],
                reach: 0.0,
            };
            let touch = screens.touch([presentation, i64::from(number)]);
            let mut inside = edges;
            let (mut raised, mut up) = (0.0, 0.0);
            self.over = touch.over.is_some() && part.enabled;
            if let Some([w, h]) = part.size {
                inside = within(edges, [at[0], at[1], at[0] + w, at[1] + h]);
                // What is higher than its room begins at the top.
                let reach = (tops[number as usize] - h).max(0.0);
                let scrolled = part.scrolled[1].min(reach);
                (raised, up) = (scrolled - reach, scrolled);
                if reach > 0.0 {
                    self.spot(i32::MIN, Spot { reach, ..spot(Zone::Room, inside) }, edges);
                    self.bar(&spot, [at, [w, h]], [scrolled, reach], part.bar, edges);
                }
            }
            rooms.push(Some(([at[0], at[1] + raised], inside)));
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
                    let [r, g, b, _] = controls::letters(part, touch, self.controls.over());
                    let area = self.text(&label, up, [r, g, b, part.alpha], edges);
                    if !part.text.is_empty() {
                        ends.insert(i64::from(number), area[1]);
                        backed.iter_mut().for_each(|own| own.area = around_both(own.area, area));
                    }
                    self.spot(TEXTS, spot(Zone::Whole, area), edges);
                }
                Kind::Mesh(_) | Kind::Named => {
                    let mesh = match part.kind {
                        Kind::Mesh(number) => Mesh::Number(number),
                        _ => Mesh::Named(part.text.clone()),
                    };
                    let first = self.pieces.len();
                    let shapes = self.shapes(&mesh);
                    let own = part.fit.and_then(|fit| Some([fit, extent(&shapes)?]));
                    let scale =
                        own.map_or(part.scale, |[fit, own]| [fit[0] / own[0], fit[1] / own[1]]);
                    let area = self.mesh(mesh, part, [at, scale], edges);
                    let order = self.pieces.get(first).map_or(0, |piece| piece.order);
                    self.spot(order, spot(Zone::Whole, area), edges);
                }
                Kind::View => {
                    let Some(view) = &part.view else { continue };
                    let key = Screens::key(view);
                    let area = self.tableau(screens, (-1, key), part, at, edges);
                    // An item is pressed by what it lies in.
                    if view.item.is_none() {
                        self.spot(0, spot(Zone::Whole, area), edges);
                    }
                }
                Kind::Tableau { mesh, tableau, value }
                | Kind::TableauButton { mesh, tableau, value } => {
                    let first = self.pieces.len();
                    let area = self.tableau(screens, (mesh, (tableau, value)), part, at, edges);
                    let order = self.pieces.get(first).map_or(0, |piece| piece.order);
                    self.spot(order, spot(Zone::Whole, area), edges);
                }
                _ => self.control(part, at, touch, &spot, edges),
            }
        }
        if let Some(own) = backed {
            self.back(own);
        }
        if let Some(text) = told {
            let mut own = self.begin(Some([self.pointer[0], self.pointer[1] + TOLD_ABOVE]));
            let flags = Flags::CENTER;
            let (at, scale, size, breaks) = ([0.0; 2], [1.0; 2], None, Breaks::Spaces);
            let label = Label { text, flags, at, scale, size, breaks };
            own.area = self.text(&label, 0.0, [1.0; 4], EVERYWHERE);
            self.back(own);
        }
    }

    fn begin(&self, top: Option<Place>) -> Backed {
        let (pieces, quads) = (self.pieces.len(), self.quads.len());
        Backed { pieces, quads, area: NOWHERE, top }
    }

    /// Puts a plate behind what was drawn since then, over everything else, and brings it to its place.
    fn back(&mut self, own: Backed) {
        let Some(plate) = self.controls.plate().filter(|_| own.area[0] < own.area[2]) else {
            return;
        };
        let [x, y] = plate.beyond;
        let mut area = [own.area[0] - x, own.area[1] - y, own.area[2] + x, own.area[3] + y];
        if let Some([middle, top]) = own.top {
            let [wide, high] = [area[2] - area[0], area[3] - area[1]];
            // It stays on the screen.
            let left = (middle - wide / 2.0).min(1000.0 - wide).max(0.0);
            let lower = (top - high).min(750.0 - high).max(0.0);
            let (right, up) = (left - area[0], lower - area[1]);
            area = [left, lower, left + wide, lower + high];
            for quad in &mut self.quads[own.quads..] {
                for place in &mut quad.places {
                    place[0] += right * self.points[0];
                    place[1] -= up * self.points[1];
                }
            }
        }
        self.pieces[own.pieces..].iter_mut().for_each(|piece| piece.order += RAISED);
        let pieces = self.pieces.len();
        let first = self.quads.len();
        let [l, b, r, t] = area;
        let corner = |place| (place, [0.0; 2], [0.0, 0.0, 0.0, plate.alpha]);
        self.quad([[l, b], [r, b], [r, t], [l, t]].map(corner), EVERYWHERE);
        self.piece(0, Paint::Plain, first);
        // Its corners are as large as they are, or smaller on a small plate.
        let plain = Part::new(Kind::Named);
        for (name, [across, up]) in plate.meshes.iter().zip([[0, 1], [1, 1], [1, 0], [0, 0]]) {
            let mesh = Mesh::Named(name.clone());
            let Some([wide, high]) = extent(&self.shapes(&mesh)) else { continue };
            let half = [wide * plate.scale[0] / 2.0, high * plate.scale[1] / 2.0];
            let at = [
                if across == 0 { l + half[0] } else { r - half[0] },
                if up == 0 { b + half[1] } else { t - half[1] },
            ];
            self.mesh(mesh, &plain, [at, plate.scale], EVERYWHERE);
        }
        self.pieces[pieces..].iter_mut().for_each(|piece| piece.order = RAISED - 1);
    }

    fn control(
        &mut self,
        part: &Part,
        at: Place,
        touch: controls::Touch,
        spot: &dyn Fn(Zone, Edges) -> Spot,
        edges: Edges,
    ) {
        let look = controls::look(self.controls, part, touch);
        // On screens of the engine, the colour of a button is that of its letters alone.
        let mut plain = part.clone();
        if matches!(part.kind, Kind::Styled(_)) {
            (plain.color, plain.hover) = (None, None);
        }
        let place = |[x, y]: Place| [at[0] + x * part.scale[0], at[1] + y * part.scale[1]];
        for bit in look.bits {
            let scale = [bit.scale[0] * part.scale[0], bit.scale[1] * part.scale[1]];
            let (quads, pieces) = (self.quads.len(), self.pieces.len());
            let turn = if bit.lies { Some(LYING) } else { part.turn };
            self.seen = bit.alpha;
            let area = self.turned(bit.mesh, &plain, [place(bit.at), scale], turn, edges);
            self.seen = 1.0;
            let order = self.pieces.get(pieces).map_or(0, |piece| piece.order);
            if !bit.seen {
                self.quads.truncate(quads);
                self.pieces.truncate(pieces);
            }
            if let Some(zone) = bit.zone {
                self.spot(order, spot(zone, area), edges);
            }
        }
        for line in look.lines {
            let mut label = Label {
                text: &line.text,
                flags: line.flags,
                at: place(line.at),
                scale: [0, 1].map(|n| part.scale[n] * line.scale[n]),
                size: None,
                breaks: Breaks::Spaces,
            };
            if line.flags.has(Flags::CENTER) {
                label.at[0] -= MARGIN / 2.0;
            }
            let [left, _, right, _] = label.lay(self.font).area;
            let smaller = line.most * part.scale[0] / (right - left - MARGIN);
            if smaller < 1.0 {
                label.at[1] += SMALLER * label.scale[1] * (1.0 - smaller);
                label.scale = label.scale.map(|scale| scale * smaller);
            }
            let [r, g, b, _] = line.color;
            self.text(&label, 0.0, [r, g, b, part.alpha], edges);
        }
    }

    /// The bar on the right of something that scrolls, with a handle as long as the share that is seen.
    fn bar(
        &mut self,
        spot: &dyn Fn(Zone, Edges) -> Spot,
        [[x, y], [w, h]]: [Place; 2],
        [scrolled, reach]: [f32; 2],
        wider: f32,
        edges: Edges,
    ) {
        let plain = Part::new(Kind::Mesh(0));
        let first = self.quads.len();
        let order = self.pieces.len();
        let long = h * h / (h + reach);
        let lower = y + (h - long) * (1.0 - scrolled / reach);
        let controls = self.controls;
        // A wider one begins at the same distance from its box.
        let from_box = controls.bars().map(|bar| bar.at[0]).fold(f32::INFINITY, f32::min);
        for bar in controls.bars() {
            let (from, long) = if bar.handle { (lower, long) } else { (y, h) };
            let left = from_box + (bar.at[0] - from_box) * wider;
            let at = [x + w + left, from + bar.at[1]];
            let ends = (bar.ends * wider).min(long / 2.0);
            let [low, middle, high] = &bar.meshes;
            for (mesh, up, long) in
                [(low, 0.0, ends), (middle, ends, long - 2.0 * ends), (high, long - ends, ends)]
            {
                // As wide and as long as it has to be, whatever size the mesh has.
                let Some([wide, high]) = extent(&self.shelf.named(mesh)) else { continue };
                let scale = [bar.wide * wider / wide, long / high];
                let place = [[at[0], at[1] + up], scale];
                self.mesh(Mesh::Named(mesh.clone()), &plain, place, edges);
            }
        }
        let area = self.covered(first);
        let order = self.pieces.get(order).map_or(0, |piece| piece.order);
        self.spot(order, Spot { reach, ..spot(Zone::Handle, area) }, edges);
    }
}

/// How high what lies in each part reaches, from the lower edge of that part.
fn tops(screen: &Screen, shelf: &dyn Shelf, font: &Font) -> Vec<f32> {
    let mut tops = vec![0.0f32; screen.parts().len()];
    for (number, part) in screen.parts().iter().enumerate().filter(|(_, part)| part.shown) {
        // A text that scrolls stands in its own room.
        if let (Kind::Text(flags), Some(_)) = (part.kind, part.size)
            && flags.scrolls()
        {
            let (text, scale, size) = (&*part.text, part.scale, part.size);
            let breaks = Breaks::Spaces;
            let label = Label { text, flags, at: [0.0; 2], scale, size, breaks };
            let area = label.lay(font).area;
            tops[number] = area[3] - area[1];
        }
        let high = match part.kind {
            Kind::Mesh(mesh) => top(&shelf.mesh(mesh)),
            Kind::Text(_) | Kind::Button(_) => 20.0,
            _ => 40.0,
        };
        if let Some(top) = part.inside.and_then(|n| tops.get_mut(n as usize)) {
            *top = top.max(part.at[1] + high * part.scale[1]);
        }
    }
    for (top, part) in tops.iter_mut().zip(screen.parts()) {
        *top = part.rows.unwrap_or(*top);
    }
    tops
}

/// How high a mesh is above its place, in units.
fn top(shapes: &[Shape]) -> f32 {
    let corners = shapes.iter().flat_map(|shape| &shape.corners);
    corners.fold(0.0, |high, corner| corner.place[1].max(high)) * 1000.0
}

/// Units between a text and what makes room for it.
const UNDER_TEXT: f32 = 10.0;

/// How wide and how high a mesh is, if there is any of it.
fn extent(shapes: &[Shape]) -> Option<Place> {
    let corners = shapes.iter().flat_map(|shape| &shape.corners);
    let reach = corners.fold([0.0f32; 2], |[x, y], corner| {
        [x.max(corner.place[0] * 1000.0), y.max(corner.place[1] * 1000.0)]
    });
    reach.iter().all(|length| *length > 0.0).then_some(reach)
}

/// Everything that is open, for a window of this size in points.
pub fn draw(screens: &Screens, shelf: &dyn Shelf, [width, height]: [f32; 2]) -> Drawn {
    let mut out = Drawn::default();
    for screen in screens.in_order() {
        let own = screens.is_sealed(screen);
        let Some(font) = (if own { shelf.own_font() } else { Some(shelf.font()) }) else {
            continue;
        };
        // The room that the screen takes in the window, in points.
        let (wide, high) = match screen.shape {
            Some(shape) if width > height * shape => (height * shape, height),
            Some(shape) => (width, width / shape),
            None => (width, height),
        };
        let points = [wide / 1000.0, high / 750.0];
        let corner = [(width - wide) / 2.0, (height + high) / 2.0];
        let (quads, pieces, spots) = (vec![], vec![], vec![]);
        let controls = &*screens.controls_of(screen);
        // From units of the screen to those of the window.
        let unit = [wide / width, high / height];
        let from = [corner[0] / width * 1000.0, (height - corner[1]) / height * 750.0];
        let [x, y] = screens.pointer;
        let pointer = [(x - from[0]) / unit[0], (y - from[1]) / unit[1]];
        let over = false;
        let mut drawing = Drawing {
            shelf,
            controls,
            font,
            own,
            points,
            corner,
            pointer,
            quads,
            pieces,
            spots,
            over,
            seen: 1.0,
        };
        if screen.dark {
            let places = [[0.0, 0.0], [width, 0.0], [width, height], [0.0, height]];
            out.quads.push(Quad { places, uvs: [[0.0; 2]; 4], colors: [[0, 0, 0, 255]; 4] });
            out.runs.push((Paint::Plain, 1));
        }
        drawing.screen(screens, screen);
        // Sorting keeps the order of those that are equal.
        drawing.pieces.sort_by_key(|piece| piece.order);
        drawing.spots.sort_by_key(|(order, _)| *order);
        let place = |[x, y]: Place| [from[0] + x * unit[0], from[1] + y * unit[1]];
        out.spots.extend(drawing.spots.iter().map(|&(_, spot)| {
            let [left, lower, right, upper] = spot.edges;
            let ([left, lower], [right, upper]) = (place([left, lower]), place([right, upper]));
            Spot { edges: [left, lower, right, upper], at: place(spot.at), unit, ..spot }
        }));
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
    use crate::{Aim, Data, Datum, Opened, Page, Pages, Speech};

    #[derive(Debug)]
    struct Few {
        font: Font,
        shapes: Vec<Shape>,
    }

    impl Shelf for Few {
        fn font(&self) -> &Font {
            &self.font
        }

        fn own_font(&self) -> Option<&Font> {
            Some(&self.font)
        }

        fn mesh(&self, number: i64) -> Rc<[Shape]> {
            let number = usize::try_from(number).ok();
            number.and_then(|n| self.shapes.get(n)).cloned().into_iter().collect()
        }

        fn named(&self, _: &str) -> Rc<[Shape]> {
            [].into()
        }

        fn material(&self, _: &str) -> (Blending, i8) {
            (Blending::Over, 0)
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
            let text = screen.create(Kind::Text(Flags(0)), "AA").unwrap();
            screen.part_mut(text).unwrap().set(Aim::Scale([1.0; 2]));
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
    fn choices_go_down_for_a_long_text_as_far_as_there_is_room() {
        let words = |_: &str| None;
        let speech = Speech { words: &words, language: "en", taken: &|_| true };
        // Of two choices, the first has its foot at 195 and can go down by 160.
        let feet = |rows: usize| -> Vec<f32> {
            let line = Data::from([("text".to_owned(), Datum::Text("A".into()))]);
            let data = Data::from([
                ("said".to_owned(), Datum::Text(vec!["A"; rows].join("^"))),
                ("choices".to_owned(), Datum::Lines(vec![line; 2])),
            ]);
            let mut screens = Screens::default();
            screens.show(&Pages::default(), "menu", Some((&data, &speech)));
            let drawn = draw(&screens, &few(), [1000.0, 750.0]);
            let choices = drawn.spots.iter().filter(|spot| spot.part >= 2);
            choices.map(|spot| spot.at[1]).collect()
        };
        assert_eq!(feet(3), [235.0, 195.0]);
        let moved = feet(24)[0];
        assert!((76.0..234.0).contains(&moved), "{moved}");
        assert_eq!(feet(100), [75.0, 35.0]);
    }

    #[test]
    fn rows_that_fit_into_a_box_need_no_bar() {
        // The label of each row stands 25 above the foot of its row, and reaches out of it.
        let text = "return { { \"box\", name = \"lines\", at = { 0, 0 }, size = { 100, 80 }, flow = \"down\",
            step = 40, scroll = true, each = { \"text\", at = { 0, 25 }, text = \"A\" } } }";
        let page = Page::read(text).unwrap();
        let speech = Speech { words: &|_| None, language: "en", taken: &|_| true };
        let scrolls = |rows: usize| {
            let lines = Datum::Lines(vec![Data::new(); rows]);
            let data = Data::from([("lines".to_owned(), lines)]);
            let mut screens = Screens::default();
            screens.open.push(page.make(-1, &[&data], &speech).unwrap());
            let drawn = draw(&screens, &few(), [1000.0, 750.0]);
            drawn.spots.iter().any(|spot| spot.zone == Zone::Room)
        };
        assert_eq!([1, 2, 3].map(scrolls), [false, false, true]);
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
