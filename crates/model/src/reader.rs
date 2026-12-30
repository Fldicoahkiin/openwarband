//! One interface for all formats, and the list of those that are known.

use crate::{Error, Folder, Limits, Model, Result, Source, format};
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    path::Path,
};

/// Decoders of other authors do a part of the work. What they do wrong must not end the game. Whoever works on with
/// what a stranger's file holds can do it in here too.
pub fn guarded<T>(name: &str, work: impl FnOnce() -> Result<T>) -> Result<T> {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|panic| {
        let text = panic
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| panic.downcast_ref::<&str>().copied())
            .unwrap_or("unknown");
        let what = format!("{name}: the reader failed: {text}");
        Err(Error::Damaged { format: "reader", what, at: None })
    })
}

/// Reads one format. Plugins add formats by implementing this.
pub trait Reader: Send + Sync {
    /// The name of the format.
    fn name(&self) -> &str;

    /// Usual file extensions in lower case.
    fn extensions(&self) -> &[&str];

    /// Looks at the content, not at the name.
    fn recognize(&self, source: &Source) -> Certainty;

    /// The result is in the engine's axes and in metres: see [`crate::Space`]. Indices in it are
    /// checked afterwards, so a damaged file may lead to wrong ones, but not to a panic, an endless
    /// loop, or memory that [`Source::spend`] has not allowed.
    fn read(&self, source: &Source) -> Result<Model>;
}

/// How sure a reader is that a file is in its format.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Certainty {
    No,
    /// The content does not rule it out. Decides if the extension fits as well.
    Maybe,
    /// The content says so.
    Yes,
}

/// All readers that are known.
pub struct Readers(Vec<Box<dyn Reader>>);

impl Default for Readers {
    fn default() -> Self {
        Self(format::all())
    }
}

impl Readers {
    /// Adds a format. It is asked before those that were there.
    pub fn add(&mut self, reader: impl Reader + 'static) {
        self.0.insert(0, Box::new(reader));
    }

    pub fn iter(&self) -> impl Iterator<Item = &dyn Reader> {
        self.0.iter().map(|reader| reader.as_ref())
    }

    /// The reader for a file.
    pub fn choose(&self, source: &Source) -> Result<&dyn Reader> {
        let extension = source.extension();
        let mut maybe = None;
        for reader in self.iter() {
            match reader.recognize(source) {
                Certainty::Yes => return Ok(reader),
                Certainty::Maybe if reader.extensions().contains(&extension.as_str()) => {
                    maybe = maybe.or(Some(reader));
                }
                _ => {}
            }
        }
        maybe.ok_or_else(|| Error::Unknown(self.unknown(source)))
    }

    fn unknown(&self, source: &Source) -> String {
        let known = [
            (&b"BLENDER"[..], "a Blender project. Export it as GLB"),
            (
                b"\x28\xb5\x2f\xfd",
                "compressed with Zstandard, as Blender projects are. Export it as GLB",
            ),
            (b"Pmd", "a PMD model. Save it as PMX with PMXEditor"),
            (b"Vocaloid Pose Data file", "an MMD pose. Load it in MMD and save the motion as VMD"),
            (b"IDP3", "an MD3 model. Export it as GLB"),
            (b"xof ", "a DirectX model. Export it as GLB"),
            (b"FOR4", "a Maya project. Export it as FBX or GLB"),
            (b"FOR8", "a Maya project. Export it as FBX or GLB"),
            (b"//Maya ASCII", "a Maya project. Export it as FBX or GLB"),
            (
                b"\xd0\xcf\x11\xe0",
                "a 3ds Max project or another old Microsoft file. Export it as FBX or GLB",
            ),
            (b"PK\x03\x04", "a ZIP archive. Unpack it first"),
            (b"Rar!", "a RAR archive. Unpack it first"),
            (b"7z\xbc\xaf", "a 7-Zip archive. Unpack it first"),
        ];
        let name = source.name;
        if source.bytes.is_empty() {
            return format!("{name}: the file is empty");
        }
        if let Some((_, hint)) = known.iter().find(|(start, _)| source.bytes.starts_with(start)) {
            return format!("{name}: this is {hint}");
        }
        let formats: Vec<&str> = self.iter().map(|reader| reader.name()).collect();
        format!("{name}: the content is in none of the known formats: {}", formats.join(", "))
    }

    /// Reads a file and checks everything in the result.
    pub fn read(&self, source: &Source) -> Result<Model> {
        guarded(source.name, || {
            let reader = self.choose(source)?;
            reader.read(source)?.checked(reader.name(), source)
        })
    }

    /// Reads a file from a disk, with everything that it names in its folder.
    pub fn open(&self, path: impl AsRef<Path>) -> Result<Model> {
        let path = path.as_ref();
        let file = |source| Error::File { path: path.to_owned(), source };
        let limits = Limits::default();
        let bytes =
            crate::source::read_up_to(&mut std::fs::File::open(path).map_err(file)?, limits.file)
                .map_err(file)?;
        let folder = Folder(path.parent().unwrap_or(Path::new("")).to_owned());
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        self.read(&Source::new(&name, &bytes, &folder))
    }
}
