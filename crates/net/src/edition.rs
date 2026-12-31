//! What somebody plays: the module, and the plugins that lie over it. Everybody on a server needs the same, because
//! messages name things by their numbers.

use crate::wire::{Wire, parts};
use openwarband_module::{Folder, Layer};
use openwarband_words::{Words, say};
use ring::digest::{Context, SHA256, digest};
use std::io;

/// The tables whose lines are named by numbers in messages, or decide what happens. Whoever has other sounds or
/// other clouds plays along all the same.
const COUNT: [&str; 14] = [
    "actions.txt",
    "factions.txt",
    "item_kinds1.txt",
    "mission_templates.txt",
    "party_templates.txt",
    "presentations.txt",
    "quick_strings.txt",
    "scene_props.txt",
    "scenes.txt",
    "scripts.txt",
    "simple_triggers.txt",
    "strings.txt",
    "triggers.txt",
    "troops.txt",
];

/// A sum of tables.
pub type Sum = [u8; 32];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Edition {
    /// The name of the module.
    pub module: String,
    /// The beginning of the sum of each of its tables without plugins, and one sum of all of them with plugins.
    bare: [u64; COUNT.len()],
    whole: Sum,
    /// The plugins that change it, in their order, each with its version.
    plugins: Vec<(String, String)>,
}

parts! {
    Edition { module, bare, whole, plugins }
}

/// The sums of all tables, and one of everything. They are the same whether lines end as on Windows or as elsewhere.
fn sums_of(folder: &Folder) -> io::Result<([u64; COUNT.len()], Sum)> {
    let (mut all, mut each) = (Context::new(&SHA256), [0; COUNT.len()]);
    for (name, own) in COUNT.iter().zip(&mut each) {
        let bytes = match folder.read(name) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => vec![],
            Err(error) => return Err(io::Error::new(error.kind(), format!("{name}: {error}"))),
        };
        let bytes: Vec<u8> = bytes.into_iter().filter(|byte| *byte != b'\r').collect();
        let sum = digest(&SHA256, &bytes);
        *own = sum.as_ref().iter().take(8).fold(0, |all, byte| all << 8 | u64::from(*byte));
        all.update(sum.as_ref());
    }
    let mut sum = Sum::default();
    sum.copy_from_slice(all.finish().as_ref());
    Ok((each, sum))
}

/// Names in one sentence at most.
const MOST_NAMED: usize = 12;

/// The longest name that is repeated to somebody.
const LONGEST: usize = 60;

fn listed(names: &[String]) -> [String; 2] {
    let short = |name: &String| -> String {
        name.chars().filter(|letter| !letter.is_control()).take(LONGEST).collect()
    };
    let all: Vec<_> = names.iter().take(MOST_NAMED).map(short).collect();
    let more = names.len().saturating_sub(MOST_NAMED);
    let more = |en: bool| match (more, en) {
        (0, _) => String::new(),
        (more, true) => format!(" and {more} more"),
        (more, false) => format!(" 等 {more} 个"),
    };
    [all.join(", ") + &more(true), all.join("、") + &more(false)]
}

impl Edition {
    /// Reads what the engine reads: the module with everything that lies over it.
    pub fn of(folder: &Folder) -> io::Result<Self> {
        let (own, whole) = sums_of(folder)?;
        let list = &folder.layers.list;
        let plugin = |layer: &Layer| (layer.id.clone(), layer.version.clone());
        Ok(Self {
            module: folder.name(),
            bare: match list.is_empty() {
                true => own,
                false => sums_of(&Folder::new(folder.path()))?.0,
            },
            whole,
            plugins: list.iter().map(plugin).collect(),
        })
    }

    /// Whether somebody with this one can play with somebody who has the other one.
    pub fn fits(&self, other: &Self) -> bool {
        self.whole == other.whole
    }

    /// The sum of everything, for those who only look around.
    pub fn sum(&self) -> Sum {
        self.whole
    }

    /// What a guest has to change to play on a server with this one. Nothing if they fit.
    pub fn asks_of(&self, guest: &Self) -> Option<Words> {
        if self.fits(guest) {
            return None;
        }
        if self.bare != guest.bare {
            let module = listed(std::slice::from_ref(&self.module))[0].clone();
            let pairs = COUNT.iter().zip(self.bare.iter().zip(&guest.bare));
            let other = pairs.filter(|(_, (own, theirs))| own != theirs);
            let other: Vec<_> = other.map(|(name, _)| (*name).to_owned()).collect();
            let [en, zh] = listed(&other);
            return Some(say!(
                "you do not have the same `{module}` as the server, it may be another version; other files: {en}",
                "你的 `{module}` 和服务器上的不一样，可能版本不同；不同的文件：{zh}"
            ));
        }
        let version = |all: &[(String, String)], id: &str| {
            all.iter().find(|(own, _)| own == id).map(|(_, version)| version.clone())
        };
        let lacking = |of: &Self, others: &Self| -> Vec<String> {
            let ids = of.plugins.iter().filter(|(id, _)| version(&others.plugins, id).is_none());
            ids.map(|(id, version)| format!("{id} {version}").trim_end().to_owned()).collect()
        };
        let (lacks, extra) = (lacking(self, guest), lacking(guest, self));
        let other: Vec<String> = (self.plugins.iter())
            .filter_map(|(id, own)| {
                let theirs = version(&guest.plugins, id).filter(|theirs| theirs != own)?;
                Some(format!("{id} ({theirs} → {own})"))
            })
            .collect();
        let mut told = vec![];
        if !lacks.is_empty() {
            let [en, zh] = listed(&lacks);
            told.push(say!("you need the plugins {en}", "你还需要这些插件：{zh}"));
        }
        if !extra.is_empty() {
            let [en, zh] = listed(&extra);
            told.push(say!(
                "the server does not have your plugins {en}",
                "服务器没有你的这些插件：{zh}"
            ));
        }
        if !other.is_empty() {
            let [en, zh] = listed(&other);
            told.push(say!("you have other versions of {en}", "这些插件的版本不同：{zh}"));
        }
        if told.is_empty() {
            // Those that lie last win, so the order counts. If that is the same, somebody has changed a file.
            let order = |of: &Self| of.plugins.iter().map(|(id, _)| id.clone()).collect::<Vec<_>>();
            let [en, zh] = listed(&order(self));
            told.push(match order(self) == order(guest) {
                true => say!(
                    "one of the plugins {en} is not the same as on the server, although its version is",
                    "这些插件里有和服务器内容不同的，虽然版本号一样：{zh}"
                ),
                false => say!("the server has the plugins in the order {en}", "服务器的插件顺序是：{zh}"),
            });
        }
        let (en, zh): (Vec<_>, Vec<_>) = told.into_iter().map(|own| (own.en, own.zh)).unzip();
        Some(Words { en: en.join("; "), zh: zh.join("；") })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openwarband_module::{File, Layers};
    use std::fs;

    #[test]
    fn a_guest_hears_what_he_has_to_change() {
        let path = std::env::temp_dir().join(format!("openwarband-edition-{}", std::process::id()));
        _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("scripts.txt"), "a\nb\n").unwrap();
        // What lies over the module is the names of the plugins here, so that each order gives another table.
        let with = |plugins: &[(&str, &str)]| {
            let mut folder = Folder::new(&path);
            let layer = |(id, version): &(&str, &str)| Layer {
                id: (*id).into(),
                version: (*version).into(),
                ..Layer::default()
            };
            let list = plugins.iter().map(layer).collect();
            folder.layers = Layers { list, ..Layers::default() }.into();
            if !plugins.is_empty() {
                folder.put("troops.txt", File::Here(format!("{plugins:?}").into_bytes().into()));
            }
            Edition::of(&folder).unwrap()
        };
        let server = with(&[("moon", "1.2"), ("horses", "2")]);
        let hears = |guest: &Edition| server.asks_of(guest).map(|words| words.en);
        assert_eq!(hears(&server.clone()), None);
        assert_eq!(hears(&with(&[])).unwrap(), "you need the plugins moon 1.2, horses 2");
        let all = hears(&with(&[("moon", "1.1"), ("sun", "3")])).unwrap();
        assert_eq!(
            all,
            "you need the plugins horses 2; the server does not have your plugins sun 3; you have other versions of moon (1.1 → 1.2)"
        );
        assert!(
            hears(&with(&[("horses", "2"), ("moon", "1.2")]))
                .unwrap()
                .contains("in the order moon, horses")
        );

        // Lines may end as they like. Another script is another module, and other sounds are not.
        let before = with(&[]);
        fs::write(path.join("scripts.txt"), "a\r\nb\r\n").unwrap();
        fs::write(path.join("sounds.txt"), "x").unwrap();
        assert!(with(&[]).fits(&before));
        fs::write(path.join("scripts.txt"), "a\nc\n").unwrap();
        assert!(before.asks_of(&with(&[])).unwrap().en.ends_with("other files: scripts.txt"));
        _ = fs::remove_dir_all(&path);
    }

    #[test]
    fn a_long_list_is_cut() {
        let guest = Edition {
            plugins: (0..500).map(|n| (format!("p{n}\n{}", "x".repeat(500)), "1".into())).collect(),
            whole: [1; 32],
            ..Edition::default()
        };
        let told = Edition::default().asks_of(&guest).unwrap();
        assert!(told.en.len() < 1200 && !told.en.contains('\n') && told.en.contains("488 more"));
    }
}
