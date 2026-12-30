//! Meshes, pictures and the font of a module, for screens.

use anyhow::{Context, Result, ensure};
use glam::{EulerRot, Mat3, Vec3};
use openwarband_assets::Library;
use openwarband_render::{Piece, Renderer, Run, SheetKind, TextureId, TextureSource, TextureUse};
use openwarband_screens::{Blending, Drawn, Font, Paint, Shape, ShapeCorner, Shelf};
use std::{
    cell::RefCell,
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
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
    /// By the numbers of `meshes.txt`.
    meshes: Vec<Rc<[Shape]>>,
    named: RefCell<HashMap<String, Rc<[Shape]>>>,
    /// Names that somebody has asked for, and that nobody has looked up yet.
    wanted: RefCell<Vec<String>>,
    files: RefCell<Files>,
}

/// Its pictures on the graphics card. They are brought there the first time that they are seen.
#[derive(Default)]
pub struct Pictures(Vec<Option<Option<TextureId>>>);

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

    fn mesh(&self, number: i64) -> Rc<[Shape]> {
        let shapes = usize::try_from(number).ok().and_then(|n| self.meshes.get(n));
        shapes.cloned().unwrap_or_else(|| [].into())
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
    pub fn open(library: &Library, game: &Path, module: &str, language: &str) -> Result<Self> {
        let root = game.join("Modules").join(module);
        let read = |path: &Path| {
            let bytes = std::fs::read(path).with_context(|| path.display().to_string())?;
            Ok::<_, anyhow::Error>(String::from_utf8_lossy(&bytes).into_owned())
        };
        let folders = [root.as_path(), game];
        let find = |kind: &str, file: &str| {
            let kinds = folders.map(|folder| folder.join(kind));
            let own = kinds.iter().map(|folder| folder.join("languages").join(language));
            own.chain(kinds.iter().cloned()).map(|folder| folder.join(file)).find(|p| p.is_file())
        };
        let path = find("Data", "font_data.xml").context("the game has no font_data.xml")?;
        let font = Font::read(&read(&path)?);
        let font = font.map_err(|problem| anyhow::anyhow!("{}: {problem}", path.display()))?;
        let letters = find("Textures", "font.dds");
        let files = Files { list: vec![letters], known: HashMap::new() };
        let mut shelf = Self {
            font,
            meshes: vec![],
            named: RefCell::default(),
            wanted: RefCell::default(),
            files: RefCell::new(files),
        };
        let path = root.join("meshes.txt");
        let text = read(&path)?;
        for (name, lies) in table(&text).with_context(|| path.display().to_string())? {
            let shapes = shelf.shapes(library, name, &lies);
            shelf.meshes.push(shapes.into());
        }
        Ok(shelf)
    }

    /// Looks up the meshes that somebody has asked for by names that were not known. They are there from then
    /// on. Says whether there were any.
    pub fn supply(&self, library: &Library) -> bool {
        let wanted = self.wanted.take();
        let any = !wanted.is_empty();
        for name in wanted {
            let lies = Lies { offset: Vec3::ZERO, turn: Mat3::IDENTITY, scale: Vec3::ONE };
            let shapes = self.shapes(library, &name, &lies).into();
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
            let blending = match flags >> 8 & 7 {
                // With an alpha that is tested, it still tells what is there.
                0 if flags & 0x3000 == 0 => Blending::Solid,
                2 | 4 => Blending::Light,
                3 => Blending::Shade,
                _ => Blending::Over,
            };
            let corner = |&n: &u32| {
                let vertex = &geometry.vertices[n as usize];
                let place = lies.turn * (Vec3::from(vertex.position) * lies.scale) + lies.offset;
                ShapeCorner { place: place.into(), uv: vertex.uv, color: vertex.color }
            };
            shapes.push(Shape {
                corners: geometry.indices.iter().map(corner).collect(),
                picture: self.picture(library, material.and_then(|m| m.diffuse.as_deref())),
                blending,
                // Four bits, of which the first is the sign.
                order: ((flags >> 24 & 0xf) as i8) << 4 >> 4,
            });
        }
        shapes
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
    /// None for one that is not there or cannot be read, which is white then.
    fn ready(
        &mut self,
        renderer: &mut Renderer,
        shelf: &GameShelf,
        picture: u32,
    ) -> Option<TextureId> {
        let place = picture as usize;
        if self.0.len() <= place {
            self.0.resize(place + 1, None);
        }
        *self.0[place].get_or_insert_with(|| {
            let file = shelf.file(picture)?;
            let bytes = std::fs::read(&file).map_err(anyhow::Error::from);
            let made = bytes.and_then(|bytes| {
                Ok(renderer.create_texture(TextureSource::Dds(&bytes), TextureUse::Data)?)
            });
            made.inspect_err(|error| eprintln!("{} is left out: {error}", file.display())).ok()
        })
    }

    /// What a sheet of the renderer needs to show screens.
    pub fn sheet(
        &mut self,
        renderer: &mut Renderer,
        shelf: &GameShelf,
        drawn: &Drawn,
    ) -> (Vec<Piece>, Vec<Run>) {
        let mut pieces = Vec::with_capacity(drawn.quads.len());
        let mut runs = Vec::with_capacity(drawn.runs.len());
        let mut quads = drawn.quads.iter();
        for &(paint, count) in &drawn.runs {
            let (kind, picture, rim) = match paint {
                Paint::Letters => (SheetKind::Letters, Some(0), [0; 4]),
                Paint::RimmedLetters => (SheetKind::Letters, Some(0), RIM),
                Paint::Plain => (SheetKind::Picture, None, [0; 4]),
                Paint::Picture(picture, blending) => {
                    let kind = match blending {
                        Blending::Over => SheetKind::Picture,
                        Blending::Solid => SheetKind::Solid,
                        Blending::Light => SheetKind::Light,
                        Blending::Shade => SheetKind::Shade,
                    };
                    (kind, Some(picture), [0; 4])
                }
            };
            let picture = picture.and_then(|picture| self.ready(renderer, shelf, picture));
            runs.push(Run { kind, picture, count });
            pieces.extend(quads.by_ref().take(count as usize).map(|quad| Piece {
                places: quad.places,
                uvs: quad.uvs,
                colors: quad.colors,
                rim,
            }));
        }
        (pieces, runs)
    }

    /// Frees all of them.
    pub fn destroy(self, renderer: &mut Renderer) -> Result<()> {
        let ready = self.0.into_iter().flatten().flatten();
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
