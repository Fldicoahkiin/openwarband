//! Finds plugins, and lays what they want over a module.

use crate::{
    Change, Effect, Manifest, Order, Place, Version,
    change::{Laying, Source, Told, add_empty},
    manifest::sort,
    tables::{Tables, id},
    things::{self, KINDS},
};
use openwarband_module::{File, Folder, Layer, Layers, Texts};
use openwarband_table::{MOST_BYTES, Problem, parse};
use openwarband_words::{Words, say};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
    path::{Path, PathBuf},
    sync::Arc,
};

/// Folders within one that are looked at, and files that a plugin can bring.
const MOST_PLUGINS: usize = 2000;
pub(crate) const MOST_FILES: usize = 20_000;
/// Things that a saved game may have from plugins.
const MOST_KEPT: usize = 100_000;
/// Files with changes of one plugin.
const MOST_SOURCES: usize = 200;

/// The folders of a module that a plugin can add files to, with what these end with.
pub(crate) const BRINGS: [(&str, &[&str]); 6] = [
    ("Resource", &["brf"]),
    ("Textures", &["dds"]),
    ("Sounds", &["ogg", "wav", "mp3"]),
    ("Music", &["ogg", "wav", "mp3"]),
    ("SceneObj", &["sco"]),
    ("Data", &["txt", "xml"]),
];

/// A plugin that is there.
#[derive(Clone, Debug)]
pub struct Plugin {
    pub folder: PathBuf,
    pub manifest: Manifest,
}

/// The plugins that are there, by their names.
#[derive(Clone, Debug, Default)]
pub struct Found {
    pub plugins: BTreeMap<String, Plugin>,
    /// Those that cannot be read.
    pub broken: BTreeMap<String, Problem>,
    /// Those that change nothing and whose `plugin.lua` is code. Only the game that runs them knows what they need.
    pub coded: BTreeSet<String>,
    /// Where all of them are.
    pub folders: BTreeMap<String, PathBuf>,
}

/// What came of laying plugins over a module.
#[derive(Clone, Debug)]
pub struct Laid {
    /// The module with all that lies over it.
    pub folder: Folder,
    /// The plugins that are in it, in order.
    pub order: Vec<String>,
    pub changes: Vec<Change>,
    /// What an author may want to know, with the name of the plugin.
    pub notes: Vec<(String, String)>,
    /// Plugins that are left out, and why.
    pub refused: BTreeMap<String, Problem>,
}

/// The folder of a plugin with models and textures that pictures have in place of those of the game. It changes no
/// module.
pub const REMASTER: &str = "remaster";
/// The folder for changes that are too many for one file.
const PARTS: &str = "module";
const SETTINGS: &str = "module.ini";
/// The folders with screens of the engine, and with changes to them.
const SCREENS: [&str; 2] = ["screens", "changes"];

/// Whether a folder has a plugin in it.
pub fn is_plugin(folder: &Path) -> bool {
    speaks(folder) || changes_something(folder) || whole_table(folder).is_some()
}

/// Whether a folder has something that only plugins have.
fn speaks(folder: &Path) -> bool {
    ["plugin.lua", "main.lua", "changes.lua"].iter().any(|name| folder.join(name).is_file())
        || folder.join(PARTS).is_dir()
        || folder.join("changes").is_dir()
        || has_pictures(folder)
}

/// A table of a module that lies in a folder. Those who share one mean it to be copied over that of a module.
fn whole_table(folder: &Path) -> Option<&'static str> {
    KINDS.iter().map(|kind| kind.file).find(|file| folder.join(file).is_file())
}

/// Why a folder without a word of its own cannot be used, if it has tables.
fn no_plugin(folder: &Path) -> Option<Problem> {
    let table = whole_table(folder).filter(|_| !speaks(folder))?;
    Some(if folder.join(SETTINGS).is_file() {
        let what = say!("it is a whole module and no plugin", "它是一整个剧本，不是插件");
        let hint = say!("It belongs in the folder Modules.", "要放进 Modules 文件夹。");
        Problem::new(0, what).hint(hint)
    } else {
        let what = say!(
            "it has the whole table {table}, which would undo what everyone else changes in it",
            "它带着整份 {table}，会盖掉别人在里面的全部改动"
        );
        let hint = say!(
            "Put it elsewhere and use `import`, which makes a plugin of it.",
            "把它挪到别处，用 `import` 变成插件。"
        );
        Problem::new(0, what).hint(hint)
    })
}

/// Whether a plugin has models and textures in place of those of the game.
fn has_pictures(folder: &Path) -> bool {
    std::fs::symlink_metadata(folder.join(REMASTER)).is_ok_and(|about| about.is_dir())
}

/// Whether a plugin has something to run, and not only changes, pictures and screens.
pub fn runs(folder: &Path, manifest: &Manifest) -> bool {
    let has_screens = SCREENS.iter().any(|name| folder.join(name).is_dir());
    folder.join(&manifest.main).is_file()
        || !(changes_something(folder) || has_pictures(folder) || has_screens)
}

/// Whether a plugin changes the module, and not only runs code.
pub fn changes_something(folder: &Path) -> bool {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    entries.take(MOST_FILES).any(|entry| {
        let name = entry.file_name();
        let known = BRINGS.iter().map(|(name, _)| *name);
        let known = known.chain([PARTS, "changes.lua", "languages", "map.txt"]);
        known.into_iter().any(|known| name.eq_ignore_ascii_case(known))
    })
}

/// Reads a small text file of a plugin. Links are not followed: they could lead anywhere.
fn text_of(path: &Path) -> Result<String, Words> {
    let failed = |error: std::io::Error| say!("it cannot be read: {error}", "读不了：{error}");
    let about = std::fs::symlink_metadata(path).map_err(failed)?;
    if !about.is_file() {
        return Err(say!("it is no file", "它不是文件"));
    }
    if about.len() > MOST_BYTES as u64 {
        let bytes = about.len();
        return Err(say!(
            "it has {bytes} bytes; {MOST_BYTES} are the most",
            "它有 {bytes} 字节，最多 {MOST_BYTES} 字节"
        ));
    }
    let bytes = std::fs::read(path).map_err(failed)?;
    String::from_utf8(bytes).map_err(|_| say!("it is not written in UTF-8", "它不是 UTF-8 编码"))
}

/// The plugins in these folders, by their names. If two have the same name, the one in the later folder counts.
pub fn plugins_in(folders: &[PathBuf]) -> BTreeMap<String, PathBuf> {
    let mut found = BTreeMap::new();
    for folder in folders {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten().take(MOST_FILES) {
            if is_plugin(&entry.path()) {
                found.insert(entry.file_name().to_string_lossy().into_owned(), entry.path());
            }
        }
    }
    found.into_iter().take(MOST_PLUGINS).collect()
}

/// What a plugin says about itself. Nothing if that is code and no plain data. Whoever loads plugins asks here, so
/// that all of them agree on which ones cannot be used.
pub fn manifest(id: &str, folder: &Path) -> Result<Option<Manifest>, Problem> {
    Manifest::check_id(id).map_err(|why| Problem::new(0, why).in_file(id))?;
    let path = folder.join("plugin.lua");
    if std::fs::symlink_metadata(&path).is_err() {
        return match no_plugin(folder) {
            Some(problem) => Err(problem.in_file(id)),
            None => Ok(Some(Manifest::bare(id))),
        };
    }
    let file = format!("{id}/plugin.lua");
    let text = text_of(&path).map_err(|why| Problem::new(0, why).in_file(&*file))?;
    match parse(&text) {
        Ok(table) => Manifest::read(id, &table).map(Some).map_err(|problem| problem.in_file(file)),
        // Changes are laid before anything runs.
        Err(problem) if changes_something(folder) => Err(problem.in_file(file)),
        Err(_) => Ok(None),
    }
}

impl Found {
    /// Looks into these folders.
    pub fn within(folders: &[PathBuf]) -> Self {
        let places = plugins_in(folders);
        let mut found = Self { folders: places.clone(), ..Self::default() };
        for (id, folder) in places {
            match manifest(&id, &folder) {
                Ok(Some(manifest)) => _ = found.plugins.insert(id, Plugin { folder, manifest }),
                Ok(None) => _ = found.coded.insert(id),
                Err(problem) => _ = found.broken.insert(id, problem),
            }
        }
        found
    }

    /// The names of all that are there.
    pub fn ids(&self) -> impl Iterator<Item = &String> + Clone {
        self.plugins.keys().chain(&self.coded).chain(self.broken.keys())
    }

    /// Whether a plugin runs code. It counts as if it did when that cannot be told.
    pub fn has_code(&self, id: &str) -> bool {
        self.plugins.get(id).is_none_or(|plugin| runs(&plugin.folder, &plugin.manifest))
    }

    /// A number for everything in the folders of these plugins, which is another one as soon as any file is. Nothing
    /// if that cannot be told, because a file cannot be read or there are too many.
    pub fn print_of(&self, ids: &BTreeSet<String>) -> Option<String> {
        let mut hash = Sha256::new();
        for id in ids {
            hash.update(format!("{}:{id}", id.len()));
            let top = self.folders.get(id)?;
            let (mut count, mut folders) = (0, vec![top.clone()]);
            while let Some(folder) = folders.pop() {
                let mut paths = vec![];
                for entry in std::fs::read_dir(&folder).ok()? {
                    paths.push(entry.ok()?.path());
                    count += 1;
                    if count > MOST_FILES {
                        return None;
                    }
                }
                paths.sort();
                for path in paths {
                    let name = path.strip_prefix(top).ok()?.to_string_lossy().into_owned();
                    let about = std::fs::symlink_metadata(&path).ok()?;
                    // A link is never followed, so only that it is one counts.
                    let kind = match (about.is_file(), about.is_dir()) {
                        (true, _) => 'f',
                        (_, true) => 'd',
                        _ => 'o',
                    };
                    hash.update(format!("{kind}{}:{name}", name.len()));
                    if about.is_dir() {
                        folders.push(path);
                    } else if about.is_file() {
                        let mut file = std::fs::File::open(&path).ok()?;
                        let mut room = vec![0; 1 << 16];
                        let mut size = 0u64;
                        loop {
                            let read = file.read(&mut room).ok()?;
                            if read == 0 {
                                break;
                            }
                            size += read as u64;
                            hash.update(&room[..read]);
                        }
                        hash.update(size.to_le_bytes());
                    }
                }
            }
        }
        Some(hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect())
    }

    /// Those that can be used together, in order, and why the others cannot. What is wrong with one that changes
    /// nothing and needs one of the coded ones is for the game to say.
    pub fn sorted(&self, order: &Order, module: &str) -> (Vec<String>, BTreeMap<String, Problem>) {
        let manifests =
            self.plugins.iter().map(|(id, plugin)| (id.clone(), plugin.manifest.clone())).collect();
        let place = Place { engine: engine(), module: Some(module.to_owned()) };
        let (sorted, refused) = sort(&manifests, order, &place);
        // Whoever changes nothing and needs a coded one is open as well, and so on.
        let mut open: BTreeSet<&String> = self.coded.iter().filter(|id| order.wants(id)).collect();
        let needs = |id: &String, open: &BTreeSet<&String>| {
            let needs = &self.plugins[id].manifest.requires;
            needs.iter().map(|(other, _)| other).find(|other| open.contains(other)).cloned()
        };
        loop {
            let more = refused.keys().find(|id| {
                let changes = changes_something(&self.plugins[*id].folder);
                !open.contains(id) && !changes && needs(id, &open).is_some()
            });
            let Some(id) = more else { break };
            open.insert(id);
        }
        let refused = refused.iter().filter(|(id, _)| !open.contains(id)).map(|(id, why)| {
            let why = match needs(id, &open) {
                None => Words::same(why),
                Some(other) => say!(
                    "it changes the module and needs the plugin {other}, whose plugin.lua or what that needs is code. Changes are laid before any code runs, so {other}/plugin.lua has to be plain data",
                    "它改动模组，又要插件 {other}，而 {other} 或它要的插件的 plugin.lua 是代码。改动在运行代码以前就叠好，所以 {other}/plugin.lua 要写成纯数据"
                ),
            };
            (id.clone(), Problem::new(0, why))
        });
        let broken = self.broken.iter().filter(|(id, _)| order.wants(id));
        (sorted, refused.chain(broken.map(|(id, p)| (id.clone(), p.clone()))).collect())
    }
}

/// The version of this engine.
pub fn engine() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).expect("the version of the engine")
}

/// The files with changes of a plugin, in the order of their names.
fn sources(id: &str, folder: &Path) -> Result<Vec<Source>, Problem> {
    let mut paths = vec![];
    if folder.join("changes.lua").is_file() {
        paths.push(("changes.lua".to_owned(), folder.join("changes.lua")));
    }
    let mut more = vec![];
    for entry in std::fs::read_dir(folder.join(PARTS)).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.to_ascii_lowercase().ends_with(".lua") {
            more.push((format!("{PARTS}/{name}"), entry.path()));
        }
    }
    more.sort();
    paths.extend(more);
    let count = paths.len();
    if count > MOST_SOURCES {
        let what = say!(
            "it has {count} files with changes; {MOST_SOURCES} are the most",
            "它有 {count} 个写改动的文件，最多 {MOST_SOURCES} 个"
        );
        return Err(Problem::new(0, what).in_file(id));
    }
    let read = |(name, path): (String, PathBuf)| {
        let file = format!("{id}/{name}");
        let text = text_of(&path).map_err(|why| Problem::new(0, why).in_file(&*file))?;
        let table = parse(&text).map_err(|problem| problem.in_file(&*file))?;
        Ok(Source { file, text, table })
    };
    paths.into_iter().map(read).collect()
}

/// A file that a plugin brings: its name in the folder of a module, and where it lies.
type Brought = (String, PathBuf);

/// The files that a plugin brings, and those with texts in other languages.
fn brought(id: &str, folder: &Path) -> Result<(Vec<Brought>, Vec<Texts>), Problem> {
    let (mut files, mut texts) = (vec![], vec![]);
    let wrong = |file: &str, what: Words| Problem::new(0, what).in_file(format!("{id}/{file}"));
    let plain =
        |path: &Path| std::fs::symlink_metadata(path).is_ok_and(|about| !about.is_symlink());
    let entries = |path: &Path| -> Vec<(String, PathBuf)> {
        let entries = std::fs::read_dir(path).into_iter().flatten().flatten().take(MOST_FILES + 1);
        let mut entries: Vec<_> = entries
            .map(|entry| (entry.file_name().to_string_lossy().into_owned(), entry.path()))
            .filter(|(_, path)| plain(path))
            .collect();
        entries.sort();
        entries
    };
    for (name, path) in entries(folder) {
        if name.eq_ignore_ascii_case("map.txt") && path.is_file() {
            files.push(("map.txt".to_owned(), path));
        } else if name.eq_ignore_ascii_case("languages") {
            for (language, path) in entries(&path) {
                for (name, path) in entries(&path) {
                    if name.to_ascii_lowercase().ends_with(".csv") && path.is_file() {
                        texts.push(Texts::File { language: language.clone(), path });
                    }
                }
            }
        } else if let Some((known, ends)) =
            BRINGS.iter().find(|(known, _)| known.eq_ignore_ascii_case(&name))
        {
            for (name, path) in entries(&path) {
                let end = name.rsplit_once('.').map_or("", |(_, end)| end).to_ascii_lowercase();
                if !ends.contains(&&*end) || !path.is_file() {
                    continue;
                }
                let file = format!("{known}/{name}");
                if name.contains(char::is_whitespace) {
                    let what = say!("its name has a space in it", "文件名里有空格");
                    return Err(wrong(&file, what));
                }
                files.push((file, path));
            }
        }
    }
    let count = files.len() + texts.len();
    if count > MOST_FILES {
        let what = say!(
            "it brings {count} files; {MOST_FILES} are the most",
            "它带了 {count} 个文件，最多 {MOST_FILES} 个"
        );
        return Err(Problem::new(0, what).in_file(id));
    }
    Ok((files, texts))
}

/// What one plugin has added to all others.
struct One {
    changes: Vec<Change>,
    notes: Vec<String>,
    adds: Vec<String>,
    texts: Vec<Told>,
    files: Vec<Brought>,
    more: Vec<Texts>,
}

/// The names of archives that a module loads from its own folder.
fn own_archives(tables: &mut Tables) -> Result<BTreeSet<String>, Problem> {
    let settings = tables.settings_mut("module.ini")?;
    let own = |name: &str| matches!(name, "load_mod_resource" | "load_module_resource");
    let archives = settings.iter().filter(|(name, _)| own(&name.show()));
    Ok(archives
        .filter_map(|(_, value)| value.show().split_whitespace().next().map(str::to_lowercase))
        .collect())
}

fn lay_one(
    tables: &mut Tables,
    id: &str,
    folder: &Path,
    saved: Option<&Layers>,
) -> Result<One, Problem> {
    let sources = sources(id, folder)?;
    let (files, more) = brought(id, folder)?;
    // The changes of a plugin are about the map that it brings.
    for (name, path) in files.iter().filter(|(name, _)| name == "map.txt") {
        tables.replace(name, File::There(path.clone()));
    }
    let mut laying = Laying::new(id, tables);
    laying.lay(&sources)?;
    let mut done = laying.done;
    // Parties that are made in a game get the numbers behind those of the module.
    if let Some(saved) = saved {
        let known = saved.added.get("parties.txt").map_or(&[][..], Vec::as_slice);
        let new = |name: &&String| things::kind_of(name).is_some_and(|k| k.file == "parties.txt");
        if let Some(party) = done.adds.iter().filter(new).find(|name| !known.contains(name)) {
            let what = say!(
                "it puts `{party}` on the map, and this game began without it",
                "它往大地图上加了 `{party}`，这局游戏开始时还没有"
            );
            let hint = say!("It works in a new game.", "新开一局才能用。");
            return Err(Problem::new(0, what).hint(hint).in_file(id));
        }
    }
    for (name, path) in &files {
        done.changes.push(Change {
            path: name.clone(),
            thing: name.clone(),
            plugin: id.to_owned(),
            file: format!("{id}/{name}"),
            line: 0,
            effect: Effect::Set(path.display().to_string()),
        });
    }
    let archives = files.iter().filter_map(|(name, _)| {
        let name = name.strip_prefix("Resource/")?;
        Some(name.rsplit_once('.')?.0.to_owned())
    });
    // Those of the core are loaded in any case.
    let archives: Vec<_> = archives.filter(|name| !name.starts_with("core_")).collect();
    if !archives.is_empty() {
        let known = own_archives(tables)?;
        let new = archives.iter().filter(|name| !known.contains(&name.to_lowercase()));
        let new: Vec<_> = new.collect();
        let settings = tables.settings_mut("module.ini")?;
        // The first archive that has a mesh counts.
        const LOADS: [&str; 3] = ["load_resource", "load_mod_resource", "load_module_resource"];
        for name in new.into_iter().rev() {
            settings.insert(&LOADS, "load_mod_resource", name);
        }
    }
    let crate::change::Done { changes, mut notes, adds, texts } = done;
    if folder.join(SETTINGS).is_file() {
        let what = say!(
            "its module.ini does not count; settings go into changes.lua, as `[\"module.ini\"] = {{ … }}`",
            "它的 module.ini 不起作用；设置写进 changes.lua：`[\"module.ini\"] = {{ … }}`"
        );
        notes.push(what.to_string());
    }
    Ok(One { changes, notes, adds, texts, files, more })
}

/// The texts of a plugin, those that count more first.
fn texts(one: &One) -> Vec<Texts> {
    let mut lines: BTreeMap<Option<String>, Vec<(String, String)>> = BTreeMap::new();
    for (language, name, text) in &one.texts {
        lines.entry(language.clone()).or_default().push((name.clone(), text.clone()));
    }
    let usual = lines.remove(&None);
    let lines = lines.into_iter().map(|(language, lines)| Texts::Lines { language, lines });
    let usual = usual.map(|lines| Texts::Lines { language: None, lines });
    lines.chain(one.more.clone()).chain(usual).collect()
}

/// Lays plugins over a module, in this order. Nothing is written into its folder. For a game that goes on, `saved`
/// is what its file says, and everything in it keeps its number.
///
/// A plugin with a mistake is left out as a whole, with those that need it. An error is one of the module.
pub fn lay(
    folder: &Folder,
    found: &Found,
    order: &[String],
    saved: Option<&Layers>,
) -> Result<Laid, Problem> {
    let mut tables = Tables::of(folder.clone());
    let kept: usize = saved.iter().flat_map(|saved| saved.added.values()).map(Vec::len).sum();
    if kept > MOST_KEPT {
        let what = say!("the saved game knows too many things", "存档里的东西太多");
        return Err(Problem::new(0, what));
    }
    for (file, names) in saved.iter().flat_map(|saved| &saved.added) {
        // A saved game can come from anybody, too.
        for name in names.iter().filter(|name| !name.contains(char::is_whitespace)) {
            if file == "variables.txt" {
                crate::blocks::variable(&mut tables, name)?;
            } else if let Some(kind) = KINDS.iter().find(|kind| kind.file == file && kind.numbered)
                && let Some(own) = kind.written(name)
                && tables.find(kind, &own)?.is_none()
            {
                add_empty(&mut tables, kind, &own)?;
            }
        }
    }
    let mut laid = Laid {
        folder: folder.clone(),
        order: vec![],
        changes: vec![],
        notes: vec![],
        refused: BTreeMap::new(),
    };
    let mut over: Vec<Texts> = vec![];
    let mut layers = Layers::default();
    for id in order {
        let Some(plugin) = found.plugins.get(id) else { continue };
        let needs = plugin.manifest.requires.iter().map(|(other, _)| other);
        if let Some(other) = needs.into_iter().find(|other| laid.refused.contains_key(*other)) {
            let what = say!(
                "it needs the plugin {other}, which cannot be used",
                "它要插件 {other}，但那个插件用不了"
            );
            laid.refused.insert(id.clone(), Problem::new(0, what).in_file(id));
            continue;
        }
        // All of a plugin or nothing.
        let before = tables.clone();
        match lay_one(&mut tables, id, &plugin.folder, saved) {
            Ok(mut one) => {
                // Later ones come first.
                over.splice(0..0, texts(&one));
                for (name, path) in &one.files {
                    laid.folder.put(name, File::There(path.clone()));
                }
                laid.changes.append(&mut one.changes);
                laid.notes.extend(one.notes.into_iter().map(|note| (id.clone(), note)));
                laid.order.push(id.clone());
                let version = plugin.manifest.version.as_ref().map(Version::to_string);
                layers.list.push(Layer {
                    id: id.clone(),
                    version: version.unwrap_or_default(),
                    adds: one.adds,
                });
            }
            Err(problem) => {
                tables = before;
                laid.refused.insert(id.clone(), problem);
            }
        }
    }
    layers.added = tables.added()?;
    for (file, bytes) in tables.finish()? {
        laid.folder.put(file, File::Here(bytes.into()));
    }
    laid.folder.texts = Arc::new(over);
    laid.folder.layers = Arc::new(layers);
    Ok(laid)
}

impl Tables {
    /// The names behind those of the module, by the files of their tables.
    fn added(&mut self) -> Result<BTreeMap<String, Vec<String>>, Problem> {
        let mut added = BTreeMap::new();
        for (file, first) in self.first.clone() {
            let names: Vec<String> = if file == "variables.txt" {
                let rows = self.table(file)?.rows("variables").iter().skip(first);
                rows.filter_map(|row| Some(row.text("name")?.show().into_owned())).collect()
            } else if let Some(kind) = KINDS.iter().find(|kind| kind.file == file && kind.numbered)
                && kind != crate::things::QUICK_STRINGS
            {
                let rows = self.table(file)?.rows(kind.list).iter().skip(first);
                rows.filter_map(|row| id(kind, row)).map(|id| kind.name(&id)).collect()
            } else {
                continue;
            };
            if !names.is_empty() {
                added.insert(file.to_owned(), names);
            }
        }
        Ok(added)
    }
}

/// How a saved game differs from what is there now, and what comes of it.
pub fn compare(saved: &Layers, now: &Layers) -> Vec<Words> {
    let find = |list: &Layers, id: &str| list.list.iter().find(|own| own.id == id).cloned();
    let mut told = vec![];
    for layer in &saved.list {
        let id = &layer.id;
        match find(now, id) {
            None => {
                let adds: Vec<_> = layer.adds.iter().take(20).map(String::as_str).collect();
                let more = if layer.adds.len() > 20 { ", …" } else { "" };
                let (count, adds) = (layer.adds.len(), adds.join(", "));
                told.push(match count {
                    0 => say!(
                        "`{id}` was on when the game was saved, and is not there now. What it has changed is as in the module again",
                        "存档时开着 `{id}`，现在没有。它改过的东西变回模组原来的样子"
                    ),
                    _ => say!(
                        "`{id}` was on when the game was saved, and is not there now. What it has changed is as in the module again. What it has brought keeps its number and is empty: {adds}{more}",
                        "存档时开着 `{id}`，现在没有。它改过的东西变回模组原来的样子，它带来的留着编号，内容是空的：{adds}{more}"
                    ),
                });
            }
            Some(own) if own.version != layer.version => {
                let (old, new) = (&layer.version, &own.version);
                told.push(say!(
                    "`{id}` was version {old} when the game was saved, and is {new} now",
                    "存档时 `{id}` 是 {old} 版，现在是 {new} 版"
                ));
            }
            Some(_) => {}
        }
    }
    for layer in now.list.iter().filter(|layer| find(saved, &layer.id).is_none()) {
        let id = &layer.id;
        told.push(say!(
            "`{id}` was not there when the game was saved. It counts from now on, but what it does at the beginning of a campaign has not happened",
            "存档时没有 `{id}`。从现在起它有效，但它在战役开始时做的事没有发生过"
        ));
    }
    told
}
