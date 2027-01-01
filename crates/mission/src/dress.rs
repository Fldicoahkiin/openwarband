//! What somebody of a troop brings with him.

use crate::{Gear, ITEM_SLOTS, Item, ItemKind, ItemType, WEAPON_SLOTS, itp};

/// `grc_` in `header_mission_templates.py`.
const INFANTRY: i32 = 0;
const ARCHERS: i32 = 1;
const CAVALRY: i32 = 2;

/// `af_override_fullhelm` there: no helmet that covers the whole head.
const NO_FULL_HELMET: i64 = 0x200;

impl Gear {
    /// Whoever comes brings what is in the first places of his troop.
    pub fn worn(kinds: &[ItemKind], things: &[Option<(u32, i32)>]) -> Self {
        let mut gear = Self::default();
        for (place, thing) in gear.items.iter_mut().zip(things).take(ITEM_SLOTS) {
            *place = thing.map(|(kind, modifier)| Item::new(kinds, kind, modifier));
        }
        gear
    }

    /// Gives him other things in the places that `bits` name, by `af_override_` in `header_mission_templates.py`: each of
    /// them gets the first of `items` that belongs there and that no place before it has got, or nothing.
    pub fn replace(&mut self, kinds: &[ItemKind], bits: i64, items: &[u32]) {
        use ItemType::*;
        const PLACES: [(usize, ItemType); 5] =
            [(4, Head), (5, Body), (6, Foot), (7, Hand), (8, Horse)];
        let kind = |item: u32| kinds.get(item as usize).map_or(None, |kind| kind.what);
        let mut left: Vec<u32> = items.to_vec();
        for (place, own) in self.items.iter_mut().enumerate() {
            let worn = PLACES.iter().find(|(at, _)| *at == place);
            if bits >> place & 1 == 0 || worn.is_none() && place >= WEAPON_SLOTS {
                continue;
            }
            let fits = |item: &u32| match worn {
                Some((_, what)) => kind(*item) == *what,
                Option::None => {
                    let what = kind(*item);
                    what.is_weapon() || what.is_ammo() || what == Shield
                }
            };
            let found = left.iter().position(fits).map(|at| left.remove(at));
            *own = found.map(|item| Item::new(kinds, item, 0));
        }
        let covers = |item: &Item| item.of(kinds).is_some_and(|kind| kind.has(itp::COVERS_HEAD));
        if bits & NO_FULL_HELMET != 0 {
            self.items[4] = self.items[4].filter(|item| !covers(item));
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A sword, a shield, a hood, a robe, a horse, and a helmet that covers the whole head.
    fn kinds() -> Vec<ItemKind> {
        use ItemType::*;
        let kind = |(what, properties)| ItemKind { what, properties, ..ItemKind::default() };
        let all = [
            (OneHanded, 0),
            (Shield, 0),
            (Head, 0),
            (Body, 0),
            (Horse, 0),
            (Head, itp::COVERS_HEAD),
        ];
        all.map(kind).to_vec()
    }

    /// What somebody has on who came with a sword in his second place, a helmet and a horse, by places.
    fn replaced(bits: i64, items: &[u32]) -> Vec<(usize, u32)> {
        let kinds = kinds();
        let mut gear = Gear::default();
        for (place, kind) in [(1, 0), (4, 5), (8, 4)] {
            gear.items[place] = Some(Item::new(&kinds, kind, 0));
        }
        gear.replace(&kinds, bits, items);
        let items = gear.items.iter().enumerate();
        items.filter_map(|(place, item)| Some((place, (*item)?.kind))).collect()
    }

    #[test]
    fn a_record_has_something_else_only_for_the_places_that_it_names() {
        // As in the streets of a town of Native: only the horse stays outside, and the disguise is not for everybody.
        assert_eq!(replaced(0x100, &[2, 3, 0]), [(1, 0), (4, 5)]);
        // With these bits it is: each place gets the first thing that is left for it.
        assert_eq!(replaced(0x1ff, &[2, 3, 1, 0]), [(0, 1), (1, 0), (4, 2), (5, 3)]);
        assert_eq!(replaced(0x10, &[]), [(1, 0), (8, 4)]);
    }

    #[test]
    fn a_full_helmet_goes_and_another_one_stays() {
        assert_eq!(replaced(0x200, &[]), [(1, 0), (8, 4)]);
        assert_eq!(replaced(0x210, &[2]), [(1, 0), (4, 2), (8, 4)]);
    }
}
