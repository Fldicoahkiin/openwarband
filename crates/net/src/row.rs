//! What changes all the time about somebody, in few bytes.

use crate::wire::{Reader, Wire};
use glam::{Vec2, Vec3};
use openwarband_mission::{AgentId, Agents, Body, Carry, Control, Status, WEAPON_SLOTS, Way};
use std::f32::consts::{PI, TAU};

/// Parts of a metre, and of a metre a second.
const FINE: f32 = 256.0;

/// Nothing is chosen, held or done.
const NONE: u16 = u16::MAX;

fn angle(radians: f32) -> u16 {
    (radians.rem_euclid(TAU) / TAU * 65536.0) as u32 as u16
}

/// From -π to π.
fn radians(angle: u16) -> f32 {
    f32::from(angle as i16) / 65536.0 * TAU
}

/// What somebody wants to do, from the keys of a player or from what he has decided.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Keys {
    go: [i8; 2],
    /// Where he looks: to the left of Y, and upwards.
    look: [u16; 2],
    /// Bits: the attack and the parry with three each, 0 for none; whether he walks, uses something, and wants
    /// his horse to go somewhere.
    does: u16,
    heading: u16,
}

impl Keys {
    pub fn of(control: &Control) -> Self {
        let way = |way: Option<Way>| way.map_or(0, |way| way as u16 + 1);
        Self {
            go: control.go.to_array().map(|part| (part.clamp(-1.0, 1.0) * 127.0).round() as i8),
            look: [angle(control.look.x), angle(control.look.y)],
            does: way(control.attack)
                | way(control.parry) << 3
                | u16::from(control.walks) << 6
                | u16::from(control.uses) << 7
                | u16::from(control.heading.is_some()) << 8
                | u16::from(control.jumps) << 9
                | u16::from(control.kicks) << 10
                | carry(control.carries) << 11,
            heading: control.heading.map_or(0, angle),
        }
    }

    /// Whatever the bits are, something comes of them that a player could have done.
    pub fn control(&self) -> Control {
        let way = |bits: u16| Way::ALL.get(usize::from(bits & 7).wrapping_sub(1)).copied();
        let up = radians(self.look[1]).clamp(-PI / 2.0, PI / 2.0);
        Control {
            go: Vec2::from(self.go.map(|part| f32::from(part.max(-127)) / 127.0)),
            walks: self.does & 1 << 6 != 0,
            look: Vec2::new(radians(self.look[0]), up),
            attack: way(self.does),
            parry: way(self.does >> 3),
            uses: self.does & 1 << 7 != 0,
            heading: (self.does & 1 << 8 != 0).then(|| radians(self.heading)),
            jumps: self.does & 1 << 9 != 0,
            kicks: self.does & 1 << 10 != 0,
            carries: CARRIES.get(usize::from(self.does >> 11).wrapping_sub(1)).copied(),
        }
    }
}

/// What somebody can want to do with his things. The number of one is its place here, from 1.
const CARRIES: [Carry; 11] = [
    Carry::Take(0),
    Carry::Take(1),
    Carry::Take(2),
    Carry::Take(3),
    Carry::Next,
    Carry::Shield,
    Carry::Sheathe,
    Carry::Turn,
    Carry::Drop,
    Carry::PickUp,
    Carry::Mount,
];

fn carry(what: Option<Carry>) -> u16 {
    CARRIES.iter().position(|own| Some(*own) == what).map_or(0, |place| place as u16 + 1)
}

crate::wire::parts! {
    Keys { go, look, does, heading }
}

/// Somebody at one moment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Row {
    /// Nothing for whoever rides, since he is where his horse is.
    place: [i32; 3],
    yaw: u16,
    speed: [i16; 3],
    keys: Keys,
    /// What the legs and the upper body do, by the numbers of `actions.txt`, and how far the upper body is.
    legs: u16,
    upper: u16,
    progress: u8,
    status: u8,
    health: u16,
    /// The places of what he holds, which weapons are used in their other way, and [`IN_AIR`].
    held: [u8; 2],
    other_way: u8,
    /// The number of the horse behind 0 for none.
    horse: u32,
}

/// Beside the ways to use his weapons: he has jumped, and has not landed yet.
const IN_AIR: u8 = 1 << 7;

/// Hit points are told to a quarter.
const PARTS_OF_HEALTH: f32 = 4.0;

/// What belongs together, and is told together when some of it has changed.
const GROUPS: usize = 7;

impl Row {
    pub fn of(agents: &Agents, id: AgentId) -> Self {
        let (body, life, doing) = (&agents.bodies[id], &agents.lives[id], &agents.doing[id]);
        let (gear, horse) = (&agents.gear[id], agents.riding[id].horse);
        let is_own = horse.is_none();
        let fine = |part: f32| (part * FINE).round();
        let held = |place: Option<u8>| place.unwrap_or(u8::MAX);
        let other_way = gear.other_way.iter().rev().fold(0, |all, own| all << 1 | u8::from(*own));
        let other_way = other_way | if body.lifts.is_some() { IN_AIR } else { 0 };
        Self {
            // As far as 24 bits go, which is more than 30 km.
            place: match is_own {
                true => body
                    .at
                    .to_array()
                    .map(|part| fine(part).clamp(-8_388_608.0, 8_388_607.0) as i32),
                false => [0; 3],
            },
            yaw: if is_own { angle(body.yaw) } else { 0 },
            speed: if is_own {
                body.speed.to_array().map(|part| fine(part) as i16)
            } else {
                [0; 3]
            },
            keys: Keys::of(&agents.controls[id]),
            legs: doing.channels[0].action().unwrap_or(NONE),
            upper: doing.channels[1].action().unwrap_or(NONE),
            progress: (doing.channels[1].progress.clamp(0.0, 1.0) * 255.0) as u8,
            status: life.status as u8,
            health: (life.health.max(0.0) * PARTS_OF_HEALTH).ceil().min(65535.0) as u16,
            held: gear.held.map(held),
            other_way,
            horse: horse.map_or(0, |horse| horse as u32 + 1),
        }
    }

    /// The moment of the body. Where he looks comes from his keys.
    pub fn body(&self, scale: f32, fixed: bool) -> Body {
        let look = self.keys.control().look;
        Body {
            at: Vec3::from(self.place.map(|part| part as f32 / FINE)),
            yaw: radians(self.yaw),
            look,
            speed: Vec3::from(self.speed.map(|part| f32::from(part) / FINE)),
            fixed,
            scale,
            lifts: (self.other_way & IN_AIR != 0).then_some(f32::from(self.speed[2]) / FINE),
        }
    }

    pub fn control(&self) -> Control {
        self.keys.control()
    }

    pub fn health(&self) -> f32 {
        f32::from(self.health) / PARTS_OF_HEALTH
    }

    pub fn status(&self) -> Status {
        match self.status {
            3 => Status::Routed,
            4 => Status::Wounded,
            5 => Status::Dead,
            _ => Status::Alive,
        }
    }

    pub fn legs(&self) -> Option<u16> {
        Some(self.legs).filter(|action| *action != NONE)
    }

    /// What the upper body does, and how far it is.
    pub fn upper(&self) -> Option<(u16, f32)> {
        (self.upper != NONE).then(|| (self.upper, f32::from(self.progress) / 255.0))
    }

    pub fn held(&self) -> [Option<u8>; 2] {
        self.held.map(|place| Some(place).filter(|place| usize::from(*place) < WEAPON_SLOTS))
    }

    pub fn other_way(&self) -> [bool; WEAPON_SLOTS] {
        std::array::from_fn(|at| self.other_way & 1 << at != 0)
    }

    pub fn horse(&self) -> Option<AgentId> {
        (self.horse as usize).checked_sub(1)
    }

    /// Groups in which it differs from another one, a bit for each.
    pub fn differs(&self, other: &Self) -> u8 {
        let differs = [
            self.place != other.place,
            self.yaw != other.yaw || self.speed != other.speed,
            self.keys != other.keys,
            self.legs != other.legs,
            (self.upper, self.progress) != (other.upper, other.progress),
            (self.status, self.health) != (other.status, other.health),
            (self.held, self.other_way, self.horse) != (other.held, other.other_way, other.horse),
        ];
        let bits: [bool; GROUPS] = differs;
        bits.iter().rev().fold(0, |all, own| all << 1 | u8::from(*own))
    }

    /// Writes these groups.
    pub fn put_groups(&self, groups: u8, to: &mut Vec<u8>) {
        to.push(groups);
        let has = |group: u8| groups & 1 << group != 0;
        if has(0) {
            self.place.iter().for_each(|part| to.extend(&part.to_le_bytes()[..3]));
        }
        if has(1) {
            self.yaw.put(to);
            self.speed.put(to);
        }
        if has(2) {
            self.keys.put(to);
        }
        if has(3) {
            self.legs.put(to);
        }
        if has(4) {
            self.upper.put(to);
            self.progress.put(to);
        }
        if has(5) {
            self.status.put(to);
            self.health.put(to);
        }
        if has(6) {
            self.held.put(to);
            self.other_way.put(to);
            self.horse.put(to);
        }
    }

    /// Reads the groups that are there, over what was known before.
    pub fn take_groups(&mut self, from: &mut Reader) -> Option<()> {
        let groups = u8::take(from)?;
        let has = |group: u8| groups & 1 << group != 0;
        if has(0) {
            for part in &mut self.place {
                let bytes = from.bytes(3)?;
                *part = i32::from_le_bytes([0, bytes[0], bytes[1], bytes[2]]) >> 8;
            }
        }
        if has(1) {
            (self.yaw, self.speed) = Wire::take(from)?;
        }
        if has(2) {
            self.keys = Wire::take(from)?;
        }
        if has(3) {
            self.legs = Wire::take(from)?;
        }
        if has(4) {
            (self.upper, self.progress) = Wire::take(from)?;
        }
        if has(5) {
            (self.status, self.health) = Wire::take(from)?;
        }
        if has(6) {
            self.held = Wire::take(from)?;
            (self.other_way, self.horse) = Wire::take(from)?;
        }
        (groups >> GROUPS == 0).then_some(())
    }
}

/// All groups.
pub const WHOLE: u8 = (1 << GROUPS) - 1;

impl Wire for Row {
    fn put(&self, to: &mut Vec<u8>) {
        self.put_groups(WHOLE, to);
    }

    fn take(from: &mut Reader) -> Option<Self> {
        let mut own = Self::default();
        own.take_groups(from)?;
        Some(own)
    }
}

/// Between two moments, or behind the later one for a part above 1.
pub fn between(from: &Body, to: &Body, part: f32) -> Body {
    let turn = |from: f32, to: f32| {
        let turned = (to - from + PI).rem_euclid(TAU) - PI;
        from + turned * part
    };
    // Whoever has been put elsewhere does not fly there.
    let near = from.at.distance_squared(to.at) < 25.0;
    Body {
        at: if near { from.at.lerp(to.at, part) } else { to.at },
        yaw: turn(from.yaw, to.yaw),
        look: Vec2::new(
            turn(from.look.x, to.look.x),
            from.look.y + (to.look.y - from.look.y) * part,
        ),
        speed: to.speed,
        ..*to
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::{read, written};

    #[test]
    fn keys_come_back_and_nonsense_is_something_a_player_could_do() {
        let control = Control {
            go: Vec2::new(-1.0, 0.5),
            look: Vec2::new(-3.0, 0.4),
            attack: Some(Way::Over),
            parry: None,
            uses: true,
            heading: Some(2.0),
            walks: false,
            jumps: true,
            kicks: false,
            carries: Some(Carry::Drop),
        };
        let back = read::<Keys>(&written(&Keys::of(&control))).unwrap().control();
        assert!(back.go.distance(control.go) < 0.01 && back.look.distance(control.look) < 0.001);
        assert_eq!((back.attack, back.parry, back.uses), (Some(Way::Over), None, true));
        assert_eq!((back.jumps, back.kicks, back.carries), (true, false, Some(Carry::Drop)));
        assert!((back.heading.unwrap() - 2.0).abs() < 0.001);
        for byte in 0..=255 {
            let control = read::<Keys>(&[byte; 10]).unwrap().control();
            assert!(control.go.abs().max_element() <= 1.0 && control.look.is_finite());
            assert!(control.look.y.abs() <= PI / 2.0);
        }
    }

    #[test]
    fn only_what_has_changed_is_told() {
        let before = Row { place: [1, -2, 3], health: 7, ..Row::default() };
        let after = Row { place: [-8_388_608, 8_388_607, -1], upper: 9, ..before };
        let mut bytes = vec![];
        after.put_groups(after.differs(&before), &mut bytes);
        assert_eq!(bytes.len(), 1 + 9 + 3);
        let mut row = before;
        row.take_groups(&mut Reader::new(&bytes)).unwrap();
        assert_eq!(row, after);
        assert_eq!(read(&written(&after)), Some(after));
        assert_eq!(read::<Row>(&[0x80]), None);
    }
}
