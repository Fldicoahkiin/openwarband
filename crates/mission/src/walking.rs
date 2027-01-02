//! How people walk, run, turn, climb stairs and fall.
//!
//! As in [`crate::damage`], each rule is a function that knows nothing of a mission. Ways are seen from whoever goes: X is to
//! his right and Y ahead. Times are in seconds, speeds in metres a second.

use glam::{Vec2, Vec3};

/// What somebody does with his hands on the way, as far as it makes him slower.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Hands {
    #[default]
    Free,
    /// He has drawn a bow so far, from 0 to 1.
    Draws(f32),
    /// He is about to throw something.
    Throws,
    /// He aims with a crossbow or a firearm.
    Aims,
    Loads,
}

/// What somebody does to get on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Effort {
    /// To the right and ahead: each is -1, 0 or 1.
    pub go: Vec2,
    pub walks: bool,
    pub hands: Hands,
    /// The proficiency with what he has in his hand.
    pub proficiency: i32,
    /// `can_reload_while_moving`: whoever aims or loads goes on slowly.
    pub loads_on_the_way: bool,
    /// How much faster he goes because he has run for a while, because he flees, and because a script says so.
    pub hurry: f32,
}

/// The way that he wants to go, whose length is the share of his full speed that he can have there.
pub fn wanted(own: &Effort) -> Vec2 {
    let Some(way) = own.go.try_normalize() else { return Vec2::ZERO };
    let practised = 0.0015 * own.proficiency.max(0) as f32;
    let slows = match own.hands {
        Hands::Aims if own.loads_on_the_way => Some([0.7, 0.6]),
        Hands::Loads if own.loads_on_the_way => {
            Some([(0.7 + practised).min(1.0), (0.6 + practised).min(0.9)])
        }
        _ if own.walks => Some([0.7, 0.6]),
        _ => None,
    };
    let share = match (own.go.y < 0.0, slows) {
        (true, slows) => 0.75 * slows.map_or(1.0, |[back, _]| back),
        (false, Some([_, other])) => other,
        (false, None) if own.go.x != 0.0 => 0.85,
        (false, None) => 1.0,
    };
    let mut way = way * share * own.hurry;
    if matches!(own.hands, Hands::Draws(drawn) if drawn > 0.5) {
        way.y *= 0.8;
    }
    if way.y < 0.0 && matches!(own.hands, Hands::Draws(_) | Hands::Throws | Hands::Aims) {
        way.y *= 0.6;
    }
    way
}

/// How much faster somebody is who has run straight ahead for so long.
pub fn sprint(seconds: f32) -> f32 {
    1.0 + (0.2 * (seconds - 2.0)).clamp(0.0, 0.2)
}

/// The same for whoever flees and is not steered by a player.
pub const FLEES: f32 = 1.1;

/// What somebody walks on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Floor {
    /// A prop of the scene, or the floor of a room.
    #[default]
    Prop,
    Terrain,
    Ladder,
}

/// By how many metres ground with this normal rises for each metre along it, towards `way` on the map.
pub fn rise(way: Vec2, normal: Vec3) -> f32 {
    let way = way.normalize_or(Vec2::Y).extend(0.0);
    (way - normal * way.dot(normal)).normalize_or(way).z
}

/// The share of his speed that somebody keeps on ground that rises so much. `upright` is the upper part of its normal.
pub fn slope(rise: f32, upright: f32, floor: Floor) -> f32 {
    let least = if floor == Floor::Ladder { 0.05 } else { 0.0 };
    match rise {
        rise if rise > 0.01 => {
            let steep = match floor {
                Floor::Terrain | Floor::Ladder if upright < 0.6 => {
                    ((upright - 0.3) / 0.3).max(0.0) + least
                }
                _ => 1.0,
            };
            (1.0 - 0.8 * rise) * steep
        }
        rise if rise < -0.3 => {
            let steep = match floor {
                Floor::Terrain | Floor::Ladder if upright < 0.7 => {
                    0.05 + (2.0 * (upright - 0.2)).max(0.0)
                }
                _ => 1.0,
            };
            (1.0 + 0.5 * rise) * steep
        }
        _ => 1.0,
    }
}

/// The same on stairs. `offset` is how much higher his body is still drawn than it is, and below 0 on the way up.
pub fn stairs(offset: f32) -> f32 {
    match offset {
        offset if offset > 1e-4 => 1.0 - 0.2 * offset,
        offset if offset < -1e-4 => (0.7 + 0.5 * offset).max(0.0),
        _ => 1.0,
    }
}

/// The same in water that is so many metres deep, and in the rain.
pub fn wet(deep: f32, rains: bool) -> f32 {
    match deep > 0.0 {
        true => (1.0 - 0.5 * deep).max(0.4),
        false if rains => 0.9,
        false => 1.0,
    }
}

/// What the ground takes from the speed of somebody: what water and rain leave of it, and what a slope and stairs leave.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Going {
    pub wet: f32,
    pub steep: f32,
}

/// Nobody goes as fast to a side as ahead.
pub const ASIDE: Vec2 = Vec2::new(0.95, 1.0);

/// How fast somebody can go who could go `full` ahead on level ground.
pub fn speed(own: &Effort, ground: Going, full: f32) -> Vec2 {
    let way = wanted(own);
    let most = [ground.wet, ground.steep].map(|share| share * own.hurry);
    let back = if way.y < -0.1 { 0.9 } else { 1.0 };
    let share = most.into_iter().fold(way.length(), |least, most| least.min(most * back));
    let speed = way.normalize_or_zero() * share * full * ASIDE;
    if own.walks { speed.clamp_length_max(2.25) } else { speed }
}

/// Metres a second at which somebody runs ahead. `load` is what he carries, with [`in_hand`]. `by_skills` is
/// `can_run_faster_with_skills`.
pub fn full_speed(agility: i32, athletics: i32, load: f32, by_skills: bool) -> f32 {
    let (agility, athletics) = (agility as f32, athletics as f32);
    let more = match by_skills {
        true => (agility + 6.0 * athletics + 25.0) * 0.3 / (load + 30.0),
        false => (0.7 * agility + 3.0 * athletics + 25.0) * 0.7 / (load + 70.0),
    };
    2.5 * (0.9 + more)
}

/// What a weapon in his right hand weighs besides, which is so many metres long.
pub fn in_hand(weight: f32, length: f32) -> f32 {
    2.5 * weight * length
}

/// By how much the speed of somebody changes in a second at most, to his side and ahead. `weight` is that of all his things.
pub fn gains(agility: i32, athletics: i32, weight: f32) -> f32 {
    let quick = athletics as f32 / 6.0 + (agility as f32 + 2.0) / 15.0;
    (1.0 + quick * 40.0 / (weight + 40.0)) * 70.0 / (weight + 70.0) * 5.0
}

/// Whether he runs, so that he gets faster after a while. `legs` is what they do otherwise.
pub fn sprints(go: Vec2, walks: bool, hands_rest: bool, leaps: bool, rides: bool) -> bool {
    go.y > 0.0 && hands_rest && !leaps && !walks && !rides
}

/// How many radians a second a player and somebody else turn besides what the look does.
const TURNS: [f32; 2] = [6.0, 3.0];

/// Who turns to where he looks, and what he does meanwhile.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Turn {
    pub is_player: bool,
    /// A player sees through his eyes.
    pub sees_as_he: bool,
    /// He goes, strikes, parries or crouches. The body of a player stays as it is as long as he does nothing of that.
    pub is_busy: bool,
    /// He lies, kicks, gets off his horse, has been pushed or rides: his body does not turn.
    pub is_held: bool,
}

/// Where the body of somebody points from now on, in radians to the left of Y. His look has another number for how far up it
/// goes.
pub fn turned(yaw: f32, look: Vec2, who: &Turn, seconds: f32) -> f32 {
    match () {
        () if who.is_held => return yaw,
        () if who.is_player && who.sees_as_he => return look.x,
        () if who.is_player && !who.is_busy => return yaw,
        () => (),
    }
    let (off, level) = (look.x - yaw, look.y.cos());
    let own = if who.is_player { TURNS[0] } else { TURNS[1] };
    let share = seconds * (5.0 * (off.cos() * level).max(0.0) + own) * level;
    // The body comes to lie along the sum of both directions.
    yaw + (share * off.sin()).atan2(1.0 + share * off.cos())
}

/// What limits how somebody turns in multiplayer: radians a second at most, and how much of it is held back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    pub most: f32,
    pub held_back: f32,
}

impl Default for Limits {
    fn default() -> Self {
        Self { most: 40.0, held_back: 0.0 }
    }
}

/// What somebody does while he turns in multiplayer.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Turner {
    /// It is somebody else, as the computer of a guest sees him.
    pub is_other: bool,
    /// No player steers him.
    pub is_computer: bool,
    pub floats: bool,
    pub kicks: bool,
    /// He strikes: from a side and not, readying it and not.
    pub strikes: Option<(bool, bool)>,
    /// `restrict_attacks_more_in_multiplayer`.
    pub is_tight: bool,
    pub speed: f32,
}

impl Turner {
    fn most(&self) -> f32 {
        let from_a_side = matches!(self.strikes, Some((true, _)));
        let all = [
            Some(if self.is_other { 20.0 } else { 40.0 }),
            self.kicks.then_some(7.0),
            (self.floats && !self.kicks).then_some(16.0),
            self.strikes.map(|(aside, readies)| match aside {
                true if readies => 14.0,
                true => 7.0,
                false if self.is_tight => 11.0,
                false => 16.0,
            }),
            (self.is_computer && !from_a_side).then_some(15.0),
            (self.speed > 0.1).then(|| 60.0 / (self.speed + 0.1)),
        ];
        all.into_iter().flatten().fold(f32::MAX, f32::min)
    }

    /// How far he turns whose look is so many radians to the left, and his limits from then on.
    pub fn turns(&self, off: f32, before: Limits, seconds: f32) -> (f32, Limits) {
        let now = self.most();
        let most = match now < before.most {
            true => now,
            false => before.most + (now - before.most) * 5.0 * seconds,
        };
        let mut held_back = (before.held_back - 4.0 * seconds).max(0.0);
        if most < 30.0 {
            held_back = (held_back + 13.0 * seconds).min(0.5);
        }
        let off = crate::step::wrap(off).clamp(-most * seconds, most * seconds);
        let share = 1.0 - held_back + held_back * (10.0 * seconds).min(1.0);
        (off * share, Limits { most, held_back })
    }
}

/// Metres a second upwards with which a jump begins, and by how much it makes somebody faster at most over the ground.
pub const LEAPS: [f32; 2] = [4.5, 0.6];

/// Somebody who jumps gets as much faster as he goes already.
pub fn leaps_ahead(speed: Vec2) -> Vec2 {
    speed + speed.clamp_length_max(LEAPS[1])
}

/// What falls through the air gets slower by this share of the square of its speed.
const AIR: f32 = 0.002;

/// The speed of somebody in the air after this time.
pub fn floats(speed: Vec3, gravity: f32, seconds: f32) -> Vec3 {
    let speed = speed - Vec3::Z * gravity * seconds;
    speed * (1.0 - AIR * speed.length_squared() * seconds)
}

/// Whoever comes down faster than this lands hard, and stands still for a moment.
pub const LANDS_HARD: f32 = 10.0;

/// How fast somebody or a horse has to come down to be hurt, how fast he has to have fallen for a while, and what it costs.
const HURTS: [[f32; 3]; 2] = [[10.5, -7.5, 1.0], [9.0, -6.5, 1.5]];

/// How fast he has fallen for a while.
pub fn fallen(before: f32, now: f32, seconds: f32) -> f32 {
    before + (now - before) * 5.0 * seconds
}

/// What it does to somebody, or to a horse, to come down so fast. `straight` is 1 if he comes down upright on level ground,
/// `fallen` is [`fallen`], and `factor` is `fall_damage_multiplier`.
pub fn lands(speed: f32, fallen: f32, straight: f32, is_horse: bool, factor: f32) -> f32 {
    let [least, for_a_while, more] = HURTS[usize::from(is_horse)];
    if speed <= least || fallen >= for_a_while {
        return 0.0;
    }
    let speed = speed.min(50.0);
    0.35 * (speed - 6.0) * (speed - 7.0) * (1.0 + straight) * factor * more
}

/// What somebody who has been pushed keeps of his speed.
pub fn slides(speed: Vec2, seconds: f32) -> Vec2 {
    speed * (1.0 - 0.75 * seconds)
}

/// He is drawn so much higher than he is for a while, if he comes up or down by more than this at once.
pub const STAIR: f32 = 0.06;

/// What is left of the difference between where somebody is drawn and where he is.
pub fn settles(offset: f32, seconds: f32) -> f32 {
    let offset = offset.clamp(-0.3, 0.3);
    match offset {
        offset if offset < -1e-3 => {
            (offset * (1.0 - 5.0 * seconds * (0.7 + offset.abs()))).min(0.0)
        }
        offset if offset > 1e-3 => (offset - (1.0 + offset) * seconds).max(0.0),
        _ => 0.0,
    }
}

/// Metres by which somebody comes up in a second at most.
pub const CLIMBS: f32 = 4.5;
/// The same for getting out of something that he is in.
pub const GETS_OUT: f32 = 10.0;
/// Ground that is so much higher is a wall.
pub const TOO_HIGH: f32 = 1.5;

/// Ground that is no farther below him than this is still under his feet.
pub fn steps_down(speed: f32, seconds: f32) -> f32 {
    0.5 + seconds * speed
}

/// Whoever is steered by nobody does not go where the ground is so much lower, or so deep under water, unless he goes faster
/// than this.
pub const CLIFF: [f32; 3] = [2.5, 1.5, 5.0];

/// What is left of the way of somebody who has come less far than his speed says. `went` is how far he has got.
pub fn held_up(speed: Vec2, went: f32, seconds: f32) -> Vec2 {
    let lost = speed.length() - went / seconds.max(1e-6);
    match () {
        () if went <= 1e-6 => Vec2::ZERO,
        () if lost <= 0.0 => speed,
        () => {
            let less = (lost * 9.9 * seconds).min(speed.y.abs());
            Vec2::new(speed.x, speed.y - less * speed.y.signum())
        }
    }
}

/// Half the width of somebody for others, and the half of a rider who has got off a moment ago.
pub const WIDE: [f32; 2] = [0.37, 0.25];

/// The ends of the line in the middle of his body, above his feet, for somebody of the usual size.
pub const HIGH: [f32; 2] = [0.75, 1.45];

/// The part of a step that somebody can make who would get into others. Each of them says how far he is away, from whoever goes
/// to him, and how near both can be.
pub fn makes_way(step: Vec2, others: impl Iterator<Item = (Vec2, f32)> + Clone) -> Vec2 {
    /// Whoever goes past one of them may come to another one.
    const AGAIN: usize = 4;
    let (mut left, mut lost) = (step, 0.0);
    for _ in 0..AGAIN {
        let before = left;
        for (to, near) in others.clone() {
            let far = to.length();
            let along = left.dot(to) / far.max(1e-6);
            let into = along - (far - near).max(0.0);
            if into > 1e-6 && along > 0.0 {
                left -= to / far * into;
                lost += into;
            }
        }
        if left == before {
            return left * (1.0 - 0.4 * lost).max(0.0);
        }
    }
    // There is no way between them.
    Vec2::ZERO
}

/// What the legs of somebody do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Gait {
    #[default]
    Stands,
    Walks,
    Runs,
}

/// What they do from now on who goes so fast and wants to go so fast.
pub fn gait(before: Gait, speed: f32, wants: f32) -> Gait {
    let runs = if before == Gait::Runs { 2.27 } else { 2.32 };
    let goes = if before == Gait::Stands { 0.3 } else { 0.27 };
    match () {
        () if speed < goes => Gait::Stands,
        () if speed >= runs || wants > 2.32 && wants > speed => Gait::Runs,
        () => Gait::Walks,
    }
}

/// How many rounds his legs make in a second.
pub fn rounds(gait: Gait, speed: f32, backwards: bool, size: f32, athletics: i32) -> f32 {
    let long = match gait {
        Gait::Stands => return 0.0,
        Gait::Walks => 1.5,
        Gait::Runs => 2.1 * (athletics as f32 + 30.0) / 30.0,
    };
    let rounds = speed / (long * size.max(0.1)) * if backwards { 0.7 } else { 1.0 };
    rounds.min(1.8)
}

/// The direction on the map of a way that somebody goes whose body points `yaw` radians to the left of Y.
pub fn on_map(yaw: f32, way: Vec2) -> Vec2 {
    Vec2::from_angle(yaw).rotate(way)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(own: f32, wanted: f32) {
        assert!((own - wanted).abs() < 1e-3, "{own} instead of {wanted}");
    }

    const RUNS: Effort = Effort {
        go: Vec2::Y,
        walks: false,
        hands: Hands::Free,
        proficiency: 100,
        loads_on_the_way: false,
        hurry: 1.0,
    };
    const LEVEL: Going = Going { wet: 1.0, steep: 1.0 };

    #[test]
    fn agility_and_athletics_make_him_faster_and_what_he_carries_slower() {
        // A sword of 1.5 kilograms that is 0.95 metres long counts for 1.5 and for 2.5 x 1.5 x 0.95.
        near(full_speed(0, 0, 1.5 + in_hand(1.5, 0.95), false), 2.25 + 43.75 / 75.0625);
        // `can_run_faster_with_skills`: agility 30, athletics 10 and 5 kilograms.
        near(full_speed(30, 10, 5.0, false), 2.5 * (0.9 + 76.0 * 0.7 / 75.0));
        near(full_speed(30, 10, 5.0, true), 2.5 * (0.9 + 115.0 * 0.3 / 35.0));
        near(gains(0, 0, 0.0), 5.0 * (1.0 + 2.0 / 15.0));
    }

    #[test]
    fn each_way_has_its_share_of_the_speed() {
        let at = |x: f32, y: f32| speed(&Effort { go: Vec2::new(x, y), ..RUNS }, LEVEL, 4.0);
        assert_eq!([at(0.0, 1.0), at(0.0, 0.0)], [Vec2::Y * 4.0, Vec2::ZERO]);
        near(at(1.0, 0.0).x, 4.0 * 0.85 * 0.95);
        near(at(-1.0, 1.0).y, 4.0 * 0.85 * 0.5f32.sqrt());
        near(at(0.0, -1.0).y, -3.0);
        let walks = Effort { walks: true, ..RUNS };
        near(speed(&walks, LEVEL, 4.0).y, 2.25);
        // Whoever has run ahead for three seconds is a fifth faster, and water of a metre takes half.
        let hurries = Effort { hurry: sprint(3.0), ..RUNS };
        near(speed(&hurries, LEVEL, 4.0).y, 4.8);
        near(speed(&hurries, Going { wet: wet(1.0, false), steep: 1.0 }, 4.0).y, 2.4);
    }

    #[test]
    fn whoever_has_something_to_shoot_in_his_hands_is_slower() {
        let with = |hands: Hands, y: f32, loads: bool| {
            let own = Effort { go: Vec2::Y * y, hands, loads_on_the_way: loads, ..RUNS };
            wanted(&own).y
        };
        near(with(Hands::Draws(0.6), 1.0, false), 0.8);
        near(with(Hands::Draws(0.4), 1.0, false), 1.0);
        near(with(Hands::Throws, -1.0, false), -0.75 * 0.6);
        near(with(Hands::Aims, 1.0, true), 0.6);
        near(with(Hands::Loads, 1.0, true), 0.75);
        near(with(Hands::Loads, 1.0, false), 1.0);
    }

    #[test]
    fn slopes_and_stairs_slow_down() {
        // Up and down a slope of 30 degrees, and across it.
        let normal = Vec3::new(0.0, -0.5, 0.75f32.sqrt());
        near(rise(Vec2::Y, normal), 0.5);
        near(rise(Vec2::X, normal), 0.0);
        near(slope(0.5, normal.z, Floor::Terrain), 0.6);
        near(slope(-0.5, normal.z, Floor::Terrain), 0.75);
        // Nobody gets up terrain of 72.5 degrees, but props and ladders let him.
        let steep = |floor: Floor| slope(0.95, 0.3, floor);
        near(steep(Floor::Terrain), 0.0);
        near(steep(Floor::Prop), 0.24);
        near(steep(Floor::Ladder), 0.24 * 0.05);
        near(stairs(-0.3), 0.55);
        near(stairs(0.3), 0.94);
    }

    #[test]
    fn the_body_turns_to_the_look_the_faster_the_closer_it_is() {
        let other = Turn::default();
        let turns = |off: f32, who: &Turn| turned(1.0, Vec2::new(1.0 + off, 0.0), who, 0.01) - 1.0;
        // Eight times of a small angle in a second, and three radians across it.
        near(turns(0.1, &other) / 0.1, 0.08 / 1.08);
        near(turns(std::f32::consts::FRAC_PI_2, &other), 0.03);
        let player = Turn { is_player: true, ..other };
        assert_eq!(turns(0.1, &player), 0.0);
        near(turns(0.1, &Turn { is_busy: true, ..player }) / 0.1, 0.11 / 1.11);
        near(turns(0.1, &Turn { sees_as_he: true, ..player }), 0.1);
        assert_eq!(turns(0.1, &Turn { is_held: true, ..other }), 0.0);
    }

    #[test]
    fn in_multiplayer_nobody_turns_faster_than_what_he_does_allows() {
        let turns = |who: Turner, before: Limits| who.turns(3.0, before, 0.01);
        let (usual, limits) = turns(Turner::default(), Limits::default());
        near(usual, 0.4);
        // A strike from the side is released: seven radians a second at once.
        let strikes = Turner { strikes: Some((true, false)), ..Turner::default() };
        let (turned, limits) = turns(strikes, limits);
        near(turned, 0.07 * (1.0 - 0.13 * 0.9));
        // Afterwards it takes a while until he is as quick again.
        let (_, after) = turns(Turner::default(), limits);
        near(after.most, 7.0 + 33.0 * 0.05);
    }

    #[test]
    fn whoever_falls_from_five_and_a_half_metres_is_hurt() {
        near(lands(10.5, -9.0, 1.0, false, 1.0), 0.0);
        near(lands(10.6, -9.0, 1.0, false, 1.0), 0.35 * 4.6 * 3.6 * 2.0);
        assert_eq!(lands(10.6, -7.0, 1.0, false, 1.0), 0.0);
        near(lands(10.0, -9.0, 1.0, true, 1.0), 0.35 * 4.0 * 3.0 * 2.0 * 1.5);
        // `fall_damage_multiplier`.
        near(lands(14.0, -9.0, 1.0, false, 3.0), 3.0 * 0.7 * 56.0);
    }

    #[test]
    fn stairs_are_climbed_by_the_eye_little_by_little() {
        near(settles(-0.2, 0.1), -0.2 * (1.0 - 0.5 * 0.9));
        near(settles(0.2, 0.1), 0.08);
        assert_eq!(settles(0.05, 0.1), 0.0);
    }

    #[test]
    fn only_what_goes_into_others_is_taken_from_a_step() {
        let step = Vec2::new(0.03, 0.08);
        let past = |to: Vec2| makes_way(step, [(to, 0.74)].into_iter());
        // He is close already: nothing ahead is left, and what goes past him stays.
        let left = past(Vec2::Y * 0.74);
        near(left.y, 0.0);
        near(left.x, 0.03 * (1.0 - 0.4 * 0.08));
        // There is room for three centimetres.
        near(past(Vec2::Y * 0.77).y, 0.03 * (1.0 - 0.4 * 0.05));
        // He may go away from somebody in whose place he is.
        assert_eq!(past(Vec2::NEG_Y * 0.1), step);
    }

    #[test]
    fn the_legs_walk_run_and_stand() {
        use Gait::{Runs, Stands, Walks};
        let all = [(Stands, 0.28, 1.0), (Walks, 0.28, 1.0), (Walks, 2.3, 2.3), (Runs, 2.3, 2.3)];
        assert_eq!(all.map(|(own, v, wants)| gait(own, v, wants)), [Stands, Walks, Walks, Runs]);
        // Whoever wants to run does so as soon as he goes.
        assert_eq!(gait(Stands, 0.3, 3.5), Runs);
        near(rounds(Walks, 1.5, false, 1.0, 0), 1.0);
        near(rounds(Runs, 3.15, false, 1.0, 15), 1.0);
        near(rounds(Runs, 2.1, true, 1.0, 0), 0.7);
        near(rounds(Runs, 9.0, false, 1.0, 0), 1.8);
    }
}
