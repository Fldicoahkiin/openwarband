//! The last time that the game got going with a setup, so that the player learns what is different since, and can go
//! back to it.

use crate::{Order, lay::MOST_FILES, setup::write};
use openwarband_table::Problem;
use openwarband_words::{Words, say};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

/// The most that is read of what was written down.
const MOST_BYTES: u64 = 16 << 20;
/// Files that are named in one sentence.
const MOST_NAMED: usize = 5;

/// What the game got going with.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Went {
    /// All plugins, as `plugins.txt` has them.
    order: String,
    /// What the files of each plugin were like that was on.
    plugins: BTreeMap<String, String>,
    /// What each of the files was like that tell what is in the module.
    module: BTreeMap<String, String>,
}

/// What is different from then.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Since {
    pub plugins: Vec<Words>,
    pub module: Vec<Words>,
}

fn hex(hash: Sha256) -> String {
    hash.finalize().iter().take(16).map(|byte| format!("{byte:02x}")).collect()
}

/// What a file says, in short.
fn content(path: &Path) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let (mut hash, mut room) = (Sha256::new(), vec![0; 1 << 16]);
    loop {
        match file.read(&mut room).ok()? {
            0 => return Some(hex(hash)),
            read => hash.update(&room[..read]),
        }
    }
}

/// Names, sizes and times of all files of a plugin. Models and textures are too large to be read at every start.
fn stamp(top: &Path) -> Option<String> {
    let (mut about, mut folders) = (BTreeSet::new(), vec![top.to_owned()]);
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).ok()? {
            let path = entry.ok()?.path();
            // A link is never followed.
            let meta = std::fs::symlink_metadata(&path).ok()?;
            if meta.is_dir() {
                folders.push(path);
            } else {
                let when = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_millis();
                let name = path.strip_prefix(top).ok()?.to_string_lossy().into_owned();
                about.insert((name, meta.len(), when));
            }
            if about.len() + folders.len() > MOST_FILES {
                return None;
            }
        }
    }
    let mut hash = Sha256::new();
    for (name, size, when) in about {
        hash.update(format!("{}:{name}{size}:{when};", name.len()));
    }
    Some(hex(hash))
}

/// The files of a module that are only text lie right in its folder.
fn texts(module: &Path) -> BTreeMap<String, String> {
    let entries = std::fs::read_dir(module).into_iter().flatten().flatten().take(MOST_FILES);
    let print = |entry: std::fs::DirEntry| {
        let path = entry.path();
        let end = path.extension()?.to_ascii_lowercase();
        let counts = (end == "txt" || end == "ini") && path.is_file();
        counts.then(|| Some((entry.file_name().to_str()?.to_owned(), content(&path)?)))?
    };
    entries.filter_map(print).collect()
}

fn names(names: &[&String]) -> String {
    let some: Vec<&str> = names.iter().take(MOST_NAMED).map(|name| name.as_str()).collect();
    let more = if names.len() > MOST_NAMED { ", …" } else { "" };
    some.join(", ") + more
}

impl Went {
    /// How everything is now.
    pub fn now(order: &Order, folders: &BTreeMap<String, PathBuf>, module: &Path) -> Self {
        let on = order.listed.iter().filter(|(_, on)| *on);
        let plugins =
            on.filter_map(|(id, _)| Some((id.clone(), stamp(folders.get(id)?)?))).collect();
        Self { order: order.text(), plugins, module: texts(module) }
    }

    pub fn read(path: &Path) -> Option<Self> {
        let size = std::fs::metadata(path).ok()?.len();
        let text = (size <= MOST_BYTES).then(|| std::fs::read(path).ok())??;
        serde_json::from_slice(&text).ok()
    }

    pub fn write(&self, path: &Path) -> Result<(), Problem> {
        write(path, &serde_json::to_vec_pretty(self).expect("only texts"))
    }

    /// The order that it had, with all plugins off that have come since.
    pub fn order(&self, now: &Order) -> Order {
        let mut order = Order::parse(&self.order);
        let known: BTreeSet<String> = order.listed.iter().map(|(id, _)| id.clone()).collect();
        let new = now.listed.iter().filter(|(id, _)| !known.contains(id));
        order.listed.extend(new.map(|(id, _)| (id.clone(), false)));
        order
    }

    /// What is different in `now`.
    pub fn since(&self, now: &Self) -> Since {
        let [was, is] = [&self.order, &now.order].map(|text| Order::parse(text));
        let on = |order: &Order| -> Vec<String> {
            let on = order.listed.iter().filter(|(_, on)| *on);
            on.map(|(id, _)| id.clone()).collect()
        };
        let [before, after] = [&was, &is].map(on);
        let there = |id: &String| is.listed.iter().any(|(own, _)| own == id);
        let mut plugins = vec![];
        for id in after.iter().filter(|id| !before.contains(id)) {
            plugins.push(say!("`{id}` is on, and was not", "多开了 `{id}`"));
        }
        for id in before.iter().filter(|id| !after.contains(id)) {
            plugins.push(match there(id) {
                true => say!("`{id}` is off, and was on", "关掉了 `{id}`"),
                false => say!("`{id}` is not there any more", "`{id}` 不见了"),
            });
        }
        let common = |one: &[String], other: &[String]| -> Vec<String> {
            one.iter().filter(|id| other.contains(id)).cloned().collect()
        };
        if common(&before, &after) != common(&after, &before) {
            plugins.push(say!("the plugins are in another order", "插件的次序变了"));
        }
        for (id, print) in &self.plugins {
            if now.plugins.get(id).is_some_and(|own| own != print) {
                plugins.push(say!("the files of `{id}` are not the same", "`{id}` 的文件换过了"));
            }
        }
        let all: BTreeSet<&String> = self.module.keys().chain(now.module.keys()).collect();
        let other: Vec<&String> = all
            .into_iter()
            .filter(|name| self.module.get(*name) != now.module.get(*name))
            .collect();
        let mut module = vec![];
        if !other.is_empty() {
            let files = names(&other);
            module.push(say!("the module is not the same: {files}", "剧本的文件变了：{files}"));
        }
        Since { plugins, module }
    }
}
