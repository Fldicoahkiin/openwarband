//! Writes the tables of `docs/compatibility.md` in both languages: which operations of modules the engine has.
//!
//! ```text
//! cargo run --release -p openwarband-play --example coverage -- Native <folder> Pendor <folder>
//! ```
//!
//! `OPENWARBAND_LACKING` may name a file for all operations that are lacking, each with how often it stands in
//! the modules, in their order.

use openwarband_module::{Value, names, read};
use openwarband_play::{KEPT, SHOWN};
use openwarband_script::{Machine, operation};
use openwarband_words::{Language, say};
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

/// So many of the operations that are lacking are named.
const NAMED: usize = 40;

/// One line of the table.
struct Line {
    title: String,
    kinds: usize,
    /// Those that the engine only keeps or passes on, and nothing shows yet.
    told: usize,
    /// Those that the engine does not have, and how often they stand in the module.
    lacking: BTreeMap<&'static str, usize>,
}

/// How often each operation stands in the tables of a module.
fn operations(folder: &Path) -> BTreeMap<u32, usize> {
    let mut found = BTreeMap::new();
    for file in names().filter(|file| folder.join(file).is_file()) {
        let table = read(file, fs::read(folder.join(file)).unwrap())
            .unwrap_or_else(|problem| panic!("{}: {problem}", folder.display()));
        for (_, value) in &table.all().0 {
            let Value::Rows(rows) = value else { continue };
            for row in rows {
                row.clone().blocks_mut(&mut |block| {
                    for (code, _) in block.iter() {
                        *found.entry(code & 0x3fff_ffff).or_default() += 1;
                    }
                });
            }
        }
    }
    found
}

fn line(title: &str, folder: &Path) -> Line {
    let machine = Machine::open(folder).unwrap_or_else(|problem| panic!("{problem}"));
    let found = operations(folder);
    let name = |code: u32| operation(code).map_or("?", |operation| operation.name);
    let lacking = found.iter().filter(|(code, _)| !machine.can(**code));
    Line {
        title: title.to_owned(),
        kinds: found.len(),
        told: (found.keys())
            .filter(|code| {
                let name = name(**code);
                machine.tells(**code) && !SHOWN.contains(&name) || KEPT.contains(&name)
            })
            .count(),
        lacking: lacking.map(|(code, count)| (name(*code), *count)).collect(),
    }
}

fn table(lines: &[Line], language: Language) -> String {
    let head = say!(
        "| Module | Operations it uses | Run | Only recorded, not shown yet | Missing |\n|---|---|---|---|---|\n",
        "| 模组 | 用到的操作 | 能跑 | 只记下，还没有画面或声音 | 还没有 |\n|---|---|---|---|---|\n"
    );
    let mut out = head.pick(language).to_owned();
    for Line { title, kinds, told, lacking } in lines {
        let lacking = lacking.len();
        out +=
            &format!("| {title} | {kinds} | {} | {told} | {lacking} |\n", kinds - told - lacking);
    }
    out
}

/// What modules use most of all that the engine does not have, by how many modules use it.
fn lacking(lines: &[Line], language: Language) -> String {
    let all: BTreeSet<_> = lines.iter().flat_map(|line| line.lacking.keys().copied()).collect();
    let mut all: Vec<_> = (all.into_iter())
        .map(|name| {
            let counts = lines.iter().filter_map(|line| line.lacking.get(name));
            (Reverse((counts.clone().count(), counts.sum::<usize>())), name)
        })
        .collect();
    all.sort();
    if all.is_empty() {
        return say!(
            "No operation that these modules use is missing.\n",
            "这些模组用到的操作都有了。\n"
        )
        .pick(language)
        .to_owned();
    }
    let names: Vec<_> = all.iter().take(NAMED).map(|(_, name)| format!("`{name}`")).collect();
    let names = names.join(say!(", ", "、").pick(language));
    let text = say!(
        "Missing ones that modules use most: {names}.\n",
        "还没有的里面，模组用得最多的：{names}。\n"
    );
    text.pick(language).to_owned()
}

/// All of them, for whoever builds them.
fn whole_list(lines: &[Line]) -> String {
    let all: BTreeSet<_> = lines.iter().flat_map(|line| line.lacking.keys().copied()).collect();
    let row = |name: &str| {
        let counts = lines.iter().map(|line| line.lacking.get(name).copied().unwrap_or(0));
        let counts: Vec<_> = counts.map(|count| count.to_string()).collect();
        format!("{name} {}\n", counts.join(" "))
    };
    all.into_iter().map(row).collect()
}

/// Puts a text between two marks of a page.
fn write(page: &str, text: &str) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(page);
    let old = fs::read_to_string(&path).unwrap();
    let (begin, end) = ("<!-- written by the engine -->\n", "<!-- end -->");
    let start = old.find(begin).expect("the page has a mark where the table begins") + begin.len();
    let rest = start + old[start..].find(end).expect("the page has a mark where the table ends");
    fs::write(path, format!("{}\n{text}\n{}", &old[..start], &old[rest..])).unwrap();
}

fn main() {
    let words: Vec<_> = std::env::args().skip(1).collect();
    let lines: Vec<_> = words
        .chunks(2)
        .map(|pair| {
            let [title, folder] = pair else { panic!("there is no folder for {}", pair[0]) };
            line(title, Path::new(folder))
        })
        .collect();
    for (page, language) in [
        ("docs/compatibility.md", Language::English),
        ("docs/zh-CN/compatibility.md", Language::Chinese),
    ] {
        write(page, &format!("{}\n{}", table(&lines, language), lacking(&lines, language)));
    }
    if let Some(file) = std::env::var_os("OPENWARBAND_LACKING") {
        fs::write(file, whole_list(&lines)).unwrap();
    }
}
