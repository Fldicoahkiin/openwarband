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
    /// Those of people, in order.
    upright: Vec<u16>,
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
    /// Whether his legs go already.
    pub goes: bool,
    /// Radians a second to the left.
    pub turns: f32,
}

/// Metres a second from which on the legs of somebody go, and below which they stand again.
const GOES: f32 = 0.3;
const STANDS: f32 = 0.27;

/// Radians a second from which on he turns on the spot.
const TURNS: f32 = 0.5;

impl Going {
    /// Whether his legs go.
    pub fn is_on_way(&self) -> bool {
        self.right.hypot(self.ahead) >= if self.goes { STANDS } else { GOES }
    }

    /// Which of [`WAYS`] he goes. It is a straight one if he goes less than half as fast to the other side.
    fn way(&self) -> usize {
        let (aside, along) = (self.right.abs(), self.ahead.abs());
        let right = if aside * 2.0 < along { 0.0 } else { self.right.signum() };
        let ahead = if along * 2.0 < aside { 0.0 } else { self.ahead.signum() };
        match (right as i32, ahead as i32) {
            (0, 1) => 0,
            (1, 1) => 1,
            (1, 0) => 2,
            (1, _) => 3,
            (0, _) => 4,
            (_, -1) => 5,
            (_, 0) => 6,
            _ => 7,
        }
    }
}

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
        let people = STANCES.map(set);
        let all = people.iter().flat_map(|set| {
            [set.stands].into_iter().chain(set.turns).chain(set.goes.into_iter().flatten())
        });
        let mut upright: Vec<u16> = all.flatten().collect();
        upright.sort_unstable();
        upright.dedup();
        Self {
            people,
            upright,
            horses: Horses {
                stands: find("horse_stand"),
                paces: ["horse_pace_1", "horse_pace_2", "horse_pace_3", "horse_pace_4"].map(find),
                backwards: find("horse_walk_backward"),
                rears: find("horse_rear"),
                rider: ["ride_0", "ride_1", "ride_2", "ride_3", "ride_4"].map(find),
            },
        }
    }

    /// Whether somebody who does this with his legs stands or walks.
    pub(crate) fn is_upright(&self, action: u16) -> bool {
        self.upright.binary_search(&action).is_ok()
    }

    /// What the legs of somebody do. For a horse and its rider, `pace` is 0 for standing and up to 4.
    pub fn legs(&self, stance: usize, going: &Going) -> Option<u16> {
        let set = &self.people[stance.min(STANCES.len() - 1)];
        if !going.is_on_way() {
            return match going.turns {
                turns if turns < -TURNS => set.turns[0],
                turns if turns > TURNS => set.turns[1],
                _ => set.stands,
            };
        }
        set.goes[usize::from(going.runs)][going.way()]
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn he_goes_straight_on_until_he_goes_half_as_fast_aside() {
        let way = |right: f32, ahead: f32| WAYS[Going { right, ahead, ..Going::default() }.way()];
        assert_eq!(
            [way(0.0, 3.0), way(1.4, 3.0), way(1.6, 3.0)],
            ["forward", "forward", "forward_right"]
        );
        assert_eq!([way(-3.0, 1.0), way(-3.0, 2.0)], ["left", "forward_left"]);
        assert_eq!([way(2.0, 0.0), way(2.0, -2.0)], ["right", "backward_right"]);
        assert_eq!([way(0.5, -2.0), way(-2.0, -2.0)], ["backward", "backward_left"]);
    }

    #[test]
    fn he_sets_off_a_little_faster_than_he_stops() {
        let goes =
            |fast: f32, goes: bool| Going { ahead: fast, goes, ..Going::default() }.is_on_way();
        assert_eq!([goes(0.28, false), goes(0.31, false)], [false, true]);
        assert_eq!([goes(0.28, true), goes(0.26, true)], [true, false]);
    }
}
