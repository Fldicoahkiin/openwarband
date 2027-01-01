//! Meshes, pictures and the font of a module, for screens.

use crate::tableau::{self, Studio};
use anyhow::{Context, Result, ensure};
use glam::{EulerRot, Mat3, Vec3};
use openwarband_assets::Library;
use openwarband_module::Folder;
use openwarband_render::{Piece, Renderer, Run, SheetKind, TextureId, TextureSource, TextureUse};
use openwarband_screens::{Blending, Drawn, Font, Paint, Paintings, Shape, ShapeCorner, Shelf};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant},
};

/// Black, as rims are.
const RIM: [u8; 4] = [0, 0, 0, 255];

/// The files behind the numbers of pictures.
#[derive(Debug, Default)]
struct Files {
    /// The first one is that of the font. None for a plain colour.
    list: Vec<Option<PathBuf>>,
    /// Places in the list by the names of textures.
    known: HashMap<String, u32>,
}

/// What the screens of a module are made of. It needs no graphics card.
#[derive(Debug)]
pub struct GameShelf {
    font: Font,
    /// That of the game, whatever the module has.
    own_font: Option<Font>,
    /// By the numbers of `meshes.txt`.
    meshes: Vec<Rc<[Shape]>>,
    named: RefCell<HashMap<String, Rc<[Shape]>>>,
    materials: RefCell<HashMap<String, (Blending, i8)>>,
    /// Names of meshes that somebody has asked for, and that nobody has looked up yet. Those of materials.
    wanted: RefCell<Vec<String>>,
    wanted_materials: RefCell<Vec<String>>,
    files: RefCell<Files>,
}

/// Its pictures on the graphics card. They are brought there the first time that they are seen.
#[derive(Default)]
pub struct Pictures {
    ready: Vec<Option<Option<TextureId>>>,
    tableaus: HashMap<(i64, i64), Hung>,
}

/// A tableau as it was drawn, from all that was on it then.
struct Hung {
    from: Paintings,
    /// None if it could not be drawn.
    texture: Option<TextureId>,
    /// It was on the last sheet.
    used: bool,
    /// It shows an item by itself.
    is_item: bool,
}

/// Tableaus that stay on the graphics card although nobody sees them, and pictures of items.
const MOST_UNUSED: usize = 32;
const MOST_UNUSED_ITEMS: usize = 256;

/// How long one picture waits for items that nobody has seen before. The others come with the next ones.
const PATIENCE: Duration = Duration::from_millis(6);
/// Items that are drawn side by side.
const AT_ONCE: usize = 8;

/// How a mesh of the table lies: metres, degrees around X, Y and Z, and times its size.
struct Lies {
    offset: Vec3,
    turn: Mat3,
    scale: Vec3,
}

impl Shelf for GameShelf {
    fn font(&self) -> &Font {
        &self.font
    }

    fn own_font(&self) -> Option<&Font> {
        self.own_font.as_ref()
    }

    fn mesh(&self, number: i64) -> Rc<[Shape]> {
        let shapes = usize::try_from(number).ok().and_then(|n| self.meshes.get(n));
        shapes.cloned().unwrap_or_else(|| [].into())
    }

    fn material(&self, name: &str) -> (Blending, i8) {
        let known = self.materials.borrow().get(name).copied();
        known.unwrap_or_else(|| {
            self.wanted_materials.borrow_mut().push(name.to_owned());
            (Blending::Over, 0)
        })
    }

    fn named(&self, name: &str) -> Rc<[Shape]> {
        let key = name.to_ascii_lowercase();
        let shapes = self.named.borrow().get(&key).cloned();
        shapes.unwrap_or_else(|| {
            self.wanted.borrow_mut().push(key);
            [].into()
        })
    }
}

/// How a material goes over what is behind it by its flags, and its order.
fn mixed(flags: u32) -> (Blending, i8) {
    let blending = match flags >> 8 & 7 {
        // With an alpha that is tested, it still tells what is there.
        0 if flags & 0x3000 == 0 => Blending::Solid,
        2 | 4 => Blending::Light,
        3 => Blending::Shade,
        _ => Blending::Over,
    };
    // Four bits, of which the first is the sign.
    (blending, ((flags >> 24 & 0xf) as i8) << 4 >> 4)
}

/// A line of `meshes.txt`: a name, flags, the mesh in the files, and nine numbers.
fn table(text: &str) -> Result<Vec<(&str, Lies)>> {
    let mut words = text.split_whitespace();
    let count: usize = words.next().unwrap_or_default().parse().context("no number of meshes")?;
    let lines: Vec<&str> = words.collect();
    ensure!(lines.len() >= count.saturating_mul(12), "{count} meshes, and lines for fewer");
    let line = |line: &'_ [&'_ str]| -> Result<Lies> {
        let mut numbers = [0.0f32; 9];
        for (number, word) in numbers.iter_mut().zip(&line[3..]) {
            *number = word.parse().with_context(|| format!("{word} is no number"))?;
        }
        let [x, y, z, a, b, c, w, d, h] = numbers;
        let [a, b, c] = [a, b, c].map(f32::to_radians);
        Ok(Lies {
            offset: Vec3::new(x, y, z),
            turn: Mat3::from_euler(EulerRot::XYZ, a, b, c),
            scale: Vec3::new(w, d, h),
        })
    };
    let lines = lines.as_chunks::<12>().0.iter().take(count);
    lines.map(|words| Ok((words[2], line(words).with_context(|| words[0].to_owned())?))).collect()
}

impl GameShelf {
    /// Reads the table of meshes and the font of a module, or that of the game if it has none. A language
    /// has the name of its folder, such as `cns`; one without a font of its own has the common one.
    pub fn open(library: &Library, game: &Path, module: &Folder, language: &str) -> Result<Self> {
        let root = module.path();
        let read = |path: &Path| {
            let bytes = std::fs::read(path).with_context(|| path.display().to_string())?;
            Ok::<_, anyhow::Error>(String::from_utf8_lossy(&bytes).into_owned())
        };
        let find = |folders: &[&Path], kind: &str, file: &str| {
            let kinds: Vec<_> = folders.iter().map(|folder| folder.join(kind)).collect();
            let own = kinds.iter().map(|folder| folder.join("languages").join(language));
            own.chain(kinds.iter().cloned()).map(|folder| folder.join(file)).find(|p| p.is_file())
        };
        let font = |folders: &[&Path]| {
            let Some(path) = find(folders, "Data", "font_data.xml") else { return Ok(None) };
            let font = Font::read(&read(&path)?);
            let font = font.map_err(|problem| anyhow::anyhow!("{}: {problem}", path.display()))?;
            Ok::<_, anyhow::Error>(Some((font, find(folders, "Textures", "font.dds"))))
        };
        let (font, letters) =
            (font(&[root, game])?.context("the game has no font_data.xml")?, font(&[game])?);
        let ((font, picture), (own_font, own_picture)) = (font, letters.unzip());
        // The pictures of the two fonts have the first places.
        let files = Files { list: vec![picture, own_picture.flatten()], known: HashMap::new() };
        let mut shelf = Self {
            font,
            own_font,
            meshes: vec![],
            named: RefCell::default(),
            materials: RefCell::default(),
            wanted: RefCell::default(),
            wanted_materials: RefCell::default(),
            files: RefCell::new(files),
        };
        let path = root.join("meshes.txt");
        let text = module.read("meshes.txt").with_context(|| path.display().to_string())?;
        let text = String::from_utf8_lossy(&text).into_owned();
        for (name, lies) in table(&text).with_context(|| path.display().to_string())? {
            let shapes = shelf.shapes(library, name, &lies);
            shelf.meshes.push(shapes.into());
        }
        Ok(shelf)
    }

    /// Looks up the meshes that somebody has asked for by names that were not known. They are there from then
    /// on. Says whether there were any.
    pub fn supply(&self, library: &Library) -> bool {
        let (wanted, materials) = (self.wanted.take(), self.wanted_materials.take());
        let any = !wanted.is_empty() || !materials.is_empty();
        for name in materials {
            let flags = library.any_material(&name).map_or(0x100, |material| material.flags);
            self.materials.borrow_mut().insert(name, mixed(flags));
        }
        for name in wanted {
            let lies = Lies { offset: Vec3::ZERO, turn: Mat3::IDENTITY, scale: Vec3::ONE };
            let mut shapes = self.shapes(library, &name, &lies);
            if shapes.is_empty() {
                shapes.extend(self.square(library, &name));
            }
            let shapes = shapes.into();
            self.named.borrow_mut().insert(name, shapes);
        }
        any
    }

    /// The parts of a mesh. What the files do not have, or cannot be read, is left out.
    fn shapes(&self, library: &Library, name: &str, lies: &Lies) -> Vec<Shape> {
        let mut shapes = vec![];
        for part in library.meshes(name).unwrap_or_default() {
            let Ok(geometry) = part.archive.geometry(part.mesh, None) else { continue };
            let material = library.material(part, &part.mesh.material).ok();
            let flags = material.map_or(0, |material| material.flags);
            let (blending, order) = mixed(flags);
            let corner = |&n: &u32| {
                let vertex = &geometry.vertices[n as usize];
                let place = lies.turn * (Vec3::from(vertex.position) * lies.scale) + lies.offset;
                ShapeCorner { place: place.into(), uv: vertex.uv, color: vertex.color }
            };
            shapes.push(Shape {
                corners: geometry.indices.iter().map(corner).collect(),
                picture: self.picture(library, material.and_then(|m| m.diffuse.as_deref())),
                blending,
                order,
            });
        }
        shapes
    }

    /// A material that has no mesh of its name, on a square of 100 units.
    fn square(&self, library: &Library, name: &str) -> Option<Shape> {
        let material = library.any_material(name)?;
        let (blending, order) = mixed(material.flags);
        let corner = |[x, y]: [f32; 2]| ShapeCorner {
            place: [x * 0.1, y * 0.1, 0.0],
            uv: [x, 1.0 - y],
            color: [255; 4],
        };
        let corners = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let picture = self.picture(library, material.diffuse.as_deref());
        Some(Shape { corners: corners.map(corner).to_vec(), picture, blending, order })
    }

    fn picture(&self, library: &Library, name: Option<&str>) -> u32 {
        let name = name.unwrap_or_default().to_ascii_lowercase();
        let Files { list, known } = &mut *self.files.borrow_mut();
        *known.entry(name).or_insert_with_key(|name| {
            list.push(library.texture(name).ok().map(Path::to_owned));
            list.len() as u32 - 1
        })
    }

    fn file(&self, picture: u32) -> Option<PathBuf> {
        self.files.borrow().list.get(picture as usize).cloned().flatten()
    }
}

impl Pictures {
    /// The picture of the font. None if there is none.
    pub fn font(&mut self, renderer: &mut Renderer, shelf: &GameShelf) -> Option<TextureId> {
        self.ready(renderer, shelf, 0)
    }

    /// None for one that is not there or cannot be read, which is white then.
    pub(crate) fn ready(
        &mut self,
        renderer: &mut Renderer,
        shelf: &GameShelf,
        picture: u32,
    ) -> Option<TextureId> {
        let place = picture as usize;
        if self.ready.len() <= place {
            self.ready.resize(place + 1, None);
        }
        *self.ready[place].get_or_insert_with(|| {
            let file = shelf.file(picture)?;
            let bytes = std::fs::read(&file).map_err(anyhow::Error::from);
            let made = bytes.and_then(|bytes| {
                Ok(renderer.create_texture(TextureSource::Dds(&bytes), TextureUse::Data)?)
            });
            made.inspect_err(|error| eprintln!("{} is left out: {error}", file.display())).ok()
        })
    }

    /// A tableau, drawn anew if something on it is not as it was.
    fn tableau(
        &mut self,
        renderer: &mut Renderer,
        studio: &Studio,
        key: (i64, i64),
    ) -> Option<TextureId> {
        let mut from = Paintings::new();
        let mut wanted = vec![key];
        while let Some(key) = wanted.pop() {
            if let Some(painting) = studio.paintings.get(&key).filter(|_| !from.contains_key(&key))
            {
                wanted.extend(painting.others());
                from.insert(key, painting.clone());
            }
        }
        if let Some(hung) = self.tableaus.get_mut(&key).filter(|hung| hung.from == from) {
            hung.used = true;
            return hung.texture;
        }
        let drawn = studio.texture(renderer, self, key);
        let texture = drawn.unwrap_or_else(|error| {
            eprintln!("tableau {} is left out: {error:#}", key.0);
            None
        });
        self.hang(renderer, key, from, texture);
        texture
    }

    /// Keeps a tableau in place of the one that was there before.
    fn hang(
        &mut self,
        renderer: &mut Renderer,
        key: (i64, i64),
        from: Paintings,
        texture: Option<TextureId>,
    ) {
        let is_item = from.get(&key).is_some_and(|painting| painting.is_item());
        let before = self.tableaus.insert(key, Hung { from, texture, used: true, is_item });
        if let Some(old) = before.and_then(|hung| hung.texture) {
            // It is there, so this cannot fail.
            let _ = renderer.destroy_texture(old);
        }
    }

    /// Draws the items of a sheet that are not there yet, for as long as there is time. Those that are left stay out
    /// of this picture.
    fn draw_items(
        &mut self,
        renderer: &mut Renderer,
        studio: &Studio,
        drawn: &Drawn,
    ) -> HashSet<(i64, i64)> {
        let begun = Instant::now();
        let mut new = vec![];
        let mut waits = HashSet::new();
        for (paint, _) in &drawn.runs {
            let Paint::Tableau(key, _) = paint else { continue };
            let Some(painting) = studio.paintings.get(key).filter(|own| own.is_item()) else {
                continue;
            };
            let known = self.tableaus.get(key).and_then(|hung| hung.from.get(key));
            if known != Some(painting) && waits.insert(*key) {
                new.push((*key, painting));
            }
        }
        // What wears a tableau needs the graphics card for that.
        let (wears, plain): (Vec<_>, Vec<_>) =
            new.into_iter().partition(|(_, painting)| painting.others().next().is_some());
        for some in plain.chunks(AT_ONCE) {
            let paintings: Vec<_> = some.iter().map(|(_, painting)| &***painting).collect();
            let layers = tableau::items(studio.library, &paintings);
            for ((key, painting), layer) in some.iter().zip(layers) {
                let texture = layer.and_then(|layer| tableau::upload(renderer, &layer).ok());
                self.hang(renderer, *key, [(*key, (*painting).clone())].into(), texture);
                waits.remove(key);
            }
            if begun.elapsed() > PATIENCE {
                return waits;
            }
        }
        for (key, _) in wears {
            self.tableau(renderer, studio, key);
            waits.remove(&key);
            if begun.elapsed() > PATIENCE {
                break;
            }
        }
        waits
    }

    /// Lets go of tableaus that nobody has seen for a while.
    fn tidy(&mut self, renderer: &mut Renderer) {
        for (items, most) in [(false, MOST_UNUSED), (true, MOST_UNUSED_ITEMS)] {
            let is_idle = |hung: &Hung| !hung.used && hung.is_item == items;
            if self.tableaus.values().filter(|hung| is_idle(hung)).count() > most {
                let gone = self.tableaus.extract_if(|_, hung| is_idle(hung));
                for texture in gone.filter_map(|(_, hung)| hung.texture) {
                    let _ = renderer.destroy_texture(texture);
                }
            }
        }
        self.tableaus.values_mut().for_each(|hung| hung.used = false);
    }

    /// What a sheet of the renderer needs to show screens.
    pub fn sheet(
        &mut self,
        renderer: &mut Renderer,
        studio: &Studio,
        drawn: &Drawn,
    ) -> (Vec<Piece>, Vec<Run>) {
        let kind = |blending| match blending {
            Blending::Over => SheetKind::Picture,
            Blending::Solid => SheetKind::Solid,
            Blending::Light => SheetKind::Light,
            Blending::Shade => SheetKind::Shade,
        };
        let waits = self.draw_items(renderer, studio, drawn);
        let mut pieces = Vec::with_capacity(drawn.quads.len());
        let mut runs = Vec::with_capacity(drawn.runs.len());
        let mut quads = drawn.quads.iter();
        for &(paint, count) in &drawn.runs {
            if let Paint::Tableau(key, _) = paint
                && waits.contains(&key)
            {
                quads.by_ref().take(count as usize).for_each(drop);
                continue;
            }
            let mut own = |picture| self.ready(renderer, studio.shelf, picture);
            let (kind, picture, rim) = match paint {
                Paint::Plain => (SheetKind::Picture, None, [0; 4]),
                Paint::Letters => (SheetKind::Letters, own(0), [0; 4]),
                Paint::RimmedLetters => (SheetKind::Letters, own(0), RIM),
                Paint::OwnLetters => (SheetKind::Letters, own(1), [0; 4]),
                Paint::Picture(picture, blending) => (kind(blending), own(picture), [0; 4]),
                Paint::Tableau(key, blending) => {
                    (kind(blending), self.tableau(renderer, studio, key), [0; 4])
                }
            };
            runs.push(Run { kind, picture, count });
            pieces.extend(quads.by_ref().take(count as usize).map(|quad| Piece {
                places: quad.places,
                uvs: quad.uvs,
                colors: quad.colors,
                rim,
            }));
        }
        self.tidy(renderer);
        (pieces, runs)
    }

    /// Frees all of them.
    pub fn destroy(self, renderer: &mut Renderer) -> Result<()> {
        let hung = self.tableaus.into_values().filter_map(|hung| hung.texture);
        let ready = self.ready.into_iter().flatten().flatten().chain(hung);
        ready.into_iter().try_for_each(|id| Ok(renderer.destroy_texture(id)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meshes_lie_as_their_table_says() {
        let text = "2\nmesh_a 0 pic_a 0 0 0 0 0 0 1 1 1\nmesh_b 0 pic_b 0.5 0 0 0 0 90 2 1 1\n";
        let all = table(text).unwrap();
        assert_eq!([all[0].0, all[1].0], ["pic_a", "pic_b"]);
        let Lies { offset, turn, scale } = &all[1].1;
        let place = *turn * (Vec3::X * *scale) + *offset;
        assert!(place.abs_diff_eq(Vec3::new(0.5, 2.0, 0.0), 1e-6), "{place}");
        assert!(table("2\nmesh_a 0 pic_a 0 0 0 0 0 0 1 1 1\n").is_err());
        assert!(table("1\nmesh_a 0 pic_a 0 0 x 0 0 0 1 1 1\n").is_err());
    }
}
