//! A scene file with everything that is in it, so that it can be written again.
//!
//! What was not changed is written as the same bytes that were read. Some of it means nothing, such as
//! a word in every object that is another one in every version of the game, and some can be said in
//! several ways, such as the runs of a ground layer.

use crate::{
    Error, Layer, Object, ObjectKind, Paint, Result, SceneFile,
    brf::Reader,
    format,
    sco::{
        COLORS, GROUND_MAGIC, HEIGHTS, LONGEST_EDGE, MAGIC, MOST_LAYERS, SHORTEST_OBJECT, object,
        runs,
    },
    walk::WalkMesh,
};
use std::sync::Arc;

/// Bytes as they were read.
type Kept = Arc<[u8]>;

/// An object with the bytes that stand for it.
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    object: Object,
    /// The word that means nothing, and the fourth coordinate in files of version 1.
    free: [u32; 2],
    /// Nothing once the object is another one than in the file.
    kept: Option<Kept>,
}

impl Record {
    pub fn new(object: Object) -> Self {
        Self { object, free: [0; 2], kept: None }
    }

    pub fn object(&self) -> &Object {
        &self.object
    }

    /// The same record with another object in it.
    pub fn with(&self, object: Object) -> Self {
        let kept = self.kept.clone().filter(|_| object == self.object);
        Self { object, free: self.free, kept }
    }

    fn read(r: &mut Reader, version: u32) -> Result<Self> {
        let before = r.0;
        let object = object(r, version)?;
        let bytes = &before[..before.len() - r.0.len()];
        let word = |at: usize| {
            bytes[at..at + 4].try_into().map(u32::from_le_bytes).expect("it has just been read")
        };
        let fourth = if version < 2 { word(60) } else { 0 };
        Ok(Self { object, free: [word(8), fourth], kept: Some(bytes.into()) })
    }

    fn write(&self, out: &mut Vec<u8>, version: u32) -> Result<()> {
        if let Some(kept) = &self.kept {
            out.extend_from_slice(kept);
            return Ok(());
        }
        let object = &self.object;
        let told = || format!("{:?} {}", object.kind, object.name);
        let kind: u32 = match object.kind {
            ObjectKind::Prop => 0,
            ObjectKind::Entry => 1,
            ObjectKind::Item => 2,
            ObjectKind::Unused => 3,
            ObjectKind::Plant => 4,
            ObjectKind::Passage => 5,
        };
        let numbers =
            object.axes.as_flattened().iter().chain(&object.position).chain(&object.scale);
        if numbers.copied().any(|v| !v.is_finite()) {
            return format(format!("{} is at no place that a number describes", told()));
        }
        // Other bytes could be read as another name.
        if !object.name.bytes().all(|b| b.is_ascii_graphic()) || object.name.len() > 255 {
            return format(format!("{} has a name that cannot be written", told()));
        }
        let word = |out: &mut Vec<u8>, word: u32| out.extend(word.to_le_bytes());
        let floats =
            |out: &mut Vec<u8>, list: &[f32]| out.extend(list.iter().flat_map(|v| v.to_le_bytes()));
        word(out, kind);
        word(out, object.number);
        word(out, self.free[0]);
        floats(out, object.axes.as_flattened());
        floats(out, &object.position);
        if version < 2 {
            if !object.name.is_empty() || object.variation != 0 || object.scale != [1.0; 3] {
                return format(format!("{}: files of version 1 have no names", told()));
            }
            word(out, self.free[1]);
            word(out, object.entry);
            return Ok(());
        }
        word(out, object.name.len() as u32);
        out.extend(object.name.bytes());
        word(out, object.entry);
        word(out, object.variation);
        if version > 2 {
            floats(out, &object.scale);
        } else if object.scale != [1.0; 3] {
            return format(format!("{}: files of version 2 have no scale", told()));
        }
        Ok(())
    }
}

/// One value for each corner of the ground's grid, along X first.
#[derive(Clone, Debug, PartialEq)]
pub enum Values {
    /// How much of a kind of ground there is.
    Shares(Arc<[u8]>),
    /// Metres that were added by hand.
    Heights(Arc<[f32]>),
    /// 0xAARRGGBB
    Colors(Arc<[u32]>),
}

impl Values {
    fn len(&self) -> usize {
        match self {
            Self::Shares(values) => values.len(),
            Self::Heights(values) => values.len(),
            Self::Colors(values) => values.len(),
        }
    }

    /// Corners that were left alone, for a layer of this number.
    fn empty(index: i32, corners: usize) -> Self {
        match index {
            HEIGHTS => Self::Heights(vec![0.0; corners].into()),
            COLORS => Self::Colors(vec![0; corners].into()),
            _ => Self::Shares(vec![0; corners].into()),
        }
    }
}

/// A layer of the ground, with the bytes that stand for it.
#[derive(Clone, Debug, PartialEq)]
pub struct GroundLayer {
    index: i32,
    name: String,
    values: Values,
    /// The name as it is in the file.
    label: Kept,
    /// 0 for a layer without values.
    flag: u32,
    kept: Option<Kept>,
}

/// Which layer of the ground.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LayerId {
    /// A kind of ground, by its position in the table of the module.
    Ground(u32),
    Heights,
    Colors,
}

impl LayerId {
    fn index(self) -> i32 {
        match self {
            Self::Ground(number) => number.cast_signed(),
            Self::Heights => HEIGHTS,
            Self::Colors => COLORS,
        }
    }
}

impl GroundLayer {
    pub fn id(&self) -> LayerId {
        match self.index {
            HEIGHTS => LayerId::Heights,
            COLORS => LayerId::Colors,
            index => LayerId::Ground(index.cast_unsigned()),
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn values(&self) -> &Values {
        &self.values
    }

    /// The same layer with other values.
    pub fn with(&self, values: Values) -> Self {
        let kept = self.kept.clone().filter(|_| values == self.values);
        Self { values, kept, ..self.clone() }
    }

    fn read(r: &mut Reader, corners: usize) -> Result<Self> {
        let index = r.word()?.cast_signed();
        let length = Reader(r.0).word()? as usize;
        let label: Kept = r.0.get(4..4usize.saturating_add(length)).unwrap_or_default().into();
        let name = r.text()?;
        if index < 0 && index != HEIGHTS && index != COLORS {
            return format(format!("ground layer {name} of the unknown kind {index}"));
        }
        let flag = r.word()?;
        if flag == 0 {
            let values = Values::empty(index, corners);
            return Ok(Self { index, name, values, label, flag, kept: Some([].into()) });
        }
        let before = r.0;
        let values = match index {
            HEIGHTS => {
                let heights = runs(r, corners, f32::from_le_bytes)?;
                check_heights(&heights)?;
                Values::Heights(heights.into())
            }
            COLORS => Values::Colors(runs(r, corners, u32::from_le_bytes)?.into()),
            _ => Values::Shares(runs(r, corners, |[value]: [u8; 1]| value)?.into()),
        };
        let kept = Some(before[..before.len() - r.0.len()].into());
        Ok(Self { index, name, values, label, flag, kept })
    }

    fn write(&self, out: &mut Vec<u8>) -> Result<()> {
        out.extend(self.index.to_le_bytes());
        out.extend((self.label.len() as u32).to_le_bytes());
        out.extend_from_slice(&self.label);
        if let Some(kept) = &self.kept {
            out.extend(self.flag.to_le_bytes());
            out.extend_from_slice(kept);
            return Ok(());
        }
        out.extend(1u32.to_le_bytes());
        match &self.values {
            Values::Shares(values) => write_runs(out, values, |v| *v == 0, |v| [*v]),
            Values::Heights(values) => {
                check_heights(values)?;
                write_runs(out, values, |v| v.to_bits() == 0, |v| v.to_le_bytes());
            }
            Values::Colors(values) => write_runs(out, values, |v| *v == 0, |v| v.to_le_bytes()),
        }
        Ok(())
    }
}

/// Metres that the ground of a scene can be raised or lowered by.
pub const MOST_RAISED: f32 = 1000.0;

/// A file can hold any bits for a height, and a corner at no height would spread over everything on it.
fn check_heights(heights: &[f32]) -> Result<()> {
    let possible = -MOST_RAISED..=MOST_RAISED;
    match heights.iter().position(|height| !possible.contains(height)) {
        None => Ok(()),
        Some(corner) => format(format!(
            "corner {corner} of the ground is raised by {} m, and {MOST_RAISED} m is the most",
            heights[corner]
        )),
    }
}

/// Counts of corners that were left alone and of values, in turns.
fn write_runs<T, const WIDTH: usize>(
    out: &mut Vec<u8>,
    values: &[T],
    alone: impl Fn(&T) -> bool,
    bytes: impl Fn(&T) -> [u8; WIDTH],
) {
    let mut rest = values;
    while !rest.is_empty() {
        let skipped = rest.iter().position(|v| !alone(v)).unwrap_or(rest.len());
        out.extend((skipped as u32).to_le_bytes());
        rest = &rest[skipped..];
        if rest.is_empty() {
            break;
        }
        let count = rest.iter().position(&alone).unwrap_or(rest.len());
        out.extend((count as u32).to_le_bytes());
        out.extend(rest[..count].iter().flat_map(&bytes));
        rest = &rest[count..];
    }
}

/// What was painted on the ground and how it was raised.
#[derive(Clone, Debug, PartialEq)]
pub struct GroundPaint {
    pub columns: usize,
    pub rows: usize,
    layers: Vec<GroundLayer>,
}

impl GroundPaint {
    /// In the order of the file: kinds of ground first, each lying over those before it.
    pub fn layers(&self) -> &[GroundLayer] {
        &self.layers
    }

    pub fn layer(&self, id: LayerId) -> Option<&GroundLayer> {
        self.layers.iter().find(|layer| layer.index == id.index())
    }

    /// Puts a layer in place of the one with the same number, or among the others by its number. The
    /// answer is the one that was there.
    pub fn put(&mut self, layer: GroundLayer) -> Option<GroundLayer> {
        assert_eq!(layer.values.len(), self.columns * self.rows, "one value for each corner");
        if let Some(old) = self.layers.iter_mut().find(|old| old.index == layer.index) {
            return Some(std::mem::replace(old, layer));
        }
        // Heights and colours have negative numbers and come last, in this order.
        let place = |index: i32| if index < 0 { (1, -i64::from(index)) } else { (0, index.into()) };
        let at = self.layers.partition_point(|old| place(old.index) < place(layer.index));
        self.layers.insert(at, layer);
        None
    }

    /// Takes a layer out that was not in the file.
    pub fn take(&mut self, id: LayerId) -> Option<GroundLayer> {
        let at = self.layers.iter().position(|layer| layer.index == id.index())?;
        Some(self.layers.remove(at))
    }

    /// A layer that this ground does not have yet, with all corners left alone.
    pub fn new_layer(&self, id: LayerId, name: &str) -> GroundLayer {
        let values = Values::empty(id.index(), self.columns * self.rows);
        let label = name.as_bytes().into();
        GroundLayer { index: id.index(), name: name.into(), values, label, flag: 1, kept: None }
    }

    fn read(r: &mut Reader) -> Result<Self> {
        let count = r.word()? as usize;
        let (columns, rows) = (r.word()? as usize, r.word()? as usize);
        let edges = 2..=LONGEST_EDGE;
        if !edges.contains(&columns) || !edges.contains(&rows) || count > MOST_LAYERS {
            return format(format!("{count} ground layers of {columns} by {rows} corners"));
        }
        let mut layers: Vec<GroundLayer> = vec![];
        for _ in 0..count {
            let layer = GroundLayer::read(r, columns * rows)?;
            if layers.iter().any(|other| other.index == layer.index) {
                return format(format!("ground layer {} is there twice", layer.name));
            }
            layers.push(layer);
        }
        Ok(Self { columns, rows, layers })
    }

    fn write(&self, out: &mut Vec<u8>) -> Result<()> {
        for count in [self.layers.len(), self.columns, self.rows] {
            out.extend((count as u32).to_le_bytes());
        }
        self.layers.iter().try_for_each(|layer| layer.write(out))
    }

    fn paint(&self) -> Paint {
        let Self { columns, rows, .. } = *self;
        let mut paint = Paint { columns, rows, ..Default::default() };
        for GroundLayer { name, values, .. } in self.layers.iter().filter(|layer| layer.is_on()) {
            match values {
                Values::Heights(values) => paint.heights = Some(values.to_vec()),
                Values::Colors(values) => paint.colors = Some(values.to_vec()),
                Values::Shares(values) => {
                    paint.grounds.push(Layer { name: name.clone(), values: values.to_vec() });
                }
            }
        }
        paint
    }
}

impl GroundLayer {
    /// Whether the file has, or will have, values for it.
    fn is_on(&self) -> bool {
        self.flag != 0 || self.kept.is_none()
    }
}

/// A scene file that can be changed and written.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneDocument {
    version: u32,
    /// In the order of the file, by which the game numbers them.
    pub objects: Vec<Record>,
    /// Where soldiers can walk. Files from version 4 on have it, if they do not end before.
    walk_mesh: Option<Kept>,
    /// Only scenes under the open sky have one.
    pub ground: Option<GroundPaint>,
}

impl SceneDocument {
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
        let objects = (0..count).map(|_| Record::read(&mut r, version)).collect::<Result<_>>()?;
        let mut document = Self { version, objects, walk_mesh: None, ground: None };
        if version > 3 && !r.0.is_empty() {
            let length = r.word()? as usize;
            document.walk_mesh = Some(r.take(length)?.into());
        }
        if !r.0.is_empty() {
            if r.word()? != GROUND_MAGIC {
                return format("scene file goes on with something unknown");
            }
            let length = r.word()? as usize;
            let mut section = Reader(r.take(length)?);
            document.ground = Some(GroundPaint::read(&mut section)?);
            if !section.0.is_empty() || !r.0.is_empty() {
                let rest = section.0.len() + r.0.len();
                return format(format!("{rest} unknown bytes at the end of the scene file"));
            }
        }
        Ok(document)
    }

    pub fn write(&self) -> Result<Vec<u8>> {
        let mut out = vec![];
        let word = |out: &mut Vec<u8>, word: usize| match u32::try_from(word) {
            Ok(word) => {
                out.extend(word.to_le_bytes());
                Ok(())
            }
            Err(_) => Err(Error::Format("the scene is too large for a file".into())),
        };
        if self.version > 1 {
            word(&mut out, MAGIC as usize)?;
            word(&mut out, self.version as usize)?;
        }
        word(&mut out, self.objects.len())?;
        for record in &self.objects {
            record.write(&mut out, self.version)?;
        }
        if let Some(mesh) = &self.walk_mesh {
            word(&mut out, mesh.len())?;
            out.extend_from_slice(mesh);
        }
        if let Some(ground) = &self.ground {
            let mut section = vec![];
            ground.write(&mut section)?;
            word(&mut out, GROUND_MAGIC as usize)?;
            word(&mut out, section.len())?;
            out.extend(section);
        }
        Ok(out)
    }

    pub fn version(&self) -> u32 {
        self.version
    }

    /// Brings a file of version 2 or 3 to version 4, which has everything that can be changed. Its
    /// objects are written anew. In version 1 they have no names, and nobody can tell what they are.
    pub fn upgrade(&mut self) -> Result<()> {
        match self.version {
            1 => return format("the scene file is of version 1, in which objects have no names"),
            4 => return Ok(()),
            _ => {}
        }
        for record in &mut self.objects {
            record.kept = None;
        }
        self.version = 4;
        // No corners, no edges and no faces.
        self.walk_mesh = Some([0; 12].into());
        Ok(())
    }

    /// Whether soldiers of the game have been told where they can walk.
    pub fn has_walk_mesh(&self) -> bool {
        self.walk_mesh.as_ref().is_some_and(|mesh| mesh.len() > 12)
    }

    /// Where soldiers can walk. Nothing if nobody has said so.
    pub fn walkable(&self) -> Result<WalkMesh> {
        self.walk_mesh
            .as_deref()
            .filter(|mesh| !mesh.is_empty())
            .map_or(Ok(WalkMesh::default()), WalkMesh::parse)
    }

    pub fn same_walk_mesh(&self, other: &Self) -> bool {
        self.walk_mesh == other.walk_mesh
    }

    /// What there is to be seen.
    pub fn scene(&self) -> SceneFile {
        SceneFile {
            version: self.version,
            objects: self.objects.iter().map(|record| record.object.clone()).collect(),
            paint: self.ground.as_ref().map(GroundPaint::paint),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prop(name: &str) -> Object {
        Object {
            kind: ObjectKind::Prop,
            name: name.into(),
            number: 7,
            axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            position: [1.5, -2.0, 0.25],
            scale: [1.0; 3],
            entry: 0,
            variation: 3,
        }
    }

    fn document(version: u32, objects: Vec<Object>) -> SceneDocument {
        let objects = objects.into_iter().map(Record::new).collect();
        SceneDocument { version, objects, walk_mesh: None, ground: None }
    }

    #[test]
    fn a_new_object_is_read_as_it_was_written() {
        let bytes = document(4, vec![prop("spr_barrel"), prop("spr_table")]).write().unwrap();
        let read = SceneDocument::parse(&bytes).unwrap();
        assert_eq!(read.scene().objects, [prop("spr_barrel"), prop("spr_table")]);
        assert_eq!(read.write().unwrap(), bytes);
    }

    #[test]
    fn what_a_version_cannot_say_is_an_error_until_the_file_is_upgraded() {
        let large = Object { scale: [2.0; 3], ..prop("spr_barrel") };
        let mut old = document(2, vec![large.clone()]);
        assert!(old.write().unwrap_err().to_string().contains("version 2 have no scale"));
        old.upgrade().unwrap();
        let read = SceneDocument::parse(&old.write().unwrap()).unwrap();
        assert_eq!((read.version(), &read.scene().objects[0]), (4, &large));
        assert!(document(1, vec![prop("spr_barrel")]).write().is_err());
        assert!(document(1, vec![]).upgrade().is_err());
    }

    #[test]
    fn nothing_is_written_that_could_not_be_read() {
        for name in ["spr barrel", "spr_\u{e9}", "spr\0", &"a".repeat(5000)] {
            assert!(document(4, vec![prop(name)]).write().is_err(), "{name}");
        }
        let nowhere = Object { position: [f32::NAN, 0.0, 0.0], ..prop("spr_barrel") };
        assert!(document(4, vec![nowhere]).write().is_err());
    }

    #[test]
    fn a_new_layer_lies_in_its_order() {
        let mut ground = GroundPaint { columns: 3, rows: 2, layers: vec![] };
        let ids = [LayerId::Colors, LayerId::Ground(7), LayerId::Heights, LayerId::Ground(2)];
        for id in ids {
            assert_eq!(ground.put(ground.new_layer(id, "layer")), None);
        }
        let order: Vec<LayerId> = ground.layers().iter().map(GroundLayer::id).collect();
        assert_eq!(order, [ids[3], ids[1], ids[2], ids[0]]);
        let layer = ground.layer(ids[1]).unwrap();
        let painted = layer.with(Values::Shares([0, 0, 9, 8, 0, 0].into()));
        ground.put(painted.clone());
        let mut scene = document(4, vec![]);
        (scene.walk_mesh, scene.ground) = (Some([].into()), Some(ground));
        let read = SceneDocument::parse(&scene.write().unwrap()).unwrap().ground.unwrap();
        assert_eq!(read.layer(ids[1]).unwrap().values(), painted.values());
        assert_eq!(read.layer(LayerId::Ground(5)), None);
    }

    #[test]
    fn heights_that_no_ground_can_have_are_refused_with_their_corner() {
        // Two corners along X and Y each, of which the third has the height.
        let layer = |height: f32| {
            let mut bytes = HEIGHTS.to_le_bytes().to_vec();
            bytes.extend([0, 1, 2, 1].iter().flat_map(|word: &u32| word.to_le_bytes()));
            bytes.extend(height.to_le_bytes());
            bytes.extend(1u32.to_le_bytes());
            bytes
        };
        let read = |height| GroundLayer::read(&mut Reader(&layer(height)), 4);
        let Values::Heights(heights) = read(-MOST_RAISED).unwrap().values else { panic!() };
        assert_eq!(*heights, [0.0, 0.0, -MOST_RAISED, 0.0]);
        for height in [f32::NAN, f32::NEG_INFINITY, 3e38, 1000.5] {
            let told = read(height).unwrap_err().to_string();
            assert!(told.starts_with("corner 2 of the ground is raised by "), "{told}");
        }
    }
}
