//! Horses: how fast they go and turn, when they rear, and what it costs them to run into somebody.
//!
//! As in [`crate::damage`], each rule is a function that knows nothing of a mission. Times are in seconds, speeds in metres a
//! second. The speed of a horse is below 0 if it goes backwards.

use crate::walking::Floor;

/// What a horse is good for by its item, and how well its rider rides. Nobody may sit on it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Horse {
    pub speed: i32,
    pub maneuver: i32,
    pub charge: i32,
    pub riding: Option<i32>,
}

/// The level of riding that counts for a horse without a rider.
const ALONE: i32 = 5;
/// A horse that begins to go backwards does it so fast, and one that is slower than that stands still.
const SLOW: f32 = 0.9;

impl Horse {
    fn riding(&self) -> f32 {
        self.riding.unwrap_or(ALONE) as f32
    }

    /// How well it does what it is told.
    fn obeys(&self) -> f32 {
        self.riding.map_or(1.0, |riding| (riding as f32 + 25.0) / 27.0)
    }

    /// How fast it goes after this time. `go` is 1 if its rider wants to go ahead, and -1 for back. A horse that was stopped
    /// goes backwards only after he has let go once: `has_stopped` says that he has not.
    pub fn goes(&self, speed: f32, go: f32, has_stopped: bool, seconds: f32) -> f32 {
        let maneuver = self.maneuver as f32;
        match speed {
            _ if go == 0.0 => {
                let speed = speed * (1.0 - 0.01 * seconds);
                if speed.abs() < SLOW { 0.0 } else { speed }
            }
            speed if go > 0.0 => match speed {
                speed if speed > 0.0 => {
                    let quick = 0.0006 * maneuver * (self.riding() + 3.0);
                    speed + quick * (18.0 - speed) * seconds
                }
                speed if speed < 0.0 => {
                    let speed = speed + seconds;
                    if speed >= -SLOW { 0.0 } else { speed }
                }
                _ => 0.04 * (maneuver - 1.0) * self.obeys(),
            },
            speed if speed > 0.0 => {
                let speed = speed - 0.08 * maneuver * seconds;
                if speed < SLOW { 0.0 } else { speed }
            }
            speed if speed < 0.0 => speed - 0.5 * seconds,
            _ if has_stopped => 0.0,
            _ => -SLOW,
        }
    }

    /// Its full speed on dry and level ground. `factor` is what a script has made of it for the rider.
    pub fn full_speed(&self, factor: f32) -> f32 {
        0.19 * (self.speed as f32 + 1.0) * (1.0 + 0.02 * self.riding()) * factor
    }

    /// How many radians a second it turns to the left from then on. `pulls` is 1 if its rider pulls it there with all his
    /// might, and -1 to the right.
    pub fn turns(&self, before: f32, pulls: f32, speed: f32, seconds: f32) -> f32 {
        let quick = (self.maneuver as f32 + 1.0) * self.obeys() / speed.max(4.0);
        before * (1.0 - 5.0 * seconds) + pulls * seconds * quick
    }

    /// The share of its speed towards somebody that it loses when it runs into him.
    pub fn loses(&self, is_enemy: bool) -> f32 {
        match is_enemy {
            true => (0.75 - 0.014 * (self.charge as f32 + self.riding())).max(0.3),
            false => 0.4,
        }
    }
}

/// A rider whose lance is under his arm pulls less.
pub const PULLS_WITH_LANCE: f32 = 0.7;

/// The speeds that a horse keeps to, whatever it is told: no more than `top`, and no faster back than this.
pub fn holds(speed: f32, top: f32) -> f32 {
    speed.min(top).max(-1.0)
}

/// The share of its full speed that a horse has in water that is so many metres deep, in the rain and at night.
pub fn weather(deep: f32, rains: bool, hour: f32) -> f32 {
    if deep > 0.0 {
        return (1.0 - 0.6 * deep).max(0.3);
    }
    let wet = if rains { 0.9 } else { 1.0 };
    wet * if is_night(hour) { 0.9 } else { 1.0 }
}

/// Before four o'clock and after eight in the evening it is dark.
pub fn is_night(hour: f32) -> bool {
    !(4.0..20.0).contains(&hour.rem_euclid(24.0))
}

/// The same on ground that rises by so much for each metre ahead. `upright` is the upper part of its normal.
pub fn slope(rise: f32, upright: f32, floor: Floor) -> f32 {
    let is_rough = matches!(floor, Floor::Terrain | Floor::Ladder);
    match rise {
        rise if rise > 0.01 => {
            let steep =
                if is_rough && upright < 0.9 { (1.852 * (upright - 0.5)).max(0.0) } else { 1.0 };
            (1.0 - 0.9 * rise) * steep
        }
        rise if rise < -0.27 => {
            let steep = match is_rough && upright < 0.8 {
                true => 0.05 + (1.667 * (upright - 0.25)).max(0.0),
                false => 1.0,
            };
            (1.0 - 1.3 * (-0.27 - rise)) * steep
        }
        _ => 1.0,
    }
}

/// The paces of a horse: -1 goes backwards, 0 stands, and 1 to 4 are walk, trot, canter and gallop. It keeps to one as long
/// as its speed fits it.
pub fn pace(before: i32, speed: f32) -> i32 {
    /// Below the first speed it goes back to the pace before, and above the second one on to the next.
    const FITS: [[f32; 2]; 4] = [[0.01, 2.1], [2.0, 3.9], [3.8, 6.3], [6.2, f32::INFINITY]];
    match speed {
        speed if speed < -0.01 => -1,
        speed if speed <= 0.01 || before < 1 && speed < 0.2 => 0,
        _ => {
            let mut pace = before.clamp(1, 4);
            while speed > FITS[pace as usize - 1][1] {
                pace += 1;
            }
            while pace > 1 && speed < FITS[pace as usize - 1][0] {
                pace -= 1;
            }
            pace
        }
    }
}

/// Rounds a second of its legs.
pub fn rounds(pace: i32, speed: f32, size: f32) -> f32 {
    let long = match pace {
        0 => return 0.0,
        1 => 1.7,
        2 => 2.0,
        3 => 3.0,
        4 => 4.8,
        _ => 1.0,
    };
    speed.abs() / (long * size.max(0.1))
}

/// How fast a horse has to go to jump, how long it waits until it does so again, and how fast it goes up then.
pub const JUMPS: [f32; 3] = [3.5, 4.0, 6.0];

/// What has held a horse up lately: the sum of the speed that it has lost, and whether it rears now that it has lost so much
/// more of it.
pub fn held_up(sum: f32, before: f32, after: f32, seconds: f32) -> (f32, bool) {
    let sum = (sum + (before - after).max(0.0)) * (1.0 - seconds);
    (sum, before > 3.0 && after < 4.1 && sum > 5.2)
}

/// Seconds in which two horses that have run into each other do nothing that they are told.
pub const SHIES: f32 = 0.21;

/// Somebody who has been pushed is run down again only after this time.
pub const AGAIN: f32 = 0.6;

/// The body of a horse for a scene and for others: how far it goes back and ahead for a horse of the usual size, how high that
/// line is there, and how thick the body is around it, for a scene and for others.
pub const LONG: [f32; 2] = [-0.3, 0.67];
pub const HIGH: [f32; 2] = [1.05, 1.15];
pub const THICK: [f32; 2] = [0.35, 0.4];
/// A horse cannot get up what is steeper, in degrees.
pub const STEEPEST: f32 = 40.0;

/// How a rider turns his upper body to where he looks: the share of the rest in a second, and radians a second at most.
pub fn twists(couches: bool, strikes: Option<bool>, shoots: bool) -> [f32; 2] {
    match strikes {
        _ if couches => [6.4, 1.6],
        // A strike from a side goes where it was meant to go.
        Some(true) => [0.0, 0.0],
        Some(false) => [8.0, 2.0],
        None if shoots => [12.8, 3.2],
        None => [19.2, 4.8],
    }
}

/// A lance that a rider may take under his arm.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lance {
    /// From 0 to 1.
    pub ready: f32,
    pub is_couched: bool,
}

/// How fast a horse has to go for it.
pub const COUCHES: f32 = 6.5;

impl Lance {
    /// What becomes of it in this time. `control` is `lance_control`, and `key` is that the rider wants to begin or end it
    /// himself. Nobody but a player does so.
    pub fn goes_on(self, speed: f32, control: i32, key: bool, strikes: bool, seconds: f32) -> Self {
        let quick = if control == 1 { 2.0 } else { 1.0 };
        let Self { mut ready, mut is_couched } = self;
        if speed <= COUCHES {
            is_couched = false;
        }
        ready = match is_couched {
            true if ready > 0.9 => (ready - 0.11 / quick).max(0.9),
            true => ready - 0.23 / quick * seconds,
            false => (ready + 0.15 * quick * seconds).min(1.0),
        };
        if is_couched && ready <= 0.01 {
            return Self { ready: 0.0, is_couched: false };
        }
        let begins = match control {
            0 => ready > 0.9,
            _ => key && !is_couched && ready > 0.95,
        };
        if key && is_couched && control != 0 {
            is_couched = false;
        } else if begins && speed > COUCHES && !strikes {
            is_couched = true;
        }
        Self { ready, is_couched }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(own: f32, wanted: f32, off: f32) {
        assert!((own - wanted).abs() < off, "{own} instead of {wanted}");
    }

    const STEP: f32 = 1.0 / 60.0;
    /// The example of the description of the original.
    const OWN: Horse = Horse { speed: 45, maneuver: 44, charge: 10, riding: Some(5) };

    #[test]
    fn a_horse_starts_at_once_and_takes_some_seconds_to_its_full_speed() {
        let mut speed = OWN.goes(0.0, 1.0, false, STEP);
        near(speed, 1.91, 0.01);
        near(OWN.full_speed(1.0), 9.61, 0.01);
        let mut seconds = 0.0;
        while speed < 9.0 {
            speed = holds(OWN.goes(speed, 1.0, false, STEP), OWN.full_speed(1.0));
            seconds += STEP;
        }
        near(seconds, 2.8, 0.1);
        for _ in 0..60 {
            speed = holds(OWN.goes(speed, 1.0, false, STEP), OWN.full_speed(1.0));
        }
        near(speed, 9.61, 0.01);
        // Left alone it hardly gets slower.
        near(OWN.goes(speed, 0.0, false, 1.0), 9.61 * 0.99, 0.01);
    }

    #[test]
    fn it_goes_backwards_only_after_its_rider_has_let_go() {
        near(OWN.goes(1.0, -1.0, false, STEP), 1.0 - 3.52 * STEP, 1e-5);
        assert_eq!(OWN.goes(0.95, -1.0, false, STEP), 0.0);
        assert_eq!(OWN.goes(0.0, -1.0, true, STEP), 0.0);
        assert_eq!(OWN.goes(0.0, -1.0, false, STEP), -0.9);
        near(OWN.goes(-0.9, -1.0, false, 0.1), -0.95, 1e-5);
        assert_eq!(holds(-1.3, 9.0), -1.0);
        assert_eq!(OWN.goes(-0.95, 1.0, false, 0.1), 0.0);
    }

    #[test]
    fn it_turns_the_slower_the_faster_it_goes() {
        let at = |speed: f32| (0..600).fold(0.0, |turns, _| OWN.turns(turns, 1.0, speed, STEP));
        near(at(0.0), 2.5, 0.01);
        near(at(4.0), 2.5, 0.01);
        near(at(9.6), 1.04, 0.01);
        near((0..600).fold(0.0, |turns, _| OWN.turns(turns, -0.7, 9.6, STEP)), -0.73, 0.01);
    }

    #[test]
    fn water_rain_night_and_slopes_slow_it_down() {
        let all = [weather(0.0, false, 12.0), weather(0.5, true, 2.0), weather(2.0, false, 12.0)];
        assert_eq!(all, [1.0, 0.7, 0.3]);
        near(weather(0.0, true, 21.0), 0.81, 1e-5);
        near(slope(0.5, 0.866, Floor::Prop), 0.55, 1e-5);
        near(slope(0.5, 0.866, Floor::Terrain), 0.55 * 1.852 * 0.366, 1e-4);
        near(slope(-0.5, 0.866, Floor::Terrain), 1.0 - 1.3 * 0.23, 1e-5);
        near(slope(-0.2, 0.9, Floor::Terrain), 1.0, 1e-5);
    }

    #[test]
    fn it_keeps_to_a_pace_as_long_as_its_speed_fits() {
        let all = [(0, 2.05), (1, 2.05), (2, 2.05), (1, 2.2), (4, 6.25), (3, 6.25), (4, 1.0)];
        assert_eq!(all.map(|(before, speed)| pace(before, speed)), [1, 1, 2, 2, 4, 3, 1]);
        assert_eq!([pace(3, -0.5), pace(3, 0.0), pace(0, 9.0)], [-1, 0, 4]);
        near(rounds(4, 9.6, 1.0), 2.0, 1e-5);
        near(rounds(1, 1.7, 2.0), 0.5, 1e-5);
    }

    #[test]
    fn running_into_somebody_costs_it_a_part_of_its_speed() {
        near(OWN.loses(true), 0.75 - 0.014 * 15.0, 1e-5);
        assert_eq!(Horse { charge: 40, ..OWN }.loses(true), 0.3);
        assert_eq!(OWN.loses(false), 0.4);
    }

    #[test]
    fn it_rears_when_something_has_stopped_it() {
        // At once, or little by little within a moment.
        assert!(held_up(0.0, 9.0, 0.0, STEP).1);
        assert!(!held_up(0.0, 9.0, 5.0, STEP).1 && !held_up(0.0, 2.9, 0.0, STEP).1);
        let (sum, rears) = held_up(0.0, 7.0, 4.0, STEP);
        assert!(!rears && held_up(sum, 4.0, 1.5, STEP).1);
        let fades = (0..120).fold(sum, |sum, _| held_up(sum, 4.0, 4.0, STEP).0);
        assert!(!held_up(fades, 4.0, 1.5, STEP).1);
    }

    #[test]
    fn a_lance_gets_ready_in_six_seconds_and_stays_under_the_arm_for_four() {
        let times = |control: i32| {
            let (mut own, mut waits, mut holds) = (Lance::default(), 0.0, 0.0);
            while !own.is_couched {
                own = own.goes_on(9.0, control, control != 0, false, STEP);
                waits += STEP;
            }
            while own.is_couched {
                own = own.goes_on(9.0, control, false, false, STEP);
                holds += STEP;
            }
            (waits, holds)
        };
        let [(waits, holds), (sooner, longer)] = [2, 1].map(times);
        near(waits, 6.3, 0.1);
        near(holds, 3.9, 0.15);
        near(sooner, 3.2, 0.1);
        near(longer, 7.7, 0.2);
        // Nobody has to press a key for the others.
        near(times(0).0, 6.0, 0.1);
        let own = Lance { ready: 0.95, is_couched: true };
        assert!(!own.goes_on(6.4, 0, false, false, STEP).is_couched);
    }
}
