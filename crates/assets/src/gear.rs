//! What somebody takes from the things of his troop, by the rules of the original. The same number and the same bag
//! always give the same things.

/// Places for what somebody wears and holds: four weapons, his head, body, feet and hands, a horse and food. The bag
/// comes behind them.
pub const AT_HAND: usize = 10;
/// Weapons have the first places. Food stays where it is.
const WEAPONS: usize = 4;
const CHOSEN: usize = 9;

/// `itp_type_` in `header_items.py`.
const HORSE: i64 = 1;
const ONE_HANDED: i64 = 2;
const TWO_HANDED: i64 = 3;
const POLEARM: i64 = 4;
const ARROWS: i64 = 5;
const BOLTS: i64 = 6;
const SHIELD: i64 = 7;
const BOW: i64 = 8;
const CROSSBOW: i64 = 9;
const THROWN: i64 = 10;
const HEAD: i64 = 12;
const BODY: i64 = 13;
const FOOT: i64 = 14;
const HAND: i64 = 15;
const PISTOL: i64 = 16;
const MUSKET: i64 = 17;
const BULLETS: i64 = 18;

/// `itp_two_handed`, `itp_civilian` and `itp_covers_head` there.
const TAKES_BOTH_HANDS: i64 = 0x20_0000;
const CIVILIAN: i64 = 0x2000_0000;
const COVERS_HEAD: i64 = 0x8000_0000;

/// `tf_guarantee_` in `header_troops.py`.
const SURE_SHIELD: i64 = 0x200_0000;
const SURE_RANGED: i64 = 0x400_0000;
const SURE_POLEARM: i64 = 0x800_0000;

/// What is worn in one place only: its type, its place, and its `tf_guarantee_`.
const WORN: [(i64, usize, i64); 5] = [
    (HEAD, 4, 0x40_0000),
    (BODY, 5, 0x20_0000),
    (FOOT, 6, 0x10_0000),
    (HAND, 7, 0x80_0000),
    (HORSE, 8, 0x100_0000),
];

/// `af_override_fullhelm` and `af_require_civilian` in `header_mission_templates.py`.
const NO_FULL_HELMET: i64 = 0x200;
const ONLY_CIVILIAN: i64 = 0x1000_0000;

/// How many more things count where nothing is guaranteed, and how the chance falls with their number.
const MORE: usize = 3;
const CHANCE: f64 = 1.7;
/// Draws have so many steps.
const STEPS: u32 = 15_817;

/// A thing that somebody could take.
#[derive(Clone, Copy, Debug)]
pub struct Offer {
    /// Its number in the table of items.
    pub item: i64,
    /// `itp_`, with the type in the lowest byte.
    pub flags: i64,
    /// Without what its modifier does to it.
    pub value: i64,
    /// He is strong and skilled enough for it. Nobody asks that of soldiers.
    pub is_usable: bool,
}

impl Offer {
    fn leaves_a_hand(&self) -> bool {
        self.flags & 0xff == THROWN || self.flags & TAKES_BOTH_HANDS == 0
    }
}

/// Who chooses.
#[derive(Clone, Copy, Debug)]
pub struct Chooser {
    pub is_hero: bool,
    /// `tf_`: what is guaranteed.
    pub flags: i64,
    /// The `dna` of whoever comes into a scene, and otherwise -1.
    pub seed: i32,
    /// `af_`: what the record of a mission wants of him.
    pub leaves: i64,
}

/// Those that are left in the bag, in its order, with their places.
type Left = Vec<(usize, Offer)>;

impl Chooser {
    /// The draw of an item, from 0 to below 1. Two of the same item have the same one.
    fn draw(&self, item: i64) -> f64 {
        let own = (self.seed as u32).wrapping_mul(157);
        let own = own.wrapping_add((item as u32).wrapping_mul(3)).wrapping_add(7 + 567_143);
        let drawn = own.wrapping_mul(31_313_759).wrapping_add(796_411_673);
        f64::from(drawn % STEPS) / f64::from(STEPS)
    }

    /// Takes one thing of these types out of the bag: the dearest one that passes, or for a guarantee the cheapest one
    /// if none does.
    fn take(&self, left: &mut Left, types: &[i64], is_sure: bool) -> Option<(usize, Offer)> {
        let fits = |own: &Offer| own.is_usable && types.contains(&(own.flags & 0xff));
        let count =
            left.iter().filter(|(_, own)| fits(own)).count() + if is_sure { 0 } else { MORE };
        let passes = |own: &Offer| self.is_hero || self.draw(own.item) < CHANCE / count as f64;
        let all = || left.iter().enumerate().filter(|(_, (_, own))| fits(own));
        let dearest = all().filter(|(_, (_, own))| passes(own));
        // Of those that cost the same, the first one counts.
        let dearest = dearest.min_by_key(|(_, (_, own))| std::cmp::Reverse(own.value));
        let cheapest = || all().filter(|_| is_sure).min_by_key(|(_, (_, own))| own.value);
        let (at, _) = dearest.or_else(cheapest)?;
        Some(left.remove(at))
    }

    /// Takes everything off into the free places of the bag, and then fills the places at hand anew. `things` are both,
    /// with all places of the bag. What the bag has no room for stays on.
    pub fn choose<T>(&self, things: &mut [Option<T>], offer: impl Fn(&T) -> Option<Offer>) {
        if things.len() < AT_HAND {
            return;
        }
        let mut free = AT_HAND;
        for at in 0..CHOSEN {
            while things.get(free).is_some_and(Option::is_some) {
                free += 1;
            }
            if things[at].is_some() && free < things.len() {
                things.swap(at, free);
            }
        }
        let may = |own: &Offer| {
            let is_clothing = matches!(own.flags & 0xff, HEAD..=HAND);
            let civilian = self.leaves & ONLY_CIVILIAN == 0 || own.flags & CIVILIAN != 0;
            let shows_face = self.leaves & NO_FULL_HELMET == 0 || own.flags & COVERS_HEAD == 0;
            !self.is_hero || own.is_usable && (civilian || !is_clothing) && shows_face
        };
        let bag = things.iter().enumerate().skip(AT_HAND);
        let bag = bag.filter_map(|(at, thing)| Some((at, offer(thing.as_ref()?)?)));
        let mut left: Left =
            bag.map(|(at, own)| (at, Offer { is_usable: may(&own), ..own })).collect();
        let sure = |flag: i64| self.flags & flag != 0;
        for (kind, place, flag) in WORN {
            if things[place].is_none()
                && let Some((from, _)) = self.take(&mut left, &[kind], sure(flag))
            {
                things.swap(from, place);
            }
        }
        let mut arms = Arms::default();
        for place in 0..WEAPONS {
            if things[place].is_none()
                && let Some(from) = self.arm(&mut left, &mut arms, place == 0)
            {
                things.swap(from, place);
            }
        }
    }

    /// What goes into the next place for a weapon.
    fn arm(&self, left: &mut Left, arms: &mut Arms, is_first: bool) -> Option<usize> {
        let sure = |flag: i64| self.flags & flag != 0;
        let blades = [ONE_HANDED, TWO_HANDED];
        if is_first {
            let guns = self.take(left, &[PISTOL, MUSKET], sure(SURE_RANGED));
            let shoots =
                guns.or_else(|| self.take(left, &[BOW, CROSSBOW, THROWN], sure(SURE_RANGED)));
            if let Some((from, own)) = shoots {
                arms.ammunition = match own.flags & 0xff {
                    BOW => Some(ARROWS),
                    CROSSBOW => Some(BOLTS),
                    PISTOL | MUSKET => Some(BULLETS),
                    _ => None,
                };
                arms.has_free_hand = own.leaves_a_hand();
                return Some(from);
            }
        }
        if let Some(kind) = arms.ammunition.filter(|_| !arms.has_ammunition)
            && let Some((from, _)) = self.take(left, &[kind], true)
        {
            arms.has_ammunition = true;
            return Some(from);
        }
        if arms.has_free_hand
            && !arms.has_shield
            && let Some((from, _)) = self.take(left, &[SHIELD], sure(SURE_SHIELD))
        {
            arms.has_shield = true;
            return Some(from);
        }
        let mut fights = None;
        if !arms.has_polearm {
            fights = self.take(left, &[POLEARM], sure(SURE_POLEARM));
            arms.has_polearm = fights.is_some();
        }
        if fights.is_none() && !arms.has_blade {
            fights = self.take(left, &blades, true);
            arms.has_blade = fights.is_some();
        }
        // Nobody goes without one, if there is any.
        if fights.is_none() && !arms.has_polearm && !arms.has_blade {
            fights = self.take(left, &[POLEARM], true);
            arms.has_polearm = fights.is_some();
        }
        let more = fights
            .or_else(|| self.take(left, &[THROWN], false))
            .or_else(|| self.take(left, &blades, false));
        if let Some((from, own)) = more {
            arms.has_free_hand |= own.leaves_a_hand();
            return Some(from);
        }
        if let Some(kind) = arms.ammunition
            && let Some((from, _)) = self.take(left, &[kind], false)
        {
            return Some(from);
        }
        // A hero leaves no place empty.
        let any = [ONE_HANDED, TWO_HANDED, POLEARM];
        let last = self
            .is_hero
            .then(|| self.take(left, &[THROWN], true).or_else(|| self.take(left, &any, true)));
        let (from, own) = last.flatten()?;
        arms.has_free_hand |= own.flags & 0xff != THROWN && own.leaves_a_hand();
        Some(from)
    }
}

/// What somebody has in his first places already.
#[derive(Default)]
struct Arms {
    /// The type that goes with what he shoots with.
    ammunition: Option<i64>,
    has_ammunition: bool,
    has_free_hand: bool,
    has_shield: bool,
    has_polearm: bool,
    has_blade: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOLDIER: Chooser = Chooser { is_hero: false, flags: 0, seed: -1, leaves: 0 };
    const HERO: Chooser = Chooser { is_hero: true, ..SOLDIER };
    const SURE_HELMET: i64 = 0x40_0000;

    /// The flags and the value of each item.
    type Table<'a> = &'a [(i64, i64)];

    /// What somebody has at hand who chooses from these things, with its places, and what is left in the bag.
    fn chosen(who: Chooser, table: Table, bag: &[i64]) -> (Vec<(usize, i64)>, Vec<i64>) {
        let mut things = vec![None; AT_HAND];
        things.extend(bag.iter().map(|item| Some(*item)));
        who.choose(&mut things, |item| {
            let (flags, value) = table[*item as usize];
            Some(Offer { item: *item, flags, value, is_usable: true })
        });
        let rest = things.split_off(AT_HAND).into_iter().map(|own| own.unwrap_or(-1)).collect();
        let at_hand = things.into_iter().enumerate();
        (at_hand.filter_map(|(at, own)| Some((at, own?))).collect(), rest)
    }

    #[test]
    fn a_soldier_takes_the_dearest_thing_that_his_draw_allows() {
        // With the number -1 the draws of the first items are 0.991, 0.251, 0.512, 0.772 and 0.032.
        let table = [(HEAD, 500), (HEAD, 10), (HEAD, 90), (HEAD, 40), (HEAD, 20)];
        let helmet = |flags: i64, bag: &[i64]| {
            let (at_hand, _) = chosen(Chooser { flags, ..SOLDIER }, &table, bag);
            at_hand.first().map(|(at, item)| (*at, *item))
        };
        // Of two that are guaranteed, a draw has to be below 0.85, and of four below 0.425.
        assert_eq!(helmet(SURE_HELMET, &[0, 1]), Some((4, 1)));
        assert_eq!(helmet(SURE_HELMET, &[0, 2, 1, 4]), Some((4, 4)));
        // None of these has passed, so that he gets the cheapest one.
        assert_eq!(helmet(SURE_HELMET, &[0, 2, 3, 3]), Some((4, 3)));
        // Without a guarantee three more count, and nothing has to pass.
        assert_eq!([helmet(0, &[1]), helmet(0, &[2])], [Some((4, 1)), None]);
        // A hero takes the best there is.
        assert_eq!(chosen(HERO, &table, &[1, 0, 2]).0, [(4, 0)]);
    }

    #[test]
    fn things_go_back_into_the_first_free_places_and_stay_on_if_there_are_none() {
        let table = [(HEAD, 500), (HEAD, 500), (BODY, 7)];
        let offer = |item: &i64| {
            let (flags, value) = table[*item as usize];
            Some(Offer { item: *item, flags, value, is_usable: true })
        };
        // He wears one of two that cost the same. It goes before the other one, and counts again.
        let mut things = vec![None; AT_HAND + 3];
        (things[4], things[AT_HAND + 1]) = (Some(1), Some(0));
        HERO.choose(&mut things, offer);
        assert_eq!((things[4], &things[AT_HAND..]), (Some(1), &[None, Some(0), None][..]));
        // The bag is full.
        let mut things = vec![None; AT_HAND + 2];
        (things[4], things[AT_HAND], things[AT_HAND + 1]) = (Some(1), Some(0), Some(2));
        HERO.choose(&mut things, offer);
        assert_eq!((things[4], things[5], things[AT_HAND]), (Some(1), Some(2), Some(0)));
    }

    #[test]
    fn a_record_lets_heroes_take_only_clothes_for_the_town_and_no_full_helmets() {
        let table = [
            (HEAD | COVERS_HEAD, 900),
            (HEAD, 300),
            (HEAD | CIVILIAN, 5),
            (BODY, 800),
            (ONE_HANDED, 100),
        ];
        let bag = [0, 1, 2, 3, 4];
        let takes = |who: Chooser, leaves: i64| chosen(Chooser { leaves, ..who }, &table, &bag).0;
        assert_eq!(takes(HERO, 0), [(0, 4), (4, 0), (5, 3)]);
        assert_eq!(takes(HERO, NO_FULL_HELMET), [(0, 4), (4, 1), (5, 3)]);
        // His sword comes along to the town.
        assert_eq!(takes(HERO, ONLY_CIVILIAN), [(0, 4), (4, 2)]);
        // Nobody asks that of soldiers.
        let guards = Chooser { flags: SURE_HELMET, ..SOLDIER };
        assert_eq!(takes(guards, ONLY_CIVILIAN), takes(guards, 0));
    }

    #[test]
    fn weapons_come_in_their_order_and_a_shield_once_a_hand_is_free() {
        let table = [
            (BOW | TAKES_BOTH_HANDS, 200),
            (ARROWS, 30),
            (SHIELD, 100),
            (POLEARM, 90),
            (TWO_HANDED | TAKES_BOTH_HANDS, 900),
            (THROWN, 150),
            (MUSKET | TAKES_BOTH_HANDS, 10),
            (BULLETS, 3),
            (ONE_HANDED, 40),
        ];
        let takes = |bag: &[i64]| -> Vec<i64> {
            chosen(HERO, &table, bag).0.into_iter().map(|(_, item)| item).collect()
        };
        // A bow takes both hands, and a spear leaves one.
        assert_eq!(takes(&[2, 1, 3, 8, 0]), [0, 1, 3, 2]);
        // What is thrown leaves one at once. Guns come before everything else, however cheap they are.
        assert_eq!(takes(&[8, 2, 5, 3]), [5, 2, 3, 8]);
        assert_eq!(takes(&[0, 1, 7, 6]), [6, 7]);
        // No shield goes with an axe for both hands, and another quiver is better than nothing.
        assert_eq!(takes(&[4, 2, 1]), [4]);
        assert_eq!(takes(&[0, 1, 1, 4]), [0, 1, 4, 1]);
    }

    #[test]
    fn a_polearm_that_nobody_goes_without_is_the_only_one() {
        // With the number -1, the draws of 0, 2 and 9 are 0.991, 0.512 and 0.332. None is below 0.283, so that he gets the
        // dearest one below 0.567. For the next place, 0.332 would be low enough.
        let table: [(i64, i64); 10] = std::array::from_fn(|item| (POLEARM, item as i64 % 9 * 10));
        assert_eq!(chosen(SOLDIER, &table, &[0, 2, 9]).0, [(0, 2)]);
    }
}
