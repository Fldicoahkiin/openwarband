//! The movements that people and horses know, as `actions.txt` lists them.

use glam::Vec3;
use openwarband_module::{Row, Table};
use openwarband_table::{Problem, Words, say};
use std::collections::HashMap;

/// Bits that have names.
macro_rules! flags {
    ($(#[$about:meta])* $name:ident { $($(#[$what:meta])* $bit:ident = $value:literal,)* }) => {
        $(#[$about])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
        pub struct $name(pub u32);

        impl $name {
            $($(#[$what])* pub const $bit: Self = Self($value);)*

            /// Whether all bits of the other are set.
            pub const fn has(self, other: Self) -> bool {
                self.0 & other.0 == other.0
            }
        }

        impl std::ops::BitOr for $name {
            type Output = Self;

            fn bitor(self, other: Self) -> Self {
                Self(self.0 | other.0)
            }
        }
    };
}

flags! {
    /// What an action does with the body. `acf_` in `header_animations.py`.
    Flags {
        /// A rider moves in step with his horse.
        SYNCH_WITH_HORSE = 0x1,
        /// The body lies along the ground.
        ALIGN_WITH_GROUND = 0x2,
        /// Somebody on foot leans with the slope as horses do. Only WSE2 has it.
        APPLY_SLOPE = 0x4,
        /// On the lower channel, it keeps the bones of the lower body, whatever the upper one does.
        ENFORCE_LOWER = 0x100,
        /// The same for the lower body and the right arm.
        ENFORCE_RIGHT = 0x200,
        ENFORCE_ALL = 0x400,
        /// He cannot turn. Only WSE has it.
        LOCK_ROTATION = 0x800,
        PARALLELS_FOR_LOOK_SLOPE = 0x1000,
        LOCK_CAMERA = 0x2000,
        /// In the end he stands where the action has taken him.
        DISPLACE = 0x4000,
        IGNORE_SLOPE = 0x8000,
        THRUST = 0x1_0000,
        RIGHT_CUT = 0x2_0000,
        LEFT_CUT = 0x4_0000,
        OVERSWING = 0x8_0000,
        /// The upper body turns up and down with the look, as for a bow.
        VERTICAL_BOW = 0x10_0000,
        /// The same as for a sword.
        VERTICAL_SWORD = 0x20_0000,
    }
}

flags! {
    /// How an action runs. `amf_` in `header_animations.py`.
    Master {
        /// It comes in at once, and is not mixed with what was there.
        START_INSTANTLY = 0x1_0000,
        /// One round takes as long as the legs need at this speed.
        USE_CYCLE_PERIOD = 0x10_0000,
        USE_WEAPON_SPEED = 0x20_0000,
        USE_DEFEND_SPEED = 0x40_0000,
        /// Hits are looked for on the bones as they are, and not on a rougher body.
        ACCURATE_BODY = 0x80_0000,
        CLIENT_PREDICTION = 0x100_0000,
        /// It runs once, and then something else begins.
        PLAY = 0x200_0000,
        /// It runs once and stays at its end.
        KEEP = 0x400_0000,
        /// It begins again even if it is what he does already.
        RESTART = 0x800_0000,
        HIDE_WEAPON = 0x1000_0000,
        CLIENT_OWNER_PREDICTION = 0x2000_0000,
        USE_INERTIA = 0x4000_0000,
        /// After it comes the next one of the list.
        CONTINUE_TO_NEXT = 0x8000_0000,
    }
}

flags! {
    /// What belongs to one part of an action. `arf_` in `header_animations.py`.
    PartFlags {
        MAKE_WALK_SOUND = 0x100,
        MAKE_CUSTOM_SOUND = 0x200,
        /// Only for whoever holds a blade with two hands.
        TWO_HANDED_BLADE = 0x100_0000,
        /// Only for whoever holds a lance.
        LANCER = 0x200_0000,
        STICK_ITEM_TO_LEFT_HAND = 0x400_0000,
        CYCLIC = 0x1000_0000,
        /// It is as far on as the round of the legs.
        USE_WALK_PROGRESS = 0x2000_0000,
        USE_STAND_PROGRESS = 0x4000_0000,
        /// The same, backwards.
        USE_INV_WALK_PROGRESS = 0x8000_0000,
    }
}

impl Flags {
    /// The number that `acf_anim_length` puts in.
    pub const fn length(self) -> u32 {
        self.0 >> 24
    }
}

/// How the upper body of a rider may turn. `amf_rider_rot_` in `header_animations.py`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RiderTurn {
    #[default]
    Free,
    Bow,
    Throw,
    Crossbow,
    Pistol,
    Overswing,
    Thrust,
    SwingRight,
    SwingLeft,
    CouchedLance,
    Shield,
    Defend,
}

impl Master {
    /// Of two actions the one with the higher number stays.
    pub const fn priority(self) -> u32 {
        self.0 & 0xfff
    }

    pub const fn rider_turn(self) -> RiderTurn {
        use RiderTurn::*;
        match self.0 >> 12 & 0xf {
            1 => Bow,
            2 => Throw,
            3 => Crossbow,
            4 => Pistol,
            5 => Overswing,
            6 => Thrust,
            7 => SwingRight,
            8 => SwingLeft,
            9 => CouchedLance,
            10 => Shield,
            11 => Defend,
            _ => Free,
        }
    }
}

impl PartFlags {
    /// The number that `arf_blend_in_` puts in: 0 for none, and otherwise one more than its name says.
    pub const fn blend(self) -> u32 {
        self.0 & 0xff
    }
}

/// One of the pieces of clips that an action may run.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub seconds: f32,
    pub clip: String,
    /// The first and the last frame in the clip. It runs backwards if the last one is smaller.
    pub frames: [i32; 2],
    pub flags: PartFlags,
    /// Up to four moments that make a sound, as shares of the part. A sound that is not there is 0.
    pub sounds: [f32; 4],
    /// Where it takes him, in metres.
    pub displace: Vec3,
    /// For what goes with the round of the legs or of those who stand, how far it is ahead of that. For
    /// somebody who dies, the seconds after which physics takes over the body.
    pub offset: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    pub name: String,
    pub flags: Flags,
    pub master: Master,
    pub parts: Vec<Part>,
}

/// All of a module. Scripts and the engine know an action by its place in the list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Actions {
    all: Vec<Action>,
    names: HashMap<String, u16>,
    /// The table does not say how the actions behave: it is older than Warband.
    pub(crate) are_old: bool,
}

fn missing(row: &Row, name: &str) -> Problem {
    let of = row.text("id").map(|id| id.show().into_owned()).unwrap_or_default();
    let what: Words = say!("the action {of:?} has no {name}", "动作 {of:?} 没有 {name}");
    Problem::new(0, what).in_file("actions.txt")
}

fn part(action: &Row, row: &Row) -> Result<Part, Problem> {
    let whole = |name| row.whole(name).ok_or_else(|| missing(action, name));
    let real = |name| row.real(name).map(|v| v as f32).ok_or_else(|| missing(action, name));
    let clip = row.text("clip").ok_or_else(|| missing(action, "clip"))?;
    let sounds = whole("sound")? as u32;
    Ok(Part {
        seconds: real("seconds")?,
        clip: clip.show().into_owned(),
        frames: [whole("first")? as i32, whole("last")? as i32],
        flags: PartFlags(whole("flags")? as u32),
        sounds: sounds.to_le_bytes().map(|byte| f32::from(byte) / 255.0),
        displace: Vec3::new(real("x")?, real("y")?, real("z")?),
        offset: real("blend")?,
    })
}

impl Actions {
    /// Those of a table that `openwarband_module` has read.
    pub fn new(table: &Table) -> Result<Self, Problem> {
        let mut out = Self::default();
        for row in table.rows("actions") {
            let id = row.text("id").ok_or_else(|| missing(row, "id"))?;
            // A channel keeps the number of a part in one byte.
            let parts = row.rows("parts").iter().take(256).map(|p| part(row, p));
            let action = Action {
                name: id.show().into_owned(),
                flags: Flags(row.whole("flags").ok_or_else(|| missing(row, "flags"))? as u32),
                master: Master(row.whole("master_flags").unwrap_or(0) as u32),
                parts: parts.collect::<Result<_, _>>()?,
            };
            out.are_old |= row.whole("master_flags").is_none();
            let Ok(number) = u16::try_from(out.all.len()) else { break };
            // Of two with one name, the first is meant.
            out.names.entry(action.name.clone()).or_insert(number);
            out.all.push(action);
        }
        Ok(out)
    }

    /// Lets those of an old table behave as the ones with the same names in another one.
    pub(crate) fn behave_like(&mut self, others: &Self) {
        for action in &mut self.all {
            let same = others.find(&action.name).and_then(|number| others.get(number));
            action.master = same.map_or(action.master, |same| same.master);
        }
    }

    pub fn get(&self, number: u16) -> Option<&Action> {
        self.all.get(usize::from(number))
    }

    /// The place in the list of the one with this name, with or without `anim_` before it.
    pub fn find(&self, name: &str) -> Option<u16> {
        self.names.get(name.strip_prefix("anim_").unwrap_or(name)).copied()
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = &Action> {
        self.all.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_from_before_warband_takes_the_behaviour_of_the_same_actions() {
        let read = |text: &str| {
            Actions::new(&openwarband_module::read("actions.txt", text.into()).unwrap()).unwrap()
        };
        let mut old = read("2\n ready 7 1\n  1.0 clip 0 30 0 0 0.0 0.0 0.0 0.0 \n own 0 0\n");
        let new = read("1\n ready 0 606089226 1\n  1.0 clip 0 30 0 0 0.0 0.0 0.0 0.0 \n");
        assert!(old.are_old && !new.are_old);
        old.behave_like(&new);
        let master = |name: &str| old.get(old.find(name).unwrap()).unwrap().master.0;
        assert_eq!((master("ready"), master("own")), (606_089_226, 0));
        assert_eq!(old.get(0).unwrap().flags.0, 7);
    }
}
