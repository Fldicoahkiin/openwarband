//! Makes a copy of a module that writes down its own state while a new game starts.
//!
//! `cargo run -p openwarband-module --example measured -- <folder of the module> <folder for the changed files>`
//!
//! Two engines that run this copy can be compared line by line. In the copy
//!
//! - every operation that takes a random number calls a script instead, which is written in operations of the
//!   module. So both engines take the same numbers. No value within it reaches 2^31.
//! - what the engine decides at random by itself is written down right after it, such as the members of a
//!   party that has just been made. Another engine can take these answers from the list.
//! - `game_start` writes down the whole state before it begins, whenever it has finished with one kind of
//!   script, and at the end.
//!
//! A record is the call of a Lua function named `dump` with whole numbers, or with a string at the end. The
//! first number says what it is:
//!
//! | | |
//! |---|---|
//! | 1 | A state begins: its number, and the script that has run before it |
//! | 2 | Global variable: number, value |
//! | 3, 4, 5, 6, 7, 8, 9 | Slot of a troop, party, faction, quest, item, scene, party template: which, slot, value |
//! | 10 | Party: which, template, faction |
//! | 11 | Its place: which, x, y |
//! | 12, 13 | A stack of it, and one of its prisoners: which, stack, troop, how many |
//! | 14 | Wounded in a stack: which, stack, how many |
//! | 15 | What it is after: which, behaviour, object |
//! | 16 | Its name |
//! | 20 | Troop: which, faction, level, gold |
//! | 21, 22, 23 | Attribute, skill, proficiency of a hero: which, number, value |
//! | 24 | Thing in the baggage: which, place, item, modifier |
//! | 25 | Its name |
//! | 30 | Relation: faction, other faction, value |
//! | 31 | An active quest |
//! | 50 | What the engine has decided: a place on the map, x, y |
//! | 51 to 56 | The same as 10 to 14 and 24, for what the engine has decided |
//! | 57 | A hero in such a party: which, level, experience |
//! | 58 | How far the random numbers of the scripts have got, after each state and each decision |
//!
//! Values that are 0, and places in the baggage that are empty, are left out.

use openwarband_module::{Block, Row, Table, Value, names, read};
use std::{fs, path::Path};

const NOT: u32 = 0x8000_0000;
const CALL: u32 = 1;
const END: u32 = 3;
const TRY: u32 = 4;
const FOR: u32 = 6;
const FOR_PARTIES: u32 = 11;
const PARAMETER: u32 = 23;
const EQ: u32 = 31;
const GT: u32 = 32;
const ACTIVE_QUEST: u32 = 200;
const EXPERIENCE: u32 = 1515;
const GET_X: u32 = 726;
const GET_Y: u32 = 727;
const IS_HERO: u32 = 1507;
const CAPACITY: u32 = 1540;
const BAGGAGE_ITEM: u32 = 1541;
const BAGGAGE_MODIFIER: u32 = 1542;
const PARTY_TEMPLATE: u32 = 1609;
const PARTY_PLACE: u32 = 1625;
const STACKS: u32 = 1650;
const PRISONER_STACKS: u32 = 1651;
const STACK_TROOP: u32 = 1652;
const STACK_SIZE: u32 = 1653;
const STACK_WOUNDED: u32 = 1654;
const PRISONER_TROOP: u32 = 1656;
const PRISONER_SIZE: u32 = 1657;
const ADD: u32 = 2105;
const MUL: u32 = 2107;
const STORE_MOD: u32 = 2119;
const STORE_SUB: u32 = 2121;
const STORE_DIV: u32 = 2123;
const ASSIGN: u32 = 2133;
const RANDOM: u32 = 2135;
const RANDOM_BETWEEN: u32 = 2136;
const GOLD: u32 = 2149;
const SKILL: u32 = 2170;
const LEVEL: u32 = 2171;
const ATTRIBUTE: u32 = 2172;
const TROOP_FACTION: u32 = 2173;
const PROFICIENCY: u32 = 2176;
const RELATION: u32 = 2190;
const PARTY_FACTION: u32 = 2204;
const BEHAVIOUR: u32 = 2290;
const OBJECT: u32 = 2291;
const TROOP_NAME: u32 = 2322;
const PARTY_NAME: u32 = 2330;
const PUSH_NUMBER: u32 = 5108;
const PUSH_TEXT: u32 = 5109;
const LUA: u32 = 5112;

/// Records of what the engine has bought for a merchant, and of how far the random numbers have got.
const BOUGHT: i64 = 56;
const SEED: i64 = 58;

/// Operations after which something random has happened in the engine, and what it has touched.
const DECIDED: [(u32, After); 9] = [
    // Whoever was made is in register 0.
    (1100, After::Party(None)),
    (1675, After::Party(Some(0))),
    (1623, After::Party(Some(0))),
    (1673, After::Party(Some(0))),
    (1627, After::Place),
    (1628, After::Place),
    (1629, After::Place),
    (1512, After::Baggage),
    (1513, After::Baggage),
];

#[derive(Clone, Copy)]
enum After {
    /// The value with this number says which.
    Party(Option<usize>),
    Place,
    Baggage,
}

const fn register(number: i64) -> i64 {
    1 << 56 | number
}

const fn local(number: i64) -> i64 {
    17 << 56 | number
}

/// Registers that no script is likely to use.
const POSITION: i64 = 61;
const TEXT: i64 = 61;

/// Slots that are looked at. Native uses some 250 of a kind.
const SLOTS: i64 = 512;

struct Copy {
    globals: i64,
    dump: i64,
    scripts: Vec<(String, Block)>,
    first_script: i64,
    seed: i64,
    drawn: i64,
    counts: [i64; 7],
}

/// Operations that are written one after the other.
#[derive(Default)]
struct Write(Block);

impl Write {
    fn op(&mut self, code: u32, values: &[i64]) -> &mut Self {
        self.0.push(code, values.iter().copied());
        self
    }

    fn record(&mut self, dump: i64, values: &[i64]) -> &mut Self {
        for value in values {
            self.op(PUSH_NUMBER, &[*value]);
        }
        self.op(LUA, &[dump, values.len() as i64])
    }

    /// Writes it down unless the last value is 0.
    fn unless_nothing(&mut self, dump: i64, values: &[i64]) -> &mut Self {
        let last = values[values.len() - 1];
        self.op(TRY, &[]).op(EQ | NOT, &[last, 0]).record(dump, values).op(END, &[])
    }
}

impl Copy {
    fn script(&mut self, name: &str, write: Write) -> i64 {
        self.scripts.push((name.to_owned(), write.0));
        13 << 56 | (self.first_script + self.scripts.len() as i64 - 1)
    }

    /// Minimal standard generator, with the multiplication in two halves.
    fn random(&mut self) -> i64 {
        let [low, high, a, b] = [0, 1, 2, 3].map(local);
        let (seed, drawn) = (self.seed, self.drawn);
        let mut write = Write::default();
        write.op(PARAMETER, &[low, 1]).op(PARAMETER, &[high, 2]);
        write.op(STORE_DIV, &[a, seed, 127_773]).op(STORE_MOD, &[b, seed, 127_773]);
        write.op(MUL, &[b, 16_807]).op(MUL, &[a, 2836]).op(STORE_SUB, &[seed, b, a]);
        write.op(TRY, &[]).op(GT | NOT, &[seed, 0]).op(ADD, &[seed, 2_147_483_647]).op(END, &[]);
        write.op(ASSIGN, &[drawn, low]).op(STORE_SUB, &[a, high, low]);
        write.op(TRY, &[]).op(GT, &[a, 0]).op(STORE_MOD, &[b, seed, a]);
        write.op(ADD, &[drawn, b]).op(END, &[]);
        self.script("measured_random", write)
    }

    /// A party with its members, as records from this number on. What the engine has decided about a party
    /// also changes the heroes in it.
    fn party(&mut self, name: &str, first: i64, heroes: Option<i64>) -> i64 {
        let [party, a, b, stacks, stack, troop, size] = [0, 1, 2, 3, 4, 5, 6].map(local);
        let dump = self.dump;
        let mut write = Write::default();
        write.op(PARAMETER, &[party, 1]);
        write.op(PARTY_TEMPLATE, &[a, party]).op(PARTY_FACTION, &[b, party]);
        write.record(dump, &[first, party, a, b]);
        write.op(PARTY_PLACE, &[POSITION, party]).op(GET_X, &[a, POSITION]);
        write.op(GET_Y, &[b, POSITION]).record(dump, &[first + 1, party, a, b]);
        write.op(STACKS, &[stacks, party]).op(FOR, &[stack, 0, stacks]);
        write.op(STACK_TROOP, &[troop, party, stack]).op(STACK_SIZE, &[size, party, stack]);
        write.record(dump, &[first + 2, party, stack, troop, size]);
        if let Some(record) = heroes {
            write.op(TRY, &[]).op(IS_HERO, &[troop]);
            write.op(LEVEL, &[a, troop]).op(EXPERIENCE, &[b, troop]);
            write.record(dump, &[record, troop, a, b]).op(END, &[]);
        }
        write.op(STACK_WOUNDED, &[size, party, stack]);
        write.unless_nothing(dump, &[first + 4, party, stack, size]).op(END, &[]);
        write.op(PRISONER_STACKS, &[stacks, party]).op(FOR, &[stack, 0, stacks]);
        write.op(PRISONER_TROOP, &[troop, party, stack]).op(PRISONER_SIZE, &[size, party, stack]);
        write.record(dump, &[first + 3, party, stack, troop, size]).op(END, &[]);
        if heroes.is_some() {
            write.record(dump, &[SEED, self.seed]);
        }
        self.script(name, write)
    }

    fn baggage(&mut self, name: &str, record: i64) -> i64 {
        let [troop, places, place, item, modifier] = [0, 1, 2, 3, 4].map(local);
        let mut write = Write::default();
        write.op(PARAMETER, &[troop, 1]).op(CAPACITY, &[places, troop]);
        write.op(FOR, &[place, 0, places]).op(BAGGAGE_ITEM, &[item, troop, place]);
        write.op(EQ | NOT, &[item, -1]).op(BAGGAGE_MODIFIER, &[modifier, troop, place]);
        write.record(self.dump, &[record, troop, place, item, modifier]).op(END, &[]);
        if record == BOUGHT {
            write.record(self.dump, &[SEED, self.seed]);
        }
        self.script(name, write)
    }

    fn place(&mut self) -> i64 {
        let [x, y] = [0, 1].map(local);
        let mut write = Write::default();
        write.op(GET_X, &[x, POSITION]).op(GET_Y, &[y, POSITION]);
        write.record(self.dump, &[50, x, y]).record(self.dump, &[SEED, self.seed]);
        self.script("measured_place", write)
    }

    fn state(&mut self, party: i64, baggage: i64) -> i64 {
        let [number, script, one, other, value, a, b] = [0, 1, 2, 3, 4, 5, 6].map(local);
        let (dump, text) = (self.dump, register(TEXT) & 0xff);
        let mut write = Write::default();
        write.op(PARAMETER, &[number, 1]).op(PARAMETER, &[script, 2]);
        write.record(dump, &[1, number, script]).record(dump, &[SEED, self.seed]);
        for global in 0..self.globals {
            write.unless_nothing(dump, &[2, global, 2 << 56 | global]);
        }
        let [troops, _, factions, quests, items, scenes, templates] = self.counts;
        for (record, get, count) in [
            (3, 520, troops),
            (5, 522, factions),
            (6, 526, quests),
            (7, 527, items),
            (8, 523, scenes),
            (9, 524, templates),
        ] {
            write.op(FOR, &[one, 0, count]).op(FOR, &[other, 0, SLOTS]);
            write.op(get, &[value, one, other]);
            write.op(EQ | NOT, &[value, 0]).record(dump, &[record, one, other, value]);
            write.op(END, &[]).op(END, &[]);
        }
        write.op(FOR_PARTIES, &[one]).op(FOR, &[other, 0, SLOTS]).op(521, &[value, one, other]);
        write.op(EQ | NOT, &[value, 0]).record(dump, &[4, one, other, value]).op(END, &[]);
        write.op(CALL, &[party, one]);
        write.op(BEHAVIOUR, &[a, one]).op(OBJECT, &[b, one]).record(dump, &[15, one, a, b]);
        write.op(PARTY_NAME, &[text, one]).op(PUSH_NUMBER, &[16]).op(PUSH_NUMBER, &[one]);
        write.op(PUSH_TEXT, &[text]).op(LUA, &[dump, 3]).op(END, &[]);
        write.op(FOR, &[one, 0, troops]);
        write.op(TROOP_FACTION, &[a, one]).op(LEVEL, &[b, one]).op(GOLD, &[value, one]);
        write.record(dump, &[20, one, a, b, value]).op(CALL, &[baggage, one]);
        write.op(TROOP_NAME, &[text, one]).op(PUSH_NUMBER, &[25]).op(PUSH_NUMBER, &[one]);
        write.op(PUSH_TEXT, &[text]).op(LUA, &[dump, 3]).op(IS_HERO, &[one]);
        for (record, get, count) in [(21, ATTRIBUTE, 4), (22, SKILL, 42), (23, PROFICIENCY, 7)] {
            write.op(FOR, &[other, 0, count]);
            // A skill comes before the one who has it.
            let which = if get == SKILL { [value, other, one] } else { [value, one, other] };
            write.op(get, &which).unless_nothing(dump, &[record, one, other, value]);
            write.op(END, &[]);
        }
        write.op(END, &[]);
        write.op(FOR, &[one, 0, factions]).op(FOR, &[other, 0, factions]);
        write.op(RELATION, &[value, one, other]);
        write.unless_nothing(dump, &[30, one, other, value]).op(END, &[]).op(END, &[]);
        write.op(FOR, &[one, 0, quests]).op(ACTIVE_QUEST, &[one]).record(dump, &[31, one]);
        write.op(END, &[]);
        self.script("measured_state", write)
    }
}

/// Everything that goes wrong here ends the program with a text.
fn told(problem: impl std::fmt::Display) -> String {
    problem.to_string()
}

fn main() -> Result<(), String> {
    let mut arguments = std::env::args().skip(1);
    let (Some(from), Some(to)) = (arguments.next(), arguments.next()) else {
        return Err("the folder of the module, and one for the files that change".into());
    };
    let (from, to) = (Path::new(&from), Path::new(&to));
    let open = |name: &str| -> Result<Table, String> {
        read(name, fs::read(from.join(name)).map_err(told)?).map_err(told)
    };
    let (mut scripts, mut variables) = (open("scripts.txt")?, open("variables.txt")?);
    let mut strings = open("quick_strings.txt")?;
    let count =
        |file: &str, list: &str| -> Result<i64, String> { Ok(open(file)?.rows(list).len() as i64) };
    let text = |text: &str| Value::Text(text.into());
    let globals = variables.rows("variables").len() as i64;
    for name in ["measured_seed", "measured_drawn"] {
        variables.append("variables", Row(vec![("name", text(name))])).map_err(told)?;
    }
    let dump = strings
        .append("strings", Row(vec![("id", text("qstr_dump")), ("text", text("dump"))]))
        .map_err(told)?;
    let mut copy = Copy {
        globals,
        dump: 22 << 56 | dump as i64,
        scripts: vec![],
        first_script: scripts.rows("scripts").len() as i64,
        seed: 2 << 56 | globals,
        drawn: 2 << 56 | (globals + 1),
        counts: [
            count("troops.txt", "troops")?,
            0,
            count("factions.txt", "factions")?,
            count("quests.txt", "quests")?,
            count("item_kinds1.txt", "items")?,
            count("scenes.txt", "scenes")?,
            count("party_templates.txt", "templates")?,
        ],
    };
    let random = copy.random();
    let (party, decided) =
        (copy.party("measured_party", 10, None), copy.party("measured_decided", 51, Some(57)));
    let (baggage, bought) =
        (copy.baggage("measured_baggage", 24), copy.baggage("measured_bought", BOUGHT));
    let place = copy.place();
    let state = copy.state(party, baggage);

    let mut changes = [0; 2];
    let mut change = |block: &mut Block| {
        if !block.iter().any(|(code, _)| {
            code == RANDOM
                || code == RANDOM_BETWEEN
                || DECIDED.iter().any(|(known, _)| *known == code)
        }) {
            return false;
        }
        let mut write = Write::default();
        for (code, values) in block.iter() {
            match (code, values) {
                (RANDOM, [to, below]) => {
                    write.op(CALL, &[random, 0, *below]).op(ASSIGN, &[*to, copy.drawn]);
                    changes[0] += 1;
                }
                (RANDOM_BETWEEN, [to, low, high]) => {
                    write.op(CALL, &[random, *low, *high]).op(ASSIGN, &[*to, copy.drawn]);
                    changes[0] += 1;
                }
                _ => _ = write.op(code, values),
            }
            let after = DECIDED.iter().find(|(known, _)| *known == code);
            changes[1] += usize::from(after.is_some());
            match after {
                Some((_, After::Party(which))) => {
                    write.op(CALL, &[decided, which.map_or(register(0), |at| values[at])]);
                }
                Some((_, After::Place)) => {
                    // The same place in a register that the script knows.
                    write.op(700, &[POSITION, values[0]]).op(CALL, &[place]);
                }
                Some((_, After::Baggage)) => _ = write.op(CALL, &[bought, values[0]]),
                None => {}
            }
        }
        *block = write.0;
        true
    };
    let mut written = vec![];
    let mut all = vec![("scripts.txt", std::mem::replace(&mut scripts, open("skills.txt")?))];
    for name in
        names().filter(|name| !["scripts.txt", "variables.txt", "quick_strings.txt"].contains(name))
    {
        if from.join(name).is_file() {
            all.push((name, open(name)?));
        }
    }
    for (name, table) in &mut all {
        let lists: Vec<(&str, usize)> = (table.all().0.iter())
            .filter_map(|(list, value)| match value {
                Value::Rows(rows) => Some((*list, rows.len())),
                _ => None,
            })
            .collect();
        for (list, count) in lists {
            for number in 0..count {
                let (mut row, mut changed) = (table.rows(list)[number].clone(), false);
                row.blocks_mut(&mut |block| changed |= change(block));
                if changed {
                    *table.row_mut(list, number).expect("it was there") = row;
                    if written.last() != Some(name) {
                        written.push(*name);
                    }
                }
            }
        }
    }
    let scripts = &mut all[0].1;
    let start = scripts
        .rows("scripts")
        .iter()
        .position(|row| row.text("id").is_some_and(|id| id.is("game_start")));
    let start = start.ok_or("the module has no script `game_start`")?;
    let mut write = Write::default();
    let mut states = 0;
    let mut look = |write: &mut Write, script: i64| {
        write.op(CALL, &[state, states, script]);
        states += 1;
    };
    write.op(ASSIGN, &[copy.seed, 20_231]);
    look(&mut write, -1);
    let (mut depth, mut last) = (0, None);
    let block = scripts.rows("scripts")[start].block("do").ok_or("game_start has no operations")?;
    for (code, values) in block.iter() {
        let called = (code == CALL && depth == 0).then(|| values[0] & 0xffff_ffff);
        // Its own scripts do not count.
        let called = called.filter(|script| *script < copy.first_script);
        if let (Some(called), Some(before)) = (called, last)
            && called != before
        {
            look(&mut write, before);
        }
        last = called.or(last);
        depth += i32::from(matches!(code, TRY | FOR | 7 | FOR_PARTIES | 12 | 16 | 17));
        depth -= i32::from(code == END);
        write.op(code, values);
    }
    look(&mut write, last.unwrap_or(-1));
    let row = scripts.row_mut("scripts", start).expect("it was found");
    *row.get_mut("do").expect("it has operations") = Value::Block(write.0);
    for (name, block) in copy.scripts {
        let interval = openwarband_module::Real { value: -1.0, digits: 0, power: 0 };
        scripts
            .append(
                "scripts",
                Row(vec![
                    ("id", text(&name)),
                    ("interval", Value::Real(interval)),
                    ("do", Value::Block(block)),
                ]),
            )
            .map_err(told)?;
    }
    fs::create_dir_all(to).map_err(told)?;
    if !written.contains(&"scripts.txt") {
        written.push("scripts.txt");
    }
    for (name, table) in all.iter().filter(|(name, _)| written.contains(name)) {
        fs::write(to.join(name), table.write().map_err(told)?).map_err(told)?;
    }
    fs::write(to.join("variables.txt"), variables.write().map_err(told)?).map_err(told)?;
    fs::write(to.join("quick_strings.txt"), strings.write().map_err(told)?).map_err(told)?;
    println!(
        "{} random numbers from the script, {} answers of the engine, {states} states",
        changes[0], changes[1]
    );
    println!("changed: {}, variables.txt, quick_strings.txt", written.join(", "));
    Ok(())
}
