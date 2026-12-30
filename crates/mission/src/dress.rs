//! What somebody of a troop brings with him.

use crate::{Gear, ITEM_SLOTS, Item, ItemKind, ItemType, WEAPON_SLOTS};

/// `tf_guarantee_` in `header_troops.py`: things of a kind that everybody of a troop has.
mod guarantee {
    pub const BOOTS: i64 = 0x10_0000;
    pub const ARMOR: i64 = 0x20_0000;
    pub const HELMET: i64 = 0x40_0000;
    pub const GLOVES: i64 = 0x80_0000;
    pub const HORSE: i64 = 0x100_0000;
    pub const SHIELD: i64 = 0x200_0000;
    pub const RANGED: i64 = 0x400_0000;
    pub const POLEARM: i64 = 0x800_0000;
}

/// `grc_` in `header_mission_templates.py`.
const INFANTRY: i32 = 0;
const ARCHERS: i32 = 1;
const CAVALRY: i32 = 2;

/// Gives a number from the first one on, and below the second one.
pub type Random<'a> = &'a mut dyn FnMut(i64, i64) -> i64;

impl Gear {
    /// Heroes and the player bring what they wear, which is in their first places.
    pub fn worn(kinds: &[ItemKind], things: &[Option<(u32, i32)>]) -> Self {
        let mut gear = Self::default();
        for (place, thing) in gear.items.iter_mut().zip(things).take(ITEM_SLOTS) {
            *place = thing.map(|(kind, modifier)| Item::new(kinds, kind, modifier));
        }
        gear
    }

    /// Others pick from the things of their troop.
    ///
    /// How the original picks is not known. Here, everybody gets one of each kind that his troop
    /// guarantees, and may get none of the others. Weapons are taken in turn until his places are full.
    pub fn picked(
        kinds: &[ItemKind],
        things: &[Option<(u32, i32)>],
        flags: i64,
        random: Random,
    ) -> Self {
        use ItemType::*;
        let mut gear = Self::default();
        let what = |thing: &(u32, i32)| kinds.get(thing.0 as usize).map_or(None, |kind| kind.what);
        let things: Vec<(u32, i32)> = things.iter().copied().flatten().collect();
        let armor = [
            (Head, 4, guarantee::HELMET),
            (Body, 5, guarantee::ARMOR),
            (Foot, 6, guarantee::BOOTS),
            (Hand, 7, guarantee::GLOVES),
            (Horse, 8, guarantee::HORSE),
        ];
        for (wanted, place, always) in armor {
            let good: Vec<_> = things.iter().filter(|thing| what(thing) == wanted).collect();
            let none = i64::from(flags & always == 0);
            let choice = random(0, good.len() as i64 + none);
            let picked = good.get(choice as usize);
            gear.items[place] = picked.map(|(kind, modifier)| Item::new(kinds, *kind, *modifier));
        }
        let mut weapons: Vec<(u32, i32)> = (things.iter().copied())
            .filter(|thing| {
                let what = what(thing);
                what.is_weapon() || what == Shield || what.is_ammo()
            })
            .collect();
        for at in (1..weapons.len()).rev() {
            let other = random(0, at as i64 + 1);
            weapons.swap(at, other as usize);
        }
        // What is guaranteed comes first, and shots go with what shoots them.
        let first = |thing: &(u32, i32)| {
            let what = what(thing);
            let always = match what {
                Shield => flags & guarantee::SHIELD != 0,
                Polearm => flags & guarantee::POLEARM != 0,
                what => what.is_ranged() && flags & guarantee::RANGED != 0,
            };
            !always
        };
        weapons.sort_by_key(first);
        let mut taken: Vec<(u32, i32)> = vec![];
        for thing in &weapons {
            let own = what(thing);
            // One of each kind will do, and shots without anything to shoot them are of no use.
            let twice = taken.iter().any(|other| what(other) == own);
            if taken.len() >= WEAPON_SLOTS || twice || own.is_ammo() && own != Thrown {
                continue;
            }
            taken.push(*thing);
            let shots = match own {
                Bow => Arrows,
                Crossbow => Bolts,
                Pistol | Musket => Bullets,
                _ => continue,
            };
            let shots = weapons.iter().find(|thing| what(thing) == shots);
            taken.extend(shots.filter(|_| taken.len() < WEAPON_SLOTS));
        }
        for (place, (kind, modifier)) in gear.items.iter_mut().zip(taken) {
            *place = Some(Item::new(kinds, kind, modifier));
        }
        gear
    }

    /// Takes away what `af_override_` in `header_mission_templates.py` names: a bit for each place.
    pub fn leave(&mut self, bits: i64) {
        for (place, item) in self.items.iter_mut().enumerate().take(9) {
            if bits >> place & 1 != 0 {
                *item = None;
            }
        }
    }

    /// Puts something where it belongs. A weapon goes into the first empty place, if there is one.
    pub fn put_on(&mut self, kinds: &[ItemKind], item: Item) {
        use ItemType::*;
        let place = match item.of(kinds).map_or(None, |kind| kind.what) {
            Head => Some(4),
            Body => Some(5),
            Foot => Some(6),
            Hand => Some(7),
            Horse => Some(8),
            None => Option::None,
            _ => self.items[..WEAPON_SLOTS].iter().position(Option::is_none),
        };
        if let Some(place) = place {
            self.items[place] = Some(item);
        }
    }

    /// `grc_`: what somebody is by his things.
    pub fn class(&self, kinds: &[ItemKind]) -> i32 {
        let weapons = self.items[..WEAPON_SLOTS].iter().flatten();
        let mut weapons = weapons.filter_map(|item| item.of(kinds)).map(|kind| kind.what);
        if self.items[8].is_some() {
            CAVALRY
        } else if weapons.any(|what| what.is_ranged() && what != ItemType::Thrown) {
            ARCHERS
        } else {
            INFANTRY
        }
    }
}
