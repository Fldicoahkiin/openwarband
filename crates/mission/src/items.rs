//! What people carry: the kinds of `item_kinds1.txt`, and single pieces of them.

use crate::damage::Cover;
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

    /// Whether it has to be loaded after each shot.
    pub fn is_loaded(self) -> bool {
        matches!(self, Self::Crossbow | Self::Pistol | Self::Musket)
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
    pub const IGNORE_GRAVITY: u64 = 0x8000_0000_0000;
    pub const IGNORE_FRICTION: u64 = 0x1_0000_0000_0000;
    pub const CANT_RELOAD_WHILE_MOVING_MOUNTED: u64 = 0x10_0000_0000_0000;
    pub const IS_PIKE: u64 = 0x2_0000_0000_0000;
    /// A horse that cannot jump. `header_items.py` has no name for it.
    pub const IS_CARRIAGE: u64 = 0x80_0000_0000_0000;
    pub const HAS_UPPER_STAB: u64 = 0x20_0000_0000_0000;
    /// Only WSE2 has it, by `header_items_addon.py`.
    pub const CRUSH_THROUGH_ANY_DIRECTION: u64 = 0x2000_0000_0000_0000;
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

    /// How accurate a weapon is that shoots, from 0 to 100: `accuracy` in `header_items.py`. Armor for the legs has the same place.
    pub fn accuracy(&self) -> i32 {
        self.leg_armor
    }

    /// Whether it strikes with its point from above: `itcf_overswing_spear`.
    pub fn stabs_down(&self) -> bool {
        self.capabilities & 1 << 53 != 0
    }
}

/// `imod_large_bag` in `header_item_modifiers.py`.
const LARGE_BAG: i32 = 42;

/// What a modifier adds to what somebody has to be able to: a masterwork, and something heavy or strong.
const HARDER: [(i32, i32); 3] = [(17, 4), (18, 1), (19, 2)];

/// What a modifier adds to the numbers of an item, by `imod_`: damage, speed, armor, and what a shield or a horse takes. The
/// program has these, and no module can change them.
pub const CHANGES: [(i32, [i32; 4]); 20] = [
    (1, [-5, 0, -4, -56]),
    (2, [-3, 0, -3, 0]),
    (3, [-3, -3, 0, 0]),
    (4, [-1, 0, 0, 0]),
    (5, [0, 0, -2, -26]),
    (7, [-2, 0, -1, 0]),
    (10, [1, 0, 0, 0]),
    (13, [3, 3, 0, 0]),
    (14, [4, 0, 0, 0]),
    (17, [5, 1, 0, 0]),
    (18, [2, -2, 3, 10]),
    (19, [3, -3, 0, 0]),
    (21, [0, 0, -3, 0]),
    (22, [0, 0, -2, 0]),
    (24, [0, 0, 1, 0]),
    (25, [0, 0, 2, 47]),
    (26, [0, 0, 3, 0]),
    (27, [0, 0, 4, 83]),
    (29, [0, 0, 6, 155]),
    (32, [0, 0, 0, 5]),
];

/// The same for a horse: its speed, how well it turns, and how hard it charges.
pub const HORSE_CHANGES: [(i32, [i32; 3]); 5] =
    [(30, [-10, -5, 0]), (31, [-4, -2, 0]), (35, [2, 1, 1]), (36, [4, 2, 2]), (18, [0, 0, 4])];

/// A number with what a modifier adds to it. What is not there does not get better, and nothing falls below 0.
fn changed(value: i32, by: i32) -> i32 {
    if value == 0 { 0 } else { value.saturating_add(by).max(0) }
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
    /// How many parts of loading it are done already, with `use_phased_reload`.
    pub part: u8,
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

    fn changes(&self) -> [i32; 4] {
        // Nearly all have none.
        let find = || CHANGES.iter().find(|(modifier, _)| *modifier == self.modifier);
        let own = if self.modifier == 0 { None } else { find() };
        own.map_or([0; 4], |(_, change)| *change)
    }

    /// What it does with its point, or with its edge.
    pub fn damage(&self, kinds: &[ItemKind], stabs: bool) -> Damage {
        let Some(kind) = self.of(kinds) else { return Damage::default() };
        let own = if stabs { kind.thrust } else { kind.swing };
        let [harder, ..] = self.changes();
        Damage { points: changed(own.points, harder), ..own }
    }

    /// What somebody has to be able to for it.
    pub fn difficulty(&self, kinds: &[ItemKind]) -> i32 {
        let more = HARDER.iter().find(|(modifier, _)| *modifier == self.modifier);
        self.of(kinds).map_or(0, |kind| changed(kind.difficulty, more.map_or(0, |(_, more)| *more)))
    }

    /// How fast a weapon is, or a shield.
    pub fn speed(&self, kinds: &[ItemKind]) -> i32 {
        let [_, faster, ..] = self.changes();
        self.of(kinds).map_or(0, |kind| changed(kind.speed, faster))
    }

    /// The armor that it is for a part of the body.
    pub fn armor(&self, kinds: &[ItemKind], cover: Cover) -> i32 {
        let Some(kind) = self.of(kinds) else { return 0 };
        let own = match cover {
            Cover::Head => kind.head_armor,
            Cover::Body => kind.body_armor,
            Cover::Legs => kind.leg_armor,
        };
        let [_, _, thicker, _] = self.changes();
        changed(own.max(0), if kind.what == ItemType::Horse { 0 } else { thicker })
    }

    /// The speed, the maneuver and the charge of a horse.
    pub fn as_horse(&self, kinds: &[ItemKind]) -> [i32; 3] {
        let change = HORSE_CHANGES.iter().find(|(modifier, _)| *modifier == self.modifier);
        let [faster, quicker, harder] = change.map_or([0; 3], |(_, change)| *change);
        self.of(kinds).map_or([0; 3], |kind| {
            let own =
                [(kind.missile_speed, faster), (kind.speed, quicker), (kind.thrust.points, harder)];
            own.map(|(own, by)| changed(own, by))
        })
    }

    pub fn charge(&self, kinds: &[ItemKind]) -> i32 {
        self.as_horse(kinds)[2]
    }

    pub fn most_ammo(&self, kinds: &[ItemKind]) -> i32 {
        // A module may say anything.
        let most = self.of(kinds).map_or(0, |kind| kind.ammo.max(0));
        match self.modifier {
            LARGE_BAG if most > 0 => {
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
        let [.., more] = self.changes();
        points.saturating_add(more).max(1)
    }

    pub fn refill(&mut self, kinds: &[ItemKind]) {
        self.hit_points = self.most_hit_points(kinds);
        self.ammo = self.most_ammo(kinds);
    }
}
