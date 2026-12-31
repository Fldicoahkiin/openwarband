//! Which movement belongs to how somebody stands and walks, by the names in `actions.txt`.

use crate::{
    Actions, Gear, ItemKind, ItemType, WEAPON_SLOTS,
    agents::{Defence, Doing},
};

/// How somebody holds himself for what he has in his hands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stance {
    Unarmed,
    OneHanded,
    Polearm,
    TwoHanded,
    Crossbow,
    /// The body turns to the side behind a shield.
    Shield,
}

/// The eight ways to go, from ahead to the right and around.
const WAYS: [&str; 8] = [
    "forward",
    "forward_right",
    "right",
    "backward_right",
    "backward",
    "backward_left",
    "left",
    "forward_left",
];

/// The names of an action behind the way, those that are tried first in front. Not every way has all.
fn endings(stance: Stance) -> &'static [&'static str] {
    match stance {
        Stance::Unarmed => &[""],
        Stance::OneHanded | Stance::Crossbow => &["_onehanded", ""],
        Stance::Polearm => &["_staff", "_polearm", ""],
        Stance::TwoHanded => &["_greatsword", "_twohanded", ""],
        Stance::Shield => &["_hips_right", ""],
    }
}

const STANCES: [Stance; 6] = [
    Stance::Unarmed,
    Stance::OneHanded,
    Stance::Polearm,
    Stance::TwoHanded,
    Stance::Crossbow,
    Stance::Shield,
];

/// The numbers of all of them, found once.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Moves {
    /// By stance: standing, turning right and left, then walking and running each of the eight ways.
    people: [Set; STANCES.len()],
    horses: Horses,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Set {
    stands: Option<u16>,
    turns: [Option<u16>; 2],
    goes: [[Option<u16>; 8]; 2],
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Horses {
    stands: Option<u16>,
    paces: [Option<u16>; 4],
    backwards: Option<u16>,
    rears: Option<u16>,
    /// What the rider does with each of these.
    rider: [Option<u16>; 5],
}

/// How somebody moves, as seen by himself.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Going {
    /// Metres a second to his right and ahead.
    pub right: f32,
    pub ahead: f32,
    pub runs: bool,
    /// Radians a second to the left.
    pub turns: f32,
}

/// Metres a second below which somebody stands, and radians a second from which on he turns on the spot.
const STANDS: f32 = 0.1;
const TURNS: f32 = 0.5;

impl Moves {
    pub fn new(actions: &Actions) -> Self {
        let first = |names: &[String]| names.iter().find_map(|name| actions.find(name));
        let set = |stance: Stance| {
            let stands = match stance {
                Stance::Unarmed => "stand_unarmed",
                Stance::OneHanded | Stance::Shield => "stand_single",
                Stance::Polearm => "stand_staff",
                Stance::TwoHanded => "stand_greatsword",
                Stance::Crossbow => "stand_crossbow",
            };
            let turn = |side: &str| {
                let ending = match stance {
                    Stance::OneHanded | Stance::Shield => "_single",
                    Stance::Polearm => "_staff",
                    Stance::TwoHanded => "_greatsword",
                    Stance::Unarmed | Stance::Crossbow => "",
                };
                first(&[format!("turn_{side}{ending}"), format!("turn_{side}")])
            };
            let goes = ["walk", "run"].map(|gait| {
                WAYS.map(|way| {
                    let names = endings(stance).iter().map(|end| format!("{gait}_{way}{end}"));
                    first(&names.collect::<Vec<_>>())
                })
            });
            Set {
                stands: first(&[stands.into(), "stand".into()]),
                turns: [turn("right"), turn("left")],
                goes,
            }
        };
        let find = |name: &str| actions.find(name);
        Self {
            people: STANCES.map(set),
            horses: Horses {
                stands: find("horse_stand"),
                paces: ["horse_pace_1", "horse_pace_2", "horse_pace_3", "horse_pace_4"].map(find),
                backwards: find("horse_walk_backward"),
                rears: find("horse_rear"),
                rider: ["ride_0", "ride_1", "ride_2", "ride_3", "ride_4"].map(find),
            },
        }
    }

    /// What the legs of somebody do. For a horse and its rider, `pace` is 0 for standing and up to 4.
    pub fn legs(&self, stance: usize, going: &Going) -> Option<u16> {
        let set = &self.people[stance.min(STANCES.len() - 1)];
        let fast = going.right.hypot(going.ahead);
        if fast < STANDS {
            return match going.turns {
                turns if turns < -TURNS => set.turns[0],
                turns if turns > TURNS => set.turns[1],
                _ => set.stands,
            };
        }
        // An eighth of a round for each way, the first one straight ahead.
        let angle = going.right.atan2(going.ahead) / std::f32::consts::FRAC_PI_4;
        let way = (angle.round() as i32).rem_euclid(8) as usize;
        set.goes[usize::from(going.runs)][way]
    }

    pub fn horse(&self, pace: i32) -> Option<u16> {
        match pace {
            ..0 => self.horses.backwards,
            0 => self.horses.stands,
            _ => self.horses.paces[(pace as usize - 1).min(3)],
        }
    }

    pub(crate) fn rears(&self) -> Option<u16> {
        self.horses.rears
    }

    pub fn rider(&self, pace: i32) -> Option<u16> {
        self.horses.rider[pace.unsigned_abs().min(4) as usize]
    }
}

/// The number of a stance in [`Moves`].
pub(crate) fn stance(kinds: &[ItemKind], gear: &Gear, doing: &Doing) -> usize {
    let held = gear.held.map(|place| {
        let item = place.and_then(|place| gear.items[usize::from(place).min(WEAPON_SLOTS - 1)]);
        item.and_then(|item| item.of(kinds)).map_or(ItemType::None, |kind| kind.what)
    });
    let stance = match held {
        [_, ItemType::Shield] if doing.defence == Defence::Blocking => Stance::Shield,
        [ItemType::OneHanded, _] | [ItemType::Polearm, ItemType::Shield] => Stance::OneHanded,
        [ItemType::Polearm, _] => Stance::Polearm,
        [ItemType::TwoHanded, _] => Stance::TwoHanded,
        [ItemType::Crossbow | ItemType::Musket, _] => Stance::Crossbow,
        [_, ItemType::Shield] => Stance::OneHanded,
        _ => Stance::Unarmed,
    };
    stance as usize
}
