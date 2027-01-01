//! How parties move on the map, and what happens where they meet.
//!
//! What each behaviour means is said in `header_parties.py`.

use crate::{
    campaign::{DISABLED, Party},
    machine::Machine,
    minds::ALWAYS_VISIBLE,
    state::Position,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// `ai_bhvr_` in `header_parties.py`. Whoever has another one stays where it is.
pub(crate) mod behaviour {
    pub const HOLD: i64 = 0;
    pub const TO_PARTY: i64 = 1;
    pub const PATROL_PLACE: i64 = 2;
    pub const PATROL_PARTY: i64 = 3;
    pub const ATTACK: i64 = 4;
    pub const AVOID: i64 = 5;
    pub const TO_PLACE: i64 = 6;
    pub const NEGOTIATE: i64 = 7;
    pub const IN_TOWN: i64 = 8;
    pub const TO_SHIP: i64 = 9;
    pub const ESCORT: i64 = 10;
    pub const DRIVEN: i64 = 11;
}
use behaviour as does;

/// Whoever does this thinks of nothing else.
pub(crate) const STAYS: [i64; 2] = [does::NEGOTIATE, does::IN_TOWN];

/// `pf_` in the same file.
const SHIP: i64 = 0x200;
const STATIC: i64 = 0x400;
const REMOVED_IN_TOWN: i64 = 0x2_0000;

/// Units between parties that meet, and between one that goes after another one and where it stops.
const TOUCH: f32 = 0.3;
const STOP: f32 = 0.18;
/// Whoever is as near to a place is there.
const THERE: f32 = 0.01;

/// Hours until a party looks again at where it is to go, and by how much more that varies.
const PLANS: f64 = 0.1;
const PLANS_VARIES: f64 = 0.1;
/// Hours until it takes the next turn of its way. The player's takes them at once.
const TURNS: f64 = 0.05;
/// It leaves out a turn if the next one is as near as this and it could go straight there, over so many triangles. The
/// player's looks farther.
const LOOKS_AHEAD: (f32, usize) = (30.0, 10);
const PLAYER_LOOKS_AHEAD: (f32, usize) = (150.0, 200);
/// Behind a party that moves and is as near as this, it goes straight on.
const NEAR: f32 = 3.0;

/// It looks for another place on patrol once it is as near as this to the one before.
const PATROLS_ON: f32 = 2.0;
/// Tries to find a place where it can go, the first one so far aside, and each one farther.
const TRIES: usize = 7;
const ASIDE: f32 = 0.6;
const MORE_ASIDE: f32 = 0.4;
/// How often somebody who goes along looks where the other one is.
const LOOKS_AFTER: f64 = 0.35;
/// The player is no faster than the party that he goes along with if he is as near as this.
const ALONGSIDE: f32 = 1.6;
/// How fast an icon turns to where its party goes: the share of the turn in an hour.
const FACES: f64 = 50.0;

/// Who is seen less than this is not there.
const VISIBLE: f32 = 0.01;

/// Units between two looks for the shore.
const SHORE: f32 = 0.1;

/// Ways that are looked for at once. The other parties wait for the next look.
const WAYS: usize = 24;

/// Parties that are attached to each other in a row, at most.
const MOST_IN_A_ROW: usize = 8;

/// Where the player wants to go.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Aim {
    Place([f32; 2]),
    Party(i64),
}

/// A battle between two parties on the map.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Battle {
    pub attacker: i64,
    pub defender: i64,
    /// The hour of its next round.
    pub next: f64,
}

/// The player's party waits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rest {
    /// The hour at which it goes on.
    pub until: f64,
    /// How many times faster time goes meanwhile.
    pub speed: i64,
    /// Others may attack.
    pub attackable: bool,
    /// The player can break it off.
    pub can_end: bool,
}

/// A party as somebody sees it who looks at the map.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen<'a> {
    pub number: i64,
    pub name: &'a str,
    /// Below the name, such as what it is about to do.
    pub remark: &'a str,
    /// The place, and the way that it faces.
    pub place: Position,
    pub icon: i64,
    /// Red, green and blue of its faction.
    pub color: i64,
    pub banner: i64,
    /// See [`Party::extra_icon`].
    pub extra_icon: Option<[i64; 5]>,
    pub particles: &'a [i64],
    pub moves: bool,
    /// It has begun a battle, whose sign stands there in its place. Towns are seen beside that.
    pub in_battle: bool,
    pub is_static: bool,
    pub people: i64,
    /// From 0 to 1, as it comes into sight and goes.
    pub opacity: f32,
}

/// What a party goes on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Land,
    Water,
    /// Nobody goes there.
    Neither,
}

impl Kind {
    pub fn of(ship: bool) -> Self {
        if ship { Self::Water } else { Self::Land }
    }
}

fn apart(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn flat(place: [f32; 3]) -> [f32; 2] {
    [place[0], place[1]]
}

impl Party {
    /// It goes about on the map by itself.
    pub(crate) fn moves(&self) -> bool {
        self.active && self.flags & (DISABLED | STATIC) == 0 && self.attached_to.is_none()
    }

    pub fn is_ship(&self) -> bool {
        self.flags & SHIP != 0
    }

    pub fn is_static(&self) -> bool {
        self.flags & STATIC != 0
    }

    /// What it does now: something has turned up, or what it was told to do.
    pub(crate) fn acts(&self) -> (i64, i64) {
        self.turned_to.unwrap_or((self.behaviour, self.object))
    }

    /// Lets it do something else for a while, or what it was told to do.
    pub(crate) fn turn_to(&mut self, turned: Option<(i64, i64)>) {
        let before = self.acts();
        self.turned_to = turned;
        if self.acts() != before {
            (self.heads_to, self.plans_at) = (None, 0.0);
        }
    }

    /// Gives it other orders.
    pub(crate) fn order(&mut self, behaviour: i64, object: i64) {
        if (self.behaviour, self.object) != (behaviour, object) {
            (self.behaviour, self.object) = (behaviour, object);
            (self.turned_to, self.heads_to, self.plans_at) = (None, None, 0.0);
            self.route.clear();
        }
    }
}

impl Machine {
    /// Sends the player's party somewhere, or lets it stop. It goes while time passes, see [`Self::travel`]. A
    /// ship that is to go on land sails to the shore, and then `game_on_disembark` runs.
    pub fn send(&mut self, aim: Option<Aim>) {
        let ship = self.state.campaign.main().filter(|party| party.is_ship());
        let from = ship.map(|ship| flat(ship.place));
        let shore = match (aim, from) {
            (Some(Aim::Place(to)), Some(from)) => self.shore(from, to),
            _ => None,
        };
        let campaign = &mut self.state.campaign;
        campaign.aim = shore.map(|(water, _)| Aim::Place(water)).or(aim);
        campaign.landing = shore.map(|(_, land)| land);
        campaign.rest = None;
        if let Some(party) = campaign.main_mut() {
            party.order(does::HOLD, -1);
            party.turn_to(None);
            party.route.clear();
            party.inside = None;
        }
    }

    /// The last water before a place on land, and the first land behind it, on the straight way there. Nothing
    /// if a ship can go to the place itself.
    fn shore(&self, from: [f32; 2], to: [f32; 2]) -> Option<([f32; 2], [f32; 2])> {
        let sails = |place: [f32; 2]| {
            let ground = self.data().map.ground(place);
            ground.is_some_and(|ground| self.goes(true, ground.terrain))
        };
        if sails(to) {
            return None;
        }
        let looks = (apart(from, to) / SHORE).ceil().clamp(1.0, 1e5);
        let at = |look: f32| [0, 1].map(|i| to[i] + (from[i] - to[i]) * look / looks);
        let water = (1..=looks as u32).find(|look| sails(at(*look as f32)))?;
        Some((at(water as f32), at(water as f32 - 1.0)))
    }

    /// Everybody whom the player sees on the map, in the order of their numbers.
    pub fn seen(&self) -> impl Iterator<Item = Seen<'_>> {
        let campaign = &self.state.campaign;
        // Towns are there before any time has passed.
        let is_always_seen = move |party: &Party, number: i64| {
            number == campaign.main_party || party.flags & ALWAYS_VISIBLE != 0
        };
        let shown = campaign.parties.iter().zip(0i64..).filter(move |(party, number)| {
            let there = party.is_enabled() && party.attached_to.is_none() && party.inside.is_none();
            // A battle has one icon in place of both that fight, which is that of whoever has begun it. Towns stay.
            let fights = campaign.battles.iter().any(|battle| battle.defender == *number);
            let there = there && (party.is_static() || !fights);
            there && (is_always_seen(party, *number) || party.opacity > VISIBLE)
        });
        shown.map(move |(party, number)| {
            let battle = campaign.battles.iter().find(|battle| battle.attacker == number);
            let other = battle.and_then(|battle| campaign.party(battle.defender));
            let middle =
                other.map(|other| [0, 1, 2].map(|i| (party.place[i] + other.place[i]) / 2.0));
            let faction = usize::try_from(party.faction).ok();
            let color = faction.and_then(|at| campaign.factions.get(at)).map_or(0, |f| f.color);
            let (sin, cos) = party.facing.sin_cos();
            Seen {
                number,
                name: &party.name,
                remark: &party.remark,
                place: Position {
                    place: middle.unwrap_or(party.place),
                    axes: [[cos, sin, 0.0], [-sin, cos, 0.0], [0.0, 0.0, 1.0]],
                },
                icon: party.icon,
                color,
                banner: party.banner,
                extra_icon: party.extra_icon,
                particles: &party.particles,
                moves: !party.route.is_empty(),
                in_battle: middle.is_some(),
                is_static: party.is_static(),
                people: Party::size(&party.members),
                opacity: if is_always_seen(party, number) { 1.0 } else { party.opacity },
            }
        })
    }

    /// The battle that a party fights in, itself or attached to somebody.
    pub(crate) fn battle_of(&self, party: i64) -> Option<usize> {
        let campaign = &self.state.campaign;
        let host = campaign.party(party).and_then(|party| party.attached_to).unwrap_or(party);
        let is_it = |battle: &Battle| {
            [battle.attacker, battle.defender].iter().any(|side| *side == party || *side == host)
        };
        campaign.battles.iter().position(is_it)
    }

    /// Whom a party fights with, or -1.
    pub(crate) fn opponent(&self, party: i64) -> i64 {
        let Some(battle) = self.battle_of(party).map(|at| self.state.campaign.battles[at]) else {
            return -1;
        };
        let host = self.state.campaign.party(party).and_then(|party| party.attached_to);
        let attacks = battle.attacker == party || Some(battle.attacker) == host;
        if attacks { battle.defender } else { battle.attacker }
    }

    /// Whether somebody can go on this kind of ground, on foot or in a ship.
    pub(crate) fn goes(&self, ship: bool, terrain: i64) -> bool {
        match terrain {
            // Many modules keep ships from sailing below bridges.
            BRIDGE => !ship || self.sails_below_bridges(),
            DEEP_WATER => ship,
            _ if terrain % 8 == 0 => ship,
            _ if ship || terrain % 8 == 1 && terrain != MOUNTAIN_FOREST => false,
            _ => {
                let ground = usize::try_from(terrain).ok();
                ground.and_then(|at| self.rules.map.ground.get(at)).is_some_and(|pace| *pace > 0.0)
            }
        }
    }

    fn sails_below_bridges(&self) -> bool {
        let strict = self.data().settings.get("use_strict_pathfinding_for_ships");
        strict.and_then(|text| text.trim().parse::<f64>().ok()).is_some_and(|value| value != 0.0)
    }

    pub(crate) fn kind_at(&self, place: [f32; 3]) -> Kind {
        let ground = self.data().map.ground(flat(place)).map_or(1, |ground| ground.terrain);
        match (self.goes(false, ground), self.goes(true, ground)) {
            (true, _) => Kind::Land,
            (false, true) => Kind::Water,
            (false, false) => Kind::Neither,
        }
    }

    /// Whether there is a way from a party to a place, all on what it goes on.
    pub fn can_reach(&self, number: i64, to: [f32; 2]) -> bool {
        let Some(party) = self.state.campaign.party(number) else { return false };
        let ship = party.is_ship();
        let goes = |terrain| self.goes(ship, terrain);
        self.data().map.way(flat(party.place), to, &goes).is_some()
    }

    /// A party and all that are attached to it, or to those.
    pub(crate) fn with_guests(&self, number: i64) -> Vec<i64> {
        // A script can attach parties to each other, or one to itself. Each of them counts once.
        let (mut all, mut known) = (vec![number], HashSet::from([number]));
        let (mut from, mut depth) = (0, 0);
        while from < all.len() && depth < MOST_IN_A_ROW {
            let own: Vec<i64> = match &self.guests {
                Some(guests) => all[from..]
                    .iter()
                    .filter_map(|host| guests.get(host))
                    .flatten()
                    .copied()
                    .collect(),
                None => {
                    let hosts: HashSet<i64> = all[from..].iter().copied().collect();
                    let is_own = |party: &Party| {
                        party.active && party.attached_to.is_some_and(|host| hosts.contains(&host))
                    };
                    let parties = self.state.campaign.parties.iter().zip(0i64..);
                    parties.filter(|(party, _)| is_own(party)).map(|(_, number)| number).collect()
                }
            };
            from = all.len();
            all.extend(own.into_iter().filter(|number| known.insert(*number)));
            depth += 1;
        }
        all
    }

    /// The one that a party is attached to in the end, or itself.
    fn host_of(&self, number: i64) -> i64 {
        let mut host = number;
        for _ in 0..MOST_IN_A_ROW {
            let party = self.state.campaign.party(host);
            let Some(next) = party.and_then(|party| party.attached_to) else { break };
            host = next;
        }
        host
    }

    /// Whether the player's party is on its way somewhere, so that time passes.
    pub(crate) fn main_goes(&self) -> bool {
        let campaign = &self.state.campaign;
        let Some(party) = campaign.main() else { return false };
        let (does, object) = party.acts();
        let object = campaign.party(object).filter(|object| object.is_enabled());
        campaign.aim.is_some()
            || match does {
                does::TO_PARTY | does::ATTACK | does::TO_SHIP => object.is_some(),
                does::ESCORT => object.is_some_and(|object| {
                    object.attached_to.is_none() && object.acts().0 != does::IN_TOWN
                }),
                does::TO_PLACE => apart(flat(party.place), party.target) > THERE,
                _ => false,
            }
    }

    /// The player's party stops where it is.
    pub(crate) fn halt(&mut self) {
        self.state.campaign.aim = None;
        self.state.campaign.landing = None;
        if let Some(party) = self.state.campaign.main_mut() {
            party.order(does::HOLD, -1);
            party.route.clear();
        }
    }

    /// Lets every party do what it wants for some time.
    pub(crate) fn move_parties(&mut self, hours: f64) {
        self.see(hours);
        let campaign = &self.state.campaign;
        let sides = |battle: &Battle| [battle.attacker, battle.defender];
        self.fighting = campaign.battles.iter().flat_map(sides).collect();
        let mut guests = HashMap::<i64, Vec<i64>>::new();
        for (party, number) in campaign.parties.iter().zip(0i64..).filter(|(p, _)| p.active) {
            if let Some(host) = party.attached_to {
                guests.entry(host).or_default().push(number);
            }
        }
        self.guests = Some(guests);
        let mut ways = WAYS;
        for number in 0..self.state.campaign.parties.len() as i64 {
            self.move_party(number, hours, &mut ways);
        }
        self.guests = None;
        self.fight(self.state.campaign.hours);
    }

    /// What a party does, whom that is about, and where it goes for it. Nothing if it stays where it is.
    fn goal(&self, number: i64) -> Option<(i64, Option<i64>, [f32; 2])> {
        let campaign = &self.state.campaign;
        let party = campaign.party(number)?;
        let aim = campaign.aim.filter(|_| number == campaign.main_party);
        let (does, object) = match aim {
            Some(Aim::Place(place)) => return Some((does::TO_PLACE, None, place)),
            Some(Aim::Party(other)) => {
                let empty = |party: &Party| party.is_ship() && party.members.is_empty();
                let boards = !party.is_ship() && campaign.party(other).is_some_and(empty);
                (if boards { does::TO_SHIP } else { does::ATTACK }, other)
            }
            None => party.acts(),
        };
        match does {
            does::TO_PARTY | does::ATTACK | does::TO_SHIP => {
                let other = campaign.party(object).filter(|other| other.is_enabled())?;
                Some((does, Some(object), flat(other.place)))
            }
            does::TO_PLACE => Some((does, None, party.target)),
            _ => Some((does, None, party.heads_to?)),
        }
    }

    /// A party looks where it is to go for what it wants.
    fn plan(&mut self, number: i64) {
        let next = self.state.campaign.hours + PLANS + PLANS_VARIES * self.state.dice();
        let campaign = &self.state.campaign;
        let Some(party) = campaign.party(number) else { return };
        let (does, object) = party.acts();
        let (place, facing, pause) = (flat(party.place), party.facing, party.pause);
        let (heads_to, radius) = (party.heads_to, party.patrol_radius.max(1) as f32);
        let other = campaign.party(object).map(|other| flat(other.place));
        let speed = self.speed_on(party, self.terrain_at(place));
        let ahead = [-facing.sin(), facing.cos()];
        let turned = |[x, y]: [f32; 2], angle: f32| {
            let (sin, cos) = angle.sin_cos();
            [x * cos - y * sin, x * sin + y * cos]
        };
        let heads_to = match does {
            does::PATROL_PLACE | does::PATROL_PARTY => {
                let middle = if does == does::PATROL_PLACE { Some(party.target) } else { other };
                let goes_on = heads_to.filter(|to| apart(*to, place) >= PATROLS_ON);
                goes_on.or_else(|| {
                    let middle = middle?;
                    self.somewhere(number, |dice, aside| {
                        let angle = (dice[0] - 0.5) * aside * std::f32::consts::PI;
                        let way = turned(ahead, angle);
                        let far = speed * (1.0 + 2.0 * dice[1]);
                        let back = dice[2] / radius;
                        [0, 1].map(|i| place[i] + way[i] * far + (middle[i] - place[i]) * back)
                    })
                })
            }
            does::AVOID | does::DRIVEN => other.and_then(|other| {
                let far = apart(place, other).max(1e-3);
                let away = [0, 1].map(|i| 0.85 * ahead[i] - (other[i] - place[i]) / far);
                let long = away[0].hypot(away[1]).max(1e-3);
                let far = 2.0 * speed * (0.5 + 2.0 * pause);
                self.somewhere(number, |dice, aside| {
                    let way = turned(away.map(|way| way / long), (dice[0] - 0.5) * aside);
                    [0, 1].map(|i| place[i] + way[i] * far)
                })
            }),
            does::ESCORT => {
                let looks = self.state.dice() < LOOKS_AFTER;
                let beside = self.beside(number);
                let far = beside[0].hypot(beside[1]);
                let left = other.filter(|other| looks && apart(*other, place) > far);
                left.map(|other| [other[0] + beside[0], other[1] + beside[1]]).or(heads_to)
            }
            _ => None,
        };
        if let Some(party) = self.state.campaign.party_mut(number) {
            (party.heads_to, party.plans_at) = (heads_to, next);
        }
    }

    /// Where a party goes that goes along with another one, from that one. It is the same all its life.
    fn beside(&mut self, number: i64) -> [f32; 2] {
        let known = self.state.campaign.party(number).and_then(|party| party.beside);
        known.unwrap_or_else(|| {
            let beside = [(); 2].map(|()| self.state.dice() as f32 * 2.0 - 1.0);
            let party = self.state.campaign.party_mut(number);
            party.into_iter().for_each(|party| party.beside = Some(beside));
            beside
        })
    }

    /// A place where a party can go, out of some that are drawn by chance, each time farther aside.
    fn somewhere(
        &mut self,
        number: i64,
        draw: impl Fn([f32; 3], f32) -> [f32; 2],
    ) -> Option<[f32; 2]> {
        (0..TRIES).find_map(|tried| {
            let dice = [(); 3].map(|()| self.state.dice() as f32);
            let place = draw(dice, ASIDE + MORE_ASIDE * tried as f32);
            self.is_connected(number, place).then_some(place)
        })
    }

    fn is_connected(&mut self, number: i64, to: [f32; 2]) -> bool {
        let Some(party) = self.state.campaign.party(number) else { return false };
        let (from, ship) = (flat(party.place), party.is_ship());
        let goes: [[bool; 16]; 2] =
            [false, true].map(|ship| std::array::from_fn(|at| self.goes(ship, at as i64)));
        if self.regions.as_ref().is_none_or(|(known, _)| *known != goes) {
            let map = &self.data.map;
            let regions = goes.map(|goes| {
                map.regions(&|terrain| usize::try_from(terrain).is_ok_and(|at| at < 16 && goes[at]))
            });
            self.regions = Some((goes, regions));
        }
        let Some((_, regions)) = &self.regions else { return false };
        let region = |place| self.data.map.region(&regions[usize::from(ship)], place);
        // Whoever stands where nobody can go may leave for anywhere.
        region(to).is_some_and(|there| region(from).is_none_or(|here| here == there))
    }

    fn terrain_at(&self, place: [f32; 2]) -> i64 {
        self.data().map.ground(place).map_or(1, |ground| ground.terrain)
    }

    fn move_party(&mut self, number: i64, hours: f64, ways: &mut usize) {
        let campaign = &self.state.campaign;
        let is_main = number == campaign.main_party;
        let Some(party) = campaign.party(number).filter(|party| party.moves()) else { return };
        if is_main && campaign.rest.is_some() || self.fighting.contains(&number) {
            return;
        }
        let now = campaign.hours;
        if is_main {
            self.pace_party(number);
        } else if now >= party.thinks_at {
            self.think(number);
        }
        if self.state.campaign.party(number).is_some_and(|party| now >= party.plans_at) {
            self.plan(number);
        }
        let Some((does, object, goal)) = self.goal(number) else {
            let party = self.state.campaign.party_mut(number);
            return party.into_iter().for_each(|party| party.route.clear());
        };
        let of = |number: i64| self.state.campaign.party(number);
        let place = of(number).map_or(goal, |party| flat(party.place));
        let is_fixed = object.and_then(of).is_none_or(Party::is_static);
        let touches = |machine: &Self| {
            let at = |number| machine.state.campaign.party(number).map(|party| flat(party.place));
            object.and_then(at).zip(at(number)).is_some_and(|(a, b)| apart(a, b) < TOUCH)
        };
        if !touches(self) && !self.walk(number, goal, is_fixed, hours, ways) {
            return;
        }
        let place = of_place(self, number).unwrap_or(place);
        match object {
            Some(object) if touches(self) => self.reach(number, does, object),
            None if does == does::TO_PLACE && apart(place, goal) <= THERE => {
                if !is_main {
                    let party = self.state.campaign.party_mut(number);
                    return party.into_iter().for_each(|p| p.turn_to(Some((does::HOLD, -1))));
                }
                let land = self.state.campaign.landing;
                self.halt();
                if let Some(land) = land {
                    self.disembark(land);
                }
            }
            _ => {}
        }
    }

    /// Goes on towards a place. False if there is no way, or nobody has had time to look for one.
    fn walk(
        &mut self,
        number: i64,
        goal: [f32; 2],
        is_fixed: bool,
        hours: f64,
        ways: &mut usize,
    ) -> bool {
        let Some(party) = self.state.campaign.party(number) else { return false };
        let is_main = number == self.state.campaign.main_party;
        let (now, ship) = (self.state.campaign.hours, party.is_ship());
        let (mut place, mut facing) = (flat(party.place), party.facing);
        let (mut route, mut turns_at) = (party.route.clone(), party.turns_at);
        if apart(place, goal) <= THERE {
            let party = self.state.campaign.party_mut(number);
            party.into_iter().for_each(|party| party.route.clear());
            return true;
        }
        let data = self.data.clone();
        let map = &data.map;
        let goes = |terrain| self.goes(ship, terrain);
        let known = route.first().copied();
        if known.is_none_or(|end| map.triangle(end) != map.triangle(goal)) {
            if known.is_some() && !is_fixed && apart(place, goal) <= NEAR {
                route = vec![goal];
            } else {
                if *ways == 0 {
                    return false;
                }
                *ways -= 1;
                let Some(mut way) = map.way(place, goal, &goes) else {
                    // It is of no use to look for this one again and again.
                    if is_main {
                        self.halt();
                    } else if let Some(party) = self.state.campaign.party_mut(number) {
                        (party.heads_to, party.plans_at) = (None, 0.0);
                    }
                    return false;
                };
                // The next place stands last.
                way.reverse();
                (route, turns_at) = (way, 0.0);
            }
        }
        if let Some(end) = route.first_mut() {
            *end = goal;
        }
        if is_main || now >= turns_at {
            turns_at = now + TURNS;
            let (far, most) = if is_main { PLAYER_LOOKS_AHEAD } else { LOOKS_AHEAD };
            if let [.., next, turn] = route[..]
                && (apart(place, turn) <= THERE
                    || apart(place, next) <= far && map.is_clear(place, next, most, &goes))
            {
                route.pop();
            }
        }
        let speed = self.pace_now(number, place);
        let turn = route.last().copied().unwrap_or(goal);
        let far = apart(place, turn);
        let stop = if route.len() == 1 && !is_fixed { STOP } else { 0.0 };
        let step = (speed * hours as f32).min((far - stop).max(0.0));
        if far > 1e-6 && step > 0.0 {
            let way = [turn[0] - place[0], turn[1] - place[1]];
            let to = [0, 1].map(|i| place[i] + way[i] / far * step);
            // Whoever stands where nobody can go gets out of there.
            let stuck = !goes(self.terrain_at(place));
            if stuck || goes(self.terrain_at(to)) {
                place = to;
            } else {
                route.clear();
            }
            let left = (-way[0]).atan2(way[1]) - facing;
            let left = (left + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
                - std::f32::consts::PI;
            facing += left * (FACES * hours).min(1.0) as f32;
        }
        let stands = map.stand(place);
        if let Some(party) = self.state.campaign.party_mut(number) {
            (party.place, party.route, party.facing) = (stands, route, facing);
            (party.turns_at, party.inside) = (turns_at, None);
        }
        true
    }

    /// Units that a party goes in an hour, here and now.
    fn pace_now(&self, number: i64, place: [f32; 2]) -> f32 {
        let campaign = &self.state.campaign;
        let Some(party) = campaign.party(number) else { return 0.0 };
        let speed = self.speed_on(party, self.terrain_at(place));
        let (does, object) = party.acts();
        let other = campaign.party(object).filter(|other| {
            let goes_along = number == campaign.main_party && campaign.aim.is_none();
            goes_along && does == does::ESCORT && apart(flat(other.place), place) < ALONGSIDE
        });
        other.map_or(speed, |other| {
            speed.min(self.speed_on(other, self.terrain_at(flat(other.place))))
        })
    }

    /// A party is where another one is that it wanted to reach.
    fn reach(&mut self, number: i64, does: i64, object: i64) {
        let is_main = number == self.state.campaign.main_party;
        match does {
            does::TO_PARTY => {
                let party = self.state.campaign.party_mut(number);
                if party.is_some_and(|party| {
                    party.turn_to(Some((does::IN_TOWN, object)));
                    (party.inside, party.route) = (Some(object), vec![]);
                    party.flags & REMOVED_IN_TOWN != 0
                }) && !is_main
                {
                    self.remove_party(number);
                }
            }
            does::TO_SHIP => {
                self.remove_party(object);
                if let Some(party) = self.state.campaign.party_mut(number) {
                    party.flags |= SHIP;
                    party.turn_to(Some((does::HOLD, -1)));
                }
                if is_main {
                    self.halt();
                }
            }
            does::ATTACK => self.collide(number, self.host_of(object)),
            _ => {}
        }
    }

    /// One party has caught another one.
    fn collide(&mut self, attacker: i64, defender: i64) {
        let campaign = &self.state.campaign;
        let main = campaign.main_party;
        let battle = self.battle_of(defender).map(|at| campaign.battles[at]);
        if attacker == main {
            let other = campaign.party(defender);
            let is_after_him =
                other.is_some_and(|o| !o.is_static() && o.acts() == (does::ATTACK, main));
            let met = battle.map_or(defender, |battle| battle.defender);
            return self.meet(met, battle.is_none() && is_after_him);
        }
        if defender == main {
            if campaign.rest.is_none_or(|rest| rest.attackable) {
                self.stop_both(attacker, defender);
                self.meet(attacker, true);
            }
            return;
        }
        let Some(party) = campaign.party(attacker) else { return };
        match battle {
            Some(_) => {
                // Whoever comes later helps the other side, unless that is an enemy as well.
                let side = self.host_of(self.opponent(defender));
                let other = campaign.party(side).map_or(0, |other| other.faction);
                if campaign.party(side).is_some() && campaign.relation(party.faction, other) >= EVEN
                {
                    if let Some(party) = self.state.campaign.party_mut(attacker) {
                        (party.attached_to, party.helps) = (Some(side), true);
                    }
                    let guests = self.guests.as_mut();
                    guests.into_iter().for_each(|all| all.entry(side).or_default().push(attacker));
                }
            }
            None => {
                let next = campaign.hours + f64::from(self.rules.map.round_first);
                self.state.campaign.battles.push(Battle { attacker, defender, next });
                self.fighting.extend([attacker, defender]);
                for (one, other) in [(attacker, defender), (defender, attacker)] {
                    let party = self.state.campaign.party_mut(one).filter(|p| !p.is_static());
                    party.into_iter().for_each(|p| p.turn_to(Some((does::NEGOTIATE, other))));
                }
            }
        }
    }

    /// Two that have met chase each other no more.
    fn stop_both(&mut self, one: i64, other: i64) {
        for number in [one, other] {
            let party = self.state.campaign.party_mut(number).filter(|party| !party.is_static());
            party.into_iter().for_each(|party| party.turn_to(Some((does::HOLD, -1))));
        }
    }

    /// The player meets a party, and the script of the module says what comes of it.
    fn meet(&mut self, party: i64, attacks: bool) {
        self.halt();
        self.state.campaign.rest = None;
        self.stop_both(party, party);
        self.state.campaign.shown.encounter(party, attacks);
    }

    /// Lets one party meet another one, or the party that this one is attached to. Nobody, or a number that is none,
    /// stands for the player.
    pub(crate) fn bring_together(&mut self, who: i64, party: i64) {
        let (main, party) = (self.state.campaign.main_party, self.host_of(party));
        if who > 0 && who != main {
            self.collide(who, party);
        } else {
            self.state.campaign.shown.encounter(party, false);
        }
    }

    /// Whether the player is on his way to a party and all but there, or has just come to it.
    pub(crate) fn enters(&self, party: i64) -> bool {
        /// As far from its middle as the original counts, in the radius that every party has.
        const ENTERS: f32 = 2.3 * 0.15;
        let campaign = &self.state.campaign;
        if campaign.shown.met.party == party {
            return true;
        }
        let Some((own, other)) = campaign.main().zip(campaign.party(party)) else { return false };
        let goes = campaign.aim == Some(Aim::Party(party)) || own.acts() == (does::TO_PARTY, party);
        let [x, y, _] = [0, 1, 2].map(|n: usize| own.place[n] - other.place[n]);
        goes && x.hypot(y) <= ENTERS
    }

    /// Takes a party off the map, with everything that has to do with it.
    pub(crate) fn remove_party(&mut self, number: i64) {
        if self.state.campaign.party(number).is_none() {
            return;
        }
        self.look(self.state.campaign.parties.len());
        self.end_battle(number);
        let campaign = &mut self.state.campaign;
        for party in &mut campaign.parties {
            if party.attached_to == Some(number) {
                party.attached_to = None;
            }
        }
        if let Some(party) = campaign.party_mut(number) {
            *party = Party { active: false, ..Party::default() };
        }
    }
}

fn of_place(machine: &Machine, number: i64) -> Option<[f32; 2]> {
    machine.state.campaign.party(number).map(|party| flat(party.place))
}

/// Kinds of ground by `header_terrain_types.py`. The others are water, mountains and land by what is left of their
/// number once it is divided by eight.
const BRIDGE: i64 = 7;
const MOUNTAIN_FOREST: i64 = 9;
const DEEP_WATER: i64 = 15;
/// Hundredths of a relation that is no longer even.
const EVEN: i64 = -1;
