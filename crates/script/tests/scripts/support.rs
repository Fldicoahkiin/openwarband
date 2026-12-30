//! Scripts for tests, written as authors of modules write them, one operation on a line:
//! `this_or_next|eq :x 3`. A name with `:` is a local variable, one with `$` a global one.

use openwarband_module::Block;
use openwarband_script::{Machine, Program, State, Texts, named};
use std::{fs, path::Path};

const HERO: i64 = 0x10;
const DISABLED: i64 = 0x100;

/// Kinds of items.
const HEAD: i64 = 12;
const BODY: i64 = 13;

#[derive(Default)]
pub struct Module {
    names: Vec<String>,
    blocks: Vec<Block>,
    globals: Vec<String>,
    quick: Vec<String>,
    strings: Vec<String>,
    files: Vec<(&'static str, String)>,
}

/// How things of a module are named here, with their number behind it, and what kind they are.
const OBJECTS: [(&str, i64); 6] =
    [("str_", 3), ("itm_", 4), ("trp_", 5), ("fac_", 6), ("pt_", 8), ("p_", 9)];

fn place(names: &mut Vec<String>, name: &str) -> i64 {
    let known = names.iter().position(|known| known == name);
    known.unwrap_or_else(|| {
        names.push(name.to_owned());
        names.len() - 1
    }) as i64
}

impl Module {
    /// Adds a script. Those that it calls have to be there already, but for itself.
    pub fn script(mut self, name: &str, text: &str) -> Self {
        let mut locals = vec![];
        let mut block = Block::default();
        self.names.push(name.to_owned());
        for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
            let (word, values) = line.split_once(' ').unwrap_or((line, ""));
            let mut code = 0;
            let mut name = word;
            while let Some((flag, rest)) = name.split_once('|') {
                code ^= if flag == "neg" { 0x8000_0000 } else { 0x4000_0000 };
                name = rest;
            }
            // Some names stand for the reverse of others.
            let (name, reverse) = match name {
                "lt" => ("ge", true),
                "neq" => ("eq", true),
                "le" => ("gt", true),
                name => (name, false),
            };
            code ^= if reverse { 0x8000_0000 } else { 0 };
            code |= named(name).unwrap_or_else(|| panic!("no operation {name}")).code;
            let mut taken = vec![];
            let mut rest = values.trim();
            while !rest.is_empty() {
                let (value, after) = match rest.strip_prefix('"') {
                    Some(text) => text.split_once('"').unwrap(),
                    None => rest.split_once(' ').unwrap_or((rest, "")),
                };
                taken.push(if rest.starts_with('"') {
                    22 << 56 | place(&mut self.quick, value)
                } else {
                    self.value(value, &mut locals)
                });
                rest = after.trim();
            }
            block.push(code, taken);
        }
        self.blocks.push(block);
        self
    }

    fn value(&mut self, value: &str, locals: &mut Vec<String>) -> i64 {
        let number = |start: &str| value.strip_prefix(start)?.parse::<i64>().ok();
        if let Ok(value) = value.parse() {
            value
        } else if value.starts_with(':') {
            17 << 56 | place(locals, value)
        } else if value.starts_with('$') {
            2 << 56 | place(&mut self.globals, value)
        } else if let Some(name) = value.strip_prefix("script_") {
            13 << 56 | self.names.iter().position(|known| known == name).expect(name) as i64
        } else if let Some(register) = number("reg") {
            1 << 56 | register
        } else if let Some((kind, thing)) =
            OBJECTS.iter().find_map(|(name, kind)| Some((kind, number(name)?)))
        {
            kind << 56 | thing
        } else {
            number("s").or(number("pos")).unwrap_or_else(|| panic!("what is {value}?"))
        }
    }

    /// The strings of the module.
    pub fn strings<const N: usize>(mut self, strings: [&str; N]) -> Self {
        self.strings = strings.map(str::to_owned).to_vec();
        self
    }

    /// The scripts as they stand in a file.
    pub fn table(&self) -> String {
        let mut text = format!("scriptsfile version 1\n{}\n", self.names.len());
        for name in &self.names {
            text += &format!("{name} -1\n {}\n", self.operations(name));
        }
        text
    }

    /// The operations of a script as they stand in a file. Nothing stands for no operations.
    pub fn operations(&self, name: &str) -> String {
        let at = self.names.iter().position(|known| known == name);
        let Some(block) = at.map(|at| &self.blocks[at]) else {
            assert!(name.is_empty(), "there is no script {name}");
            return "0 ".into();
        };
        let mut text = format!("{} ", block.len());
        for (code, values) in block.iter() {
            text += &format!("{code} {} ", values.len());
            values.iter().for_each(|value| text += &format!("{value} "));
        }
        text
    }

    /// Adds another table, made from the scripts that are there already.
    pub fn file(mut self, name: &'static str, text: impl Fn(&Self) -> String) -> Self {
        let text = text(&self);
        self.files.push((name, text));
        self
    }

    pub fn files(&self) -> &[(&'static str, String)] {
        &self.files
    }

    /// The quick strings that were used.
    pub fn quick(&self) -> &[String] {
        &self.quick
    }

    /// The names of the global variables that were used.
    pub fn globals(&self) -> &[String] {
        &self.globals
    }

    /// Writes the folder of a small module. On its map, the ground rises by one for ten from the middle to the
    /// right. The parties are in the middle, far to the right, near, nearer, and disabled.
    pub fn write(&self, folder: &Path) {
        fs::create_dir_all(folder).unwrap();
        let write = |file: &str, text: String| fs::write(folder.join(file), text).unwrap();
        let troop = |name: &str, flags: i64, things: [i64; 4]| {
            let things = things.iter().chain([-1; 60].iter()).map(|item| format!("{item} 0 "));
            format!(
                "trp_{name} {name}_Man {name}_Men 0 {flags} 0 0 1 2 0\n  {}\n  7 6 5 4 3\n 10 20 30 40 50 60 70\n1 65536 0 0 0 0 \n  0 0 0 0 0 0 0 0 \n\n",
                things.collect::<String>()
            )
        };
        write(
            "troops.txt",
            format!(
                "troopsfile version 2\n4 \n{}{}{}{}",
                troop("player", HERO, [-1; 4]),
                troop("lady", HERO, [1, 2, 3, 4]),
                troop("recruit", 0, [-1; 4]),
                troop("veteran", 0, [-1; 4])
            ),
        );
        let item = |name: &str, kind: i64, value: i64| {
            format!(
                " itm_{name} {name} {name}s 1  {name} 0  {kind} 0 {value} 0 1.000000 100 0 0 0 0 0 0 0 0 0 0 0\n 0\n0\n\n"
            )
        };
        write(
            "item_kinds1.txt",
            format!(
                "itemsfile version 3\n8\n{}{}{}{}{}{}{}{}",
                item("none", 0, 0),
                item("plain_dress", BODY, 10),
                item("cap", HEAD, 5),
                item("dear_dress", BODY, 500),
                item("other_dress", BODY, 500),
                item("grain", 11, 30),
                item("club", 2, 3),
                item("sword", 3, 90)
            ),
        );
        let party = |number: usize, name: &str, flags: i64, x: f32, y: f32| {
            format!(
                " 1 {number} {number} p_{name} {name}_Party {flags} 0 0 1 0 0 0 0 0 {x:.6} {y:.6} {x:.6} {y:.6} {x:.6} {y:.6} 0.0 1 {number} 1 0 0 \n0.000000\n"
            )
        };
        write(
            "parties.txt",
            format!(
                "partiesfile version 1\n5 5\n{}{}{}{}{}",
                party(0, "main", 0, 0.0, 0.0),
                party(1, "far", 0, 50.0, 0.0),
                party(2, "near", 0, 0.0, 7.6),
                party(3, "nearer", 0, 0.0, -7.4),
                party(4, "disabled", DISABLED, 5.0, 5.0)
            ),
        );
        write("party_templates.txt", "partytemplatesfile version 1\n2\npt_none none 0 0 0 0 -1 -1 -1 -1 -1 -1 \npt_band Merry_Band 3 0 1 0 2 5 9 0 -1 -1 -1 -1 -1 \n".into());
        write("skills.txt", format!("42\n{}", "skl_some Some 2 10 About_it.\n".repeat(42)));
        write("factions.txt", "factionsfile version 1\n2\nfac_none None 0 255 \n 0.000000  0.250000 \n0 fac_town Town 0 16711680 \n 0.250000  1.000000 \n0 ".into());
        write("quests.txt", "questsfile version 1\n1\nqst_first First 0 Go_to_{s1}. \n".into());
        write("scenes.txt", "scenesfile version 1\n 0\n".into());
        write("strings.txt", "stringsfile version 1\n1\nstr_welcome Welcome_to_{s1}!\n".into());
        let quick =
            self.quick().iter().map(|text| format!("qstr_{0} {0}\n", text.replace(' ', "_")));
        write("quick_strings.txt", format!("{}\n{}", quick.len(), quick.collect::<String>()));
        write(
            "variables.txt",
            self.globals().iter().map(|name| format!("{}\n", &name[1..])).collect(),
        );
        write(
        "map.txt",
        "6\n-100.000000 -100.000000 0.000000\n0.000000 -100.000000 0.000000\n100.000000 -100.000000 10.000000\n-100.000000 100.000000 0.000000\n0.000000 100.000000 0.000000\n100.000000 100.000000 10.000000\n4\n3 0 3  0 1 3 \n3 0 3  1 4 3 \n1 0 3  1 2 4 \n1 0 3  2 5 4 \n".into(),
    );
        write("scripts.txt", self.table());
        for (file, text) in self.files() {
            write(file, text.clone());
        }
    }

    pub fn machine(self) -> Ready {
        let mut program = Program::default();
        for (name, block) in self.names.iter().zip(&self.blocks) {
            program.add_script(name, block);
        }
        let texts = Texts { quick: self.quick, strings: self.strings };
        Ready { machine: Machine::new(program, texts, State::default()), globals: self.globals }
    }
}

pub struct Ready {
    pub machine: Machine,
    pub globals: Vec<String>,
}

impl Ready {
    /// Runs the script with this name.
    pub fn run(&mut self, name: &str) -> bool {
        let part = self.machine.program().named(name).expect(name);
        self.machine.run(part, &[])
    }

    /// A global variable, by its name with `$`.
    pub fn global(&self, name: &str) -> i64 {
        let at = self.globals.iter().position(|known| known == name).expect(name);
        self.machine.state.globals.get(at).copied().unwrap_or(0)
    }
}
