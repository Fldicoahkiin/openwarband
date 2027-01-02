//! How values are written into messages and read again. Whoever has sent a message may have written anything, so
//! reading gives nothing as soon as something cannot be.

use glam::{Mat3, Vec3};
use openwarband_mission::{
    Able, Blow, Defence, Deform, Factors, Fade, Frame, Gear, How, Hurts, Item, Kind, Moving,
    Origin, Side, Sort, Status, TEAMS, Tumbles, WEAPON_SLOTS, Way, melee::Stops,
};
use openwarband_script::{Face, MailPart, Position, Tally};

#[derive(Clone, Copy, Debug)]
pub struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self(bytes)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn bytes(&mut self, count: usize) -> Option<&'a [u8]> {
        let (own, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(own)
    }

    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.bytes(N)?.try_into().ok()
    }
}

/// Something that goes over the network.
pub trait Wire: Sized {
    fn put(&self, to: &mut Vec<u8>);
    fn take(from: &mut Reader) -> Option<Self>;
}

/// The bytes of one value.
pub fn written(value: &impl Wire) -> Vec<u8> {
    let mut bytes = vec![];
    value.put(&mut bytes);
    bytes
}

/// Reads one value that takes all of the bytes.
pub fn read<T: Wire>(bytes: &[u8]) -> Option<T> {
    let mut from = Reader::new(bytes);
    let value = T::take(&mut from)?;
    from.is_empty().then_some(value)
}

/// Seven bits in each byte, the low ones first.
impl Wire for u64 {
    fn put(&self, to: &mut Vec<u8>) {
        let mut rest = *self;
        while rest > 0x7f {
            to.push(rest as u8 | 0x80);
            rest >>= 7;
        }
        to.push(rest as u8);
    }

    fn take(from: &mut Reader) -> Option<Self> {
        let mut value = 0;
        for shift in (0..64).step_by(7) {
            let [byte] = from.array()?;
            let bits = u64::from(byte & 0x7f);
            value |= bits << shift;
            if byte < 0x80 {
                return (bits << shift >> shift == bits).then_some(value);
            }
        }
        None
    }
}

/// Numbers near 0 are short, on both sides of it.
impl Wire for i64 {
    fn put(&self, to: &mut Vec<u8>) {
        ((self << 1 ^ self >> 63) as u64).put(to);
    }

    fn take(from: &mut Reader) -> Option<Self> {
        let value = u64::take(from)?;
        Some((value >> 1) as i64 ^ -((value & 1) as i64))
    }
}

macro_rules! narrower {
    ($($own:ty as $wide:ty),*) => { $(
        impl Wire for $own {
            fn put(&self, to: &mut Vec<u8>) {
                (*self as $wide).put(to);
            }

            fn take(from: &mut Reader) -> Option<Self> {
                <$wide>::take(from)?.try_into().ok()
            }
        }
    )* };
}
narrower!(u32 as u64, usize as u64, i32 as i64);

macro_rules! plain {
    ($($own:ty),*) => { $(
        impl Wire for $own {
            fn put(&self, to: &mut Vec<u8>) {
                to.extend(self.to_le_bytes());
            }

            fn take(from: &mut Reader) -> Option<Self> {
                from.array().map(<$own>::from_le_bytes)
            }
        }
    )* };
}
plain!(u8, i8, u16, i16);

/// Infinities and what is no number do not get in.
impl Wire for f32 {
    fn put(&self, to: &mut Vec<u8>) {
        to.extend(self.to_le_bytes());
    }

    fn take(from: &mut Reader) -> Option<Self> {
        from.array().map(f32::from_le_bytes).filter(|value| value.is_finite())
    }
}

impl Wire for bool {
    fn put(&self, to: &mut Vec<u8>) {
        to.push((*self).into());
    }

    fn take(from: &mut Reader) -> Option<Self> {
        match u8::take(from)? {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }
}

impl Wire for String {
    fn put(&self, to: &mut Vec<u8>) {
        self.len().put(to);
        to.extend(self.as_bytes());
    }

    fn take(from: &mut Reader) -> Option<Self> {
        let length = usize::take(from)?;
        str::from_utf8(from.bytes(length)?).ok().map(str::to_owned)
    }
}

impl<T: Wire> Wire for Option<T> {
    fn put(&self, to: &mut Vec<u8>) {
        self.is_some().put(to);
        self.iter().for_each(|value| value.put(to));
    }

    fn take(from: &mut Reader) -> Option<Self> {
        match bool::take(from)? {
            true => T::take(from).map(Some),
            false => Some(None),
        }
    }
}

/// Values in one list at most. No message has more things or people.
const MOST_LISTED: usize = 1 << 16;

/// Each value takes a byte at least, so no list is longer than its message.
impl<T: Wire> Wire for Vec<T> {
    fn put(&self, to: &mut Vec<u8>) {
        self.len().put(to);
        self.iter().for_each(|value| value.put(to));
    }

    fn take(from: &mut Reader) -> Option<Self> {
        let count = usize::take(from)?;
        if count > from.0.len().min(MOST_LISTED) {
            return None;
        }
        (0..count).map(|_| T::take(from)).collect()
    }
}

impl<T: Wire> Wire for Box<T> {
    fn put(&self, to: &mut Vec<u8>) {
        (**self).put(to);
    }

    fn take(from: &mut Reader) -> Option<Self> {
        T::take(from).map(Self::new)
    }
}

impl<T: Wire, const N: usize> Wire for [T; N] {
    fn put(&self, to: &mut Vec<u8>) {
        self.iter().for_each(|value| value.put(to));
    }

    fn take(from: &mut Reader) -> Option<Self> {
        let all: Option<Vec<_>> = (0..N).map(|_| T::take(from)).collect();
        all?.try_into().ok()
    }
}

impl<A: Wire, B: Wire> Wire for (A, B) {
    fn put(&self, to: &mut Vec<u8>) {
        self.0.put(to);
        self.1.put(to);
    }

    fn take(from: &mut Reader) -> Option<Self> {
        Some((A::take(from)?, B::take(from)?))
    }
}

/// Values of which each part is written one behind the other.
macro_rules! parts {
    ($($own:ident { $($part:ident),* $(,)? })*) => { $(
        impl Wire for $own {
            fn put(&self, to: &mut Vec<u8>) {
                $(self.$part.put(to);)*
            }

            fn take(from: &mut $crate::wire::Reader) -> Option<Self> {
                Some(Self { $($part: Wire::take(from)?),* })
            }
        }
    )* };
}
pub(crate) use parts;

/// One of several cases, each with its number in front.
macro_rules! cases {
    ($own:ident { $($number:literal => $case:ident { $($part:ident),* $(,)? }),* $(,)? }) => {
        impl Wire for $own {
            fn put(&self, to: &mut Vec<u8>) {
                match self {
                    $(Self::$case { $($part),* } => {
                        to.push($number);
                        $($part.put(to);)*
                    })*
                }
            }

            fn take(from: &mut $crate::wire::Reader) -> Option<Self> {
                match u8::take(from)? {
                    $($number => Some(Self::$case { $($part: Wire::take(from)?),* }),)*
                    _ => None,
                }
            }
        }
    };
}
pub(crate) use cases;

cases!(Kind { 0 => Human {}, 1 => Horse {} });
cases!(Status { 1 => Alive {}, 3 => Routed {}, 4 => Wounded {}, 5 => Dead {} });
cases!(Way { 0 => Thrust {}, 1 => Right {}, 2 => Left {}, 3 => Over {} });
cases!(Defence { 0 => None {}, 1 => Parrying {}, 2 => Blocking {} });
cases!(Stops { 0 => Held {}, 1 => Raised {}, 2 => Strike {}, 3 => Light {} });
cases!(Hurts { 0 => Cut {}, 1 => Pierce {}, 2 => Blunt {} });
cases!(Sort {
    0 => Prop {}, 1 => Entry {}, 2 => Item {}, 3 => Baggage {}, 4 => Plant {}, 5 => Passage {}, 6 => SpawnedItem {},
    7 => Missile {}, 8 => DeathItem {}, 9 => BrokenShield {}, 10 => SpawnedProp {},
});

parts! {
    Vec3 { x, y, z }
    Item { kind, modifier, ammo, hit_points, is_empty, part }
    Origin { troop, party, entry, dna }
    Able {
        strength, agility, power_strike, power_throw, power_draw, athletics, shield, riding, horse_archery,
        proficiencies,
    }
    Factors { damage, ranged_damage, accuracy, speed, reload, use_speed, horse_speed }
    Blow {
        by, to, weapon, missile, horse, way, hurts, raw, damage, at, from, along, bone, beyond,
        met, blocked, pierces, how,
    }
    How { charges, kick, falls, crushed, stops, off_balance, heavy }
    Position { place, axes }
    Frame { at, axes }
    Moving { from, to, begins, lasts, rolls, rolled }
    Fade { begins, lasts, from, to }
    Deform { from, to, begins, lasts, cycles, is_over }
    Tumbles { mass, friction, flies, spins }
    Tally { score, faction, bot_kills, bot_deaths }
}

/// Infinities and what is no number do not get in.
impl Wire for f64 {
    fn put(&self, to: &mut Vec<u8>) {
        to.extend(self.to_le_bytes());
    }

    fn take(from: &mut Reader) -> Option<Self> {
        from.array().map(f64::from_le_bytes).filter(|value| value.is_finite())
    }
}

impl Wire for Mat3 {
    fn put(&self, to: &mut Vec<u8>) {
        self.to_cols_array().put(to);
    }

    fn take(from: &mut Reader) -> Option<Self> {
        Wire::take(from).map(|own| Self::from_cols_array(&own))
    }
}

impl Wire for Side {
    fn put(&self, to: &mut Vec<u8>) {
        [self.team, self.group, self.class, self.division, self.own_division].put(to);
    }

    fn take(from: &mut Reader) -> Option<Self> {
        let [team, group, class, division, own_division] = Wire::take(from)?;
        let is_one = (-1..TEAMS as i32).contains(&team);
        is_one.then_some(Self { team, group, class, division, own_division })
    }
}

impl Wire for Gear {
    fn put(&self, to: &mut Vec<u8>) {
        self.items.put(to);
        self.held.put(to);
        self.other_way.put(to);
        self.shield_holds.put(to);
    }

    fn take(from: &mut Reader) -> Option<Self> {
        let own = Self {
            items: Wire::take(from)?,
            held: Wire::take(from)?,
            other_way: Wire::take(from)?,
            shield_holds: Wire::take(from)?,
        };
        own.held.iter().flatten().all(|place| usize::from(*place) < WEAPON_SLOTS).then_some(own)
    }
}

impl Wire for Face {
    fn put(&self, to: &mut Vec<u8>) {
        self.0.put(to);
    }

    fn take(from: &mut Reader) -> Option<Self> {
        Wire::take(from).map(Self)
    }
}

impl Wire for MailPart {
    fn put(&self, to: &mut Vec<u8>) {
        match self {
            Self::Number(number, bits) => {
                to.push(*bits);
                number.put(to);
            }
            Self::Text(text) => {
                to.push(100);
                text.put(to);
            }
            Self::Position(position, is_near) => {
                to.push(101);
                position.put(to);
                is_near.put(to);
            }
            Self::Place(place, is_near) => {
                to.push(102);
                place.put(to);
                is_near.put(to);
            }
        }
    }

    fn take(from: &mut Reader) -> Option<Self> {
        match u8::take(from)? {
            bits @ 1..=32 => Some(Self::Number(Wire::take(from)?, bits)),
            100 => Some(Self::Text(Wire::take(from)?)),
            101 => Some(Self::Position(Wire::take(from)?, Wire::take(from)?)),
            102 => Some(Self::Place(Wire::take(from)?, Wire::take(from)?)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn same<T: Wire + PartialEq + std::fmt::Debug>(value: T) {
        assert_eq!(read(&written(&value)), Some(value));
    }

    #[test]
    fn values_come_back_as_they_were() {
        [0, 1, -1, 63, 64, -64, -65, i64::MAX, i64::MIN].into_iter().for_each(same);
        [0, 127, 128, u64::MAX].into_iter().for_each(same);
        same(u32::MAX);
        same(i32::MIN);
        same((Some("王 hello".to_owned()), vec![1.5f32, -0.0]));
        assert_eq!(written(&-64i64).len(), 1);
        let part =
            [MailPart::Number(-5, 32), MailPart::Text("a".into()), MailPart::Place([1.0; 3], true)];
        same(part.to_vec());
        same(Gear { held: [Some(3), None], ..Gear::default() });
    }

    #[test]
    fn what_cannot_be_is_not_read() {
        assert_eq!(read::<u32>(&written(&(1u64 << 32))), None);
        assert_eq!(read::<f32>(&f32::NAN.to_le_bytes()), None);
        assert_eq!(read::<f32>(&f32::INFINITY.to_le_bytes()), None);
        assert_eq!(read::<bool>(&[2]), None);
        assert_eq!(read::<String>(&[2, 0xff, 0xff]), None);
        // A list that says it is long, a number that never ends, and one that is too large.
        assert_eq!(read::<Vec<u8>>(&written(&usize::MAX)), None);
        assert_eq!(read::<u64>(&[0xff; 20]), None);
        assert_eq!(read::<u64>(&[255, 255, 255, 255, 255, 255, 255, 255, 255, 2]), None);
        // Something behind the value.
        assert_eq!(read::<u8>(&[1, 2]), None);
        assert_eq!(
            read::<Gear>(&written(&Gear { held: [Some(4), None], ..Gear::default() })),
            None
        );
        assert_eq!(read::<Side>(&written(&Side { team: 8, ..Side::default() })), None);
    }
}
