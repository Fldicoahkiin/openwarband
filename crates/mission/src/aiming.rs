//! Shots: how fast they begin, how far they go astray, and how they fly.
//!
//! As in [`crate::damage`], each rule is a function that knows nothing of a mission. Angles are in radians, times in seconds,
//! speeds in metres a second.

use crate::ItemType;
use glam::Vec3;
use std::f32::consts::TAU;

/// Metres from the bone of the head, ahead of it, at which a shot of somebody of the usual size begins.
pub const BEFORE_HEAD: f32 = 0.15;

/// What a shot has its speed from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Throw {
    pub what: ItemType,
    /// The speed of shots by the item, and how difficult the item is.
    pub shoots: i32,
    pub difficulty: i32,
    pub power_draw: i32,
    pub power_throw: i32,
    /// His skill of shooting from a horse, if he rides.
    pub rides: Option<i32>,
    pub rains: bool,
}

/// How fast a shot begins if whoever shoots stands still.
pub fn launches(own: &Throw) -> f32 {
    let strong = match own.what {
        ItemType::Bow => 1.0 + 0.12 * own.power_draw.min(own.difficulty + 4) as f32,
        ItemType::Thrown => 1.0 + 0.1 * own.power_throw as f32,
        _ => 1.0,
    };
    let rides = match own.what {
        ItemType::Bow | ItemType::Thrown => {
            own.rides.map_or(1.0, |skill| 0.8 + 0.019 * skill as f32)
        }
        _ => 1.0,
    };
    let wet = match own.what {
        ItemType::Bow if own.rains => 0.9,
        ItemType::Crossbow if own.rains => 0.75,
        _ => 1.0,
    };
    1.2 * own.shoots as f32 * (strong * rides * wet).sqrt()
}

/// How a shot flies at first that goes this way, for somebody who moves like this or whose horse does.
pub fn begins(way: Vec3, speed: f32, moves: Vec3) -> Vec3 {
    let along = way.dot(moves);
    way * (speed + along) + (moves - way * along) * 0.1
}

/// What decides how well somebody aims, whatever he does just now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aim {
    pub what: ItemType,
    /// The damage of the weapon by its item, how difficult it is, and how accurate: 0 counts as 99.
    pub damage: i32,
    pub difficulty: i32,
    pub accuracy: i32,
    /// How fast somebody is with it: [`crate::melee::speed`].
    pub quick: f32,
    pub proficiency: i32,
    /// Power draw for a bow, and power throw for what is thrown.
    pub power: i32,
    pub riding: i32,
    pub horse_archery: i32,
    pub rides: bool,
    /// What a script has made of his accuracy.
    pub steady: f32,
    /// `use_crossbow_as_firearm`.
    pub as_firearm: bool,
    /// The share of what the weapon is not exact in that goes into the shot: [`by_weapon`].
    pub by_weapon: f32,
}

/// For whom a firearm counts in another way with `use_crossbow_as_firearm`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shooter {
    #[default]
    Anybody,
    /// The player, if he plays alone.
    Alone,
    /// An enemy of his. `reduce_combat_ai` makes him worse.
    AgainstHim { ease: i32 },
}

/// How much of what a weapon is not exact in goes into a shot.
pub fn by_weapon(what: ItemType, as_firearm: bool, who: Shooter) -> f32 {
    let is_such =
        as_firearm && matches!(what, ItemType::Crossbow | ItemType::Pistol | ItemType::Musket);
    match who {
        Shooter::Alone if is_such => 0.065,
        Shooter::AgainstHim { ease } if is_such => 0.08 * (1.0 + 0.15 * ease as f32),
        _ => 0.08,
    }
}

/// What he does while he aims.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Moment {
    /// Since he has raised the weapon.
    pub since: f32,
    /// How fast he goes, or his horse.
    pub speed: f32,
    pub floats: bool,
    /// How far he has turned lately, which only counts in multiplayer.
    pub turned: f32,
    /// A crossbow or a firearm that is not loaded does not aim.
    pub is_empty: bool,
    /// Two numbers that change smoothly with the time, for [`Spread::sways`].
    pub noise: [f32; 2],
}

/// How far a shot can go astray, and how much more the picture of that on the screen moves.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spread {
    pub strays: f32,
    pub sways: f32,
}

/// What both come to, as long as he goes on with that.
pub fn spread(own: &Aim, now: &Moment) -> Spread {
    let practised = own.proficiency as f32;
    let speed = now.speed + if now.floats { if own.rides { 6.0 } else { 2.0 } } else { 0.0 };
    let turned = (now.turned.abs() - 1.0).max(0.0);
    let steady = if own.accuracy == 0 { 99 } else { own.accuracy } as f32 * own.steady / 100.0;
    let by_weapon = own.by_weapon * (1.0 - steady);
    // A horse that goes on counts from one metre a second on. With a bow that is so in the air as well.
    let moves = if own.what == ItemType::Bow { speed } else { now.speed } > 1.0;
    let ride = 1.4 * 4.0 / (own.horse_archery as f32 + 4.0);
    let rides = |factor: f32, more: f32, skill: i32, practised: f32| {
        let used = 0.0004 * (own.riding + 5) as f32 * skill as f32 * practised;
        if moves { ride * (factor * (speed + more - used)).max(0.0) } else { 0.0 }
    };
    let (strays, goes, sways) = match own.what {
        ItemType::Bow => {
            let able = practised + 20.0 * own.power as f32;
            let heavy = (70 + 8 * own.damage + 10 * own.difficulty) as f32;
            let goes = match own.rides {
                true => rides(0.008, 3.0, own.horse_archery, able + 200.0),
                false if speed > 0.0 => 70.0 * (3.0 + speed) / (able + 1000.0),
                false => 0.0,
            };
            let drawn = 1.25 / own.quick.max(1e-3);
            let tires = drawn + (0.01 * (able - heavy / 2.0)).max(0.3);
            let (mut strays, mut sways) = ((0.00006 * (heavy + 50.0 - able)).max(0.0), 0.0);
            if now.since < drawn {
                strays += (1.0 - now.since / drawn - 0.001 * able).max(0.0);
            } else if now.since > tires {
                let tired = 0.0006 * heavy * (0.4 * (now.since - tires)).min(1.0);
                strays += 0.5 * tired;
                sways = tired * now.noise[1].max(-0.5);
            }
            (strays + 0.5 * turned * 100.0 / (able + 100.0), goes, sways)
        }
        ItemType::Thrown => {
            let able = practised + 20.0 * own.power as f32;
            let heavy = (8 * (30 + own.damage + 5 * own.difficulty)) as f32;
            let goes = match own.rides {
                true => rides(0.004, 5.0, own.horse_archery, able + 200.0),
                false if speed > 0.0 => 1.12 * (3.0 + speed) / (able + 50.0),
                false => 0.0,
            };
            let strays = (0.00012 * (heavy - able)).max(0.0);
            (strays + 0.3 * turned * 100.0 / (able + 100.0), goes, 0.0)
        }
        _ if now.is_empty => return Spread::default(),
        what => {
            let able = practised.max(1.0);
            let is_pistol = what == ItemType::Pistol;
            let goes = match own.rides {
                true => rides(0.005, 5.0, own.horse_archery + 2, able + 150.0),
                false if speed <= 0.01 => 0.0,
                false if own.as_firearm => {
                    let heavy = if is_pistol { 2.0 } else { 6.0 };
                    (1.4 * heavy * (speed - 0.01 * able).max(0.0) / able).min(1.0)
                }
                false => 4.2 * (3.0 + speed) / (able + 100.0),
            };
            let strays = (0.0001 * (100.0 + 2.0 * own.damage as f32 - able)).max(0.0)
                + (0.6 - 0.01 * (able + 100.0) * now.since).max(0.0);
            let turns = match own.as_firearm {
                true if is_pistol => 0.2 * turned * 100.0 / able,
                true => 0.65 * turned * 100.0 / able,
                false => 0.35 * turned * 100.0 / (able + 100.0),
            };
            (strays + turns, goes, 0.0)
        }
    };
    Spread { strays: (strays + goes + by_weapon).max(0.0), sways: goes * now.noise[0] + sways }
}

impl Spread {
    /// What both are after this time, on their way to `wanted`. They get larger twice as fast as smaller, and come to rest slowly
    /// if he does not aim.
    pub fn goes_to(self, wanted: Self, aims: bool, seconds: f32) -> Self {
        let grows = if wanted.strays > self.strays { 2.0 } else { 1.0 };
        let share = (seconds * if aims { 5.0 } else { 1.0 } * grows).min(1.0);
        Self {
            strays: self.strays + (wanted.strays - self.strays) * share,
            sways: self.sways + (wanted.sways - self.sways) * share,
        }
    }
}

/// What makes somebody err who is steered by no player.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Errs {
    pub proficiency: i32,
    /// `reduce_combat_ai`, from 0 to 2: the higher it is, the worse they shoot.
    pub ease: i32,
    /// Where the other one is, seen from him, and how fast he moves, compared with him.
    pub to: Vec3,
    pub moves: Vec3,
    /// How far one can see at most.
    pub fog: f32,
    pub hour: f32,
}

/// By how much each part of the direction in which he aims can be wrong.
pub fn errs(own: &Errs) -> f32 {
    let (ease, practised) = (own.ease as f32, own.proficiency as f32 + 20.0);
    let far = own.to.length();
    // How much the direction to the other one changes in a second.
    let later = (own.to + own.moves).normalize_or_zero();
    let aside = own.to.normalize_or_zero().cross(later).length();
    let still = 0.65 * (1.0 + 0.5 * ease) / practised;
    let moving = 0.3 * (0.5 + 0.5 * ease) * own.moves.length() * aside * 10.0;
    let dark = if crate::horses::is_night(own.hour) { 0.001 * far } else { 0.0 };
    let fog = if own.fog > 0.0 && own.fog < 200.0 { 0.05 * far / own.fog } else { 0.0 };
    (still + moving / ((far + 10.0) * practised)).min(0.2) + fog + dark
}

/// Where he aims who errs that much.
pub fn wrong(way: Vec3, errs: f32, chance: &mut dyn FnMut() -> f32) -> Vec3 {
    let off = Vec3::from_array(std::array::from_fn(|_| (0.5 - chance()) * errs));
    (way + off).normalize_or(way)
}

/// Where a shot goes that somebody aims there. Most of them stay near the middle of what it can be off.
pub fn strays(way: Vec3, spread: f32, chance: &mut dyn FnMut() -> f32) -> Vec3 {
    let off = (chance() - 0.5) * 2.0 * spread;
    let around = chance() * TAU;
    let side = way.cross(Vec3::Z).normalize_or(Vec3::X);
    let up = side.cross(way);
    way * off.cos() + (side * around.sin() + up * around.cos()) * off.sin()
}

/// Seconds between two points of the way of a shot, and how many there are. It goes straight from each to the next.
pub const POINT: f32 = 0.02;
pub const POINTS: u32 = 499;

/// What slows a shot, and how strongly it falls. Some items ignore both.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Air {
    pub friction: f32,
    pub gravity: f32,
}

/// The next point of the way of a shot, and how fast it is there.
pub fn flies_on([at, flies]: [Vec3; 2], air: &Air) -> [Vec3; 2] {
    let flies = flies - Vec3::Z * air.gravity * POINT;
    [at + flies * POINT, flies * (1.0 - air.friction * flies.length() * POINT)]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(own: f32, wanted: f32) {
        assert!((own - wanted).abs() < 1e-3, "{own} instead of {wanted}");
    }

    const BOW: Aim = Aim {
        what: ItemType::Bow,
        damage: 20,
        difficulty: 2,
        accuracy: 0,
        quick: 1.0,
        proficiency: 100,
        power: 3,
        riding: 0,
        horse_archery: 0,
        rides: false,
        steady: 1.0,
        as_firearm: false,
        by_weapon: 0.08,
    };

    #[test]
    fn a_strong_archer_shoots_faster_as_far_as_the_bow_lets_him() {
        let own = Throw {
            what: ItemType::Bow,
            shoots: 50,
            difficulty: 2,
            power_draw: 3,
            power_throw: 5,
            rides: None,
            rains: false,
        };
        near(launches(&own), 60.0 * 1.36f32.sqrt());
        near(launches(&Throw { power_draw: 9, ..own }), 60.0 * 1.72f32.sqrt());
        near(launches(&Throw { rides: Some(10), ..own }), 60.0 * (1.36f32 * 0.99).sqrt());
        let what = |what: ItemType| launches(&Throw { what, rains: true, ..own });
        near(what(ItemType::Crossbow), 60.0 * 0.75f32.sqrt());
        near(what(ItemType::Thrown), 60.0 * 1.5f32.sqrt());
        near(what(ItemType::Musket), 60.0);
        // All of his own speed ahead counts, and a tenth of that to the side.
        assert_eq!(begins(Vec3::Y, 60.0, Vec3::new(3.0, 4.0, 0.0)), Vec3::new(0.3, 64.0, 0.0));
    }

    #[test]
    fn a_bow_is_steady_for_a_while_once_it_is_drawn() {
        let at = |since: f32, speed: f32| {
            spread(&BOW, &Moment { since, speed, ..Moment::default() }).strays
        };
        // H is 250 and P 160: it is drawn after 1.25 seconds, and steady for 0.35.
        let rest = 0.00006 * 140.0 + 0.08 * 0.01;
        near(at(1.4, 0.0), rest);
        near(at(0.5, 0.0), rest + 1.0 - 0.4 - 0.16);
        near(at(2.6, 0.0), rest + 0.5 * 0.15 * 0.4);
        near(at(9.0, 0.0), rest + 0.5 * 0.15);
        near(at(1.4, 3.0), rest + 70.0 * 6.0 / 1160.0);
    }

    #[test]
    fn the_spread_grows_twice_as_fast_as_it_gets_smaller() {
        let to = |from: f32, wanted: f32, aims: bool| {
            let of = |strays: f32| Spread { strays, sways: 0.0 };
            of(from).goes_to(of(wanted), aims, 0.05).strays
        };
        near(to(0.0, 1.0, true), 0.5);
        near(to(1.0, 0.0, true), 0.75);
        near(to(1.0, 0.0, false), 0.95);
    }

    #[test]
    fn an_empty_crossbow_aims_nowhere_and_a_loaded_one_soon() {
        let own = Aim { what: ItemType::Crossbow, damage: 40, ..BOW };
        let at = |since: f32, is_empty: bool| {
            spread(&own, &Moment { since, is_empty, ..Moment::default() }).strays
        };
        assert_eq!(at(1.0, true), 0.0);
        near(at(0.1, false), 0.008 + 0.4 + 0.0008);
        near(at(0.4, false), 0.008 + 0.0008);
    }

    #[test]
    fn firearms_are_better_in_the_hands_of_a_player_alone_and_worse_in_those_of_his_enemies() {
        let own = |what: ItemType, as_firearm: bool| {
            [Shooter::Anybody, Shooter::Alone, Shooter::AgainstHim { ease: 2 }]
                .map(|who| by_weapon(what, as_firearm, who))
        };
        assert_eq!(own(ItemType::Musket, true), [0.08, 0.065, 0.08 * 1.3]);
        assert_eq!(own(ItemType::Musket, false), [0.08; 3]);
        assert_eq!(own(ItemType::Bow, true), [0.08; 3]);
    }

    #[test]
    fn nobody_errs_by_more_than_he_may_and_darkness_and_fog_add_to_it() {
        let own = Errs {
            proficiency: 100,
            ease: 0,
            to: Vec3::Y * 50.0,
            moves: Vec3::ZERO,
            fog: 0.0,
            hour: 12.0,
        };
        near(errs(&own), 0.65 / 120.0);
        near(errs(&Errs { ease: 2, ..own }), 1.3 / 120.0);
        near(errs(&Errs { hour: 23.0, ..own }), 0.65 / 120.0 + 0.05);
        near(errs(&Errs { fog: 100.0, ..own }), 0.65 / 120.0 + 0.025);
        assert!(errs(&Errs { moves: Vec3::X * 5.0, ..own }) > errs(&own));
        near(errs(&Errs { proficiency: -17, ..own }), 0.2);
    }

    #[test]
    fn a_shot_goes_astray_to_any_side_and_keeps_its_length() {
        let mut all = [0.0, 0.25].into_iter();
        let way = strays(Vec3::Y, 0.1, &mut || all.next().unwrap());
        near(way.length(), 1.0);
        near(way.angle_between(Vec3::Y), 0.1);
        near(way.x, -(0.1f32.sin()));
    }

    #[test]
    fn a_shot_falls_and_gets_slower() {
        let after =
            |air: Air| (0..50).fold([Vec3::ZERO, Vec3::Y * 60.0], |own, _| flies_on(own, &air));
        // The fall of each of fifty points adds up, and nothing holds it back ahead.
        let [at, _] = after(Air { friction: 0.0, gravity: 9.8 });
        near(at.z, -9.8 * POINT * POINT * 1275.0);
        near(at.y, 60.0);
        // 1 / (1 / 60 + 0.002) after a second.
        let [_, flies] = after(Air { friction: 0.002, gravity: 0.0 });
        assert!((flies.y - 53.57).abs() < 0.1, "{flies}");
    }
}
