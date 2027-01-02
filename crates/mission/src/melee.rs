//! Strikes and what somebody holds up against them: how long both take, when a weapon can hit, what a parry and a shield
//! hold off, and what comes of it for both.
//!
//! As in [`crate::damage`], each rule is a function that knows nothing of a mission.

use crate::{Hurts, ItemType, Way, damage::stabs, shape};
use glam::{Affine3A, Vec2, Vec3, Vec3Swizzles};

/// How fast somebody is with a thing in his hand, as a share of what `actions.txt` says.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Handling {
    pub what: ItemType,
    /// The speed of the item.
    pub speed: i32,
    pub two_handed: bool,
    pub proficiency: i32,
    /// Levels of the skill with shields.
    pub shield: i32,
    /// He has something in his left hand besides, or he rides.
    pub other_hand: bool,
    /// `combat_speed`, from 0 to 4. 2 is the usual one.
    pub tempo: i32,
}

pub fn speed(with: &Handling) -> f32 {
    use ItemType::{Bow, OneHanded, Polearm, Shield, TwoHanded};
    let (own, practised) = (with.speed as f32 / 100.0, with.proficiency as f32);
    let speed = match with.what {
        Shield => return own * (1.0 + 0.03 * with.shield as f32),
        Bow => own * (0.89 + 0.0011 * practised),
        _ => own * (0.93 + 0.0007 * practised),
    };
    let is_slow = with.other_hand && matches!(with.what, TwoHanded | Polearm);
    let slow = if is_slow { 0.15 + if with.two_handed { 0.05 } else { 0.0 } } else { 0.0 };
    let tempo = match with.what {
        OneHanded | TwoHanded | Polearm => 0.94 + 0.03 * with.tempo as f32,
        _ => 1.0,
    };
    (speed - slow) * tempo
}

/// How far a strike is once it is ready, and once it is over.
pub const READY: f32 = 0.99;

/// What becomes of a strike that is made ready.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Readies {
    GoesOn,
    /// He has changed his mind about where it comes from.
    Turns(Way),
    /// He holds it, which makes it harder.
    Holds,
    LetsGo,
}

/// `wants` is the strike that he wants now, and `since` the seconds since he has chosen the one that he readies.
pub fn readies(own: Way, wants: Option<Way>, progress: f32, since: f32) -> Readies {
    let is_ready = progress > READY;
    match wants {
        None if is_ready => Readies::LetsGo,
        Some(other) if other != own && since > 0.4 && progress < 0.3 => Readies::Turns(other),
        _ if is_ready => Readies::Holds,
        _ => Readies::GoesOn,
    }
}

/// Whether a strike that was let go can hit anything now. `from` and `until` are for those from a side and from above.
pub fn can_hit(way: Way, spear: bool, progress: f32, [from, until]: [f32; 2]) -> bool {
    let after = match way {
        Way::Thrust => return progress < until,
        Way::Over if spear => 0.1,
        _ => from,
    };
    after < progress && progress < until
}

/// What somebody holds up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Guard {
    Shield,
    Hands,
    /// His weapon, against strikes that come this way.
    Against(Way),
}

/// What comes at him.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Comes {
    pub way: Way,
    /// Whoever strikes has a weapon, and not only his hands.
    pub armed: bool,
    /// It is a lance under an arm.
    pub couched: bool,
    /// The weapon has `itp_has_upper_stab`.
    pub upper_stab: bool,
}

impl Comes {
    /// The way that counts: a lance under an arm is a thrust.
    pub fn goes(&self) -> Way {
        if self.couched { Way::Thrust } else { self.way }
    }
}

/// Seconds until a guard holds anything off. It goes by the speed of the shield, or else of the weapon.
pub fn guards_after(speed: Option<i32>) -> f32 {
    0.05 * speed.map_or(1.0, |speed| 100.0 / speed.max(1) as f32)
}

/// Whether a guard is on the side that something comes from. `aside` is how far to the left of where he who holds it up
/// looks the other one stands, in radians.
pub fn guards(guard: Guard, comes: &Comes, aside: f32) -> bool {
    let way = comes.goes();
    if comes.couched && guard != Guard::Shield || guard == Guard::Hands && comes.armed {
        return false;
    }
    let against = if let Guard::Against(way) = guard { way } else { way };
    let [from, to] = match (way, against) {
        (Way::Left, Way::Left) => [-1.2, 1.6],
        (Way::Left, Way::Right) => [0.6, 2.8],
        (Way::Right, Way::Right) => [-1.6, 1.2],
        (Way::Right, Way::Left) => [-2.8, -0.6],
        (Way::Over, Way::Over) | (Way::Thrust, Way::Thrust) => [-1.4, 1.4],
        _ => return false,
    };
    from <= aside && aside < to
}

/// Whether somebody who readies a strike himself meets this one with it. A lance only meets those who have a shield.
pub fn meets(own: Way, progress: f32, comes: &Comes, aside: f32, has_shield: bool) -> bool {
    let is_right = match (comes.goes(), own) {
        (Way::Thrust, Way::Over) => !comes.upper_stab,
        (Way::Right, Way::Left) | (Way::Left, Way::Right) => true,
        (comes, own) => comes == own && matches!(own, Way::Thrust | Way::Over),
    };
    (!comes.couched || has_shield)
        && is_right
        && (0.3..0.7).contains(&progress)
        && (-0.7..0.7).contains(&aside)
}

/// What a strike has met that stops it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stops {
    /// A guard, a wall, or somebody whom it does nothing to.
    #[default]
    Held,
    /// A guard that was just being raised.
    Raised,
    /// The strike of the other one.
    Strike,
    /// It does too little to somebody, and bounces off.
    Light,
}

impl Stops {
    /// What a guard is that somebody raises: how far its movement is, if he still does that. Hands are no such thing, and
    /// neither is a weapon on the side where it is in the way anyhow.
    pub fn by(guard: Guard, comes: Way, raises: Option<f32>) -> Self {
        let is_usual = matches!(guard, Guard::Shield)
            || matches!(guard, Guard::Against(way) if matches!(comes, Way::Over | Way::Thrust) || way == comes);
        let is_raised = raises.is_some_and(|progress| (0.2..0.9).contains(&progress));
        if is_raised && is_usual { Self::Raised } else { Self::Held }
    }
}

/// How much of the time a strike that was stopped costs: more if it has only just begun or is nearly over. `power` is that
/// of [`crate::damage::swing_power`].
pub fn off_balance(power: f32) -> f32 {
    1.0 / power.max(0.5)
}

/// Seconds for which somebody can begin no other strike whose strike was stopped.
pub fn stuns(stops: Stops, way: Way, spear: bool, off_balance: f32) -> f32 {
    let more = if stabs(way, spear) { 0.2 } else { 0.0 };
    match stops {
        Stops::Held => 0.35 * off_balance + more,
        Stops::Raised => 0.5 * off_balance + more,
        Stops::Strike => 0.4 * off_balance,
        // He only waits until that movement is over.
        Stops::Light => 0.0,
    }
}

/// Seconds for which somebody can begin no strike who has held one off, and the same after a heavy one.
pub const RECOVERS: [f32; 2] = [0.02, 0.52];

/// A weapon as far as it has weight.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Heft {
    pub what: ItemType,
    pub weight: f32,
    /// Its speed, or for a shield how wide it is, in centimetres.
    pub speed: i32,
}

/// A strike as far as it is heavy.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weight {
    pub with: Option<Heft>,
    pub way: Way,
    pub upper_stab: bool,
    pub hurts: Hurts,
    pub left: f32,
    pub held: f32,
}

/// Whether a strike throws back whoever holds it off with this, or with his hands.
pub fn is_heavy(strike: &Weight, with: Option<Heft>) -> bool {
    use ItemType::{Polearm, Shield, TwoHanded};
    let held = match strike.held {
        ..0.2 => 0.0,
        ..0.5 => 1.0 + strike.held,
        ..0.6 => 1.5,
        ..1.1 => 1.2 + 0.6 * (1.1 - strike.held),
        _ => 1.2,
    };
    let way = match strike.way {
        Way::Thrust => 0.0,
        Way::Over if strike.upper_stab => 0.0,
        Way::Over => 2.0,
        _ => 1.0,
    };
    let own = strike.with.map_or(1.0, |own| {
        let what = match own.what {
            TwoHanded => 1.4,
            Polearm => 1.3,
            _ => 1.0,
        };
        what * way * (1.0 + own.weight) / 2.0
    });
    let blunt = if strike.hurts == Hurts::Blunt { 1.5 } else { 1.0 };
    let force = blunt * strike.left * strike.left * held * own;
    let steady = with.map_or(1.0, |with| match with.what {
        Shield => 1.8 * (1.0 + 0.3 * with.weight + 0.7 * with.speed as f32 / 100.0),
        what => {
            let what = match what {
                TwoHanded => 1.3,
                Polearm => 1.5,
                _ => 1.0,
            };
            0.75 * (1.0 + with.weight) * (100.0 / with.speed.max(1) as f32).powi(2) * what
        }
    });
    force / steady > 2.0
}

/// Whether a strike with a weapon that has `itp_crush_through` goes through what the other one holds up: its kind and its
/// weight, or nothing for hands. `hit` is how hard it is before armor, and `limit` is `crush_through_treshold`.
pub fn crushes(
    hit: f32,
    hurts: Hurts,
    way: Way,
    (what, weight): (ItemType, f32),
    with: Option<(ItemType, f32)>,
    limit: f32,
) -> bool {
    use ItemType::{OneHanded, Polearm, TwoHanded};
    let kind =
        if hurts == Hurts::Cut { 2.0 } else { 3.0 } * if what == OneHanded { 1.0 } else { 2.0 };
    let way = if way == Way::Thrust { 0.5 } else { 1.0 };
    let pressure = 0.02 * hit * kind * (4.0 + weight) / 5.0 * way;
    let resists = with.map_or(1.0, |(what, weight)| {
        (5.0 + 0.2 * weight) * if matches!(what, TwoHanded | Polearm) { 1.2 } else { 1.0 }
    });
    pressure / resists > limit
}

/// A shield in the left hand, in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shield {
    /// From its middle to its edge: `shield_width`.
    pub width: f32,
    /// From its middle to its lower end: `shield_height`. 0 if it is as wide as high.
    pub height: f32,
    /// Levels of the skill.
    pub skill: i32,
    pub raised: bool,
}

/// Metres around a missile that count.
const MISSILE: f32 = 0.01;

/// Whether something that flies from one place to another one meets the shield of somebody before his body. The body is
/// that of [`trunk`], `arm` the bone that carries the shield, and `ahead` is where he points.
pub fn shield_meets(
    [from, to]: [Vec3; 2],
    (body, radius): ([Vec3; 2], f32),
    arm: &Affine3A,
    ahead: Vec2,
    shield: &Shield,
) -> bool {
    let way = (to - from).normalize_or_zero();
    // Where it gets to his body.
    let (mut before, mut behind) = (from - way * 0.5, to);
    for _ in 0..20 {
        if before.distance_squared(behind) <= 0.002 {
            break;
        }
        let middle = before.midpoint(behind);
        if shape::apart([before, middle], body) < radius + MISSILE {
            behind = middle;
        } else {
            before = middle;
        }
    }
    let [side, front, face] = [arm.matrix3.x_axis, arm.matrix3.y_axis, arm.matrix3.z_axis]
        .map(|axis| Vec3::from(axis).normalize_or_zero());
    let (across, up) = ((front - side).normalize_or_zero(), (front + side).normalize_or_zero());
    let off = before - (Vec3::from(arm.translation) + front * 0.2);
    let on = |v: Vec3| Vec3::new(v.dot(across), v.dot(face), v.dot(up));
    let (mut at, flies) = (on(off), on(way));
    // Whatever has gone past its middle has met it where it went through.
    if at.dot(flies) > 0.0 {
        at = (at - flies * (at.y / flies.y)).with_y(0.0);
    }
    let (width, height) = (shield.width, shield.height.max(shield.width));
    let skill = shield.skill as f32;
    let straight = (-way).xy().normalize_or_zero().dot(ahead).max(0.0).powi(3);
    let (half, top, bottom) = if shield.raised {
        let (more, large) = (0.1 * skill, 1.0 + 0.02 * skill);
        (
            width.min(0.6) + 0.04 * skill * straight,
            width.min(0.3) * large + more + 0.02 * skill * straight,
            height * large + more + 0.05 * skill * straight,
        )
    } else {
        (width.min(0.6), 0.9 * width, 0.9 * width)
    };
    let covers = |high: f32| -bottom < high && high < top;
    at.x.abs() < half && covers(at.z) && covers(off.z) && at.y > -0.1
}

/// The points that a shield loses by a blow. `armor` is that of the shield.
pub fn shield_loses(blow: f32, armor: i32, skill: i32) -> i32 {
    let rest = (blow.floor() as i32 - armor).max(0) as f32;
    ((1.0 - skill as f32 * 0.08) * rest).floor().max(0.0) as i32
}

/// What is said of a shield that has broken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Breaks {
    /// It was cracked already, and is gone.
    Lost,
    /// It was battered.
    Cracked,
    Battered,
}

pub fn breaks(modifier: i32, chance: &mut dyn FnMut() -> f32) -> Option<Breaks> {
    const CRACKED: i32 = 1;
    const BATTERED: i32 = 5;
    (chance() < 0.2).then_some(match modifier {
        CRACKED => Breaks::Lost,
        BATTERED => Breaks::Cracked,
        _ => Breaks::Battered,
    })
}

/// The body of somebody as far as guards and missiles have to do with it: a line from between his feet to his head, and
/// metres around it.
pub fn trunk(feet: [Vec3; 2], head: Vec3, size: f32) -> ([Vec3; 2], f32) {
    ([feet[0].midpoint(feet[1]), head], 0.38 * size)
}

/// That of a horse, seen from itself.
pub const TRUNK_OF_HORSE: ([Vec3; 2], f32) =
    ([Vec3::new(0.0, -0.3, 0.8), Vec3::new(0.0, 0.8, 0.85)], 0.6);

/// Where a kick goes, to the right and ahead of whoever kicks, in metres.
const KICKS: Vec2 = Vec2::new(0.1, 0.6);

/// What a wall is looked for along before a kick, seen from whoever kicks.
pub const BEFORE_KICK: [Vec3; 2] = [Vec3::new(0.0, 0.0, 0.5), Vec3::new(KICKS.x, KICKS.y, 0.5)];

/// Whether a kick meets somebody whose feet are here, seen from whoever kicks. `steep` is the upright part of the normal of
/// the ground, `range` the square of the metres around its middle: `fKickRange`.
pub fn kick_meets(feet: Vec3, steep: f32, is_hidden: bool, range: f32) -> bool {
    let range = if is_hidden { range.min(0.05) } else { range };
    let high = (0.55 + 0.25 / steep.max(1e-3)).max(1.05);
    feet.xy().distance_squared(KICKS) < range && -1.3 < feet.z && feet.z < high
}

/// How a player says from which side he strikes: `attack_direction_control`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Chooses {
    /// By where the other one is in the picture.
    ByPlace {
        /// How far to the right of the middle and above it, by the metres between both.
        at: Vec2,
        /// Somebody who rides: how fast, in metres a second, and how far to the left he looks.
        rides: Option<(f32, f32)>,
    },
    /// By where the mouse has gone: to the right, and down.
    ByMouse { went: Vec2, turned: bool },
    /// By the key that was pressed last, in the order ahead, back, left and right.
    ByKey(u8),
}

pub fn chooses(by: Chooses) -> Way {
    match by {
        Chooses::ByMouse { went, turned } => {
            let Vec2 { x, y } = if turned { -went } else { went };
            match () {
                () if y.abs() >= x.abs() && y < 0.0 => Way::Over,
                () if y.abs() >= x.abs() => Way::Thrust,
                () if x > 0.0 => Way::Right,
                () => Way::Left,
            }
        }
        Chooses::ByKey(key) => match key {
            0 => Way::Over,
            1 => Way::Thrust,
            2 => Way::Left,
            _ => Way::Right,
        },
        Chooses::ByPlace { at: Vec2 { x, y }, rides } => {
            let beside = 0.02 + 0.4 * y.abs();
            let way = match () {
                () if x < -beside => Way::Right,
                () if x > beside => Way::Left,
                () if y < -0.1 => Way::Over,
                () => Way::Thrust,
            };
            match rides {
                Some((fast, looks)) if fast > 1.0 || matches!(way, Way::Right | Way::Left) => {
                    if looks > 0.0 {
                        Way::Left
                    } else {
                        Way::Right
                    }
                }
                _ => way,
            }
        }
    }
}

/// How far the mouse has gone lately, after a step of a sixtieth of a second. `went` is how far it went in that, to the right
/// and down, and `still` the steps for which it has not moved so far.
pub fn sweeps(lately: Vec2, went: Vec2, still: u32) -> Vec2 {
    let left = match (went == Vec2::ZERO, still) {
        (false, _) => 1.0 / 6.0,
        (true, 0..8) => 0.5,
        _ => 1.0,
    };
    (lately * left + went).clamp_length_max(30.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Mat3;

    fn near(own: f32, wanted: f32) {
        assert!((own - wanted).abs() < 1e-3, "{own}, not {wanted}");
    }

    const SWORD: Handling = Handling {
        what: ItemType::OneHanded,
        speed: 100,
        two_handed: false,
        proficiency: 100,
        shield: 0,
        other_hand: false,
        tempo: 2,
    };

    #[test]
    fn a_weapon_is_faster_for_whoever_knows_it() {
        near(speed(&SWORD), 1.0);
        near(speed(&Handling { proficiency: 0, ..SWORD }), 0.93);
        near(speed(&Handling { tempo: 4, ..SWORD }), 1.06);
        near(speed(&Handling { what: ItemType::Bow, tempo: 4, ..SWORD }), 1.0);
        let long =
            Handling { what: ItemType::Polearm, two_handed: true, other_hand: true, ..SWORD };
        near(speed(&long), 0.8);
        near(speed(&Handling { what: ItemType::Shield, shield: 5, ..SWORD }), 1.15);
    }

    #[test]
    fn a_strike_goes_once_it_is_ready_and_hits_in_the_middle_of_its_way() {
        let (own, other) = (Way::Right, Way::Over);
        assert_eq!(readies(own, None, 0.5, 1.0), Readies::GoesOn);
        assert_eq!(readies(own, None, 1.0, 1.0), Readies::LetsGo);
        assert_eq!(readies(own, Some(own), 1.0, 1.0), Readies::Holds);
        // He can change his mind only early on, and not at once.
        assert_eq!(readies(own, Some(other), 0.2, 0.5), Readies::Turns(other));
        assert_eq!(readies(own, Some(other), 0.2, 0.3), Readies::GoesOn);
        assert_eq!(readies(own, Some(other), 0.4, 0.5), Readies::GoesOn);
        let hits =
            |way, spear| [0.05, 0.15, 0.5, 0.95].map(|at| can_hit(way, spear, at, [0.2, 0.9]));
        assert_eq!(hits(Way::Thrust, false), [true, true, true, false]);
        assert_eq!(hits(Way::Over, true), [false, true, true, false]);
        assert_eq!(hits(Way::Over, false), [false, false, true, false]);
    }

    fn comes(way: Way) -> Comes {
        Comes { way, armed: true, couched: false, upper_stab: false }
    }

    #[test]
    fn a_guard_holds_off_what_comes_from_its_side() {
        for (guard, way, good, bad) in [
            (Guard::Shield, Way::Over, 1.3, 1.5),
            (Guard::Against(Way::Left), Way::Left, 1.5, 1.7),
            (Guard::Against(Way::Right), Way::Left, 0.7, 0.5),
            (Guard::Against(Way::Right), Way::Right, -1.5, -1.7),
            (Guard::Against(Way::Left), Way::Right, -0.7, -0.5),
        ] {
            assert!(guards(guard, &comes(way), good), "{guard:?} {way:?}");
            assert!(!guards(guard, &comes(way), bad), "{guard:?} {way:?}");
        }
        assert!(!guards(Guard::Against(Way::Over), &comes(Way::Thrust), 0.0));
        // Hands are good against hands, and only a shield against a lance.
        let (hand, lance) = (
            Comes { armed: false, ..comes(Way::Over) },
            Comes { couched: true, ..comes(Way::Over) },
        );
        assert!(guards(Guard::Hands, &hand, 0.0) && !guards(Guard::Hands, &comes(Way::Over), 0.0));
        assert!(
            guards(Guard::Shield, &lance, 0.0) && !guards(Guard::Against(Way::Over), &lance, 0.0)
        );
        near(guards_after(Some(80)), 0.0625);
        near(guards_after(None), 0.05);
    }

    #[test]
    fn strikes_meet_each_other() {
        let does = |own, way, progress, aside| meets(own, progress, &comes(way), aside, false);
        assert!(does(Way::Right, Way::Left, 0.5, 0.0) && !does(Way::Right, Way::Right, 0.5, 0.0));
        assert!(does(Way::Over, Way::Thrust, 0.5, 0.6) && !does(Way::Thrust, Way::Over, 0.5, 0.0));
        assert!(!does(Way::Over, Way::Over, 0.8, 0.0) && !does(Way::Over, Way::Over, 0.5, 0.8));
        assert!(!meets(
            Way::Over,
            0.5,
            &Comes { upper_stab: true, ..comes(Way::Thrust) },
            0.0,
            false
        ));
    }

    #[test]
    fn a_strike_that_was_stopped_costs_time() {
        near(stuns(Stops::Held, Way::Right, false, 1.0), 0.35);
        near(stuns(Stops::Held, Way::Thrust, false, off_balance(0.0)), 0.9);
        near(stuns(Stops::Raised, Way::Over, true, 1.0), 0.7);
        near(stuns(Stops::Strike, Way::Thrust, false, 1.0), 0.4);
        // Whoever hardly hurts somebody loses no more time than the movement takes.
        near(stuns(Stops::Light, Way::Thrust, false, off_balance(0.0)), 0.0);
        let by = |guard, way, raises| Stops::by(guard, way, raises);
        assert_eq!(by(Guard::Shield, Way::Left, Some(0.5)), Stops::Raised);
        assert_eq!(by(Guard::Shield, Way::Left, Some(0.95)), Stops::Held);
        assert_eq!(by(Guard::Against(Way::Right), Way::Left, Some(0.5)), Stops::Held);
        assert_eq!(by(Guard::Hands, Way::Left, Some(0.5)), Stops::Held);
    }

    #[test]
    fn heavy_weapons_throw_back_light_ones_and_go_through_them() {
        let axe = Heft { what: ItemType::TwoHanded, weight: 6.0, speed: 90 };
        let strike = Weight {
            with: Some(axe),
            way: Way::Over,
            upper_stab: false,
            hurts: Hurts::Cut,
            left: 1.0,
            held: 0.5,
        };
        let sword = Some(Heft { what: ItemType::OneHanded, weight: 1.5, speed: 100 });
        assert!(is_heavy(&strike, sword) && is_heavy(&strike, None));
        // Not if he has not held it, or has hardly any force left.
        assert!(!is_heavy(&Weight { held: 0.1, ..strike }, sword));
        assert!(!is_heavy(&Weight { left: 0.5, ..strike }, sword));
        assert!(!is_heavy(&strike, Some(axe)));
        let goes = |hit: f32, way: Way| {
            let own = (ItemType::TwoHanded, 6.0);
            crushes(hit, Hurts::Cut, way, own, Some((ItemType::OneHanded, 1.5)), 2.4)
        };
        // 2.4 times 5.3 is 12.72, and each point of the hit makes 0.16 of that.
        assert!(goes(80.0, Way::Over) && !goes(79.0, Way::Over) && !goes(80.0, Way::Thrust));
    }

    #[test]
    fn a_shield_holds_off_what_hits_it_before_the_body() {
        // It hangs at the arm before him, with its face ahead, as wide as high.
        let turn = Mat3::from_cols(Vec3::new(-0.7, 0.0, 0.7), Vec3::new(0.7, 0.0, 0.7), Vec3::Y);
        let arm = Affine3A::from_mat3_translation(turn, Vec3::new(-0.14, 0.35, 1.06));
        let body = trunk([Vec3::NEG_X * 0.1, Vec3::X * 0.1], Vec3::Z * 1.6, 1.0);
        let shield = Shield { width: 0.3, height: 0.0, skill: 0, raised: true };
        let meets = |at: Vec3, shield: &Shield| {
            let flies = [at + Vec3::Y * 2.0, at - Vec3::Y];
            shield_meets(flies, body, &arm, Vec2::Y, shield)
        };
        assert!(meets(Vec3::Z * 1.2, &shield) && !meets(Vec3::Z * 0.7, &shield));
        assert!(!meets(Vec3::new(0.35, 0.0, 1.2), &shield));
        // The skill makes it larger, but only as long as he holds it up.
        let skilled = Shield { skill: 5, ..shield };
        assert!(meets(Vec3::new(0.35, 0.0, 1.2), &skilled));
        assert!(!meets(Vec3::new(0.35, 0.0, 1.2), &Shield { raised: false, ..skilled }));
        // From behind it is of no use.
        assert!(!shield_meets(
            [Vec3::new(0.0, -2.0, 1.2), Vec3::new(0.0, 1.0, 1.2)],
            body,
            &arm,
            Vec2::Y,
            &shield
        ));
        assert_eq!(
            [shield_loses(28.9, 8, 0), shield_loses(28.0, 8, 5), shield_loses(5.0, 8, 0)],
            [20, 12, 0]
        );
        assert_eq!([breaks(1, &mut || 0.1), breaks(0, &mut || 0.2)], [Some(Breaks::Lost), None]);
    }

    #[test]
    fn a_kick_meets_whoever_stands_right_before_him() {
        let meets = |at: Vec3, hidden: bool| kick_meets(at, 1.0, hidden, 0.16);
        assert!(meets(Vec3::Y * 0.9, false) && !meets(Vec3::Y * 1.1, false));
        assert!(!meets(Vec3::Y * 0.9, true) && !meets(Vec3::new(0.1, 0.6, 1.1), false));
        // Uphill it meets those who stand higher.
        assert!(kick_meets(Vec3::new(0.1, 0.6, 1.1), 0.4, false, 0.16));
    }

    #[test]
    fn a_player_strikes_where_the_mouse_goes() {
        let went =
            |x: f32, y: f32| chooses(Chooses::ByMouse { went: Vec2::new(x, y), turned: false });
        assert_eq!([went(0.0, -5.0), went(0.0, 5.0)], [Way::Over, Way::Thrust]);
        assert_eq!([went(5.0, 1.0), went(-5.0, 1.0)], [Way::Right, Way::Left]);
        let turned = Chooses::ByMouse { went: Vec2::X, turned: true };
        assert_eq!(chooses(turned), Way::Left);
        // Somebody who rides strikes on the side on which he looks.
        let seen = |x: f32, rides| chooses(Chooses::ByPlace { at: Vec2::new(x, 0.0), rides });
        assert_eq!([seen(-0.1, None), seen(0.0, None)], [Way::Right, Way::Thrust]);
        assert_eq!(seen(0.0, Some((2.0, 1.0))), Way::Left);
        // What the mouse did before fades while it goes on, and stays once it stands still.
        let first = sweeps(Vec2::X * 6.0, Vec2::Y, 0);
        near(first.x, 1.0);
        near(sweeps(first, Vec2::ZERO, 1).y, 0.5);
        near(sweeps(first, Vec2::ZERO, 8).y, 1.0);
        near(sweeps(Vec2::ZERO, Vec2::X * 90.0, 0).x, 30.0);
    }
}
