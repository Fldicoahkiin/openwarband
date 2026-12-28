//! Scene files: what stands where, and what is painted on the ground.
//!
//! The layout is that of the public templates `mab_sco_file.bt` and `mab_sco_file_old.bt` in
//! <https://github.com/Swyter/mab-tools>, which are in the public domain.

use crate::{Error, Result, brf::Reader, format};

const MAGIC: u32 = 0xffff_fd33;
const GROUND_MAGIC: u32 = 0xff4a_d1a6;
/// Numbers of the two layers that are not a kind of ground.
const HEIGHTS: i32 = -7793;
const COLORS: i32 = -12565;

/// A few bytes can stand for a whole layer, so the size of a file says nothing about how much memory
/// it takes. The widest ground of the game has some 300 corners, and 13 layers.
const LONGEST_EDGE: usize = 512;
const MOST_LAYERS: usize = 32;
/// Bytes of an object in the oldest version, which has the shortest ones.
const SHORTEST_OBJECT: usize = 68;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectKind {
    Prop,
    Entry,
    Item,
    Plant,
    Passage,
    /// Has a place in the file format, and nobody uses it.
    Unused,
}

/// Something that was placed in the scene editor.
#[derive(Clone, Debug, PartialEq)]
pub struct Object {
    pub kind: ObjectKind,
    /// What to look up in the module's tables. Empty for entries and passages, and in files that
    /// are older than version 2.
    pub name: String,
    /// Position in the module's table when the scene was saved. Tables have changed since: the game
    /// goes by the name, and so should everyone who has one.
    pub number: u32,
    /// Right, front and up. Without the scale.
    pub axes: [[f32; 3]; 3],
    pub position: [f32; 3],
    /// Along each of the axes. May be negative.
    pub scale: [f32; 3],
    /// Number of the entry point, or the first of two free numbers for other kinds.
    pub entry: u32,
    pub variation: u32,
}

/// One value for each corner of the ground's grid, along X first.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer<T> {
    pub name: String,
    pub values: Vec<T>,
}

/// What was painted on the ground. Corners that were left alone are 0.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Paint {
    pub columns: usize,
    pub rows: usize,
    /// How much of a kind of ground there is, from 0 to 255. Later ones cover earlier ones.
    pub grounds: Vec<Layer<u8>>,
    /// Metres that were added by hand.
    pub heights: Option<Vec<f32>>,
    /// 0xAARRGGBB
    pub colors: Option<Vec<u32>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SceneFile {
    pub version: u32,
    pub objects: Vec<Object>,
    /// Only scenes under the open sky have one.
    pub paint: Option<Paint>,
}

fn object(r: &mut Reader, version: u32) -> Result<Object> {
    let kind = match r.word()? {
        0 => ObjectKind::Prop,
        1 => ObjectKind::Entry,
        2 => ObjectKind::Item,
        3 => ObjectKind::Unused,
        4 => ObjectKind::Plant,
        5 => ObjectKind::Passage,
        other => return format(format!("object of the unknown kind {other}")),
    };
    let number = r.word()?;
    // The template has no use for it, and it differs from file to file.
    r.word()?;
    let axes = [r.floats()?, r.floats()?, r.floats()?];
    let position = r.floats()?;
    let mut object = Object {
        kind,
        name: String::new(),
        number,
        axes,
        position,
        scale: [1.0; 3],
        entry: 0,
        variation: 0,
    };
    if version < 2 {
        // Fourth coordinate of the position.
        r.word()?;
        object.entry = r.word()?;
        return Ok(object);
    }
    object.name = r.text()?;
    object.entry = r.word()?;
    object.variation = r.word()?;
    if version > 2 {
        object.scale = r.floats()?;
    }
    let numbers = object.axes.as_flattened().iter().chain(&object.position).chain(&object.scale);
    if numbers.copied().any(|v| !v.is_finite()) {
        return format(format!("{} is at no place that a number describes", object.name));
    }
    Ok(object)
}

/// Runs of corners that were left alone and of values, in turns.
fn runs<T: Default + Copy, const WIDTH: usize>(
    r: &mut Reader,
    corners: usize,
    value: impl Fn([u8; WIDTH]) -> T,
) -> Result<Vec<T>> {
    let mut out = Vec::with_capacity(corners);
    let too_long = || Error::Format("a ground layer is longer than the ground".into());
    while out.len() < corners {
        let skipped = r.word()? as usize;
        if skipped > corners - out.len() {
            return Err(too_long());
        }
        out.resize(out.len() + skipped, T::default());
        if out.len() == corners {
            break;
        }
        let values = r.table::<WIDTH>()?;
        if values.len() > corners - out.len() {
            return Err(too_long());
        }
        out.extend(values.iter().map(|bytes| value(*bytes)));
    }
    Ok(out)
}

fn paint(r: &mut Reader) -> Result<Paint> {
    let count = r.word()? as usize;
    let (columns, rows) = (r.word()? as usize, r.word()? as usize);
    let edges = 2..=LONGEST_EDGE;
    if !edges.contains(&columns) || !edges.contains(&rows) || count > MOST_LAYERS {
        return format(format!("{count} ground layers of {columns} by {rows} corners"));
    }
    let corners = columns * rows;
    let mut paint = Paint { columns, rows, ..Default::default() };
    let mut seen = vec![];
    for _ in 0..count {
        let index = r.word()?.cast_signed();
        let name = r.text()?;
        if seen.contains(&index) {
            return format(format!("ground layer {name} is there twice"));
        }
        seen.push(index);
        if r.word()? == 0 {
            continue;
        }
        match index {
            HEIGHTS => paint.heights = Some(runs(r, corners, f32::from_le_bytes)?),
            COLORS => paint.colors = Some(runs(r, corners, u32::from_le_bytes)?),
            0.. => {
                let values = runs(r, corners, |[value]: [u8; 1]| value)?;
                paint.grounds.push(Layer { name, values });
            }
            _ => return format(format!("ground layer {name} of the unknown kind {index}")),
        }
    }
    Ok(paint)
}

impl SceneFile {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let mut r = Reader(bytes);
        // The oldest files start with their objects.
        let first = r.word()?;
        let (version, count) = if first == MAGIC { (r.word()?, r.word()?) } else { (1, first) };
        if !(1..=4).contains(&version) {
            return format(format!("scene file of the unknown version {version}"));
        }
        if count as usize > r.0.len() / SHORTEST_OBJECT {
            return format(format!("{count} objects in {} bytes", r.0.len()));
        }
        let mut objects = Vec::with_capacity(count as usize);
        for _ in 0..count {
            objects.push(object(&mut r, version)?);
        }
        if version > 3 && !r.0.is_empty() {
            // Where people can walk, as a mesh.
            let length = r.word()? as usize;
            r.take(length)?;
        }
        let mut file = Self { version, objects, paint: None };
        if !r.0.is_empty() {
            if r.word()? != GROUND_MAGIC {
                return format("scene file goes on with something unknown");
            }
            let length = r.word()? as usize;
            let mut section = Reader(r.take(length)?);
            file.paint = Some(paint(&mut section)?);
            if !section.0.is_empty() || !r.0.is_empty() {
                let rest = section.0.len() + r.0.len();
                return format(format!("{rest} unknown bytes at the end of the scene file"));
            }
        }
        Ok(file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(values: &[u32]) -> Vec<u8> {
        values.iter().flat_map(|v| v.to_le_bytes()).collect()
    }

    #[test]
    fn runs_leave_corners_alone_and_then_give_values() {
        // Two left alone, three values, and the rest left alone.
        let mut bytes = words(&[2, 3]);
        bytes.extend([7, 8, 9]);
        bytes.extend(words(&[4]));
        let mut r = Reader(&bytes);
        let values = runs(&mut r, 9, |[v]: [u8; 1]| v).unwrap();
        assert_eq!(values, [0, 0, 7, 8, 9, 0, 0, 0, 0]);
        assert!(r.0.is_empty());
    }

    #[test]
    fn a_layer_beyond_the_ground_is_an_error() {
        let bytes = words(&[0, 5, 0, 0]);
        assert!(runs(&mut Reader(&bytes), 4, |[v]: [u8; 1]| v).is_err());
    }

    /// A scene without objects whose ground has these corners and layers, all of them left alone.
    fn ground(columns: u32, rows: u32, layers: &[u32]) -> Vec<u8> {
        let mut section = words(&[layers.len() as u32, columns, rows]);
        for &index in layers {
            section.extend(words(&[index, 0, 1, columns.wrapping_mul(rows)]));
        }
        let mut file = words(&[MAGIC, 4, 0, 0, GROUND_MAGIC, section.len() as u32]);
        file.extend(section);
        file
    }

    #[test]
    fn a_ground_as_large_as_those_of_the_game_can_be_read() {
        let file = SceneFile::parse(&ground(300, 300, &[0, 1, 2])).unwrap();
        assert_eq!(file.paint.unwrap().grounds.len(), 3);
    }

    #[test]
    fn a_small_file_cannot_ask_for_much_memory() {
        let many: Vec<u32> = (0..100_000).collect();
        let errors = [ground(300, 300, &many), ground(65_536, 65_536, &[0]), ground(4096, 2, &[0])]
            .map(|file| SceneFile::parse(&file).unwrap_err().to_string());
        assert!(errors.iter().all(|e| e.contains("ground layers of")), "{errors:?}");
        let objects = SceneFile::parse(&words(&[MAGIC, 4, u32::MAX])).unwrap_err().to_string();
        assert!(objects.contains("4294967295 objects in 0 bytes"), "{objects}");
    }

    #[test]
    fn a_layer_that_is_there_twice_is_an_error() {
        let error = SceneFile::parse(&ground(3, 3, &[4, 4])).unwrap_err().to_string();
        assert!(error.contains("twice"), "{error}");
    }

    #[test]
    fn what_follows_the_last_section_is_an_error() {
        let empty = words(&[MAGIC, 4, 0]);
        assert_eq!(SceneFile::parse(&empty).unwrap().objects, []);
        let more = words(&[MAGIC, 4, 0, 0, 1234]);
        assert!(SceneFile::parse(&more).unwrap_err().to_string().contains("unknown"));
    }

    #[test]
    fn an_unknown_kind_of_object_is_an_error() {
        let mut bytes = words(&[MAGIC, 4, 1, 9]);
        bytes.extend([0; SHORTEST_OBJECT]);
        assert!(SceneFile::parse(&bytes).unwrap_err().to_string().contains("kind 9"));
    }
}
