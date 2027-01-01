//! Everything that scripts can see and change, as plain data.

use crate::{
    campaign::Campaign,
    clock::Twister,
    objects::Objects,
    text::{Fill, REGISTERS},
    triggers::{Place, Watch},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// A place and a direction. Numbers are as wide as in the original.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Position {
    /// Metres.
    pub place: [f32; 3],
    /// Right, front and up.
    pub axes: [[f32; 3]; 3],
}

impl Default for Position {
    fn default() -> Self {
        Self { place: [0.0; 3], axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] }
    }
}

/// What has slots. The order is that of saved games, so new kinds come last.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(usize)]
pub enum Kind {
    Troop,
    Party,
    Faction,
    Scene,
    Template,
    Agent,
    Quest,
    Item,
    Player,
    Team,
    Prop,
}

impl Kind {
    pub(crate) const COUNT: usize = 11;

    /// What one of them is called.
    pub(crate) fn names(self) -> (&'static str, &'static str) {
        match self {
            Self::Troop => ("troop", "兵种"),
            Self::Party => ("party", "队伍"),
            Self::Faction => ("faction", "势力"),
            Self::Scene => ("scene", "场景"),
            Self::Template => ("party template", "队伍模板"),
            Self::Agent => ("agent", "单位"),
            Self::Quest => ("quest", "任务"),
            Self::Item => ("item", "物品"),
            Self::Player => ("player", "玩家"),
            Self::Team => ("team", "队"),
            Self::Prop => ("prop", "场景物件"),
        }
    }
}

/// The slots of all things of one kind. One that nobody has written is 0.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Vec<Vec<i64>>", into = "Vec<Vec<i64>>")]
pub struct Slots {
    things: Vec<Vec<i64>>,
    /// How many there are of all things together.
    count: usize,
}

/// Slots that all things of a kind may have together. A broken script must not ask for all the memory there
/// is, and Native has some 100,000 for its troops.
const MOST_SLOTS: usize = 1 << 23;

impl From<Vec<Vec<i64>>> for Slots {
    fn from(things: Vec<Vec<i64>>) -> Self {
        Self { count: things.iter().map(Vec::len).sum(), things }
    }
}

impl From<Slots> for Vec<Vec<i64>> {
    fn from(slots: Slots) -> Self {
        slots.things
    }
}

impl Slots {
    /// How many things there are.
    pub(crate) fn things(&self) -> usize {
        self.things.len()
    }

    /// Says how many things there are. Nobody can write slots of one that is not there.
    pub fn room(&mut self, count: usize) {
        self.things.resize(count, vec![]);
        self.count = self.things.iter().map(Vec::len).sum();
    }

    /// Something new begins with empty slots.
    pub(crate) fn begin(&mut self, thing: usize, count: usize) {
        self.things.resize(count.max(self.things.len()), vec![]);
        if let Some(slots) = self.things.get_mut(thing) {
            self.count -= slots.len();
            *slots = vec![];
        }
    }

    pub fn get(&self, thing: i64, slot: i64) -> i64 {
        let slots = usize::try_from(thing).ok().and_then(|thing| self.things.get(thing));
        let slot = usize::try_from(slot).ok().and_then(|slot| slots?.get(slot));
        slot.copied().unwrap_or(0)
    }

    /// How many slots have to be made to write this one, if there is room for them.
    pub(crate) fn lacks(&self, thing: i64, slot: i64, value: i64) -> usize {
        let slots = usize::try_from(thing).ok().and_then(|thing| self.things.get(thing));
        let (Some(slots), Ok(slot)) = (slots, usize::try_from(slot)) else { return 0 };
        let more = slot.saturating_add(1).saturating_sub(slots.len());
        if value == 0 || more > MOST_SLOTS - self.count { 0 } else { more }
    }

    pub fn set(&mut self, thing: i64, slot: i64, value: i64) {
        let slots = usize::try_from(thing).ok().and_then(|thing| self.things.get_mut(thing));
        let (Some(slots), Ok(slot)) = (slots, usize::try_from(slot)) else { return };
        if slot >= slots.len() {
            let more = slot - slots.len() + 1;
            if value == 0 || more > MOST_SLOTS - self.count {
                return;
            }
            self.count += more;
            slots.resize(slot + 1, 0);
        }
        slots[slot] = value;
    }
}

/// The state of a game.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub registers: Vec<i64>,
    pub strings: Vec<String>,
    pub positions: Vec<Position>,
    /// Registers for numbers with digits behind the point.
    #[serde(with = "bits")]
    pub floats: Vec<f32>,
    pub globals: Vec<i64>,
    /// How many units make one when numbers with digits behind the point are given as whole ones.
    pub multiplier: i64,
    pub slots: Vec<Slots>,
    /// Where the random numbers have got to.
    pub random: u64,
    pub player_name: String,
    pub player_is_female: bool,
    /// Whether messages are shown at present.
    pub show_messages: bool,
    /// Triggers that run only once and have done so.
    pub spent: BTreeSet<(Place, u32)>,
    /// Triggers that wait for some time to pass. All others are ready.
    #[serde(with = "crate::campaign::pairs")]
    pub watches: BTreeMap<(Place, u32), Watch>,
    /// What the clock of the game stands at, and where it stood when each timer began.
    pub milliseconds: f64,
    /// The same of a clock that only goes on in battles and visits.
    pub mission_milliseconds: f64,
    pub timers: Vec<f64>,
    /// Timers that go by the clock of the game. All others go by that of battles and visits.
    pub timers_of_game: BTreeSet<usize>,
    /// The second kind of random numbers, once a script has asked for it.
    pub twister: Option<Twister>,
    /// What the last script that did so has returned with `return_values`.
    pub returned: Vec<i64>,
    /// Dictionaries and arrays.
    pub objects: Objects,
    pub campaign: Campaign,
}

/// Numbers bit by bit. JSON has no word for what comes of a division by 0.
mod bits {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(list: &[f32], to: S) -> Result<S::Ok, S::Error> {
        to.collect_seq(list.iter().map(|number| number.to_bits()))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<f32>, D::Error> {
        Ok(Vec::deserialize(from)?.into_iter().map(f32::from_bits).collect())
    }
}

impl Default for State {
    fn default() -> Self {
        Self {
            registers: vec![0; REGISTERS],
            strings: vec![String::new(); REGISTERS],
            positions: vec![Position::default(); REGISTERS],
            floats: vec![0.0; REGISTERS],
            globals: vec![],
            multiplier: 100,
            slots: vec![Slots::default(); Kind::COUNT],
            random: 0x2545_f491_4f6c_dd1d,
            player_name: String::new(),
            player_is_female: false,
            show_messages: true,
            spent: BTreeSet::new(),
            watches: BTreeMap::new(),
            milliseconds: 0.0,
            mission_milliseconds: 0.0,
            timers_of_game: BTreeSet::new(),
            timers: vec![0.0; REGISTERS],
            twister: None,
            returned: vec![],
            objects: Objects::default(),
            campaign: Campaign::default(),
        }
    }
}

impl State {
    pub fn slots(&self, kind: Kind) -> &Slots {
        &self.slots[kind as usize]
    }

    pub fn slots_mut(&mut self, kind: Kind) -> &mut Slots {
        &mut self.slots[kind as usize]
    }

    /// The next random number, by xorshift with a multiplication at the end.
    pub(crate) fn draw(&mut self) -> u64 {
        self.random ^= self.random >> 12;
        self.random ^= self.random << 25;
        self.random ^= self.random >> 27;
        self.random.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    /// A number from 0 up to below 1.
    pub(crate) fn dice(&mut self) -> f64 {
        (self.draw() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// One number from `low` up to below `high`. If there is none, it is `low`.
    pub fn random_between(&mut self, low: i64, high: i64) -> i64 {
        let wide = high.wrapping_sub(low);
        if high <= low {
            return low;
        }
        // Wide enough that nobody notices that some come up more often, by one in many millions.
        let share = (u128::from(self.draw()) * wide as u128) >> 64;
        low.wrapping_add(share as i64)
    }
}

impl Fill for State {
    fn register(&self, number: usize) -> i64 {
        self.registers.get(number).copied().unwrap_or(0)
    }

    fn string(&self, number: usize) -> &str {
        self.strings.get(number).map_or("", String::as_str)
    }

    fn player(&self) -> &str {
        &self.player_name
    }

    fn female(&self) -> bool {
        self.player_is_female
    }
}
