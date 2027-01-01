//! What somebody of a troop brings with him.

use crate::{Gear, ITEM_SLOTS, Item, ItemKind, ItemType, WEAPON_SLOTS};

/// `grc_` in `header_mission_templates.py`.
const INFANTRY: i32 = 0;
const ARCHERS: i32 = 1;
const CAVALRY: i32 = 2;

impl Gear {
    /// Whoever comes brings what is in the first places of his troop.
    pub fn worn(kinds: &[ItemKind], things: &[Option<(u32, i32)>]) -> Self {
        let mut gear = Self::default();
        for (place, thing) in gear.items.iter_mut().zip(things).take(ITEM_SLOTS) {
            *place = thing.map(|(kind, modifier)| Item::new(kinds, kind, modifier));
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
