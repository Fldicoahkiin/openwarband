//! How parties move on the map, whom they see, chase and flee, and what happens where they meet.
//!
//! What each behaviour means is said in `header_parties.py`. How fast parties are and when they dare to attack is
//! written nowhere, so those numbers are parameters, and a guess where the page of parameters says so.

use crate::{
    campaign::{DISABLED, Party},
    machine::Machine,
    state::Position,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// `ai_bhvr_` in `header_parties.py`. Whoever has another one stays where it is.
pub(crate) mod behaviour {
    pub const TO_PARTY: i64 = 1;
    pub const PATROL_PLACE: i64 = 2;
    pub const PATROL_PARTY: i64 = 3;
    pub const ATTACK: i64 = 4;
    pub const AVOID: i64 = 5;
    pub const TO_PLACE: i64 = 6;
    pub const NEGOTIATE: i64 = 7;
    pub const TO_SHIP: i64 = 9;
    pub const ESCORT: i64 = 10;
    pub const DRIVEN: i64 = 11;
}

/// `pf_` in the same file.
const SHIP: i64 = 0x200;
const STATIC: i64 = 0x400;
const REMOVED_IN_TOWN: i64 = 0x2_0000;
const SPARES_CIVILIANS: i64 = 0x200_0000;
const CIVILIAN: i64 = 0x400_0000;

/// Units between parties that meet.
const TOUCH: f32 = 0.6;

/// How far somebody who follows stays behind.
const BEHIND: f32 = 1.5;

/// A goal that has moved so far needs another way.
const MOVED: f32 = 2.0;

/// Units between two looks for the shore.
const SHORE: f32 = 0.1;

/// Ways that are looked for at once. The other parties wait for the next look.
const WAYS: usize = 24;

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
    pub in_battle: bool,
    pub people: i64,
}

/// Where a party is on its way to.
enum Goal {
    Stay,
    /// A place, and the party that is there.
    To([f32; 2], Option<i64>),
    /// As far away from this place as it can.
    From([f32; 2]),
}

fn apart(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn flat(place: [f32; 3]) -> [f32; 2] {
    [place[0], place[1]]
}

impl Party {
    /// It goes about on the map by itself.
    fn moves(&self) -> bool {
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
            party.route.clear();
            party.inside = None;
        }
    }

    /// The last water before a place on land, and the first land behind it, on the straight way there. Nothing
    /// if a ship can go to the place itself.
    fn shore(&self, from: [f32; 2], to: [f32; 2]) -> Option<([f32; 2], [f32; 2])> {
        let sails = |place: [f32; 2]| {
            let ground = self.data().map.ground(place);
            ground.is_some_and(|ground| self.pace(true, ground.terrain) > 0.0)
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
        let shown = campaign.parties.iter().zip(0i64..).filter(|(party, number)| {
            let there = party.is_enabled() && party.attached_to.is_none() && party.inside.is_none();
            there && (*number == campaign.main_party || party.is_static() || party.seen)
        });
        shown.map(|(party, number)| {
            let faction = usize::try_from(party.faction).ok();
            let color = faction.and_then(|at| campaign.factions.get(at)).map_or(0, |f| f.color);
            let (sin, cos) = party.facing.sin_cos();
            Seen {
                number,
                name: &party.name,
                remark: &party.remark,
                place: Position {
                    place: party.place,
                    axes: [[cos, sin, 0.0], [-sin, cos, 0.0], [0.0, 0.0, 1.0]],
                },
                icon: party.icon,
                color,
                banner: party.banner,
                extra_icon: party.extra_icon,
                particles: &party.particles,
                moves: !party.route.is_empty(),
                in_battle: self.battle_of(number).is_some(),
                people: Party::size(&party.members),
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

    /// Ends the battle of a party.
    pub(crate) fn end_battle(&mut self, party: i64) {
        self.look(self.state.campaign.battles.len());
        if let Some(at) = self.battle_of(party) {
            self.state.campaign.battles.remove(at);
        }
    }

    /// How fast a party is on this ground, in units an hour. It is 0 where it cannot go.
    fn pace(&self, ship: bool, terrain: i64) -> f32 {
        let rules = &self.rules.map;
        let at = usize::try_from(terrain).unwrap_or(0).min(rules.ground.len() - 1);
        match (ship, terrain) {
            (true, 0 | 8) => 1.0,
            (true, _) | (false, 0 | 1 | 8) => 0.0,
            (false, _) => rules.ground[at],
        }
    }

    /// Units that a party goes in an hour on good ground.
    pub fn speed_of(&self, number: i64) -> f32 {
        let (campaign, rules) = (&self.state.campaign, &self.rules.map);
        let Some(party) = campaign.party(number) else { return 0.0 };
        let people = Party::size(&party.members) as f32;
        let rides = |troop: i64| campaign.troop(troop).is_some_and(|troop| troop.rides());
        let riders = party.members.iter().filter(|stack| rides(stack.troop));
        let share = riders.map(|stack| stack.count as f32).sum::<f32>() / people.max(1.0);
        let crowd = 1.0 + (people + Party::size(&party.prisoners) as f32) * rules.crowd;
        let night = if self.is_night() { rules.night } else { 1.0 };
        let skill = 1.0 + campaign.pathfinding.max(0) as f32 * rules.pathfinding;
        let skill = if number == campaign.main_party { skill } else { 1.0 };
        rules.speed * (1.0 + share * rules.riders) / crowd * night * skill
    }

    /// The hour of the day, from 0 up to below 24.
    pub fn hour_of_day(&self) -> f64 {
        (self.state.campaign.hours + f64::from(self.rules.map.begins)).rem_euclid(24.0)
    }

    pub fn is_night(&self) -> bool {
        let hour = self.hour_of_day();
        !(f64::from(self.rules.map.dawn)..f64::from(self.rules.map.dusk)).contains(&hour)
    }

    /// Lets every party do what it wants for some time.
    pub(crate) fn move_parties(&mut self, hours: f64) {
        let quarter = |hours: f64| (hours * 4.0).floor();
        let now = self.state.campaign.hours;
        if quarter(now) != quarter(now - hours) {
            self.look_around();
        }
        let sides = |battle: &Battle| [battle.attacker, battle.defender];
        self.fighting = self.state.campaign.battles.iter().flat_map(sides).collect();
        let mut ways = WAYS;
        for number in 0..self.state.campaign.parties.len() as i64 {
            self.move_party(number, hours, &mut ways);
            if self.leads_on() {
                // The player has met somebody, so time stands still.
                return;
            }
        }
        // Whoever belongs to somebody is where he is.
        for number in 0..self.state.campaign.parties.len() as i64 {
            let campaign = &self.state.campaign;
            let host = campaign.party(number).and_then(|party| party.attached_to.or(party.inside));
            let place = host.and_then(|host| campaign.party(host)).map(|host| host.place);
            if let (Some(place), Some(party)) = (place, self.state.campaign.party_mut(number)) {
                party.place = place;
            }
        }
        self.fight(now);
    }

    fn goal(&mut self, number: i64) -> Goal {
        let campaign = &self.state.campaign;
        let place_of =
            |party: i64| campaign.party(party).filter(|p| p.active).map(|p| flat(p.place));
        if number == campaign.main_party {
            return match campaign.aim {
                Some(Aim::Place(place)) => Goal::To(place, None),
                Some(Aim::Party(party)) => {
                    place_of(party).map_or(Goal::Stay, |place| Goal::To(place, Some(party)))
                }
                None => Goal::Stay,
            };
        }
        let Some(party) = campaign.party(number) else { return Goal::Stay };
        let (does, object) = party.acts();
        let near = place_of(object);
        match does {
            behaviour::TO_PARTY
            | behaviour::ATTACK
            | behaviour::NEGOTIATE
            | behaviour::TO_SHIP
            | behaviour::ESCORT => near.map_or(Goal::Stay, |place| Goal::To(place, Some(object))),
            behaviour::TO_PLACE => Goal::To(party.target, None),
            behaviour::AVOID => near.map_or(Goal::Stay, Goal::From),
            // Cattle go away from whoever comes too close.
            behaviour::DRIVEN => match near {
                Some(place) if apart(place, flat(party.place)) < BEHIND * 2.0 => Goal::From(place),
                _ => Goal::Stay,
            },
            behaviour::PATROL_PLACE | behaviour::PATROL_PARTY => {
                let middle =
                    if does == behaviour::PATROL_PARTY { near } else { Some(party.target) };
                let Some(middle) = middle else { return Goal::Stay };
                let radius = party.patrol_radius.max(1) as f32;
                let wanders = party.wanders_to.filter(|place| {
                    apart(*place, middle) <= radius * 1.5
                        && apart(*place, flat(party.place)) > TOUCH
                });
                if let Some(place) = wanders {
                    return Goal::To(place, None);
                }
                let place = self.place_for_party([middle[0], middle[1], 0.0], radius);
                if let Some(party) = self.state.campaign.party_mut(number) {
                    party.wanders_to = Some(flat(place));
                }
                Goal::To(flat(place), None)
            }
            _ => Goal::Stay,
        }
    }

    fn move_party(&mut self, number: i64, hours: f64, ways: &mut usize) {
        let campaign = &self.state.campaign;
        let Some(party) = campaign.party(number).filter(|party| party.moves()) else { return };
        if number == campaign.main_party && campaign.rest.is_some()
            || self.fighting.contains(&number)
        {
            return;
        }
        let (place, ship, inside) = (flat(party.place), party.is_ship(), party.inside);
        let (goal, with) = match self.goal(number) {
            Goal::Stay => return,
            Goal::To(goal, with) => (goal, with),
            Goal::From(danger) => {
                let far = apart(place, danger).max(0.1);
                let away = [0, 1].map(|i| place[i] + (place[i] - danger[i]) / far * 8.0);
                // Where there is no ground, any place near by is better than none.
                let away = self.place_for_party([away[0], away[1], 0.0], 4.0);
                (flat(away), None)
            }
        };
        if with.is_some() && inside == with {
            return;
        }
        let (does, _) = self.state.campaign.party(number).map_or((0, 0), Party::acts);
        let is_player = number == self.state.campaign.main_party;
        let reach = if !is_player && does == behaviour::ESCORT { BEHIND } else { TOUCH };
        if apart(place, goal) > reach {
            if !self.walk(number, goal, reach, ship, hours, ways) {
                return;
            }
            let place = self.state.campaign.party(number).map_or(place, |party| flat(party.place));
            if apart(place, goal) > reach + 1e-3 {
                return;
            }
        }
        self.arrive(number, with);
    }

    /// Goes on towards a place. False if there is no way, or nobody has had time to look for one.
    fn walk(
        &mut self,
        number: i64,
        goal: [f32; 2],
        reach: f32,
        ship: bool,
        hours: f64,
        ways: &mut usize,
    ) -> bool {
        let Some(party) = self.state.campaign.party(number) else { return false };
        let place = flat(party.place);
        let leads_there = party.route.first().is_some_and(|end| apart(*end, goal) <= MOVED);
        if !leads_there {
            if *ways == 0 {
                return false;
            }
            *ways -= 1;
            let way = self.data().map.way(place, goal, &|terrain| self.pace(ship, terrain));
            let Some(mut way) = way else {
                // It is of no use to look for this one again and again.
                if number == self.state.campaign.main_party {
                    self.state.campaign.aim = None;
                }
                return false;
            };
            // The next place stands last.
            way.reverse();
            if let Some(party) = self.state.campaign.party_mut(number) {
                (party.route, party.inside) = (way, None);
            }
        }
        let speed = self.speed_of(number);
        let map = self.data.clone();
        let Some(party) = self.state.campaign.party(number) else { return false };
        let (mut place, mut route, mut facing) = (place, party.route.clone(), party.facing);
        let mut left = hours as f32;
        while let Some(turn) = route.last().copied() {
            let far = apart(place, turn);
            let is_last = route.len() == 1;
            let stop = if is_last { (far - reach).max(0.0) } else { far };
            let ground = map.map.ground(place).map_or(0, |ground| ground.terrain);
            // Whoever stands where nobody can go gets out of there slowly.
            let pace = (speed * self.pace(ship, ground).max(0.2)).max(0.01);
            let step = (left * pace).min(stop);
            if far > 1e-6 {
                let way = [turn[0] - place[0], turn[1] - place[1]];
                facing = (-way[0]).atan2(way[1]);
                place = [0, 1].map(|i| place[i] + way[i] / far * step);
            }
            left -= step / pace;
            if step < stop {
                break;
            }
            route.pop();
            if left <= 0.0 {
                break;
            }
        }
        let stands = map.map.stand(place);
        if let Some(party) = self.state.campaign.party_mut(number) {
            (party.place, party.route, party.facing) = (stands, route, facing);
        }
        true
    }

    /// A party is where it wanted to be.
    fn arrive(&mut self, number: i64, with: Option<i64>) {
        if let Some(party) = self.state.campaign.party_mut(number) {
            party.route.clear();
        }
        if number == self.state.campaign.main_party {
            self.state.campaign.aim = None;
            if let Some(land) = self.state.campaign.landing.take() {
                self.disembark(land);
            }
            if let Some(party) = with {
                self.meet(party, false);
            }
            return;
        }
        let Some(object) = with else { return };
        let campaign = &self.state.campaign;
        let Some(party) = campaign.party(number) else { return };
        let (does, _) = party.acts();
        let is_town = campaign.party(object).is_some_and(Party::is_static);
        match does {
            behaviour::TO_PARTY | behaviour::TO_SHIP if is_town => {
                if party.flags & REMOVED_IN_TOWN != 0 {
                    self.remove_party(number);
                } else if let Some(party) = self.state.campaign.party_mut(number) {
                    party.inside = Some(object);
                }
            }
            behaviour::ATTACK if object == campaign.main_party => self.meet(number, true),
            behaviour::NEGOTIATE if object == campaign.main_party => self.meet(number, true),
            behaviour::ATTACK => self.clash(number, object),
            _ => {}
        }
    }

    /// The player meets a party, and the script of the module says what comes of it.
    fn meet(&mut self, party: i64, attacks: bool) {
        let may = self.state.campaign.rest.is_none_or(|rest| rest.attackable);
        if attacks && !may {
            return;
        }
        self.state.campaign.aim = None;
        self.state.campaign.rest = None;
        self.state.campaign.shown.encounter(party, attacks);
    }

    /// Two parties begin to fight, or one comes into a battle that goes on already.
    fn clash(&mut self, attacker: i64, defender: i64) {
        let is_there =
            |party: Option<&Party>| party.is_some_and(|p| p.is_enabled() && p.inside.is_none());
        if !is_there(self.state.campaign.party(defender)) {
            return;
        }
        if let Some(at) = self.battle_of(defender) {
            // Whoever comes later helps the other side.
            let battle = self.state.campaign.battles[at];
            let side = if battle.defender == defender { battle.attacker } else { battle.defender };
            if let Some(party) = self.state.campaign.party_mut(attacker) {
                party.attached_to = Some(side);
            }
            return;
        }
        let next = self.state.campaign.hours + f64::from(self.rules.map.round);
        self.state.campaign.battles.push(Battle { attacker, defender, next });
        self.fighting.extend([attacker, defender]);
    }

    /// Fights a round of each battle that is due.
    fn fight(&mut self, now: f64) {
        let due: Vec<_> = self
            .state
            .campaign
            .battles
            .iter()
            .filter(|battle| battle.next <= now)
            .copied()
            .collect();
        for Battle { attacker, defender, .. } in due {
            let ends = self.consult("game_event_simulate_battle", &[defender, attacker]);
            let fit = |machine: &Self, party: i64| machine.able_in(party) > 0;
            let goes_on = ends.unwrap_or(1) == 0 && fit(self, attacker) && fit(self, defender);
            let Some(at) = self.battle_of(attacker) else { continue };
            if goes_on {
                self.state.campaign.battles[at].next = now + f64::from(self.rules.map.round);
                continue;
            }
            self.state.campaign.battles.remove(at);
            for side in [attacker, defender] {
                // Whoever has nobody left is gone. Towns stay.
                let moves = self.state.campaign.party(side).is_some_and(Party::moves);
                if moves && side != self.state.campaign.main_party && !fit(self, side) {
                    self.count_loss(side, false);
                    self.remove_party(side);
                }
            }
            if let Some(script) = self.program().named("game_event_battle_end") {
                self.run(script, &[defender, attacker]);
            }
        }
    }

    /// How many of a party and of those attached to it can fight.
    pub(crate) fn able_in(&self, party: i64) -> i64 {
        let campaign = &self.state.campaign;
        let able = |party: &Party| {
            let stacks = party.members.iter();
            stacks
                .map(|stack| match campaign.troop(stack.troop) {
                    Some(troop) if troop.is_hero() => {
                        stack.count * i64::from(!troop.is_wounded(stack.troop, &self.rules))
                    }
                    _ => stack.count - stack.wounded,
                })
                .fold(0i64, i64::saturating_add)
        };
        let group = campaign.parties.iter().zip(0i64..);
        group
            .filter(|(p, at)| p.active && (*at == party || p.attached_to == Some(party)))
            .map(|(party, _)| able(party))
            .fold(0, i64::saturating_add)
    }

    /// What a party is worth in a fight, by the levels of those who can fight.
    fn strength(&self, party: &Party) -> f32 {
        let value = |level: f32| level * level + 10.0 * level + 60.0;
        let worth = party.members.iter().map(|stack| {
            let level = self.state.campaign.troop(stack.troop).map_or(1, |troop| troop.level);
            value(level as f32) * (stack.count - stack.wounded) as f32
        });
        worth.sum()
    }

    /// Everybody looks for enemies near by, and chases or flees them. The player learns whom he sees.
    fn look_around(&mut self) {
        self.see();
        let range = self.rules.map.sight;
        let campaign = &self.state.campaign;
        let square = |place: [f32; 3]| [0, 1].map(|i| (place[i] / range).floor() as i64);
        let mut near = BTreeMap::<[i64; 2], Vec<i64>>::new();
        let out = |party: &Party| party.moves() && party.inside.is_none();
        for (party, number) in campaign.parties.iter().zip(0i64..).filter(|(party, _)| out(party)) {
            near.entry(square(party.place)).or_default().push(number);
        }
        let strengths: Vec<_> = campaign.parties.iter().map(|party| self.strength(party)).collect();
        let mut turned = vec![];
        for (party, number) in campaign.parties.iter().zip(0i64..) {
            let is_player = number == campaign.main_party;
            if is_player || !out(party) || party.initiative <= 0 || self.fighting.contains(&number)
            {
                continue;
            }
            let [x, y] = square(party.place);
            let mut best: Option<(f32, (i64, i64))> = None;
            let around = (x - 1..=x + 1).flat_map(|x| (y - 1..=y + 1).map(move |y| [x, y]));
            for other in around.filter_map(|square| near.get(&square)).flatten().copied() {
                let Some(them) = campaign.party(other).filter(|_| other != number) else {
                    continue;
                };
                let far = apart(flat(party.place), flat(them.place));
                if far > range || campaign.relation(party.faction, them.faction) >= 0 {
                    continue;
                }
                let hidden = other == campaign.main_party
                    && campaign.rest.is_some_and(|rest| !rest.attackable);
                let ignores =
                    other == campaign.main_party && party.ignores_player_until > campaign.hours;
                if hidden || ignores {
                    continue;
                }
                let of = |number: i64| strengths[number as usize].max(1.0);
                let share = of(number) / of(other);
                let bold = party.courage.max(1) as f32 / 8.0;
                let spared = party.flags & SPARES_CIVILIANS != 0 && them.flags & CIVILIAN != 0;
                let does = if share * bold < 1.0 / self.rules.map.dares {
                    behaviour::AVOID
                } else if party.aggressiveness > 0
                    && !spared
                    && share * bold * party.aggressiveness as f32 / 8.0 > self.rules.map.dares
                {
                    behaviour::ATTACK
                } else {
                    continue;
                };
                // Danger comes before prey, and then the nearest counts.
                let rank = far + if does == behaviour::AVOID { 0.0 } else { range };
                if best.is_none_or(|(known, _)| rank < known) {
                    best = Some((rank, (does, other)));
                }
            }
            turned.push((number, best.map(|(_, turned)| turned)));
        }
        for (number, does) in turned {
            if let Some(party) = self.state.campaign.party_mut(number) {
                party.turned_to = does;
            }
        }
    }

    /// Tells the module whom the player has begun to see, and whom he has lost out of sight.
    fn see(&mut self) {
        if let Some(skill) = self.party_skill(self.state.campaign.main_party, SPOTTING) {
            self.state.campaign.spotting = skill;
        }
        if let Some(skill) = self.party_skill(self.state.campaign.main_party, PATHFINDING) {
            self.state.campaign.pathfinding = skill;
        }
        let campaign = &self.state.campaign;
        let range =
            self.rules.map.sight * (1.0 + campaign.spotting as f32 * self.rules.map.spotting);
        let Some(player) = campaign.main().map(|party| flat(party.place)) else { return };
        let changed: Vec<_> = (campaign.parties.iter().zip(0i64..))
            .filter(|(party, number)| party.active && *number != campaign.main_party)
            .filter_map(|(party, number)| {
                let is_near = party.is_enabled() && apart(player, flat(party.place)) <= range;
                (is_near != party.seen).then_some((number, is_near))
            })
            .collect();
        for (number, is_near) in changed {
            if let Some(party) = self.state.campaign.party_mut(number) {
                party.seen = is_near;
            }
            let script =
                if is_near { "game_event_detect_party" } else { "game_event_undetect_party" };
            if let Some(script) = self.program().named(script) {
                self.run(script, &[number]);
            }
        }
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

    /// Counts a party of its template that was beaten.
    pub(crate) fn count_loss(&mut self, party: i64, by_player: bool) {
        let campaign = &mut self.state.campaign;
        let Some(template) = campaign.party(party).map(|party| party.template) else { return };
        if (0..1 << 16).contains(&template) {
            let counts = campaign.template_counts.entry(template).or_default();
            counts[1] += 1;
            counts[2] += i64::from(by_player);
        }
    }
}

/// Skills that count on the map, by `skills.txt`.
const SPOTTING: i64 = 13;
const PATHFINDING: i64 = 14;
