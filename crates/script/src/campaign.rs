//! What a campaign consists of: troops, parties, factions and quests, and the parts of a module that never
//! change.

use crate::{
    armies::Override,
    faces::Face,
    looks::Looks,
    map::Map,
    shown::Shown,
    travel::{Aim, Battle, Rest},
};
use openwarband_module::{Folder, Problem, Row, Settings, Table, Translation, Value, read};
use openwarband_screens::Opened;
use openwarband_words::say;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};

/// The places that a troop wears or carries at hand. Behind them comes the baggage.
pub use openwarband_assets::AT_HAND;

/// An item that somebody has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Thing {
    pub item: i64,
    pub modifier: i64,
    /// How much is left of it, such as arrows, portions, or what a shield can still take. 0 stands for all of it, and
    /// [`SPENT`] for nothing.
    pub amount: i64,
}

/// What [`Thing::amount`] says of a quiver without arrows.
pub(crate) const SPENT: i64 = -1;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Troop {
    pub name: String,
    pub plural: String,
    pub flags: i64,
    pub faction: i64,
    pub level: i64,
    pub experience: i64,
    pub gold: i64,
    pub attributes: Vec<i64>,
    pub skills: Vec<i64>,
    pub proficiencies: Vec<i64>,
    /// The part of the next point of each of them that somebody has got already by using his weapons.
    pub practice: [f32; 7],
    /// Places may be empty.
    pub things: Vec<Option<Thing>>,
    pub upgrades: [i64; 2],
    pub age: i64,
    /// Hundredths of its health that it has lost.
    pub hurt: i64,
    /// The division that it fights in.
    pub class: i64,
    /// Whether the player can read about them.
    pub known: bool,
    /// For attributes, skills and proficiencies, still to be given out.
    pub points: [i64; 3],
    /// Two of them: ordinary soldiers have something in between.
    pub faces: [Face; 2],
    /// It puts on whatever it gets.
    pub equips_itself: bool,
}

const HERO: i64 = 0x10;

/// What the party of the player begins with.
const PLAYER_AGGRESSIVENESS: i64 = 8;

impl Troop {
    pub fn is_hero(&self) -> bool {
        self.flags & HERO != 0
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stack {
    pub troop: i64,
    pub count: i64,
    pub wounded: i64,
    /// What all of them together have beyond their level.
    pub experience: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Party {
    pub active: bool,
    pub name: String,
    pub flags: i64,
    pub template: i64,
    pub faction: i64,
    /// On the map, and how high the ground is there.
    pub place: [f32; 3],
    pub members: Vec<Stack>,
    pub prisoners: Vec<Stack>,
    pub behaviour: i64,
    pub object: i64,
    pub target: [f32; 2],
    pub patrol_radius: i64,
    pub initiative: i64,
    pub helpfulness: i64,
    pub courage: i64,
    pub aggressiveness: i64,
    /// From 0 to 100.
    pub morale: f64,
    pub icon: i64,
    /// An icon above it, how far it goes up and down, and how fast it does that, turns and fades.
    pub extra_icon: Option<[i64; 5]>,
    pub attached_to: Option<i64>,
    /// The town it has gone into. That happens while time passes on the map: one that a script has attached
    /// to a town is not in it yet.
    pub inside: Option<i64>,
    pub banner: i64,
    /// The places that it still goes to, the next one last, and the way that it faces: radians to the left of
    /// north.
    pub route: Vec<[f32; 2]>,
    pub facing: f32,
    /// What has made it forget for a while what it was told to do: a behaviour, and whom it is about.
    pub turned_to: Option<(i64, i64)>,
    /// Where it goes for what it does now, such as on patrol.
    pub heads_to: Option<[f32; 2]>,
    /// Hours at which it thinks again, looks where to go, and takes the next turn, and how long it has thought before.
    pub thinks_at: f64,
    pub plans_at: f64,
    pub turns_at: f64,
    pub pause: f32,
    /// Where it goes beside somebody.
    pub beside: Option<[f32; 2]>,
    /// Units an hour on good ground by day, and what the module makes of that, in hundredths.
    pub speed: f32,
    pub share: i64,
    /// The player sees it, and how much of it, from 0 to 1.
    pub seen: bool,
    pub opacity: f32,
    /// It is attached to another one only for a battle.
    pub helps: bool,
    pub is_bandit: bool,
    /// The hour until which it lets the player be.
    pub ignores_player_until: f64,
    pub ignored_with_player: i64,
    /// How much bandits like it, in hundredths.
    pub attraction: i64,
    /// Smoke, fire and so on above it.
    pub particles: Vec<i64>,
    /// What can be taken from it when it is beaten.
    pub gold: i64,
    pub remark: String,
    pub marshal: bool,
    pub known: bool,
}

impl Default for Party {
    fn default() -> Self {
        Self {
            active: true,
            name: String::new(),
            flags: 0,
            template: 0,
            faction: 0,
            place: [0.0; 3],
            members: vec![],
            prisoners: vec![],
            behaviour: 0,
            object: 0,
            target: [0.0; 2],
            patrol_radius: 10,
            initiative: 100,
            helpfulness: 100,
            courage: 0,
            aggressiveness: 0,
            morale: 70.0,
            icon: 0,
            extra_icon: None,
            attached_to: None,
            inside: None,
            banner: 0,
            route: vec![],
            facing: 0.0,
            turned_to: None,
            heads_to: None,
            thinks_at: 0.0,
            plans_at: 0.0,
            turns_at: 0.0,
            pause: 0.0,
            beside: None,
            speed: 0.0,
            share: 100,
            seen: false,
            opacity: 0.0,
            helps: false,
            is_bandit: false,
            ignores_player_until: 0.0,
            ignored_with_player: 0,
            attraction: 0,
            particles: vec![],
            gold: 0,
            remark: String::new(),
            marshal: false,
            known: false,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Faction {
    pub name: String,
    pub color: i64,
    /// What it thinks of every faction, in hundredths.
    pub relations: Vec<i64>,
    pub known: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Quest {
    /// The two texts for the player, as they were when a script has filled them in.
    pub title: String,
    pub text: String,
    /// Who has given it.
    pub giver: i64,
    /// It stands in the list of the player.
    pub active: bool,
    /// How it has ended. This stays until somebody gives it again.
    pub succeeded: bool,
    pub failed: bool,
    pub concluded: bool,
    /// It has been completed.
    pub finished: bool,
    /// How much of it is done, in hundredths, as a script has said.
    #[serde(default)]
    pub progression: i64,
    /// The player can read about it.
    pub known: bool,
}

/// What a note is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum About {
    Troop,
    Faction,
    Party,
    Quest,
    /// A page of the module about something else.
    Info,
}

/// Where the player goes when the next battle or visit begins.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Next {
    pub scene: i64,
    pub mission: i64,
    pub entry: i64,
    /// The menu whose options the passages of the scene lead to, by their numbers.
    pub passages: Option<i64>,
}

/// So many people of a troop who wait to come into a scene.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Visiting {
    pub troop: i64,
    pub count: i64,
    /// Another team and another group than those of their record, where several people play.
    pub team: Option<i32>,
    pub group: Option<i32>,
}

/// Those whom scripts have named for a record of a mission. Whoever was named last comes first, and nobody comes twice.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Visitors {
    pub groups: Vec<Visiting>,
}

/// A line of the log.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Line {
    pub hours: f64,
    pub text: String,
    /// Red, green and blue.
    pub color: Option<u32>,
    /// The day as the module writes it.
    pub date: String,
}

impl Line {
    fn bytes(&self) -> usize {
        self.text.len() + self.date.len()
    }
}

/// Lines and bytes that the log keeps. The oldest ones go first.
const LOG: (usize, usize) = (1 << 14, 1 << 23);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(from = "Vec<Line>", into = "Vec<Line>")]
pub struct Log {
    lines: VecDeque<Line>,
    bytes: usize,
}

impl Log {
    pub fn iter(&self) -> impl Iterator<Item = &Line> {
        self.lines.iter()
    }

    pub(crate) fn add(&mut self, line: Line) {
        self.bytes += line.bytes();
        self.lines.push_back(line);
        while self.lines.len() > LOG.0 || self.bytes > LOG.1 {
            self.bytes -= self.lines.pop_front().map_or(0, |line| line.bytes());
        }
    }
}

impl From<Vec<Line>> for Log {
    fn from(lines: Vec<Line>) -> Self {
        let mut log = Self::default();
        lines.into_iter().for_each(|line| log.add(line));
        log
    }
}

impl From<Log> for Vec<Line> {
    fn from(log: Log) -> Self {
        log.lines.into()
    }
}

/// A map whose keys are pairs, as a list of keys and values.
pub(crate) mod pairs {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use std::collections::BTreeMap;

    pub fn serialize<K: Serialize, V: Serialize, S: Serializer>(
        map: &BTreeMap<K, V>,
        to: S,
    ) -> Result<S::Ok, S::Error> {
        to.collect_seq(map)
    }

    pub fn deserialize<
        'de,
        K: Deserialize<'de> + Ord,
        V: Deserialize<'de>,
        D: Deserializer<'de>,
    >(
        from: D,
    ) -> Result<BTreeMap<K, V>, D::Error> {
        Ok(Vec::<(K, V)>::deserialize(from)?.into_iter().collect())
    }
}

/// Pages about something else than people, places and so on.
const MOST_PAGES: usize = 1 << 10;

/// Notes that there may be of one thing.
const NOTES: i64 = 16;

/// Bytes that all notes may have together.
const MOST_NOTES: usize = 1 << 26;

/// One paragraph of what the player can read about something.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Note {
    pub text: String,
    /// When it was written, if the player is told how old it is.
    pub hours: Option<f64>,
}

/// What the player can read about people, places and so on.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(from = "SavedNotes", into = "SavedNotes")]
pub struct Notes {
    /// By what they are about, the number of it, and their own number.
    texts: BTreeMap<(About, i64, i64), Note>,
    bytes: usize,
    /// The tableau material that draws the picture of a page.
    pictures: BTreeMap<(About, i64), i64>,
}

/// Notes as they stand in a saved game.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct SavedNotes {
    texts: Vec<(About, i64, i64, Note)>,
    pictures: Vec<(About, i64, i64)>,
}

impl From<Notes> for SavedNotes {
    fn from(notes: Notes) -> Self {
        let text = |((about, which, number), text)| (about, which, number, text);
        let picture = |((about, which), tableau)| (about, which, tableau);
        Self {
            texts: notes.texts.into_iter().map(text).collect(),
            pictures: notes.pictures.into_iter().map(picture).collect(),
        }
    }
}

impl From<SavedNotes> for Notes {
    fn from(saved: SavedNotes) -> Self {
        let mut notes = Self::default();
        for (about, which, number, text) in saved.texts {
            // There are no more than fit, unless somebody has made the file longer.
            notes.set(about, which, number, text);
        }
        for (about, which, tableau) in saved.pictures {
            notes.set_picture(about, which, tableau);
        }
        notes
    }
}

impl Notes {
    pub fn get(&self, about: About, which: i64, number: i64) -> Option<&Note> {
        self.texts.get(&(about, which, number))
    }

    pub fn picture(&self, about: About, which: i64) -> Option<i64> {
        self.pictures.get(&(about, which)).copied()
    }

    pub(crate) fn set_picture(&mut self, about: About, which: i64, tableau: i64) {
        self.pictures.insert((about, which), tableau);
    }

    /// False if there is no room for it.
    pub(crate) fn set(&mut self, about: About, which: i64, number: i64, note: Note) -> bool {
        if !(0..NOTES).contains(&number) {
            return true;
        }
        let place = (about, which, number);
        self.bytes -= self.texts.remove(&place).map_or(0, |old| old.text.len());
        // An empty one is as good as none.
        if note.text.is_empty() {
            return true;
        }
        if self.bytes + note.text.len() > MOST_NOTES {
            return false;
        }
        self.bytes += note.text.len();
        self.texts.insert(place, note);
        true
    }
}

/// Parties that there may be at a time, and kinds of members or prisoners that one may have. Large modules
/// have some thousand and some dozen.
pub(crate) const MOST_PARTIES: usize = 1 << 14;
pub(crate) const MOST_STACKS: usize = 1 << 9;

/// The state of a campaign.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Campaign {
    pub troops: Vec<Troop>,
    /// By their numbers. A party that is gone leaves its place empty.
    pub parties: Vec<Party>,
    /// How many of them the module has. The others came later.
    pub own_parties: usize,
    pub factions: Vec<Faction>,
    pub quests: Vec<Quest>,
    pub notes: Notes,
    /// How likely merchants have an item, in hundredths.
    pub offered: Vec<i64>,
    /// How good the things are that merchants get: 100 is as usual.
    pub goods_quality: i64,
    /// Hundredths of the usual price. The first number is 0 for an item, and 1 for a kind of items.
    #[serde(with = "pairs")]
    pub price_rates: BTreeMap<(i64, i64), i64>,
    /// The party that the player leads.
    pub main_party: i64,
    /// Where troops live whom scripts have put somewhere else than `troops.txt` does: the scene in the lowest 16 bits, and
    /// its entry point in the next 8. 0 is the first point of the first scene, as in the original.
    pub homes: BTreeMap<i64, i64>,
    /// The place on land next to where the player's ship is going.
    pub landing: Option<[f32; 2]>,
    /// Where the player is on his way to, and whether he waits.
    pub aim: Option<Aim>,
    pub rest: Option<Rest>,
    pub battles: Vec<Battle>,
    /// How many parties of each template there have been, how many were beaten, and how many by the player.
    pub template_counts: BTreeMap<i64, [i64; 3]>,
    /// From 0 to 100. They change a little from hour to hour.
    pub clouds: f64,
    pub haze: f64,
    /// How hungry the party of the player is, from 0 to 1, if its food is not left to the scripts.
    pub hunger: f64,
    pub allows_ironman: bool,
    /// Milliseconds that were played, and the same times how hard the game was then.
    pub(crate) rated: [f64; 2],
    /// Numbers that are kept for achievements.
    #[serde(with = "pairs")]
    pub achievements: BTreeMap<(i64, i64), i64>,
    /// What the divisions of the player's army are called, if they have other names than usual.
    pub class_names: BTreeMap<i64, String>,
    /// Hours since the campaign has begun.
    pub hours: f64,
    /// How far from another party a new one may be.
    pub spawn_radius: i64,
    /// Between which hundredths new parties have their members.
    pub spawn_size: [i64; 2],
    pub next: Next,
    /// What scripts have changed in the records of mission templates, by the template and the record.
    #[serde(with = "pairs")]
    pub overrides: BTreeMap<(i64, i64), Override>,
    /// The advantage that the player has in the next battle.
    pub advantage: i64,
    /// What stays the same in this campaign from one visit to the next is drawn from it: from 0 up to below 32768.
    pub seed: i64,
    /// What the faces and the things of the first soldiers of the player are drawn from.
    pub(crate) own_dna: Looks,
    /// The troop that the player plays, and what the last mission has come to.
    pub player_troop: i64,
    pub mission_result: i64,
    /// The scene whose visitors are being changed.
    pub visited: i64,
    /// Who will be in scenes: by the scene, and the record of the mission template that brings them in.
    #[serde(with = "pairs")]
    pub visitors: BTreeMap<(i64, i64), Visitors>,
    /// What the faces and the things of the soldiers among them are drawn from, if a script has said it. It stays after they
    /// have come, until a script names others without it.
    #[serde(with = "pairs")]
    pub visitor_dna: BTreeMap<(i64, i64), i64>,
    /// What the player can read again later.
    pub log: Log,
    /// What the player has in front of him.
    pub shown: Shown,
    /// The things of the player as they were when the mission began that goes on. He gets them back behind it. What is
    /// gone for good is gone from these.
    pub(crate) kept: Option<Vec<Option<Thing>>>,
}

/// A kind of item.
#[derive(Clone, Debug, Default)]
pub struct Item {
    pub name: String,
    pub plural: String,
    /// The first one of its shapes.
    pub mesh: String,
    pub flags: i64,
    pub value: i64,
    pub abundance: i64,
    pub difficulty: i64,
    /// A bit for each modifier that it may have.
    pub modifiers: i64,
    /// The damage, and above it how it hurts.
    pub thrust: i64,
    pub swing: i64,
    /// By `itcf_` in `header_items.py`.
    pub capabilities: i64,
    pub weight: f64,
    pub head_armor: i64,
    pub body_armor: i64,
    pub leg_armor: i64,
    pub hit_points: i64,
    pub speed: i64,
    pub missile_speed: i64,
    pub length: i64,
    pub ammo: i64,
    /// Who has it. Nobody means everybody.
    pub factions: Vec<i64>,
}

impl Item {
    /// The lowest byte of the flags.
    pub fn kind(&self) -> i64 {
        self.flags & 0xff
    }
}

#[derive(Clone, Debug, Default)]
pub struct Skill {
    pub name: String,
    pub text: String,
    pub flags: i64,
    /// The highest level.
    pub most: i64,
}

/// Parties that can be made.
#[derive(Clone, Debug, Default)]
pub struct Template {
    pub name: String,
    pub flags: i64,
    pub faction: i64,
    /// Courage in the first four bits, and aggressiveness in the next four.
    pub personality: i64,
    /// Troop, least and most of it, and flags.
    pub members: Vec<[i64; 4]>,
}

/// What things are called in the tables, in their order.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Names {
    pub troops: Vec<String>,
    pub parties: Vec<String>,
    pub templates: Vec<String>,
    pub factions: Vec<String>,
    pub items: Vec<String>,
    pub quests: Vec<String>,
    pub scenes: Vec<String>,
    /// No saved game depends on the order of these.
    #[serde(skip)]
    pub menus: Vec<String>,
    pub globals: Vec<String>,
}

/// What a module says once and for all.
#[derive(Clone, Debug, Default)]
pub struct Data {
    pub names: Names,
    pub map: Map,
    pub items: Vec<Item>,
    pub skills: Vec<Skill>,
    pub templates: Vec<Template>,
    /// Title and text of each quest, with places to fill in.
    pub quests: Vec<[String; 2]>,
    pub presentations: Vec<Opened>,
    /// The mesh of each icon of the map.
    pub icons: Vec<String>,
    /// The names of the sounds of `sounds.txt`.
    pub sounds: Vec<String>,
    /// How large people with each skin of `skins.txt` are.
    pub skins: Vec<f32>,
    pub missions: Vec<crate::battle::Template>,
    /// Where each troop lives: a scene, and from the 17th bit on an entry point there.
    pub sites: Vec<i64>,
    /// What `module.ini` and `module_config.ini` say, by their names.
    pub settings: BTreeMap<String, String>,
    /// The `sf_` flags of each scene.
    pub scene_flags: Vec<i64>,
    /// The troops whose things are in the chests of each scene, by the entry numbers of the chests.
    pub chests: Vec<Vec<i64>>,
    /// How high the water stands in each scene.
    pub water: Vec<f64>,
    /// The codes that their grounds are made from.
    pub terrain: Vec<String>,
    /// Price and frequency of each modifier of items, compared with a plain one. The game has them beside its
    /// modules.
    pub modifiers: Vec<[f64; 2]>,
    /// The name of each modifier in the language files, and what it makes of the name of an item, such as `Rusty %s`.
    pub modifier_names: Vec<[String; 2]>,
    /// Titles of the pages about other things.
    pub pages: Vec<String>,
    /// What `module_config.ini` says, by sections and names.
    pub sections: BTreeMap<[String; 2], String>,
    /// The same as in `settings` for `game_variables.txt`.
    pub game_variables: BTreeMap<String, String>,
}

impl Data {
    /// What a thing costs with its modifier, before anybody has set a rate.
    pub(crate) fn price(&self, thing: Thing) -> f64 {
        let item = usize::try_from(thing.item).ok().and_then(|item| self.items.get(item));
        let modifier = usize::try_from(thing.modifier).ok();
        let modifier =
            modifier.and_then(|at| self.modifiers.get(at)).map_or(1.0, |[price, _]| *price);
        item.map_or(0.0, |item| item.value as f64 * modifier)
    }
}

/// Texts are written without spaces.
pub(crate) fn words(row: &Row, field: &str) -> String {
    row.text(field).map(|text| text.show().replace('_', " ")).unwrap_or_default()
}

/// Flags may use all 64 bits.
pub(crate) fn whole(row: &Row, field: &str) -> i64 {
    match row.get(field) {
        Some(Value::Whole(number)) => *number,
        Some(Value::Large(number)) => *number as i64,
        other => {
            debug_assert!(other.is_some(), "the table has no field `{field}`");
            0
        }
    }
}

/// Opens a table of the module in this folder.
pub(crate) fn open(folder: &Folder, file: &str) -> Result<Table, Problem> {
    folder.table(file)
}

/// Opens a file that is laid out as this table.
fn open_as(folder: &Folder, table: &str, file: &str) -> Result<Table, Problem> {
    let bytes = folder.read(file).map_err(|error| {
        Problem::new(0, say!("it cannot be read: {error}", "读不了：{error}")).in_file(file)
    })?;
    read(table, bytes)
}

/// The same, with its texts in another language.
pub(crate) fn translated(
    folder: &Folder,
    file: &str,
    translation: &Translation,
) -> Result<Table, Problem> {
    let mut table = open(folder, file)?;
    translation.apply(file, &mut table);
    Ok(table)
}

/// Skills are packed four bits each, eight in a number.
fn skills(row: &Row) -> Vec<i64> {
    let packed = row.rows("skills").iter().map(|word| whole(word, "points"));
    packed.flat_map(|word| (0..8).map(move |at| word >> (at * 4) & 15)).collect()
}

/// Two faces of four numbers each.
fn faces(row: &Row) -> [Face; 2] {
    let keys: Vec<_> = row.rows("faces").iter().map(|row| whole(row, "key") as u64).collect();
    let key = |at: usize| keys.get(at).copied().unwrap_or(0);
    [0, 4].map(|first| Face([first, first + 1, first + 2, first + 3].map(key)))
}

/// Reads `Data/item_modifiers.txt` of the game that the module is in: a name, a text, the price and the
/// frequency on each line. Without it, all modifiers are alike.
fn modifiers(folder: &Folder) -> (Vec<[f64; 2]>, Vec<[String; 2]>) {
    const FILE: &str = "Data/item_modifiers.txt";
    let over = folder.over().any(|(name, _)| name.eq_ignore_ascii_case(FILE));
    let text = if over { folder.read(FILE) } else { std::fs::read(folder.game().join(FILE)) };
    let text = text.unwrap_or_default();
    let text = String::from_utf8_lossy(&text);
    let lines = text.lines().filter_map(|line| {
        let mut words = line.split_whitespace().rev().map_while(|word| word.parse::<f64>().ok());
        let (frequency, price) = (words.next()?, words.next()?);
        let numbers =
            [price, frequency].map(|n| if n.is_finite() { n.clamp(0.0, 1e6) } else { 1.0 });
        let mut words = line.split_whitespace();
        let [name, text] = [words.next(), words.next()].map(Option::unwrap_or_default);
        Some((numbers, [name.to_owned(), text.replace('_', " ")]))
    });
    lines.take(64).unzip()
}

fn troop(row: &Row) -> Troop {
    let things = row.rows("items").iter().map(|thing| {
        let item = whole(thing, "item");
        let modifier = whole(thing, "modifier");
        (item >= 0).then_some(Thing { item, modifier, amount: 0 })
    });
    // Everything lies in the baggage first.
    let things = std::iter::repeat_n(None, AT_HAND).chain(things).collect();
    Troop {
        name: words(row, "name"),
        plural: words(row, "plural"),
        flags: whole(row, "flags"),
        faction: whole(row, "faction"),
        level: whole(row, "level").max(1),
        attributes: ["strength", "agility", "intelligence", "charisma"]
            .map(|name| whole(row, name))
            .to_vec(),
        skills: skills(row),
        proficiencies: row.rows("proficiencies").iter().map(|row| whole(row, "points")).collect(),
        practice: [0.0; 7],
        things,
        upgrades: [whole(row, "upgrade"), whole(row, "other_upgrade")],
        faces: faces(row),
        ..Troop::default()
    }
}

/// The flag of a party that is not on the map.
pub(crate) const DISABLED: i64 = 0x100;
/// Its icon is part of the flags.
pub(crate) const ICON: i64 = 0xff;

/// `banditness` in `header_parties.py`, in the personality of a party.
pub(crate) const BANDIT: i64 = 0x100;

/// Behind each member of a party in the table stands whether it is a prisoner.
const PRISONER: i64 = 1;

fn party(row: &Row, map: &Map) -> Party {
    let stack = |member: &&Row| Stack {
        troop: whole(member, "troop"),
        count: whole(member, "count"),
        wounded: whole(member, "wounded"),
        experience: 0,
    };
    // Whoever stands behind a prisoner is one as well.
    let people = row.rows("members");
    let is_prisoner = |row: &Row| whole(row, "flags") & PRISONER != 0;
    let free = people.iter().position(is_prisoner).unwrap_or(people.len());
    let stacks = |rows: &[Row]| rows.iter().map(|row| stack(&row)).collect();
    let place = |x: &str, y: &str| [x, y].map(|name| row.real(name).unwrap_or(0.0) as f32);
    Party {
        name: words(row, "name"),
        flags: whole(row, "flags"),
        icon: whole(row, "flags") & ICON,
        courage: whole(row, "personality") & 15,
        aggressiveness: whole(row, "personality") >> 4 & 15,
        is_bandit: whole(row, "personality") & BANDIT != 0,
        // Cargo stands in the flags, and thirty of it are all that bandits could wish for.
        attraction: (whole(row, "flags") >> 48 & 0xff) * 100 / 30,
        template: whole(row, "template"),
        faction: whole(row, "faction"),
        place: map.stand(place("x", "y")),
        members: stacks(&people[..free]),
        prisoners: stacks(&people[free..]),
        behaviour: whole(row, "behavior"),
        object: whole(row, "target"),
        target: place("target_x", "target_y"),
        facing: row.real("bearing").unwrap_or(0.0) as f32,
        ..Party::default()
    }
}

impl Campaign {
    /// As it is before the first script of a new game runs.
    pub(crate) fn open(
        folder: &Folder,
        translation: &Translation,
    ) -> Result<(Self, Data), Problem> {
        Self::open_with(folder, translation, ["", ""])
    }

    /// The same, but one of the tables is read from another file.
    pub(crate) fn open_with(
        folder: &Folder,
        translation: &Translation,
        [table, other]: [&str; 2],
    ) -> Result<(Self, Data), Problem> {
        let rows = |file: &str, list: &str| -> Result<Vec<Row>, Problem> {
            let mut own = open_as(folder, file, if file == table { other } else { file })?;
            translation.apply(file, &mut own);
            Ok(own.rows(list).to_vec())
        };
        let names = |file: &str, list: &str, field: &str| -> Result<Vec<String>, Problem> {
            let name = |row: &Row| row.text(field).map(|text| text.show().into_owned());
            Ok(rows(file, list)?.iter().map(|row| name(row).unwrap_or_default()).collect())
        };
        let faction = |row: &Row| Faction {
            name: words(row, "name"),
            color: whole(row, "color"),
            relations: (row.rows("relations").iter())
                .map(|row| (row.real("relation").unwrap_or(0.0) * 100.0).round() as i64)
                .collect(),
            known: false,
        };
        let item = |row: &Row| Item {
            name: words(row, "name"),
            plural: words(row, "plural"),
            mesh: (row.rows("meshes").first())
                .and_then(|mesh| Some(mesh.text("mesh")?.show().into_owned()))
                .unwrap_or_default(),
            flags: whole(row, "flags"),
            value: whole(row, "value"),
            abundance: whole(row, "abundance"),
            difficulty: whole(row, "difficulty"),
            modifiers: whole(row, "modifiers"),
            thrust: whole(row, "thrust"),
            swing: whole(row, "swing"),
            capabilities: whole(row, "capabilities"),
            weight: row.real("weight").unwrap_or(0.0),
            head_armor: whole(row, "head_armor"),
            body_armor: whole(row, "body_armor"),
            leg_armor: whole(row, "leg_armor"),
            hit_points: whole(row, "hit_points"),
            speed: whole(row, "speed"),
            missile_speed: whole(row, "missile_speed"),
            length: whole(row, "length"),
            ammo: whole(row, "ammo"),
            factions: row.rows("factions").iter().map(|row| whole(row, "faction")).collect(),
        };
        let template = |row: &Row| Template {
            name: words(row, "name"),
            flags: whole(row, "flags"),
            personality: whole(row, "personality"),
            faction: whole(row, "faction"),
            members: (row.rows("members").iter())
                .filter(|row| whole(row, "troop") >= 0)
                .map(|row| ["troop", "least", "most", "flags"].map(|name| whole(row, name)))
                .collect(),
        };
        // A module without a map has none to move on.
        let map = match folder.has("map.txt") {
            true => Map::read(&open(folder, "map.txt")?),
            false => Map::default(),
        };
        let items: Vec<Item> = rows("item_kinds1.txt", "items")?.iter().map(item).collect();
        let mut parties: Vec<_> =
            rows("parties.txt", "parties")?.iter().map(|row| party(row, &map)).collect();
        // Whatever the file says about the party of the player, others may be afraid of it.
        if let Some(main) = parties.first_mut() {
            (main.courage, main.aggressiveness, main.is_bandit) = (0, PLAYER_AGGRESSIVENESS, false);
        }
        let campaign = Self {
            own_parties: parties.len(),
            parties,
            troops: rows("troops.txt", "troops")?.iter().map(troop).collect(),
            factions: rows("factions.txt", "factions")?.iter().map(faction).collect(),
            quests: vec![Quest::default(); rows("quests.txt", "quests")?.len()],
            offered: vec![100; items.len()],
            spawn_size: [0, 100],
            clouds: 50.0,
            haze: 50.0,
            goods_quality: 100,
            ..Self::default()
        };
        let settings = |file: &str| -> BTreeMap<String, String> {
            let settings = folder.read(file).map(|bytes| Settings::read(&bytes));
            let settings = settings.iter().flat_map(Settings::iter);
            settings
                .map(|(name, value)| (name.show().into_owned(), value.show().into_owned()))
                .collect()
        };
        let (modifiers, modifier_names) = modifiers(folder);
        let data = Data {
            map,
            skills: (rows("skills.txt", "skills")?.iter())
                .map(|row| Skill {
                    name: words(row, "name"),
                    text: words(row, "text"),
                    flags: whole(row, "flags"),
                    most: whole(row, "most"),
                })
                .collect(),
            items,
            templates: rows("party_templates.txt", "templates")?.iter().map(template).collect(),
            quests: (rows("quests.txt", "quests")?.iter())
                .map(|row| ["title", "text"].map(|field| words(row, field)))
                .collect(),
            missions: crate::battle::templates(folder)?,
            sites: rows("troops.txt", "troops")?.iter().map(|row| whole(row, "scene")).collect(),
            presentations: match folder.has("presentations.txt") {
                true => (rows("presentations.txt", "presentations")?.iter().zip(0..))
                    .map(|(row, presentation)| Opened {
                        presentation,
                        flags: whole(row, "flags") as u32,
                        background: whole(row, "mesh"),
                    })
                    .collect(),
                false => vec![],
            },
            icons: match folder.has("map_icons.txt") {
                true => names("map_icons.txt", "icons", "mesh")?,
                false => vec![],
            },
            sounds: match folder.has("sounds.txt") {
                true => names("sounds.txt", "sounds", "id")?,
                false => vec![],
            },
            skins: match folder.has("skins.txt") {
                true => (rows("skins.txt", "skins")?.iter())
                    .map(|row| row.real("scale").filter(|size| *size > 0.0).unwrap_or(1.0) as f32)
                    .collect(),
                false => vec![],
            },
            settings: {
                let mut both = settings("module_config.ini");
                both.extend(settings("module.ini"));
                both
            },
            sections: {
                let config = folder.read("module_config.ini").map(|bytes| Settings::read(&bytes));
                let lines = config.iter().flat_map(Settings::in_sections);
                let owned = |text: &openwarband_module::Text| text.show().into_owned();
                lines
                    .map(|[section, name, value]| ([&section, &name].map(owned), owned(&value)))
                    .collect()
            },
            scene_flags: (rows("scenes.txt", "scenes")?.iter().map(|row| whole(row, "flags")))
                .collect(),
            chests: (rows("scenes.txt", "scenes")?.iter())
                .map(|row| row.rows("chests").iter().map(|chest| whole(chest, "troop")).collect())
                .collect(),
            water: (rows("scenes.txt", "scenes")?.iter())
                .map(|row| row.real("water").unwrap_or(0.0))
                .collect(),
            terrain: (rows("scenes.txt", "scenes")?.iter())
                .map(|row| {
                    row.text("terrain").map(|code| code.show().into_owned()).unwrap_or_default()
                })
                .collect(),
            modifiers,
            modifier_names,
            pages: match folder.has("info_pages.txt") {
                true => {
                    rows("info_pages.txt", "pages")?.iter().map(|r| words(r, "title")).collect()
                }
                false => vec![],
            },
            game_variables: settings("game_variables.txt"),
            names: Names {
                troops: names("troops.txt", "troops", "id")?,
                parties: names("parties.txt", "parties", "id")?,
                templates: names("party_templates.txt", "templates", "id")?,
                factions: names("factions.txt", "factions", "id")?,
                items: names("item_kinds1.txt", "items", "id")?,
                quests: names("quests.txt", "quests", "id")?,
                menus: match folder.has("menus.txt") {
                    true => names("menus.txt", "menus", "id")?,
                    false => vec![],
                },
                scenes: names("scenes.txt", "scenes", "id")?,
                globals: names("variables.txt", "variables", "name")?,
            },
        };
        Ok((campaign, data))
    }

    pub fn troop(&self, number: i64) -> Option<&Troop> {
        self.troops.get(usize::try_from(number).ok()?)
    }

    pub fn troop_mut(&mut self, number: i64) -> Option<&mut Troop> {
        self.troops.get_mut(usize::try_from(number).ok()?)
    }

    /// A party that is there.
    /// The party that the player leads.
    pub fn main(&self) -> Option<&Party> {
        self.party(self.main_party)
    }

    pub fn main_mut(&mut self) -> Option<&mut Party> {
        self.party_mut(self.main_party)
    }

    pub fn party(&self, number: i64) -> Option<&Party> {
        self.parties.get(usize::try_from(number).ok()?).filter(|party| party.active)
    }

    pub fn party_mut(&mut self, number: i64) -> Option<&mut Party> {
        self.parties.get_mut(usize::try_from(number).ok()?).filter(|party| party.active)
    }

    /// Where a party is in the order in which scripts go through them, and the other way round. Those of the
    /// module are in their own order. Behind them come blocks of 16 numbers, each of them backwards. The first
    /// block has only those that the module has left of it.
    fn turn(&self, at: usize) -> usize {
        const BLOCK: usize = 16;
        if at < self.own_parties {
            return at;
        }
        let block = at / BLOCK * BLOCK;
        block.max(self.own_parties) + (block + BLOCK - 1 - at)
    }

    /// Whether there is what a note would be about.
    pub(crate) fn has(&self, about: About, which: i64) -> bool {
        let count = match about {
            About::Party => return self.party(which).is_some(),
            About::Troop => self.troops.len(),
            About::Faction => self.factions.len(),
            About::Quest => self.quests.len(),
            About::Info => MOST_PAGES,
        };
        usize::try_from(which).is_ok_and(|which| which < count)
    }

    /// The next party behind this one, or the first one.
    pub(crate) fn party_after(&self, last: Option<i64>) -> Option<i64> {
        let first = match last {
            Some(last) => self.turn(usize::try_from(last).ok()?) + 1,
            None => 0,
        };
        // The last block may have numbers that nobody has yet.
        (first..self.parties.len().next_multiple_of(16) + 16)
            .map(|at| self.turn(at))
            .find(|at| self.parties.get(*at).is_some_and(|party| party.active))
            .map(|at| at as i64)
    }

    pub fn relation(&self, one: i64, other: i64) -> i64 {
        let of = |number: i64| usize::try_from(number).ok();
        let relations = of(one).and_then(|one| self.factions.get(one));
        let relation = relations.and_then(|faction| faction.relations.get(of(other)?));
        relation.copied().unwrap_or(0)
    }

    pub(crate) fn relate(&mut self, one: i64, other: i64, value: i64) {
        for (one, other) in [(one, other), (other, one)] {
            let (Ok(one), Ok(other)) = (usize::try_from(one), usize::try_from(other)) else {
                return;
            };
            let relations = self.factions.get_mut(one).map(|faction| &mut faction.relations);
            if let Some(relation) = relations.and_then(|relations| relations.get_mut(other)) {
                *relation = value;
            }
        }
    }
}

impl Party {
    /// On the map, and not only there for scripts.
    pub fn is_enabled(&self) -> bool {
        self.active && self.flags & DISABLED == 0
    }

    pub(crate) fn stacks_mut(&mut self, of_prisoners: bool) -> &mut Vec<Stack> {
        if of_prisoners { &mut self.prisoners } else { &mut self.members }
    }

    /// Adds members to the stack of their kind, or to a new one behind the others.
    pub(crate) fn add(stacks: &mut Vec<Stack>, troop: i64, count: i64) {
        if count <= 0 {
            return;
        }
        match stacks.iter_mut().find(|stack| stack.troop == troop) {
            Some(stack) => stack.count = stack.count.saturating_add(count),
            None => Self::insert(stacks, stacks.len(), Stack { troop, count, ..Stack::default() }),
        }
    }

    pub(crate) fn insert(stacks: &mut Vec<Stack>, at: usize, stack: Stack) {
        if stacks.len() < MOST_STACKS {
            stacks.insert(at, stack);
        }
    }

    /// Takes members away, and says how many there were to take.
    pub(crate) fn take(stacks: &mut Vec<Stack>, troop: i64, count: i64) -> i64 {
        let Some(at) = stacks.iter().position(|stack| stack.troop == troop) else { return 0 };
        let stack = &mut stacks[at];
        let taken = count.min(stack.count).max(0);
        stack.count -= taken;
        stack.wounded = stack.wounded.min(stack.count);
        if stack.count == 0 {
            stacks.remove(at);
        }
        taken
    }

    pub fn size(stacks: &[Stack]) -> i64 {
        stacks.iter().fold(0, |sum, stack| sum.saturating_add(stack.count))
    }
}
