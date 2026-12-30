//! Writes the tables of `docs/compatibility.md` in both languages: how far modules run.
//!
//! ```text
//! cargo run --release -p openwarband-script --example coverage -- \
//!     --module Native <folder> --start <folder of the measuring copy> <record of WSE2> <campaign AI> \
//!     --module Pendor <folder>
//! ```
//!
//! `--start` belongs to the module before it. It compares a new game with what WSE2 has written down, see
//! `tests/start/compare.rs`. The campaign AI is the option that was chosen then, from 0 to 2.

#[path = "../tests/start/compare.rs"]
mod compare;

use openwarband_module::{Value, names, read};
use openwarband_script::{Machine, operation};
use openwarband_words::{Language, Words, say};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

struct Module {
    title: String,
    folder: PathBuf,
    start: Option<(PathBuf, PathBuf, i64)>,
}

/// One line of the table.
struct Line {
    title: String,
    /// Operations in all scripts, triggers, menus and so on: how many different ones there are, and which the
    /// engine does not have.
    kinds: usize,
    lacking: BTreeMap<&'static str, usize>,
    start: Option<Start>,
}

struct Start {
    skipped: usize,
    states: usize,
    records: usize,
    different: usize,
}

fn modules() -> Vec<Module> {
    let mut modules: Vec<Module> = vec![];
    let mut words = std::env::args().skip(1);
    while let Some(word) = words.next() {
        let mut next =
            || words.next().unwrap_or_else(|| panic!("something is missing behind {word}"));
        match &*word {
            "--module" => {
                modules.push(Module { title: next(), folder: next().into(), start: None });
            }
            "--start" => {
                let start = (next().into(), next().into(), next().parse().expect("0, 1 or 2"));
                modules.last_mut().expect("--module comes first").start = Some(start);
            }
            _ => panic!("what is {word}?"),
        }
    }
    modules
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

fn line(module: &Module) -> Line {
    let machine = Machine::open(&module.folder).unwrap_or_else(|problem| panic!("{problem}"));
    let found = operations(&module.folder);
    let lacking = found.iter().filter(|(code, _)| !machine.can(**code));
    let name = |code: u32| operation(code).map_or("?", |operation| operation.name);
    Line {
        title: module.title.clone(),
        kinds: found.len(),
        lacking: lacking.map(|(code, count)| (name(*code), *count)).collect(),
        start: module.start.as_ref().map(|(folder, record, campaign_ai)| {
            let outcome = compare::start(folder, record, *campaign_ai);
            println!("{}:", module.title);
            outcome.show();
            Start {
                skipped: outcome.machine.missing().count(),
                states: outcome.states,
                records: outcome.records,
                different: outcome.different.len(),
            }
        }),
    }
}

/// 848447 as 848,447.
fn thousands(number: usize) -> String {
    let digits = number.to_string();
    let groups: Vec<_> = digits.as_bytes().rchunks(3).rev().collect();
    groups.iter().map(|group| str::from_utf8(group).unwrap()).collect::<Vec<_>>().join(",")
}

fn table(lines: &[Line], language: Language) -> String {
    let head = say!(
        "| Module | Kinds of operations in it | The engine has | Beginning a game | Compared with WSE2 1.1.5.9 |\n|---|---|---|---|---|\n",
        "| 模组 | 用到的操作种数 | 引擎已有 | 开一局新游戏 | 和 WSE2 1.1.5.9 比较 |\n|---|---|---|---|---|\n"
    );
    let mut out = head.pick(language).to_owned();
    for line in lines {
        let (title, kinds, have) = (&line.title, line.kinds, line.kinds - line.lacking.len());
        let (runs, compared): (Words, Words) = match &line.start {
            None => (say!("not tried yet", "还没试"), say!("", "")),
            Some(start) => {
                let (skipped, states) = (start.skipped, start.states);
                let (records, different) = (thousands(start.records), start.different);
                (
                    match skipped {
                        0 => say!("runs, nothing skipped", "跑完，没有跳过"),
                        _ => say!("runs, {skipped} kinds skipped", "跑完，跳过 {skipped} 种"),
                    },
                    match different {
                        0 => say!(
                            "the same at {states} points, {records} records",
                            "{states} 个时刻都相同，{records} 条记录"
                        ),
                        _ => say!(
                            "{different} differences at {states} points",
                            "{states} 个时刻里有 {different} 处不同"
                        ),
                    },
                )
            }
        };
        let (runs, compared) = (runs.pick(language), compared.pick(language));
        out += &format!("| {title} | {kinds} | {have} | {runs} | {compared} |\n");
    }
    out
}

/// So many of the operations that are lacking are named.
const NAMED: usize = 40;

/// What modules use most of all that the engine does not have, by how many modules use it.
fn lacking(lines: &[Line], language: Language) -> String {
    let all: BTreeSet<_> = lines.iter().flat_map(|line| line.lacking.keys().copied()).collect();
    let mut all: Vec<_> = (all.into_iter())
        .map(|name| {
            let counts = lines.iter().filter_map(|line| line.lacking.get(name));
            (counts.clone().count(), counts.sum::<usize>(), name)
        })
        .collect();
    all.sort_by_key(|(modules, times, name)| (std::cmp::Reverse((*modules, *times)), *name));
    let count = all.len();
    let names: Vec<_> = all.iter().take(NAMED).map(|(_, _, name)| format!("`{name}`")).collect();
    let names = names.join(say!(", ", "、").pick(language));
    let text = say!(
        "Together, these modules use {count} kinds of operations that the engine does not have. Most often they need {names}.\n",
        "这些模组用到、引擎还没有的操作一共 {count} 种。用得最多的是 {names}。\n"
    );
    text.pick(language).to_owned()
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
    let lines: Vec<_> = modules().iter().map(line).collect();
    for (page, language) in [
        ("docs/compatibility.md", Language::English),
        ("docs/zh-CN/compatibility.md", Language::Chinese),
    ] {
        write(page, &format!("{}\n{}", table(&lines, language), lacking(&lines, language)));
    }
}
