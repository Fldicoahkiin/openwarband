//! Scripts for tests, written as authors of modules write them, one operation on a line:
//! `this_or_next|eq :x 3`. A name with `:` is a local variable, one with `$` a global one.

use openwarband_module::Block;
use openwarband_script::{Machine, Program, State, Texts, named};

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
