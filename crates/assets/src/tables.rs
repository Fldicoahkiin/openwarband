//! The compiled text tables of a module: actions, items and skins.
//!
//! Column meanings and flag values are those of the public module system
//! (`header_items.py`, `header_skins.py`, `header_animations.py`). The readers are adapted from
//! OpenBRF Studio (MIT), see THIRD_PARTY.md.

use crate::{Chooser, Error, Result, format};
use std::str::{FromStr, SplitWhitespace};

pub(crate) struct Words<'a> {
    table: &'a str,
    rest: SplitWhitespace<'a>,
}

impl<'a> Words<'a> {
    pub fn new(table: &'a str) -> Self {
        Self { table, rest: table.split_whitespace() }
    }

    pub fn text(&mut self) -> Result<&'a str> {
        self.rest.next().map_or_else(|| format("table ends early"), Ok)
    }

    /// A name that files are called by. Tables come with modules that anyone can make, so a name must
    /// not lead out of the folder that it is looked for or written in.
    pub fn file_name(&mut self) -> Result<&'a str> {
        let word = self.text()?;
        if matches!(word, "." | "..") || word.contains(['/', '\\', ':', '\0']) {
            // The word is a part of the table.
            let place = word.as_ptr().addr() - self.table.as_ptr().addr();
            let line = self.table[..place].matches('\n').count() + 1;
            return format(format!("line {line}: {word:?} cannot be the name of a file"));
        }
        Ok(word)
    }

    pub fn number<T: FromStr>(&mut self) -> Result<T> {
        let word = self.text()?;
        word.parse().or_else(|_| format(format!("{word} is not the expected number")))
    }

    pub fn skip(&mut self, count: usize) -> Result<()> {
        (0..count).try_for_each(|_| self.text().map(drop))
    }

    pub fn names(&mut self) -> Result<Vec<String>> {
        let count: usize = self.number()?;
        (0..count).map(|_| self.text().map(str::to_owned)).collect()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    pub name: String,
    pub sequences: Vec<Sequence>,
}

/// Part of a clip, played over a time.
#[derive(Clone, Debug, PartialEq)]
pub struct Sequence {
    pub clip: String,
    pub start: f32,
    pub end: f32,
    pub seconds: f32,
}

impl Sequence {
    /// Position in the clip after a share of the sequence, from 0 to 1.
    pub fn time(&self, progress: f32) -> f32 {
        self.start + (self.end - self.start) * progress
    }
}

pub(crate) fn actions(text: &str) -> Result<Vec<Action>> {
    let mut lines = text.lines().filter(|line| !line.trim().is_empty());
    let mut line = || lines.next().ok_or_else(|| Error::Format("action table ends early".into()));
    let count: usize = Words::new(line()?).number()?;
    let mut actions = vec![];
    for _ in 0..count {
        let head = line()?;
        let name = Words::new(head).text()?.to_owned();
        let last = head.split_whitespace().next_back().unwrap_or_default();
        let mut sequences = vec![];
        for _ in 0..Words::new(last).number::<usize>()? {
            let mut row = Words::new(line()?);
            sequences.push(Sequence {
                seconds: row.number()?,
                clip: row.text()?.to_owned(),
                start: row.number()?,
                end: row.number()?,
            });
        }
        actions.push(Action { name, sequences });
    }
    Ok(actions)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemKind {
    Melee,
    Bow,
    Crossbow,
    Thrown,
    Firearm,
    Shield,
    Head,
    Body,
    Foot,
    Hand,
    /// Horses, ammunition, goods and other things that are not worn or held.
    Other,
}

/// Where the item flags put the mesh.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attachment {
    LeftHand,
    RightHand,
    LeftForearm,
    /// Skinned to the whole skeleton.
    Armature,
    /// Whatever is usual for the kind.
    Default,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: String,
    pub kind: ItemKind,
    pub flags: u64,
    pub attachment: Attachment,
    /// The mesh without an item modifier.
    pub mesh: String,
    /// What it looks like when it flies.
    pub flying: String,
    /// What is on the body of whoever carries it: a scabbard, a quiver, or something else than the item itself.
    pub sheath: Option<String>,
    /// The place for that, by the bits of `itcf_carry_mask` moved down. 0 for what nobody can carry.
    pub carries: u8,
    /// The sheath stays there while the item is in his hand.
    pub keeps_sheath: bool,
    pub value: i64,
    /// Metres that it is long, for weapons.
    pub length: f32,
    /// Arrows, bolts and bullets.
    pub is_ammo: bool,
    /// All of its meshes, each with a number: the top four bits say what it is for, and without them the others say
    /// for which modifiers, a bit for each.
    pub meshes: Vec<(String, u64)>,
}

impl Item {
    /// What it looks like by itself in a window, with a modifier by `imod_`. One without a mesh of its own looks like
    /// the first one.
    pub fn in_window(&self, modifier: i64) -> &str {
        let bit = u32::try_from(modifier).ok().and_then(|at| 1u64.checked_shl(at)).unwrap_or(0);
        let of = |wanted: fn(u64, u64) -> bool| {
            self.meshes.iter().find(|(_, own)| wanted(*own, bit)).map(|(name, _)| name.as_str())
        };
        of(|own, _| own >> 60 == INVENTORY)
            .or_else(|| of(|own, bit| own >> 60 == 0 && own & bit != 0))
            .unwrap_or(&self.mesh)
    }

    /// Whether it has a mesh only for the window of the inventory.
    pub fn has_own_in_window(&self) -> bool {
        self.meshes.iter().any(|(_, own)| own >> 60 == INVENTORY)
    }
}

/// `ixmesh_` in `header_items.py`, which are the top bits.
const INVENTORY: u64 = 1;
const FLYING_AMMO: u64 = 2;
const CARRIED: u64 = 3;
/// `itcf_show_holster_when_drawn`.
const KEEPS_SHEATH: u64 = 1 << 35;

pub(crate) fn items(text: &str) -> Result<Vec<Item>> {
    let mut items = vec![];
    for line in text.lines().filter(|line| line.trim_start().starts_with("itm_")) {
        let mut row = Words::new(line);
        let id = row.text()?.to_owned();
        row.skip(2)?;
        let mut meshes = vec![];
        for _ in 0..row.number::<usize>()? {
            meshes.push((row.text()?.to_owned(), row.number::<u64>()?));
        }
        let flags: u64 = row.number()?;
        // The top bits tell inventory, carried and projectile meshes from the item itself.
        let plain = meshes.iter().find(|m| m.1 == 0);
        let mesh = plain.or(meshes.first()).map(|m| m.0.clone()).unwrap_or_default();
        let flying = meshes.iter().find(|m| m.1 >> 60 == FLYING_AMMO);
        let flying = flying.map_or_else(|| mesh.clone(), |m| m.0.clone());
        let sheath = meshes.iter().find(|m| m.1 >> 60 == CARRIED).map(|m| m.0.clone());
        let capabilities: u64 = row.number().unwrap_or(0);
        let value = row.number().unwrap_or(0);
        // What it does comes before.
        let length = row.skip(10).and_then(|()| row.number::<f32>()).unwrap_or(0.0);
        items.push(Item {
            id,
            kind: match flags & 0xff {
                2..=4 => ItemKind::Melee,
                7 => ItemKind::Shield,
                8 => ItemKind::Bow,
                9 => ItemKind::Crossbow,
                10 => ItemKind::Thrown,
                12 => ItemKind::Head,
                13 => ItemKind::Body,
                14 => ItemKind::Foot,
                15 => ItemKind::Hand,
                16 | 17 => ItemKind::Firearm,
                _ => ItemKind::Other,
            },
            flags,
            attachment: match flags >> 8 & 15 {
                1 => Attachment::LeftHand,
                2 => Attachment::RightHand,
                3 => Attachment::LeftForearm,
                15 => Attachment::Armature,
                _ => Attachment::Default,
            },
            mesh,
            flying,
            sheath,
            carries: (capabilities >> 28 & 0x7f) as u8,
            keeps_sheath: capabilities & KEEPS_SHEATH != 0,
            value,
            length: length.clamp(0.0, 1000.0) / 100.0,
            is_ammo: matches!(flags & 0xff, 5 | 6 | 18),
            meshes,
        });
    }
    Ok(items)
}

/// A kind of soldier, or one person with a name.
#[derive(Clone, Debug, PartialEq)]
pub struct Troop {
    pub id: String,
    flags: u32,
    /// What its soldiers may carry, as positions in the table of items.
    pub items: Vec<usize>,
}

impl Troop {
    /// Position in the table of skins.
    pub fn skin(&self) -> usize {
        (self.flags & 15) as usize
    }

    /// There is only one of them.
    pub fn hero(&self) -> bool {
        self.flags & 0x10 != 0
    }

    /// How one of its soldiers chooses what he takes along, by his number.
    pub(crate) fn chooser(&self, seed: i32) -> Chooser {
        Chooser { is_hero: self.hero(), flags: self.flags.into(), seed, leaves: 0 }
    }
}

pub(crate) fn troops(text: &str) -> Result<Vec<Troop>> {
    let mut lines = text.lines();
    let mut troops = vec![];
    while let Some(line) = lines.next() {
        if !line.starts_with("trp_") {
            continue;
        }
        let mut head = Words::new(line);
        let id = head.text()?.to_owned();
        // Name, plural and picture.
        head.skip(3)?;
        let flags: u64 = head.number()?;
        // Pairs of an item and its modifier. Empty places have -1.
        let row = lines.next().unwrap_or_default().split_whitespace().step_by(2);
        let items = row.filter_map(|item| item.parse().ok()).collect();
        troops.push(Troop { id, flags: flags as u32, items });
    }
    Ok(troops)
}

/// A kind of person: man, woman, or what a mod adds.
#[derive(Default, Clone, Debug, PartialEq)]
pub struct Skin {
    pub name: String,
    pub flags: u32,
    pub body: String,
    /// Left foot and hand. The right ones end in R instead of L.
    pub calf: String,
    pub hand: String,
    pub head: String,
    /// What can be changed about the shape of a face.
    pub keys: Vec<FaceKey>,
    pub hair: Vec<String>,
    pub beards: Vec<String>,
    pub hair_materials: Vec<String>,
    pub beard_materials: Vec<String>,
    pub faces: Vec<Face>,
    pub skeleton: String,
    pub scale: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    pub material: String,
    /// Skin colour as 0xAARRGGBB.
    pub color: u32,
    /// The materials that hair can have with it, and the colours that it goes through.
    pub hair: Vec<String>,
    pub hair_colors: Vec<u32>,
}

/// Something about the shape of a face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FaceKey {
    /// The frame of the head that shows it.
    pub time: i32,
    /// How far the head goes there with the least and with the most.
    pub ends: [f32; 2],
}

/// Colours are written as signed or unsigned.
fn color(word: &str) -> Result<u32> {
    word.parse::<i64>().map(|v| v as u32).or_else(|_| format(format!("{word} is not a colour")))
}

fn skin(words: &mut Words) -> Result<Skin> {
    let name = words.text()?.to_owned();
    let flags = words.number()?;
    let [body, calf, hand, head] =
        [words.text()?, words.text()?, words.text()?, words.text()?].map(str::to_owned);
    let mut keys = vec![];
    for _ in 0..words.number::<usize>()? {
        // Its name stands before the time, a number without a use behind it, and at the end what players read.
        words.skip(1)?;
        let time = words.number()?;
        words.skip(1)?;
        keys.push(FaceKey { time, ends: [words.number()?, words.number()?] });
        words.skip(1)?;
    }
    let (hair, beards) = (words.names()?, words.names()?);
    let (hair_materials, beard_materials) = (words.names()?, words.names()?);
    let mut faces = vec![];
    for _ in 0..words.number::<usize>()? {
        let material = words.text()?.to_owned();
        let tint = color(words.text()?)?;
        let (hairs, colors): (usize, usize) = (words.number()?, words.number()?);
        let (mut hair, mut hair_colors) = (vec![], vec![]);
        for _ in 0..hairs {
            hair.push(words.text()?.to_owned());
        }
        for _ in 0..colors {
            hair_colors.push(color(words.text()?)?);
        }
        faces.push(Face { material, color: tint, hair, hair_colors });
    }
    let voices: usize = words.number()?;
    words.skip(voices * 2)?;
    let skeleton = words.text()?.to_owned();
    let scale = words.number()?;
    // Blood particles, then constraints between face sliders.
    words.skip(2)?;
    for _ in 0..words.number::<usize>()? {
        words.skip(2)?;
        let pairs: usize = words.number()?;
        words.skip(pairs * 2)?;
    }
    Ok(Skin {
        name,
        flags,
        body,
        calf,
        hand,
        head,
        keys,
        hair,
        beards,
        hair_materials,
        beard_materials,
        faces,
        skeleton,
        scale,
    })
}

pub(crate) fn skins(text: &str) -> Result<Vec<Skin>> {
    let mut words = Words::new(text);
    if [words.text()?, words.text()?, words.text()?] != ["skins_file", "version", "1"] {
        return format("not a version 1 skin table");
    }
    let count: usize = words.number()?;
    (0..count).map(|_| skin(&mut words)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_item_says_where_it_is_carried_and_what_is_left_there() {
        let text = " itm_sword Sword Sword 2  sword 0  sheath 3458764513820540928  4259842 34628173824 163 155668 1.500000 100 0 0 0 0 0 99 0 95 0 0 28 27\n itm_short Short Short 1  short 0  2\n";
        let [sword, short] = &items(text).unwrap()[..] else { panic!() };
        // The left hip is place 1, and the bit for an empty holster is set.
        assert_eq!((sword.carries, sword.keeps_sheath, sword.length), (1, true, 0.95));
        assert_eq!((&*sword.mesh, sword.sheath.as_deref()), ("sword", Some("sheath")));
        // A line that ends early is an item that nobody can carry.
        assert_eq!((short.carries, short.length, &short.sheath), (0, 0.0, &None));
    }
}
