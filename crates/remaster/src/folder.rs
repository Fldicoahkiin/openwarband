//! What packs have, by name.

use openwarband_table::{
    Kind, Parameters, Problem, Value, Words, meant, parse, read_file, say, short,
};
use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::Arc,
};

/// Files of one kind in a pack. The game has 5,000 meshes and 3,000 textures.
const MOST_FILES: usize = 20_000;
/// Bytes of a model, and of a picture.
pub(crate) const MOST_MODEL: u64 = 256 << 20;
pub(crate) const MOST_PICTURE: u64 = 256 << 20;
/// Things that are written down about one pack.
const MOST_PROBLEMS: usize = 200;
/// Endings of pictures. The first that is there counts.
const PICTURES: [&str; 3] = ["ktx2", "webp", "png"];
const REPLACE: &str = "replace.lua";
/// What one repeat of a picture may cover.
const METRES: std::ops::RangeInclusive<f64> = 0.01..=100.0;

/// The pictures of a material that models share. Only its colour has to be there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Made {
    pub color: PathBuf,
    /// Green points up.
    pub normal: Option<PathBuf>,
    /// Red is the share of ambient light that arrives, green how rough it is, and blue whether it is metal.
    pub orm: Option<PathBuf>,
    pub emission: Option<PathBuf>,
}

/// A material of a pack that takes the place of one of the game.
#[derive(Clone, Debug, PartialEq)]
pub struct StandIn {
    pub material: String,
    /// How much one repeat of its pictures covers. Without it, they lie on things as the original ones did.
    pub metres: Option<f32>,
}

/// One pack.
#[derive(Clone, Debug, Default)]
pub struct Pack {
    /// What it is called: its folder, or the one around it.
    pub name: String,
    pub folder: PathBuf,
    /// By the names that the game has, in small letters.
    pub meshes: BTreeMap<String, PathBuf>,
    pub materials: BTreeMap<String, Made>,
    pub textures: BTreeMap<String, PathBuf>,
    /// Materials of the game, and what takes their place.
    pub replace: BTreeMap<String, StandIn>,
    /// What is wrong with it. The rest counts.
    pub problems: Vec<Problem>,
}

/// Something of a pack that takes the place of something of the game.
#[derive(Clone, Copy, Debug)]
pub struct Used<'p, T> {
    pub pack: &'p Pack,
    pub what: &'p T,
}

/// What is there under a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum There {
    Nothing,
    Folder,
    File,
    /// It could lead anywhere, even to another computer. So only the name itself is asked about, and what it leads to
    /// stays untouched.
    Link,
}

impl There {
    fn at(path: &Path) -> Self {
        match fs::symlink_metadata(path).map(|about| about.file_type()) {
            Ok(kind) if kind.is_symlink() => Self::Link,
            Ok(kind) if kind.is_dir() => Self::Folder,
            Ok(kind) if kind.is_file() => Self::File,
            _ => Self::Nothing,
        }
    }
}

fn no_link() -> Words {
    say!(
        "it is a link, and links inside a pack are not followed",
        "这是一个链接，包里面的链接不会被打开"
    )
}

/// Reads a file of a pack, unless it has more than so many bytes.
pub fn bytes(path: &Path, most: u64) -> Result<Vec<u8>, Words> {
    let shown = path.file_name().unwrap_or_default().to_string_lossy();
    read_file(path, most).map_err(|why| say!("{shown}: {why}", "{shown}：{why}", why = why.text()))
}

/// The same for the first bytes of a file that may have more.
pub(crate) fn start(path: &Path, most: u64) -> Result<Vec<u8>, Words> {
    let shown = path.file_name().unwrap_or_default().to_string_lossy();
    // Opening something else, such as a pipe, could wait for ever.
    if There::at(path) != There::File {
        return Err(say!("{shown} is no file", "{shown} 不是文件"));
    }
    let mut bytes = vec![];
    let read = fs::File::open(path).and_then(|file| file.take(most).read_to_end(&mut bytes));
    read.map_err(|error| say!("{shown}: {error}", "{shown}：{error}"))?;
    Ok(bytes)
}

impl Pack {
    /// Looks at what a folder has. It is `remaster`, or the one around that. Nothing if there is no such folder. It
    /// may itself be a link, but nothing in it.
    pub fn open(folder: &Path) -> Option<Self> {
        let inner = folder.join("remaster");
        let linked = There::at(&inner) == There::Link;
        let inside = if There::at(&inner) == There::Folder { inner } else { folder.to_owned() };
        let there = |name: &str| There::at(&inside.join(name)) != There::Nothing;
        if !linked && !["meshes", "materials", "textures", REPLACE].into_iter().any(there) {
            return None;
        }
        let around = |path: &Path| path.file_name().map(|name| name.to_string_lossy().into_owned());
        let named = if inside.ends_with("remaster") { inside.parent() } else { Some(&*inside) };
        let name = named.and_then(around).unwrap_or_else(|| "remaster".into());
        let mut pack = Self { name, folder: inside, ..Self::default() };
        if linked {
            pack.wrong("remaster", 0, no_link(), "");
            return Some(pack);
        }
        pack.meshes = pack.files("meshes", &["glb"]);
        pack.textures = pack.files("textures", &PICTURES);
        pack.materials = pack.made();
        pack.replaced();
        Some(pack)
    }

    fn wrong(&mut self, file: &str, line: u32, what: Words, hint: impl std::fmt::Display) {
        if self.problems.len() < MOST_PROBLEMS {
            self.problems.push(Problem::new(line, what).hint(hint.to_string()).in_file(file));
        }
    }

    /// What lies in one of its folders, without links.
    fn entries(&mut self, folder: &str) -> Vec<(String, PathBuf, bool)> {
        let place = self.folder.join(folder);
        match There::at(&place) {
            There::Folder => {}
            There::Nothing => return vec![],
            There::Link => {
                self.wrong(folder, 0, no_link(), "");
                return vec![];
            }
            There::File => {
                self.wrong(folder, 0, say!("it is no folder", "它不是文件夹"), "");
                return vec![];
            }
        }
        let Ok(found) = fs::read_dir(place) else { return vec![] };
        let mut out = vec![];
        for entry in found.filter_map(Result::ok) {
            if out.len() >= MOST_FILES {
                self.wrong(
                    folder,
                    0,
                    say!("there are more than {MOST_FILES} files", "文件多于 {MOST_FILES} 个"),
                    say!("The others are left out.", "多出来的不用。"),
                );
                break;
            }
            let (Ok(kind), Ok(name)) = (entry.file_type(), entry.file_name().into_string()) else {
                continue;
            };
            if kind.is_symlink() {
                self.wrong(&format!("{folder}/{name}"), 0, no_link(), "");
            } else if !name.starts_with('.') {
                out.push((name, entry.path(), kind.is_dir()));
            }
        }
        out.sort();
        out
    }

    /// Files with one of these endings by their names in small letters. An earlier ending counts more.
    fn files(&mut self, folder: &str, endings: &[&str]) -> BTreeMap<String, PathBuf> {
        let mut out: BTreeMap<String, (usize, PathBuf)> = BTreeMap::new();
        for (name, path, is_folder) in self.entries(folder) {
            let lower = name.to_ascii_lowercase();
            let parts = lower.rsplit_once('.');
            let found = parts.and_then(|(stem, ending)| {
                Some((stem, endings.iter().position(|known| *known == ending)?))
            });
            let Some((stem, rank)) = found.filter(|_| !is_folder) else {
                let endings = endings.join(", ");
                let what = say!("`{name}` is not used", "没有用到 `{name}`");
                let hint = say!("Files here end with {endings}.", "这里的文件以 {endings} 结尾。");
                self.wrong(folder, 0, what, hint);
                continue;
            };
            if out.get(stem).is_none_or(|(known, _)| rank < *known) {
                out.insert(stem.to_owned(), (rank, path));
            }
        }
        out.into_iter().map(|(name, (_, path))| (name, path)).collect()
    }

    fn made(&mut self) -> BTreeMap<String, Made> {
        let mut out = BTreeMap::new();
        for (name, path, is_folder) in self.entries("materials") {
            if !is_folder {
                continue;
            }
            let picture = |kind: &str| {
                let files = PICTURES.iter().map(|ending| path.join(format!("{kind}.{ending}")));
                files.into_iter().find(|file| There::at(file) == There::File)
            };
            let Some(color) = picture("color") else {
                let what = say!("the material has no `color`", "材质里没有 `color`");
                let hint = say!(
                    "Put color.webp, color.png or color.ktx2 into its folder.",
                    "在它的文件夹里放 color.webp、color.png 或 color.ktx2。"
                );
                self.wrong(&format!("materials/{name}"), 0, what, hint);
                continue;
            };
            let [normal, orm, emission] = ["normal", "orm", "emission"].map(picture);
            out.insert(name.to_ascii_lowercase(), Made { color, normal, orm, emission });
        }
        out
    }

    /// Reads `replace.lua`.
    fn replaced(&mut self) {
        let path = self.folder.join(REPLACE);
        if There::at(&path) == There::Nothing {
            return;
        }
        let text = bytes(&path, openwarband_table::MOST_BYTES as u64).and_then(|bytes| {
            let wrong = |_| say!("the file is not UTF-8", "文件不是 UTF-8 编码");
            String::from_utf8(bytes).map_err(wrong)
        });
        let table = text.map_err(|what| Problem::new(0, what)).and_then(|text| parse(&text));
        let table = match table {
            Ok(table) => table,
            Err(problem) => return self.problems.push(problem.in_file(REPLACE)),
        };
        for (old, value) in table.named {
            let stand = match self.stand_in(&old, &value) {
                Ok(stand) => stand,
                Err(problem) => {
                    if self.problems.len() < MOST_PROBLEMS {
                        self.problems.push(problem.in_file(REPLACE));
                    }
                    continue;
                }
            };
            self.replace.insert(old.to_ascii_lowercase(), stand);
        }
    }

    /// What one line of `replace.lua` says: the name of a material, or a table with that and more.
    fn stand_in(&self, old: &str, value: &Value) -> Result<StandIn, Problem> {
        let old = short(old);
        let name = |value: Option<&Value>| match value.map(|value| &value.kind) {
            Some(Kind::Text(name)) => Some(name.clone()),
            _ => None,
        };
        let (new, metres) = match &value.kind {
            Kind::Table(table) => {
                let known = ["material", "metres"];
                let other = table.named.iter().find(|(key, _)| !known.contains(&&**key));
                if let Some((key, own)) = other {
                    let hint = meant(key, known);
                    let key = short(key);
                    let what = say!("`{old}` has no field `{key}`", "`{old}` 没有 `{key}` 这一项");
                    return Err(Problem::new(own.line, what).hint(hint));
                }
                let metres = match table.get("metres").map(|own| (&own.kind, own.line)) {
                    None => None,
                    Some((Kind::Number(metres), _)) if METRES.contains(metres) => {
                        Some(*metres as f32)
                    }
                    Some((_, line)) => {
                        let (least, most) = (METRES.start(), METRES.end());
                        let what = say!(
                            "`metres` of `{old}` has to be a number from {least} to {most}",
                            "`{old}` 的 `metres` 要是 {least} 到 {most} 之间的数"
                        );
                        return Err(Problem::new(line, what));
                    }
                };
                (name(table.get("material")), metres)
            }
            _ => (name(Some(value)), None),
        };
        let Some(new) = new else {
            let what = say!(
                "`{old}` needs the name of a material in quotation marks",
                "`{old}` 后面要写引号里的材质名"
            );
            return Err(Problem::new(value.line, what));
        };
        let new = new.strip_prefix("materials/").unwrap_or(&new).to_ascii_lowercase();
        if self.materials.contains_key(&new) {
            return Ok(StandIn { material: new, metres });
        }
        let hint = meant(&new, self.materials.keys().map(String::as_str));
        let new = short(&new);
        let what = say!("the pack has no material `{new}`", "这个包里没有材质 `{new}`");
        Err(Problem::new(value.line, what).hint(hint))
    }
}

/// Packs in their order. If two of them have something for the same name, that of the later one counts.
#[derive(Clone, Debug, Default)]
pub struct Packs {
    list: Vec<Arc<Pack>>,
    /// The longest side of a texture, and bytes of all textures together, on the graphics card.
    pub side: u32,
    pub room: u64,
}

impl Packs {
    pub fn new(list: Vec<Arc<Pack>>) -> Self {
        Self { list, side: 2048, room: 1 << 30 }
    }

    /// The same packs as the parameters want them.
    pub fn chosen(mut self, parameters: &Parameters) -> Self {
        if parameters.value("remaster.on") == 0.0 {
            self.list.clear();
        }
        self.side = parameters.value("remaster.texture_size") as u32;
        self.room = (parameters.value("remaster.memory") as u64) << 20;
        self
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Arc<Pack>> {
        self.list.iter()
    }

    fn last<T>(&self, get: impl Fn(&Pack) -> Option<&T>) -> Option<Used<'_, T>> {
        self.list.iter().rev().find_map(|pack| Some(Used { pack, what: get(pack)? }))
    }

    /// The model that takes the place of a mesh.
    pub fn mesh(&self, name: &str) -> Option<Used<'_, PathBuf>> {
        let name = name.to_ascii_lowercase();
        self.last(|pack| pack.meshes.get(&name))
    }

    /// A material that a model names, which may write `materials/` before it. The packs behind its own help out.
    pub fn material(&self, name: &str) -> Option<Used<'_, Made>> {
        let name = name.to_ascii_lowercase();
        let name = name.strip_prefix("materials/").unwrap_or(&name);
        self.last(|pack| pack.materials.get(name))
    }

    /// The material that takes the place of one of the game.
    pub fn instead(&self, name: &str) -> Option<Used<'_, StandIn>> {
        let name = name.to_ascii_lowercase();
        self.last(|pack| pack.replace.get(&name))
    }

    /// The picture that takes the place of a texture.
    pub fn texture(&self, name: &str) -> Option<Used<'_, PathBuf>> {
        let name = name.to_ascii_lowercase();
        let name = name.strip_suffix(".dds").unwrap_or(&name);
        self.last(|pack| pack.textures.get(name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Scratch(PathBuf);

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    impl Scratch {
        fn new(name: &str, files: &[(&str, &str)]) -> Self {
            let id = std::process::id();
            let folder = std::env::temp_dir().join(format!("openwarband-remaster-{id}-{name}"));
            for (file, text) in files {
                let path = folder.join(file);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, text).unwrap();
            }
            Self(folder)
        }
    }

    #[test]
    fn the_later_pack_counts_and_materials_are_found_in_any() {
        let one = Scratch::new(
            "one",
            &[
                ("remaster/meshes/Barrel.glb", ""),
                ("remaster/meshes/table.glb", ""),
                ("remaster/materials/old_planks/color.webp", ""),
                ("remaster/materials/old_planks/orm.png", ""),
                ("remaster/replace.lua", "return { [\"Planks_1\"] = \"old_planks\" }"),
            ],
        );
        let other = Scratch::new(
            "other",
            &[
                ("meshes/barrel.glb", ""),
                ("textures/stone.webp", ""),
                ("textures/stone.ktx2", ""),
                ("materials/iron/color.png", ""),
            ],
        );
        let packs = [&one, &other].map(|folder| Arc::new(Pack::open(&folder.0).unwrap()));
        assert!(packs.iter().all(|pack| pack.problems.is_empty()), "{packs:?}");
        let packs = Packs::new(packs.to_vec());
        let from = |used: Option<Used<PathBuf>>| {
            used.map(|used| used.what.strip_prefix(std::env::temp_dir()).unwrap().to_owned())
        };
        assert!(from(packs.mesh("BARREL")).unwrap().ends_with("meshes/barrel.glb"));
        assert!(packs.mesh("barrel").unwrap().pack.name.ends_with("other"));
        assert!(packs.mesh("table").unwrap().pack.name.ends_with("one"));
        assert!(packs.mesh("chair").is_none());
        assert!(packs.material("materials/old_planks").unwrap().what.orm.is_some());
        assert_eq!(packs.instead("planks_1").unwrap().what.material, "old_planks");
        assert!(from(packs.texture("stone.dds")).unwrap().ends_with("stone.ktx2"));
        assert!(Pack::open(&std::env::temp_dir().join("openwarband-nothing-here")).is_none());
    }

    #[test]
    fn mistakes_say_where_they_are_and_the_rest_counts() {
        let folder = Scratch::new(
            "wrong",
            &[
                ("meshes/barrel.blend", ""),
                ("materials/iron/colour.webp", ""),
                ("materials/planks/color.webp", ""),
                (
                    "replace.lua",
                    "return {\n  [\"a\"] = \"planks\",\n  [\"b\"] = \"plank\",\n  [\"c\"] = 3,\n}",
                ),
            ],
        );
        let pack = Pack::open(&folder.0).unwrap();
        let said: Vec<_> = pack.problems.iter().map(ToString::to_string).collect();
        assert_eq!(said.len(), 4, "{said:?}");
        assert!(said[0].contains("barrel.blend") && said[1].contains("materials/iron"));
        assert!(said[2].starts_with("replace.lua:3") && said[2].contains("`planks`"), "{said:?}");
        assert!(said[3].starts_with("replace.lua:4"));
        assert_eq!(pack.replace.len(), 1);
        assert_eq!(pack.materials.len(), 1);
    }

    #[test]
    fn a_material_can_say_how_much_its_pictures_cover() {
        let text = "return {\n\
            [\"a\"] = { material = \"materials/wood\", metres = 2.5 },\n\
            [\"b\"] = { material = \"wood\" },\n\
            [\"c\"] = { material = \"wood\", metres = 0 },\n\
            [\"d\"] = { material = \"wood\", meters = 2 },\n\
            [\"e\"] = { metres = 2 },\n}";
        let folder =
            Scratch::new("metres", &[("materials/wood/color.png", ""), ("replace.lua", text)]);
        let pack = Pack::open(&folder.0).unwrap();
        let stand = |metres| StandIn { material: "wood".into(), metres };
        assert_eq!(pack.replace["a"], stand(Some(2.5)));
        assert_eq!(pack.replace["b"], stand(None));
        assert_eq!(pack.replace.len(), 2);
        let said: Vec<_> = pack.problems.iter().map(ToString::to_string).collect();
        assert_eq!(said.len(), 3, "{said:?}");
        assert!(said[0].starts_with("replace.lua:4") && said[0].contains("0.01"), "{said:?}");
        assert!(said[1].starts_with("replace.lua:5") && said[1].contains("`metres`"), "{said:?}");
        assert!(said[2].starts_with("replace.lua:6"), "{said:?}");
    }

    #[cfg(unix)]
    #[test]
    fn only_the_pack_itself_may_be_a_link() {
        use std::os::unix::fs::symlink;
        let outside =
            Scratch::new("outside", &[("meshes/barrel.glb", ""), ("replace.lua", "return {}")]);
        let link = Scratch(outside.0.with_extension("link"));
        symlink(&outside.0, &link.0).unwrap();
        assert_eq!(Pack::open(&link.0).unwrap().meshes.len(), 1);
        fs::remove_file(&link.0).unwrap();

        // Each of these leads out of the pack.
        for name in ["remaster", "meshes", "textures", "materials", "replace.lua", "meshes/a.glb"] {
            let pack = Scratch::new("links", &[("meshes/table.glb", "")]);
            let place = pack.0.join(name);
            if name == "meshes" {
                fs::remove_dir_all(&place).unwrap();
            }
            let target = if name.contains('.') { "replace.lua" } else { "meshes" };
            symlink(outside.0.join(target), place).unwrap();
            let opened = Pack::open(&pack.0).unwrap();
            let said: Vec<_> = opened.problems.iter().map(ToString::to_string).collect();
            assert!(said.len() == 1 && said[0].starts_with(name), "{name}: {said:?}");
            assert!(!opened.meshes.contains_key("barrel") && !opened.meshes.contains_key("a"));
            assert!(opened.textures.is_empty() && opened.materials.is_empty());
        }
        assert!(bytes(&outside.0, 10).is_err());
    }
}
