//! What people carry: the kinds of `item_kinds1.txt`, and single pieces of them.

use openwarband_module::{Row, Table, Value};

/// `itp_type_` in `header_items.py`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ItemType {
    #[default]
    None,
    Horse,
    OneHanded,
    TwoHanded,
    Polearm,
    Arrows,
    Bolts,
    Shield,
    Bow,
    Crossbow,
    Thrown,
    Goods,
    Head,
    Body,
    Foot,
    Hand,
    Pistol,
    Musket,
    Bullets,
    Animal,
    Book,
}

impl ItemType {
    fn of(number: u64) -> Self {
        use ItemType::*;
        const ALL: [ItemType; 21] = [
            None, Horse, OneHanded, TwoHanded, Polearm, Arrows, Bolts, Shield, Bow, Crossbow,
            Thrown, Goods, Head, Body, Foot, Hand, Pistol, Musket, Bullets, Animal, Book,
        ];
        ALL.get(number as usize).copied().unwrap_or_default()
    }

    pub fn is_melee(self) -> bool {
        matches!(self, Self::OneHanded | Self::TwoHanded | Self::Polearm)
    }

    pub fn is_ranged(self) -> bool {
        matches!(self, Self::Bow | Self::Crossbow | Self::Thrown | Self::Pistol | Self::Musket)
    }

    pub fn is_weapon(self) -> bool {
        self.is_melee() || self.is_ranged()
    }

    pub fn is_ammo(self) -> bool {
        matches!(self, Self::Arrows | Self::Bolts | Self::Bullets | Self::Thrown)
    }
}

/// Bits of [`ItemKind::properties`]. Some mean different things for weapons, armor and so on.
pub mod itp {
    pub const UNIQUE: u64 = 0x1000;
    pub const NO_PARRY: u64 = 0x4000;
    pub const WOODEN_ATTACK: u64 = 0x2_0000;
    pub const WOODEN_PARRY: u64 = 0x4_0000;
    pub const CANT_RELOAD_ON_HORSEBACK: u64 = 0x10_0000;
    pub const TWO_HANDED: u64 = 0x20_0000;
    pub const PRIMARY: u64 = 0x40_0000;
    pub const CAN_PENETRATE_SHIELD: u64 = 0x100_0000;
    pub const BONUS_AGAINST_SHIELD: u64 = 0x400_0000;
    pub const PENALTY_WITH_SHIELD: u64 = 0x800_0000;
    pub const CANT_USE_ON_HORSEBACK: u64 = 0x1000_0000;
    /// For clothes, those for the town. For weapons, the next kind is another way to use this one.
    pub const CIVILIAN: u64 = 0x2000_0000;
    pub const NEXT_ITEM_AS_MELEE: u64 = 0x2000_0000;
    /// For clothes, those that leave nothing to be seen of a head. For weapons, those that a rider can hold under his arm.
    pub const COVERS_HEAD: u64 = 0x8000_0000;
    pub const COUCHABLE: u64 = 0x8000_0000;
    pub const CRUSH_THROUGH: u64 = 0x1_0000_0000;
    pub const REMOVE_ON_USE: u64 = 0x4_0000_0000;
    pub const UNBALANCED: u64 = 0x8_0000_0000;
    pub const NO_PICK_UP: u64 = 0x20_0000_0000;
    pub const CAN_KNOCK_DOWN: u64 = 0x40_0000_0000;
    pub const EXTRA_PENETRATION: u64 = 0x1000_0000_0000;
    pub const CANT_RELOAD_WHILE_MOVING: u64 = 0x4000_0000_0000;
    pub const IS_PIKE: u64 = 0x2_0000_0000_0000;
}

/// How a blow hurts. The numbers are those of the module system.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hurts {
    #[default]
    Cut,
    Pierce,
    Blunt,
}

impl Hurts {
    /// By its number. Every other number is a cut.
    pub fn of(number: i64) -> Self {
        match number {
            1 => Self::Pierce,
            2 => Self::Blunt,
            _ => Self::Cut,
        }
    }
}

/// What a thrust or a swing does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Damage {
    pub points: i32,
    pub hurts: Hurts,
}

impl Damage {
    fn of(number: i64) -> Self {
        let hurts = match number >> 8 & 3 {
            1 => Hurts::Pierce,
            2 => Hurts::Blunt,
            _ => Hurts::Cut,
        };
        Self { points: (number & 0xff) as i32, hurts }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ItemKind {
    pub id: String,
    pub what: ItemType,
    /// [`itp`].
    pub properties: u64,
    /// `itcf_` in `header_items.py`: the ways to strike, to parry and to carry it.
    pub capabilities: u64,
    pub weight: f32,
    pub head_armor: i32,
    pub body_armor: i32,
    pub leg_armor: i32,
    pub difficulty: i32,
    pub hit_points: i32,
    pub speed: i32,
    pub missile_speed: i32,
    /// Centimetres.
    pub length: i32,
    pub ammo: i32,
    pub thrust: Damage,
    pub swing: Damage,
}

fn whole(row: &Row, name: &str) -> i64 {
    match row.get(name) {
        Some(Value::Whole(number)) => *number,
        Some(Value::Large(number)) => *number as i64,
        _ => 0,
    }
}

impl ItemKind {
    /// All kinds of a table that `openwarband_module` has read. Scripts know them by their place.
    pub fn all(table: &Table) -> Vec<Self> {
        let kind = |row: &Row| {
            let small = |name| whole(row, name).clamp(i32::MIN.into(), i32::MAX.into()) as i32;
            let properties = whole(row, "flags") as u64;
            Self {
                id: row.text("id").map(|id| id.show().into_owned()).unwrap_or_default(),
                what: ItemType::of(properties & 0xff),
                properties,
                capabilities: whole(row, "capabilities") as u64,
                weight: row.real("weight").unwrap_or(0.0) as f32,
                head_armor: small("head_armor"),
                body_armor: small("body_armor"),
                leg_armor: small("leg_armor"),
                difficulty: small("difficulty"),
                hit_points: small("hit_points"),
                speed: small("speed"),
                missile_speed: small("missile_speed"),
                length: small("length"),
                ammo: small("ammo"),
                thrust: Damage::of(whole(row, "thrust")),
                swing: Damage::of(whole(row, "swing")),
            }
        };
        table.rows("items").iter().map(kind).collect()
    }

    pub fn has(&self, property: u64) -> bool {
        self.properties & property == property
    }
}

/// `imod_` in `header_items.py`, as far as it changes how much a piece holds or how many shots it has.
mod imod {
    pub const CRACKED: i32 = 1;
    pub const BATTERED: i32 = 5;
    pub const HEAVY: i32 = 18;
    pub const THICK: i32 = 25;
    pub const REINFORCED: i32 = 27;
    pub const LORDLY: i32 = 29;
    pub const STUBBORN: i32 = 32;
    pub const LARGE_BAG: i32 = 42;
}

/// One piece of a kind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Item {
    /// The place of its kind in the table.
    pub kind: u32,
    /// `imod_` in `header_items.py`.
    pub modifier: i32,
    /// Shots that are left.
    pub ammo: i32,
    /// What a shield can still take.
    pub hit_points: i32,
    /// A crossbow or a gun that has to be loaded before the next shot.
    pub is_empty: bool,
}

impl Item {
    /// A new one, with all of its shots and points.
    pub fn new(kinds: &[ItemKind], kind: u32, modifier: i32) -> Self {
        let mut out = Self { kind, modifier, ..Self::default() };
        out.refill(kinds);
        out
    }

    pub fn of<'a>(&self, kinds: &'a [ItemKind]) -> Option<&'a ItemKind> {
        kinds.get(self.kind as usize)
    }

    pub fn most_ammo(&self, kinds: &[ItemKind]) -> i32 {
        // A module may say anything.
        let most = self.of(kinds).map_or(0, |kind| kind.ammo.max(0));
        match self.modifier {
            imod::LARGE_BAG if most > 0 => {
                most.saturating_add(((most as f32 * 0.13).round() as i32).max(1))
            }
            _ => most,
        }
    }

    pub fn most_hit_points(&self, kinds: &[ItemKind]) -> i32 {
        let Some(kind) = self.of(kinds) else { return 1 };
        let points = match (kind.what, kind.hit_points) {
            (ItemType::Horse, 0) => 100,
            (_, 0) => return 0,
            (_, points) => points,
        };
        let more = match self.modifier {
            imod::CRACKED => -56,
            imod::BATTERED => -26,
            imod::THICK => 47,
            imod::REINFORCED => 83,
            imod::LORDLY => 155,
            imod::HEAVY => 10,
            imod::STUBBORN => 5,
            _ => 0,
        };
        points.saturating_add(more).max(1)
    }

    pub fn refill(&mut self, kinds: &[ItemKind]) {
        self.hit_points = self.most_hit_points(kinds);
        self.ammo = self.most_ammo(kinds);
    }
}
