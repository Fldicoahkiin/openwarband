//! Writes a module with all that lies over it as one of its own.

use crate::{Found, Laid};
use openwarband_module::{File, Texts};
use openwarband_table::Problem;
use openwarband_words::say;
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    fs, io,
    path::{Path, PathBuf},
};

/// The file in a folder of `languages` that has the texts of a kind, by what their names begin with. The game
/// reads no others.
const FILES: [(&str, &str); 14] = [
    ("itm_", "item_kinds.csv"),
    ("trp_", "troops.csv"),
    ("fac_", "factions.csv"),
    ("skl_", "skills.csv"),
    ("qst_", "quests.csv"),
    ("qstr_", "quick_strings.csv"),
    ("str_", "game_strings.csv"),
    ("menu_", "game_menus.csv"),
    ("mno_", "game_menus.csv"),
    ("dlga_", "dialogs.csv"),
    ("ip_", "info_pages.csv"),
    ("pt_", "party_templates.csv"),
    ("p_", "parties.csv"),
    ("skinkey_", "skins.csv"),
];

fn failed(path: &Path, error: &io::Error) -> Problem {
    let what = say!("it cannot be written: {error}", "写不了：{error}");
    Problem::new(0, what).in_file(path.display().to_string()).hint(say!(
        "Look at the space on the disk, and whether the folder can be written.",
        "看看磁盘还有没有空间，这个文件夹能不能写。"
    ))
}

/// Copies the content of a file and not its rights. A game from a store may have files that nobody can change.
fn copy(from: &Path, to: &Path) -> Result<(), Problem> {
    let done = (|| {
        if let Some(folder) = to.parent() {
            fs::create_dir_all(folder)?;
        }
        io::copy(&mut fs::File::open(from)?, &mut fs::File::create(to)?)
    })();
    done.map(drop).map_err(|error| failed(to, &error))
}

/// All files in a folder and the folders in it, by their paths from there.
fn files(folder: &Path) -> Result<Vec<PathBuf>, Problem> {
    let (mut files, mut open) = (vec![], vec![PathBuf::new()]);
    while let Some(inner) = open.pop() {
        let there = folder.join(&inner);
        for entry in fs::read_dir(&there).map_err(|error| failed(&there, &error))? {
            let entry = entry.map_err(|error| failed(&there, &error))?;
            let path = inner.join(entry.file_name());
            // Some have linked their textures from elsewhere. An export has the files themselves.
            let about = fs::metadata(folder.join(&path));
            let about = about.map_err(|error| failed(&folder.join(&path), &error))?;
            if about.is_dir() { open.push(path) } else { files.push(path) }
        }
    }
    files.sort();
    Ok(files)
}

fn key(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/").to_lowercase()
}

/// The languages that a module has a folder for, as they are written there.
fn languages(module: &Path) -> Vec<String> {
    let entries = fs::read_dir(module.join("languages")).into_iter().flatten().flatten();
    let folders = entries.filter(|entry| entry.path().is_dir());
    folders.map(|entry| entry.file_name().to_string_lossy().into_owned()).collect()
}

/// Puts texts into the `.csv` files of one language. A text for all languages only replaces one that is there.
fn translate(folder: &Path, texts: &[(bool, &str, &str)]) -> Result<(), Problem> {
    let mut by_file: BTreeMap<&str, Vec<&(bool, &str, &str)>> = BTreeMap::new();
    for text in texts {
        if let Some((_, file)) = FILES.iter().find(|(start, _)| text.1.starts_with(start)) {
            by_file.entry(file).or_default().push(text);
        }
    }
    for (file, texts) in by_file {
        let path = folder.join(file);
        let old = fs::read(&path).unwrap_or_default();
        let mut wanted: BTreeMap<&[u8], &(bool, &str, &str)> =
            texts.iter().map(|text| (text.1.as_bytes(), *text)).collect();
        let mut new = Vec::with_capacity(old.len());
        for line in old.split_inclusive(|b| *b == b'\n') {
            let start = line.strip_prefix(b"\xef\xbb\xbf").unwrap_or(line);
            let name = start.split(|b| *b == b'|').next().unwrap_or_default();
            let Some((_, name, text)) = wanted.remove(name) else {
                new.extend_from_slice(line);
                continue;
            };
            new.extend_from_slice(&line[..line.len() - start.len()]);
            new.extend_from_slice(format!("{name}|{text}\r\n").as_bytes());
        }
        let more: Vec<_> = wanted.values().filter(|text| text.0).collect();
        if !more.is_empty() && !new.is_empty() && !new.ends_with(b"\n") {
            new.extend_from_slice(b"\r\n");
        }
        for (_, name, text) in more {
            new.extend_from_slice(format!("{name}|{text}\r\n").as_bytes());
        }
        if new != old {
            if let Some(folder) = path.parent() {
                fs::create_dir_all(folder).map_err(|error| failed(folder, &error))?;
            }
            fs::write(&path, new).map_err(|error| failed(&path, &error))?;
        }
    }
    Ok(())
}

/// The texts that lie over the module in one language, the ones that count: whether each is for this language
/// alone, its name, and what it says.
fn over<'a>(
    texts: &'a [Texts],
    language: &str,
    read: &'a BTreeMap<PathBuf, String>,
) -> Vec<(bool, &'a str, &'a str)> {
    let (mut found, mut known) = (vec![], HashSet::new());
    let mut add = |own: bool, name: &'a str, text: &'a str| {
        if known.insert(name) {
            found.push((own, name, text));
        }
    };
    for source in texts {
        match source {
            Texts::Lines { language: own, lines }
                if own.as_ref().is_none_or(|own| own.eq_ignore_ascii_case(language)) =>
            {
                lines.iter().for_each(|(name, text)| add(own.is_some(), name, text));
            }
            Texts::File { language: own, path } if own.eq_ignore_ascii_case(language) => {
                let lines = read.get(path).map_or("", String::as_str).lines();
                let lines = lines.filter_map(|line| line.split_once('|'));
                lines.for_each(|(name, text)| add(true, name, text));
            }
            _ => {}
        }
    }
    found
}

/// Writes the module into the folder of the game under another name.
pub fn export(
    game: &Path,
    laid: &Laid,
    found: &Found,
    name: &str,
) -> Result<Map<String, Value>, Problem> {
    let (from, modules) = (laid.folder.path(), game.join("Modules"));
    let to = modules.join(name);
    if to.exists() {
        let folder = to.display();
        let what = say!("{folder} is there already", "{folder} 已经有了");
        return Err(Problem::new(0, what).hint(say!(
            "Take another name. Nothing is written over.",
            "换个名称，不会覆盖已有的。"
        )));
    }
    let part = modules.join(format!("{name}.part"));
    // Only a folder that was made here is taken away again.
    fs::create_dir(&part).map_err(|error| failed(&part, &error))?;
    let done = fill(from, laid, &part)
        .and_then(|count| fs::rename(&part, &to).map(|()| count).map_err(|e| failed(&to, &e)));
    let count = match done {
        Ok(count) => count,
        Err(problem) => {
            let _ = fs::remove_dir_all(&part);
            return Err(problem);
        }
    };
    let scripts: Vec<_> = (laid.order.iter())
        .filter(|id| {
            let plugin = found.plugins.get(*id);
            plugin.is_some_and(|plugin| plugin.folder.join(&plugin.manifest.main).is_file())
        })
        .collect();
    let mut answer = Map::new();
    answer.insert("folder".into(), json!(to));
    answer.insert("files".into(), count.into());
    answer.insert("plugins".into(), json!(laid.order));
    if !scripts.is_empty() {
        let scripts = scripts.iter().map(|id| id.as_str()).collect::<Vec<_>>().join(", ");
        let what = say!(
            "the Lua scripts of these plugins are not in it: {scripts}",
            "这些插件的 Lua 脚本没有写进去：{scripts}"
        );
        answer.insert("without".into(), what.to_string().into());
    }
    Ok(answer)
}

fn fill(from: &Path, laid: &Laid, to: &Path) -> Result<usize, Problem> {
    let over_it: BTreeSet<&str> = laid.folder.over().map(|(name, _)| name).collect();
    let mut count = 0;
    let mut names: BTreeMap<String, PathBuf> = BTreeMap::new();
    for file in files(from)? {
        let own = key(&file);
        if !over_it.contains(&*own) {
            copy(&from.join(&file), &to.join(&file))?;
            count += 1;
        }
        names.insert(own, file);
    }
    for (name, file) in laid.folder.over() {
        // Under the name that it had, or else as the plugin has it.
        let path = names.get(name).cloned().unwrap_or_else(|| {
            let is_it = |change: &&crate::Change| key(Path::new(&change.path)) == name;
            let own = laid.changes.iter().find(is_it).map(|change| change.path.clone());
            PathBuf::from(own.unwrap_or_else(|| name.to_owned()))
        });
        let path = to.join(path);
        match file {
            File::There(from) => copy(from, &path)?,
            File::Here(bytes) => {
                if let Some(folder) = path.parent() {
                    fs::create_dir_all(folder).map_err(|error| failed(folder, &error))?;
                }
                fs::write(&path, bytes).map_err(|error| failed(&path, &error))?;
            }
        }
        count += 1;
    }
    let texts = &*laid.folder.texts;
    let mut read = BTreeMap::new();
    let mut spoken: Vec<String> = languages(to);
    for source in texts {
        let own = match source {
            Texts::Lines { language, .. } => language.clone(),
            Texts::File { language, path } => {
                let bytes = fs::read(path).map_err(|error| failed(path, &error))?;
                let text = String::from_utf8_lossy(&bytes);
                read.insert(path.clone(), text.trim_start_matches('\u{feff}').to_owned());
                Some(language.clone())
            }
        };
        if let Some(own) = own
            && !spoken.iter().any(|known| known.eq_ignore_ascii_case(&own))
        {
            spoken.push(own);
        }
    }
    for language in spoken {
        let folder = to.join("languages").join(&language);
        translate(&folder, &over(texts, &language, &read))?;
    }
    Ok(count)
}
