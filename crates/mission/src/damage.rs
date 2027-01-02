//! What a hit does: how hard it is, what armor leaves of it, and what becomes of whom it meets.
//!
//! Each rule is a function that knows nothing of a mission. Whatever is left to chance comes from outside, as numbers
//! from 0 up to below 1, and in the order in which the original draws them.

use crate::{Fighting, Hurts, ItemType, Way};
use glam::{Vec2, Vec3};

/// Nothing hits harder, and nothing costs more.
const MOST: f32 = 500.0;

/// How a value goes from 0 to 1 between two places.
fn rise(at: f32, from: f32, to: f32) -> f32 {
    ((at - from) / (to - from)).clamp(0.0, 1.0)
}

/// Whether a strike pierces with the point of the weapon: a thrust, or one from above with a spear that has
/// `itcf_overswing_spear`.
pub fn stabs(way: Way, spear: bool) -> bool {
    way == Way::Thrust || spear && way == Way::Over
}

/// How much of its speed a strike has at this moment, from 0 to 1. `facing` is for somebody on foot who swings at
/// somebody else from a side: the cosine of the angle between where his body points and where the other one is.
pub fn swing_power(way: Way, spear: bool, facing: Option<f32>, progress: f32) -> f32 {
    if stabs(way, spear) {
        return rise(progress, 0.0, 0.45).min(1.0 - rise(progress, 0.7, 0.85));
    }
    match (way, facing) {
        (Way::Over, _) => rise(progress, 0.3, 0.45),
        (_, Some(facing)) => rise(facing, 0.05, 0.55),
        (_, None) => rise(progress, 0.2, 0.45).min(1.0 - rise(progress, 0.7, 0.9)),
    }
}

/// Where a weapon goes that points along `blade`.
pub fn heading(way: Way, spear: bool, blade: Vec3) -> Vec3 {
    if stabs(way, spear) {
        return blade;
    }
    let side = Vec3::Z.cross(blade).normalize_or_zero();
    match way {
        Way::Right => side,
        Way::Left => -side,
        _ => {
            let down = blade.cross(side).normalize_or_zero();
            if down.z > 0.0 { -down } else { down }
        }
    }
}

/// How fast a strike meets somebody, as a share of its own full speed. `meets` is how much faster whoever strikes goes
/// where his weapon goes than the other one, in metres a second, `weapon` the speed of the weapon by its item, and
/// `rides` is for either of them.
pub fn pace(way: Way, power: f32, meets: f32, weapon: f32, rides: bool) -> f32 {
    if power < 1e-6 {
        return 0.0;
    }
    let own = if rides { 15.5 } else { 19.5 } * weapon / 100.0;
    let own = if way == Way::Thrust { own * 0.93 } else { own };
    (power + meets / own.max(1e-3)).clamp(0.0, 3.0)
}

/// What comes of the seconds for which a strike was held after it was ready.
fn held(seconds: f32) -> f32 {
    match seconds {
        ..0.5 => 1.0 + seconds / 2.0,
        ..0.6 => 1.25,
        ..1.1 => 1.1 + 0.3 * (1.1 - seconds),
        _ => 1.1,
    }
}

/// What becomes of the force of a weapon that is made for two hands if one of them holds something else, a shield or the
/// reins.
pub fn one_handed(what: ItemType, two_handed: bool, other_hand: bool) -> f32 {
    let is_long = what == ItemType::Polearm;
    if !other_hand || !is_long && what != ItemType::TwoHanded {
        return 1.0;
    }
    0.85 * if is_long { 0.85 } else { 1.0 } * if two_handed { 0.9 } else { 1.0 }
}

/// What somebody can do with the weapon in his hand.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Skill {
    pub strength: i32,
    pub proficiency: i32,
    pub power_strike: i32,
    /// [`one_handed`].
    pub grip: f32,
}

impl Skill {
    fn of(&self, rules: &Fighting, hit: f32) -> f32 {
        let practised = rules.unskilled + rules.by_proficiency * self.proficiency as f32;
        let power = 1.0 + rules.power_strike * self.power_strike as f32;
        (hit * practised * power + self.strength as f32 * rules.by_strength) * self.grip
    }
}

/// A strike that meets somebody.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    /// The points of his weapon and what he can do with it, or nothing for bare hands.
    pub weapon: Option<(f32, Skill)>,
    /// That of whoever strikes with his hands.
    pub strength: i32,
    pub way: Way,
    pub spear: bool,
    /// What is left of it: 1 at first, and less once it has gone through something.
    pub left: f32,
    /// Seconds for which it was held after it was ready.
    pub held: f32,
    /// [`pace`].
    pub pace: f32,
    /// `agent_set_damage_modifier`.
    pub factor: f32,
}

/// How hard a strike is.
pub fn strike(rules: &Fighting, stroke: &Stroke) -> f32 {
    let points = match stroke.weapon {
        Some((points, _)) => points * held(stroke.held),
        None => rules.fist + rules.fist_by_strength * stroke.strength as f32,
    };
    let down = stroke.way == Way::Over && !stroke.spear;
    let down = if down { 1.1 } else { 1.0 };
    let speed = stroke.pace.powf(rules.speed_power);
    let hit = points * stroke.left * down * speed * stroke.factor;
    stroke.weapon.map_or(hit, |(_, skill)| skill.of(rules, hit)).clamp(0.0, MOST)
}

/// How hard a kick is.
pub fn kick(rules: &Fighting, strength: i32, factor: f32) -> f32 {
    (rules.kick * (strength as f32 + 10.0) * factor).clamp(0.0, MOST)
}

/// How hard a lance under the arm is, or one that is braced. `meets` is the velocity of whoever holds it less that of the
/// other one, `multiplier` is `couched_lance_damage_multiplier`, and `factor` is `agent_set_damage_modifier`.
pub fn couched(
    rules: &Fighting,
    (points, skill): (f32, &Skill),
    lance: Vec3,
    meets: Vec3,
    (multiplier, factor): (f32, f32),
) -> f32 {
    let speed = meets.length();
    let straight = meets.dot(lance) / speed.max(1e-6);
    let hit = (points + 5.0) * speed.powf(1.8) * 0.2 * (0.2 + straight) * multiplier;
    skill.of(rules, hit * factor).clamp(0.0, MOST)
}

/// Something that was shot or thrown and meets somebody.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flying {
    /// What it has been shot with, or what was thrown.
    pub what: ItemType,
    pub points: f32,
    /// How fast both meet, as a share of how fast it was at first.
    pub speed: f32,
    /// As for [`Stroke`].
    pub left: f32,
    /// `agent_set_ranged_damage_modifier`.
    pub factor: f32,
    pub strength: i32,
    pub proficiency: i32,
    /// Levels of power draw for a bow, of which up to four more count than it asks for, or of power throw.
    pub power: i32,
    pub difficulty: i32,
    /// The levels of horse archery of whoever shoots from a horse.
    pub rides: Option<i32>,
    pub rain: bool,
}

/// How hard it is. The powers are those of `missile_damage_speed_power` and of a level of power draw and of power throw.
pub fn shot(rules: &Fighting, flying: &Flying, [speed, draw, throw]: [f32; 3]) -> f32 {
    let practised = rules.unskilled + rules.by_proficiency * flying.proficiency as f32;
    let rides = flying.rides.map_or(1.0, |level| 0.8 + 0.019 * level as f32);
    let (wet, strength) = (flying.rain, flying.strength as f32 * rules.by_strength);
    let hit = flying.speed.powf(speed) * flying.points * flying.left * flying.factor;
    let (share, more) = match flying.what {
        ItemType::Bow => {
            let power = flying.power.min(flying.difficulty.saturating_add(4)) as f32;
            let wet = if wet { 0.9 } else { 1.0 };
            (practised * (1.0 + draw * power) * rides * wet, strength)
        }
        ItemType::Crossbow => (if wet { 0.75 } else { 1.0 }, 0.0),
        ItemType::Thrown => (practised * (1.0 + throw * flying.power as f32) * rides, strength),
        _ => (practised, strength),
    };
    (hit * share + more).clamp(0.0, MOST)
}

/// What armor leaves of a hit. `soak` and `reduces` are the factors of `module.ini` for this kind of damage, and already
/// those of a weapon that gets through armor better.
pub fn behind_armor(
    hit: f32,
    armor: f32,
    [soak, reduces]: [f32; 2],
    chance: &mut dyn FnMut() -> f32,
) -> f32 {
    let mut part = |least: f32| least + (1.0 - least) * chance();
    let soaked = soak * armor * part(0.45);
    let hit = hit * part(0.9);
    let rest = (hit - soaked).max(0.0);
    let stopped = soaked + rest * (1.0 - (-0.014 * reduces * armor * part(0.45)).exp());
    hit - (stopped + 0.5).floor()
}

/// The bone of a head.
pub(crate) const HEAD: usize = 9;
const HEAD_OF_HORSE: usize = 7;

/// Which armor covers a bone of a person.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cover {
    Head,
    Body,
    Legs,
}

impl Cover {
    pub fn of(bone: usize) -> Self {
        match bone {
            HEAD => Self::Head,
            1..=6 => Self::Legs,
            _ => Self::Body,
        }
    }
}

/// What the place of a hit does to the damage behind armor. `flies` is for what was shot or thrown.
pub fn at_bone(damage: f32, bone: usize, is_horse: bool, flies: bool) -> f32 {
    let share = match (is_horse, bone) {
        (true, HEAD_OF_HORSE) | (false, HEAD) => 1.2 * if flies { 1.75 } else { 1.0 },
        (false, 1 | 2 | 4 | 5) => 0.9,
        _ => 1.0,
    };
    (damage * share).clamp(0.0, MOST)
}

/// Whoever is not on his feet any more after a hit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stumbles {
    /// `strike2_`.
    Lightly,
    /// `strike3_`.
    Badly,
    /// `strike_fall_back_rise`.
    Falls,
}

/// A hit, as far as it decides what somebody does about it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Impact {
    /// How hard it was before armor, and what it costs him.
    pub hit: f32,
    pub damage: f32,
    pub hurts: Hurts,
    /// The weapon and its weight, if there is one, and whether it has `itp_can_knock_down`.
    pub what: Option<ItemType>,
    pub weight: f32,
    pub knocks: bool,
    /// It comes from a lance under an arm, or from a horse that runs into him.
    pub charges: bool,
    pub horse: bool,
    pub kick: bool,
    /// It has gone through what he held up.
    pub crushed: bool,
    /// He does something about it whatever it costs him.
    pub always: bool,
    /// Where it goes.
    pub along: Vec3,
}

/// Somebody who is hit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub strength: i32,
    /// Where his body points, in radians to the left of Y.
    pub yaw: f32,
    pub rides: bool,
    /// He lies there already, or is about to.
    pub falls: bool,
    /// He is in the air because something has pushed him.
    pub floats: bool,
    pub crouches: bool,
}

/// What somebody does who was hit: with his whole body or his legs, with his upper body, and how fast he goes from there,
/// in metres a second.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reaction {
    pub lower: Option<Stumbles>,
    pub upper: Option<Stumbles>,
    pub push: Option<Vec3>,
}

/// What somebody does about a hit. Damage below `least` does not stop him: `damage_interrupt_attack_threshold`.
pub fn reaction(
    impact: &Impact,
    who: &Hit,
    least: f32,
    chance: &mut dyn FnMut() -> f32,
) -> Reaction {
    use Stumbles::{Badly, Falls, Lightly};
    let &Impact { hit, along, charges, .. } = impact;
    let hurts = |chance: &mut dyn FnMut() -> f32| {
        let mut felt = || (1.0 + chance()) * 0.2 * (who.strength as f32 + 15.0);
        (impact.damage >= 1.0 || hit >= felt()) && impact.damage >= least
    };
    let reacts = impact.horse || impact.always || impact.kick || hurts(chance);
    let (side, ahead) = {
        let (sin, cos) = who.yaw.sin_cos();
        (Vec3::new(cos, sin, 0.0), Vec3::new(-sin, cos, 0.0))
    };
    let is_plain = impact
        .what
        .is_some_and(|what| what.is_ranged() || what == ItemType::Polearm && !impact.knocks);
    let mut out = Reaction::default();
    if who.rides {
        out.upper = Some(Lightly);
    } else if impact.kick {
        (out.lower, out.push) = (Some(Badly), Some(along * (2.1 + 0.2 * chance())));
    } else if is_plain {
        if reacts {
            let (likely, above) = match impact.what {
                Some(ItemType::Polearm) => (0.5, 15.0),
                Some(ItemType::Thrown) => (0.4, 15.0),
                Some(ItemType::Bow | ItemType::Crossbow) => (0.3, 25.0),
                _ => (0.0, 0.0),
            };
            let badly = likely > 0.0 && chance() < likely && hit > above;
            out.lower = Some(if badly { Badly } else { Lightly });
            out.push = badly.then(|| along * (2.1 + 0.2 * chance()));
        }
    } else {
        let weight = impact.what.map_or(0.33, |_| (0.33 * impact.weight).min(2.0));
        let likely = (0.015 * (hit - 20.0) / 2.0).min(0.15) * weight;
        let down = charges && hit > 10.0 || chance() < likely && impact.hurts == Hurts::Blunt;
        let can = impact.what.is_none() || impact.knocks;
        if down && can && !impact.crushed && !who.falls {
            (out.lower, out.upper) = (Some(Falls), Some(Falls));
            let more = if charges { along * (1.5 + 0.4 * chance()) } else { Vec3::ZERO };
            out.push = Some(more - ahead * 0.6);
        } else {
            out.upper = Some(Lightly);
            if charges || hit > 15.0 && chance() < 0.3 {
                let aside = (chance() - 0.5) * 0.5;
                out.push = Some(side * aside + along * (chance() + 0.6) * (hit + 30.0) * 0.02);
            }
        }
    }
    if !reacts {
        return Reaction::default();
    }
    out.push = out.push.filter(|_| !who.rides && !who.floats);
    if impact.horse {
        out.push = out.push.map(|_| Vec3::Z);
    }
    // Whoever crouches and stays where he is stumbles only above his hips.
    if who.crouches && out.push.is_none() {
        out.upper = out.upper.or(out.lower);
        out.lower = None;
    }
    out
}

/// How somebody falls, by his troop.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Falls {
    #[default]
    Soldier,
    Hero,
    /// `tf_allways_fall_dead`.
    Dead,
}

/// Whether somebody who falls is dead, and not only wounded. `surgery` is for those on the side of the player: how
/// well his party heals.
pub fn dies(
    who: Falls,
    arena: bool,
    hurts: Hurts,
    surgery: Option<i32>,
    chance: &mut dyn FnMut() -> f32,
) -> bool {
    if arena || who == Falls::Dead {
        return !arena;
    }
    let is_spared = hurts == Hurts::Blunt || who == Falls::Hero;
    !is_spared && surgery.is_none_or(|level| chance() > 0.25 + 0.04 * level as f32)
}

/// What is left of a horse that the player came with, and that dies under him in a battle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HorseSuffers {
    /// It is `imod_lame` from here on.
    Lame,
    /// It was lame or swaybacked already, and is gone.
    Lost,
}

pub fn horse_suffers(modifier: i32, chance: &mut dyn FnMut() -> f32) -> Option<HorseSuffers> {
    const LAME: i32 = 30;
    const SWAYBACKED: i32 = 31;
    let is_weak = [LAME, SWAYBACKED].contains(&modifier);
    let suffers = if is_weak { HorseSuffers::Lost } else { HorseSuffers::Lame };
    (chance() < 0.2).then_some(suffers)
}

/// The experience for bringing down somebody of a level. `factor` is the multiplier of `module.ini` for whoever did it.
pub fn experience(level: i32, arena: bool, factor: f32) -> i64 {
    let whole = ((i64::from(level) + 10).pow(2) / 10) as f64;
    (whole * if arena { 0.1 } else { 1.0 } * f64::from(factor)).floor() as i64
}

/// How hard it was to hit somebody from here with something that flies, from 1 to 12. `meets` is the velocity of the one
/// less that of the other.
pub fn difficulty(way: Vec2, meets: Vec2) -> f32 {
    let far = way.length();
    let aside = meets.perp_dot(way).abs() / far.max(1e-6);
    ((far + 4.0) * 0.25 * 0.3 * 0.25 * (aside + 4.0)).clamp(1.0, 12.0)
}

/// How much somebody gets better with a weapon whose proficiency he has, when he hurts an enemy of this level.
/// `limit` is how far he gets easily, and `difficulty` that of [`difficulty`], or 1 for a strike.
pub fn practice(
    proficiency: f32,
    limit: f32,
    damage: f32,
    (level, arena): (i32, bool),
    difficulty: f32,
) -> f32 {
    let worth = damage * if arena { 0.33 } else { 1.0 } * (level as f32 + 10.0) * 0.05;
    let steps = (1..15).filter(|step| proficiency > *step as f32 * 50.0).count();
    let slow = if proficiency > limit { 20.0 / (proficiency - limit + 20.0) } else { 1.0 };
    let gets = 0.04 * worth * difficulty * 70.0 / (proficiency + 70.0) * slow;
    gets * f32::powi(0.65, steps as i32)
}

/// How hard a horse is that runs into somebody. `nears` is how fast both come together along the line between them, and
/// `multiplier` is `horse_charge_damage_multiplier`.
pub fn charge(charge: i32, speed: f32, nears: f32, multiplier: f32) -> f32 {
    (0.007 * (charge as f32 + 5.0) * speed * (nears + 0.1) * multiplier).clamp(0.0, MOST)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(own: f32, wanted: f32) {
        assert!((own - wanted).abs() < 0.01 * wanted.abs().max(0.1), "{own}, not {wanted}");
    }

    /// A strike from the right in its full course, with 28 points, by somebody of 100 points of proficiency.
    fn stroke() -> Stroke {
        let skill = Skill { strength: 10, proficiency: 100, power_strike: 0, grip: 1.0 };
        Stroke {
            weapon: Some((28.0, skill)),
            strength: 10,
            way: Way::Right,
            spear: false,
            left: 1.0,
            held: 0.0,
            pace: 1.0,
            factor: 1.0,
        }
    }

    #[test]
    fn a_strike_is_harder_the_better_he_is_and_the_faster_they_meet() {
        let rules = Fighting::default();
        let hit = |change: fn(&mut Stroke)| {
            let mut own = stroke();
            change(&mut own);
            strike(&rules, &own)
        };
        near(hit(|_| ()), 30.0);
        near(hit(|own| own.pace = 1.5), 65.0);
        // Nothing but his strength is left of a strike that hardly moves.
        near(hit(|own| own.pace = 0.0), 2.0);
        near(hit(|own| own.held = 0.55), 37.0);
        near(hit(|own| own.held = 9.0), 32.8);
        near(hit(|own| own.way = Way::Over), 32.8);
        near(hit(|own| (own.way, own.spear) = (Way::Over, true)), 30.0);
        near(hit(|own| own.weapon = None), 5.0);
        // A long weapon that is made for two hands, in one of them.
        near(one_handed(ItemType::Polearm, true, true), 0.85 * 0.85 * 0.9);
        near(one_handed(ItemType::OneHanded, true, true), 1.0);
    }

    #[test]
    fn a_strike_gets_its_force_on_its_way_and_loses_it_again() {
        let power = |way, facing, progress| swing_power(way, false, facing, progress);
        assert_eq!(
            [0.0, 0.45, 0.7, 0.85].map(|at| power(Way::Thrust, None, at)),
            [0.0, 1.0, 1.0, 0.0]
        );
        assert_eq!([0.2, 0.5, 0.9].map(|at| power(Way::Left, None, at)), [0.0, 1.0, 0.0]);
        // On foot it only counts whether he has turned to the other one.
        assert_eq!([0.0, 1.0].map(|facing| power(Way::Left, Some(facing), 0.9)), [0.0, 1.0]);
        assert_eq!([0.3, 0.45, 1.0].map(|at| power(Way::Over, None, at)), [0.0, 1.0, 1.0]);
        // To ride at somebody makes a strike faster, and to be too slow for him makes nothing of it.
        near(pace(Way::Right, 1.0, 15.5, 100.0, true), 2.0);
        near(pace(Way::Right, 1.0, -40.0, 100.0, false), 0.0);
        near(heading(Way::Right, false, Vec3::Y).x, -1.0);
        near(heading(Way::Over, false, Vec3::Y).z, -1.0);
    }

    #[test]
    fn a_lance_counts_by_how_fast_both_come_together() {
        let skill = Skill { strength: 10, proficiency: 100, power_strike: 0, grip: 0.7225 };
        let hit = |meets: Vec3| {
            couched(&Fighting::default(), (28.0, &skill), Vec3::Y, meets, (0.65, 1.0))
        };
        near(hit(Vec3::Y * 10.0), 236.0);
        // Beside it there is hardly anything.
        assert!(hit(Vec3::X * 10.0) < 41.0 && hit(Vec3::ZERO) < 2.0);
        near(charge(10, 9.6, 9.6, 1.0), 9.8);
        near(kick(&Fighting::default(), 20, 1.5), 15.75);
    }

    #[test]
    fn a_shot_loses_what_it_has_lost_of_its_speed() {
        let bow = Flying {
            what: ItemType::Bow,
            points: 30.0,
            speed: 1.0,
            left: 1.0,
            factor: 1.0,
            strength: 10,
            proficiency: 100,
            power: 6,
            difficulty: 0,
            rides: None,
            rain: false,
        };
        let hit = |own: Flying| shot(&Fighting::default(), &own, [1.9, 0.14, 0.1]);
        // Only four levels more than the bow asks for count.
        near(hit(bow), 30.0 * 1.56 + 2.0);
        near(hit(Flying { speed: 0.5, ..bow }), 30.0 * 1.56 * 0.268 + 2.0);
        near(hit(Flying { rain: true, ..bow }), 30.0 * 1.56 * 0.9 + 2.0);
        near(hit(Flying { rides: Some(0), ..bow }), 30.0 * 1.56 * 0.8 + 2.0);
        near(hit(Flying { what: ItemType::Crossbow, rain: true, ..bow }), 22.5);
        near(hit(Flying { what: ItemType::Thrown, ..bow }), 30.0 * 1.6 + 2.0);
    }

    #[test]
    fn armor_stops_a_part_and_makes_the_rest_less() {
        let left = |armor: f32, drawn: f32| behind_armor(100.0, armor, [0.8, 1.0], &mut || drawn);
        near(left(0.0, 1.0), 100.0);
        near(left(20.0, 0.0), 73.0);
        near(left(20.0, 1.0), 63.0);
        near(at_bone(10.0, HEAD, false, false), 12.0);
        near(at_bone(10.0, HEAD, false, true), 21.0);
        near(at_bone(10.0, 1, false, true), 9.0);
        near(at_bone(10.0, 3, false, true), 10.0);
        near(at_bone(10.0, HEAD_OF_HORSE, true, false), 12.0);
    }

    fn impact() -> Impact {
        Impact {
            hit: 30.0,
            damage: 10.0,
            hurts: Hurts::Cut,
            what: Some(ItemType::OneHanded),
            weight: 2.0,
            knocks: false,
            charges: false,
            horse: false,
            kick: false,
            crushed: false,
            always: false,
            along: Vec3::Y,
        }
    }

    const STANDS: Hit =
        Hit { strength: 10, yaw: 0.0, rides: false, falls: false, floats: false, crouches: false };

    #[test]
    fn whoever_is_hit_stumbles_or_falls() {
        let does =
            |impact: Impact, who: Hit, drawn: f32| reaction(&impact, &who, 3.0, &mut || drawn);
        let lightly = Reaction { upper: Some(Stumbles::Lightly), ..Reaction::default() };
        assert_eq!(does(impact(), STANDS, 0.9), lightly);
        assert_eq!(does(Impact { damage: 2.0, ..impact() }, STANDS, 0.9), Reaction::default());
        // A kick does it always, and a horse that is fast enough throws him over.
        let kicked = does(Impact { kick: true, damage: 0.0, ..impact() }, STANDS, 0.5);
        assert_eq!(kicked.lower, Some(Stumbles::Badly));
        near(kicked.push.unwrap().y, 2.2);
        let ridden = Impact { charges: true, horse: true, what: None, ..impact() };
        let thrown = does(ridden, STANDS, 0.9);
        assert_eq!((thrown.lower, thrown.push), (Some(Stumbles::Falls), Some(Vec3::Z)));
        assert_eq!(does(Impact { hit: 9.0, ..ridden }, STANDS, 0.9).lower, None);
        // A long weapon keeps him from walking on.
        let long = Impact { what: Some(ItemType::Polearm), ..impact() };
        assert_eq!(does(long, STANDS, 0.9).lower, Some(Stumbles::Lightly));
        assert_eq!(does(long, STANDS, 0.4).lower, Some(Stumbles::Badly));
        // Riders keep their seat.
        let rides = Hit { rides: true, ..STANDS };
        assert_eq!(does(ridden, rides, 0.0), lightly);
    }

    #[test]
    fn heroes_and_those_who_were_hit_with_something_blunt_live_on() {
        let dead = |who: Falls, hurts: Hurts, surgery: Option<i32>, drawn: f32| {
            dies(who, false, hurts, surgery, &mut || drawn)
        };
        assert!(dead(Falls::Soldier, Hurts::Cut, None, 0.0));
        assert!(
            !dead(Falls::Soldier, Hurts::Blunt, None, 0.0)
                && !dead(Falls::Hero, Hurts::Cut, None, 0.0)
        );
        assert!(dead(Falls::Dead, Hurts::Blunt, Some(10), 0.0));
        // 0.25 and 0.04 more for each level of the one who heals.
        assert!(
            !dead(Falls::Soldier, Hurts::Cut, Some(5), 0.44)
                && dead(Falls::Soldier, Hurts::Cut, Some(5), 0.46)
        );
        assert!(!dies(Falls::Dead, true, Hurts::Cut, None, &mut || 0.0));
        let horse = |modifier: i32, drawn: f32| horse_suffers(modifier, &mut || drawn);
        assert_eq!([horse(0, 0.1), horse(0, 0.3)], [Some(HorseSuffers::Lame), None]);
        assert_eq!(horse(30, 0.1), Some(HorseSuffers::Lost));
    }

    #[test]
    fn he_learns_more_from_strong_enemies_and_less_the_better_he_is() {
        assert_eq!([experience(10, false, 2.0), experience(10, true, 2.0)], [80, 8]);
        // An arena counts a tenth, and is rounded once.
        assert_eq!(experience(49, true, 2.08), 72);
        let gets = |q: f32, limit: f32| practice(q, limit, 50.0, (10, false), 1.0);
        near(gets(0.0, 60.0), 2.0);
        near(gets(50.0, 60.0), 2.0 * 70.0 / 120.0);
        near(gets(80.0, 60.0), 2.0 * 70.0 / 150.0 * 0.5 * 0.65);
        // Far away, and aside of how the other one goes, it is harder.
        near(difficulty(Vec2::Y * 4.0, Vec2::ZERO), 1.0);
        near(difficulty(Vec2::Y * 36.0, Vec2::X * 4.0), 6.0);
    }
}
