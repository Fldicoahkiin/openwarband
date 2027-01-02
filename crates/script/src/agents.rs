//! Operations on agents. Without a mission, or for a number that nobody has, a condition does not hold, and the others
//! do nothing: what they would write stays as it was.

use crate::{
    Position,
    machine::{Does, Given, Machine},
    teams::look_at_all,
};
use glam::{Mat3, Vec3};
use openwarband_mission::{
    AgentId, Attack, Carried, Defence, Frame, Gear, ITEM_SLOTS, Item, ItemKind, ItemType, Kind,
    Mission, Start, Status, WEAPON_SLOTS, itp,
};
use openwarband_words::say;

/// The values of an operation as numbers. Those that the script left out are 0.
pub(crate) struct Values {
    numbers: [i64; 8],
    pub count: usize,
    /// What the script counts as 1.
    pub unit: f32,
}

impl Values {
    pub fn get(&self, at: usize) -> i64 {
        self.numbers.get(at).copied().unwrap_or(0)
    }

    /// One that may be left out.
    pub fn given(&self, at: usize) -> Option<i64> {
        (at < self.count).then(|| self.get(at))
    }

    pub fn is_on(&self, at: usize) -> bool {
        self.get(at) != 0
    }

    /// In parts of the unit of the script.
    pub fn real(&self, at: usize) -> f32 {
        self.get(at) as f32 / self.unit
    }
}

impl From<Position> for Frame {
    fn from(position: Position) -> Self {
        Self { at: position.place.into(), axes: Mat3::from_cols_array_2d(&position.axes) }
    }
}

impl From<Frame> for Position {
    fn from(frame: Frame) -> Self {
        Self { place: frame.at.to_array(), axes: frame.axes.to_cols_array_2d() }
    }
}

/// To the nearest whole number, as the engine does it with what it hands to scripts.
pub(crate) fn whole(number: f32) -> i64 {
    number.round() as i64
}

impl Machine {
    pub(crate) fn values(&self, given: Given) -> Values {
        let number = |at| if at < given.count { self.get(given, at) } else { 0 };
        Values {
            numbers: std::array::from_fn(number),
            count: given.count,
            unit: self.state.multiplier.max(1) as f32,
        }
    }

    /// The agent whom a value names. If there is none, that is written down.
    pub(crate) fn whom(&mut self, given: Given, at: usize) -> Option<AgentId> {
        let number = self.get(given, at);
        let found = self.mission.as_ref().map(|mission| mission.agents.find(number));
        match found {
            Some(Some(id)) => Some(id),
            Some(None) => {
                self.wrong(say!("there is no agent {number}", "没有编号是 {number} 的 agent"));
                None
            }
            None => {
                self.wrong(say!("there is no mission going on", "现在没有任务在进行"));
                None
            }
        }
    }
}

/// Whether something is so with the agent that comes first.
fn is(m: &mut Machine, v: Given, holds: fn(&Mission, AgentId, &Values) -> bool) -> bool {
    let (Some(id), values) = (m.whom(v, 0), m.values(v)) else { return false };
    m.mission.as_ref().is_some_and(|mission| holds(mission, id, &values))
}

/// Writes something about the agent in the second place. If there is no such thing, the variable stays as it is.
fn known(m: &mut Machine, v: Given, get: fn(&Mission, AgentId, &Values) -> Option<i64>) -> bool {
    let (id, values) = (m.whom(v, 1), m.values(v));
    let found = m.mission.as_ref().zip(id).and_then(|(mission, id)| get(mission, id, &values));
    found.into_iter().for_each(|found| m.put(v, 0, found));
    true
}

/// The same for what every agent has.
fn number(m: &mut Machine, v: Given, get: fn(&Mission, AgentId, &Values) -> i64) -> bool {
    let (id, values) = (m.whom(v, 1), m.values(v));
    if let Some((mission, id)) = m.mission.as_ref().zip(id) {
        let found = get(mission, id, &values);
        m.put(v, 0, found);
    }
    true
}

/// The same for somebody or something by its number, with -1 for nobody and nothing.
fn which(m: &mut Machine, v: Given, get: fn(&Mission, AgentId, &Values) -> Option<i64>) -> bool {
    let (id, values) = (m.whom(v, 1), m.values(v));
    if let Some((mission, id)) = m.mission.as_ref().zip(id) {
        let found = get(mission, id, &values);
        m.put(v, 0, found.unwrap_or(-1));
    }
    true
}

/// A place among the things of somebody, or nothing for one that nobody has.
fn place_of(value: i64) -> Option<usize> {
    usize::try_from(value).ok().filter(|place| *place < ITEM_SLOTS)
}

/// Writes a place that belongs to the agent in the second place.
fn place(m: &mut Machine, v: Given, get: fn(&Mission, AgentId) -> Option<Frame>) -> bool {
    let id = m.whom(v, 1);
    match m.mission.as_ref().zip(id).and_then(|(mission, id)| get(mission, id)) {
        Some(frame) => m.put_position(v, 0, frame.into()),
        None => true,
    }
}

/// Changes the agent that comes first.
fn change(m: &mut Machine, v: Given, does: fn(&mut Mission, AgentId, &Values)) -> bool {
    let (id, values) = (m.whom(v, 0), m.values(v));
    if let (Some(mission), Some(id)) = (&mut m.mission, id) {
        does(mission, id, &values);
    }
    true
}

/// The same for a change that knows more than the values.
fn with(m: &mut Machine, v: Given, does: impl FnOnce(&mut Mission, AgentId)) -> bool {
    let id = m.whom(v, 0);
    if let Some((mission, id)) = m.mission.as_mut().zip(id) {
        does(mission, id);
    }
    true
}

/// The same with a place that comes second.
fn change_at(m: &mut Machine, v: Given, does: fn(&mut Mission, AgentId, Frame, &Values)) -> bool {
    let (id, values, place) = (m.whom(v, 0), m.values(v), m.known_positions(v, [1]));
    if let (Some(mission), Some(id), Some([place])) = (&mut m.mission, id, place) {
        does(mission, id, place.into(), &values);
    }
    true
}

/// Writes something about the player's own agent. Without one it is -1.
fn of_player(m: &mut Machine, v: Given, get: fn(&Mission, AgentId, &Values) -> i64) -> bool {
    let values = m.values(v);
    let found = m.mission.as_ref().and_then(|mission| Some((mission, mission.player?)));
    m.put(v, 0, found.map_or(-1, |(mission, id)| get(mission, id, &values)));
    true
}

fn agent(id: Option<AgentId>) -> Option<i64> {
    id.map(|id| id as i64)
}

/// The kind that a script sees: that of the other way to use it, if it is used so.
fn seen(kinds: &[ItemKind], gear: &Gear, place: usize) -> Option<i64> {
    let item = (*gear.items.get(place)?)?;
    let turns = item.of(kinds)?.has(itp::NEXT_ITEM_AS_MELEE);
    let other = gear.other_way.get(place) == Some(&true) && turns;
    Some(i64::from(item.kind) + i64::from(other))
}

fn wielded(mission: &Mission, id: AgentId, values: &Values) -> Option<i64> {
    let gear = &mission.agents.gear[id];
    let place = (*gear.held.get(usize::try_from(values.get(2)).ok()?)?)?;
    seen(&mission.rules.items, gear, place.into())
}

/// What the weapon shoots.
fn shoots(what: ItemType) -> Option<ItemType> {
    match what {
        ItemType::Bow => Some(ItemType::Arrows),
        ItemType::Crossbow => Some(ItemType::Bolts),
        ItemType::Pistol | ItemType::Musket => Some(ItemType::Bullets),
        ItemType::Thrown => Some(ItemType::Thrown),
        _ => None,
    }
}

/// Shots for the weapon in his hand, or for all that he has.
fn shots(mission: &Mission, id: AgentId, values: &Values) -> i64 {
    let (kinds, gear) = (&mission.rules.items, &mission.agents.gear[id]);
    let what = |item: &Item| item.of(kinds).map_or(ItemType::None, |kind| kind.what);
    let held = gear.held[0].and_then(|place| gear.items[usize::from(place)]);
    let wanted = held.and_then(|held| shoots(what(&held)));
    let counts = |item: &&Item| match values.get(2) {
        0 => what(item).is_ammo(),
        _ if wanted == Some(ItemType::Thrown) => held.is_some_and(|held| held.kind == item.kind),
        _ => wanted == Some(what(item)),
    };
    gear.items.iter().flatten().filter(counts).map(|item| i64::from(item.ammo)).sum()
}

/// Shares the shots out among all pieces of a kind.
fn set_shots(mission: &mut Mission, id: AgentId, values: &Values) {
    let (kinds, wanted) = (&mission.rules.items, values.get(1));
    let mut left = values.get(2).clamp(0, i32::MAX.into()) as i32;
    let items = mission.agents.gear[id].items.iter_mut().flatten();
    for item in items.filter(|item| i64::from(item.kind) == wanted) {
        item.ammo = left.min(item.most_ammo(kinds));
        left -= item.ammo;
    }
}

/// Where a kind is worn, if it is no weapon.
fn worn_at(what: ItemType) -> Option<usize> {
    match what {
        ItemType::Head => Some(4),
        ItemType::Body => Some(5),
        ItemType::Foot => Some(6),
        ItemType::Hand => Some(7),
        _ => None,
    }
}

/// The answer is the place of the new item among his things.
fn equip(mission: &mut Mission, id: AgentId, values: &Values) -> Option<usize> {
    let kind = u32::try_from(values.get(1)).ok()?;
    let what = mission.rules.items.get(kind as usize)?.what;
    let gear = &mission.agents.gear[id];
    let wanted = values.given(2).filter(|place| (1..=WEAPON_SLOTS as i64).contains(place));
    let place = worn_at(what).or_else(|| {
        let empty = || (0..WEAPON_SLOTS).find(|place| gear.items[*place].is_none());
        wanted.map(|place| place as usize - 1).or_else(empty)
    });
    let place = place?;
    let item = Item::new(&mission.rules.items, kind, values.get(3) as i32);
    let gear = &mut mission.agents.gear[id];
    gear.items[place] = Some(item);
    if place < WEAPON_SLOTS {
        gear.other_way[place] = false;
        // What was in his hand is gone, and the new one is taken like any other.
        for hand in &mut gear.held {
            hand.take_if(|held| usize::from(*held) == place);
        }
        mission.wield(id, Some(place));
    }
    Some(place)
}

fn unequip(mission: &mut Mission, id: AgentId, values: &Values) {
    let gear = &mut mission.agents.gear[id];
    let wanted = values.given(2).filter(|place| (1..=WEAPON_SLOTS as i64).contains(place));
    let is_it = |place: &usize| {
        gear.items[*place].is_some_and(|item| i64::from(item.kind) == values.get(1))
            && wanted.is_none_or(|wanted| wanted == *place as i64 + 1)
    };
    let Some(place) = (0..ITEM_SLOTS).find(is_it) else { return };
    gear.give_up(place);
}

/// Takes one of his things into his hands. The kind may be that of the other way to use it.
fn wield(mission: &mut Mission, id: AgentId, values: &Values) {
    let wanted = values.get(1);
    if wanted < 0 {
        mission.wield(id, None);
        return;
    }
    let (kinds, gear) = (&mission.rules.items, &mission.agents.gear[id]);
    let way = |place: usize| {
        let item = gear.items[place]?;
        let turns = item.of(kinds)?.has(itp::NEXT_ITEM_AS_MELEE);
        match wanted - i64::from(item.kind) {
            0 => Some((place, false)),
            1 if turns => Some((place, true)),
            _ => None,
        }
    };
    if let Some((place, other)) = (0..WEAPON_SLOTS).find_map(way) {
        mission.agents.gear[id].other_way[place] = other;
        mission.wield(id, Some(place));
    }
}

fn kills(mission: &Mission, id: AgentId, wounds: bool) -> i64 {
    let life = &mission.agents.lives[id];
    i64::from(if wounds { life.wounds } else { life.kills })
}

/// Sends somebody to a place, with or without fighting on the way.
fn send(mission: &mut Mission, id: AgentId, frame: Frame, values: &Values, fights: bool) {
    let mind = &mut mission.agents.minds[id];
    (mind.goes, mind.fights) = (Some(frame), fights);
    mind.rethinks |= !values.is_on(3);
}

/// Percent of a factor.
macro_rules! factor {
    ($get:literal, $set:literal, $which:ident) => {
        [
            ($get, |m, v| {
                number(m, v, |mission, id, _| whole(mission.agents.factors[id].$which * 100.0))
            }),
            ($set, |m, v| {
                change(m, v, |mission, id, v| {
                    mission.agents.factors[id].$which = v.get(1).clamp(0, 1000) as f32 / 100.0;
                })
            }),
        ]
    };
}

pub(crate) const FACTORS: [[(&str, Does); 2]; 6] = [
    factor!("agent_get_damage_modifier", "agent_set_damage_modifier", damage),
    factor!("agent_get_ranged_damage_modifier", "agent_set_ranged_damage_modifier", ranged_damage),
    factor!("agent_get_accuracy_modifier", "agent_set_accuracy_modifier", accuracy),
    factor!("agent_get_speed_modifier", "agent_set_speed_modifier", speed),
    factor!("agent_get_reload_speed_modifier", "agent_set_reload_speed_modifier", reload),
    factor!("agent_get_use_speed_modifier", "agent_set_use_speed_modifier", use_speed),
];

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    // Conditions.
    ("agent_is_active", |m, v| {
        let number = m.get(v, 0);
        m.mission.as_ref().is_some_and(|mission| mission.agents.find(number).is_some())
    }),
    ("agent_is_alive", |m, v| is(m, v, |mission, id, _| mission.agents.is_alive(id))),
    ("agent_is_wounded", |m, v| {
        is(m, v, |mission, id, _| mission.agents.lives[id].status == Status::Wounded)
    }),
    ("agent_is_routed", |m, v| {
        is(m, v, |mission, id, _| mission.agents.lives[id].status == Status::Routed)
    }),
    ("agent_is_human", |m, v| is(m, v, |mission, id, _| mission.agents.kinds[id] == Kind::Human)),
    ("agent_is_ally", |m, v| is(m, v, |mission, id, _| mission.is_ally(id))),
    ("agent_is_non_player", |m, v| is(m, v, |mission, id, _| mission.player != Some(id))),
    ("agent_is_defender", |m, v| is(m, v, |mission, id, _| mission.defends(id))),
    ("agent_is_alarmed", |m, v| is(m, v, |mission, id, _| mission.agents.minds[id].alarmed)),
    ("agent_is_in_special_mode", |m, v| {
        is(m, v, |mission, id, _| mission.agents.minds[id].goes.is_some())
    }),
    ("agent_is_in_parried_animation", |m, v| {
        is(m, v, |mission, id, _| mission.agents.doing[id].attack == Attack::Parried)
    }),
    ("agent_has_item_equipped", |m, v| {
        is(m, v, |mission, id, v| {
            let mut items = mission.agents.gear[id].items.iter().flatten();
            items.any(|item| i64::from(item.kind) == v.get(1))
        })
    }),
    // Who somebody is.
    ("get_player_agent_no", |m, v| of_player(m, v, |_, id, _| id as i64)),
    ("get_player_agent_kill_count", |m, v| {
        of_player(m, v, |mission, id, v| kills(mission, id, v.is_on(1)))
    }),
    ("get_player_agent_own_troop_kill_count", |m, v| {
        of_player(m, v, |mission, id, v| {
            let life = &mission.agents.lives[id];
            i64::from(if v.is_on(1) { life.own_wounds } else { life.own_kills })
        })
    }),
    ("agent_get_horse", |m, v| {
        which(m, v, |mission, id, _| agent(mission.agents.riding[id].horse))
    }),
    ("agent_get_rider", |m, v| {
        which(m, v, |mission, id, _| agent(mission.agents.riding[id].rider))
    }),
    ("agent_set_horse", |m, v| {
        change(m, v, |mission, id, v| {
            let horse = mission.agents.find(v.get(1)).filter(|horse| *horse != id);
            mission.agents.mount(id, horse);
        })
    }),
    ("agent_get_party_id", |m, v| {
        which(m, v, |mission, id, _| Some(mission.agents.origins[id].party))
    }),
    ("agent_get_entry_no", |m, v| {
        which(m, v, |mission, id, _| Some(mission.agents.origins[id].entry))
    }),
    ("agent_get_troop_id", |m, v| {
        which(m, v, |mission, id, _| Some(mission.agents.origins[id].troop))
    }),
    ("agent_get_item_id", |m, v| {
        which(m, v, |mission, id, _| match mission.agents.kinds[id] {
            Kind::Horse => mission.agents.gear[id].items[8].map(|item| item.kind.into()),
            Kind::Human => None,
        })
    }),
    ("agent_get_item_modifier", |m, v| {
        which(m, v, |mission, id, _| match mission.agents.kinds[id] {
            Kind::Horse => mission.agents.gear[id].items[8].map(|item| item.modifier.into()),
            Kind::Human => None,
        })
    }),
    ("agent_get_dna", |m, v| {
        number(m, v, |mission, id, _| (mission.agents.origins[id].dna as i32).into())
    }),
    ("agent_get_scale", |m, v| number(m, v, |mission, id, v| whole(mission.size(id) * v.unit))),
    // Where somebody is.
    ("agent_get_position", |m, v| place(m, v, |mission, id| Some(mission.agents.frame(id)))),
    ("agent_get_look_position", |m, v| {
        place(m, v, |mission, id| {
            let body = mission.agents.bodies[id];
            let axes = Mat3::from_rotation_z(body.look.x) * Mat3::from_rotation_x(body.look.y);
            Some(Frame { at: mission.agents.frame(id).at, axes })
        })
    }),
    ("agent_get_speed", |m, v| {
        place(m, v, |mission, id| {
            let speed = mission.agents.bodies[mission.agents.carrier(id)].speed;
            Some(Frame { at: speed.with_z(0.0), ..Frame::default() })
        })
    }),
    ("agent_set_position", |m, v| {
        change_at(m, v, |mission, id, frame, _| mission.agents.put(id, frame))
    }),
    ("agent_set_no_dynamics", |m, v| {
        change(m, v, |mission, id, v| mission.agents.bodies[id].fixed = v.is_on(1))
    }),
    // How it is with him.
    ("store_agent_hit_points", |m, v| {
        number(m, v, |mission, id, v| {
            let life = &mission.agents.lives[id];
            whole(if v.is_on(2) { life.health } else { life.health / life.most.max(1.0) * 100.0 })
        })
    }),
    ("agent_set_hit_points", |m, v| {
        change(m, v, |mission, id, v| {
            let life = &mut mission.agents.lives[id];
            let value = v.get(1) as f32;
            let health = if v.is_on(2) { value } else { value / 100.0 * life.most };
            life.health = health.min(life.most).max(0.0);
        })
    }),
    ("agent_set_max_hit_points", |m, v| {
        change(m, v, |mission, id, v| {
            let life = &mut mission.agents.lives[id];
            let value = v.get(1) as f32;
            life.most = if v.is_on(2) { value } else { value / 100.0 * life.begun }.max(1.0);
            life.health = life.health.min(life.most);
        })
    }),
    ("agent_set_no_death_knock_down_only", |m, v| {
        change(m, v, |mission, id, v| mission.agents.lives[id].cannot_die = v.is_on(1))
    }),
    ("agent_get_kill_count", |m, v| number(m, v, |mission, id, v| kills(mission, id, v.is_on(2)))),
    ("agent_get_time_elapsed_since_removed", |m, v| {
        number(m, v, |mission, id, _| {
            let until = mission.agents.lives[id].until;
            until.map_or(0, |until| (mission.time - until) as i64)
        })
    }),
    ("agent_fade_out", |m, v| {
        change(m, v, |mission, id, _| {
            if mission.agents.is_alive(id) {
                mission.agents.mount(id, None);
                mission.agents.there[id] = false;
                mission.player.take_if(|player| *player == id);
            }
        })
    }),
    ("agent_set_horse_speed_factor", |m, v| {
        change(m, v, |mission, id, v| {
            mission.agents.factors[id].horse_speed = v.get(1).clamp(0, 1000) as f32 / 100.0;
        })
    }),
    ("agent_set_speed_limit", |m, v| {
        change(m, v, |mission, id, v| {
            mission.agents.minds[id].speed_limit = Some(v.get(1) as f32).filter(|v| *v >= 0.0);
        })
    }),
    // What he has.
    ("agent_get_wielded_item", |m, v| which(m, v, wielded)),
    ("agent_get_wielded_item_slot_no", |m, v| {
        known(m, v, |mission, id, v| {
            let hand = usize::try_from(v.get(2)).ok()?;
            Some(mission.agents.gear[id].held.get(hand)?.map_or(-1, i64::from))
        })
    }),
    ("agent_get_item_slot", |m, v| {
        which(m, v, |mission, id, v| {
            let place = usize::try_from(v.get(2)).ok().filter(|place| *place < 8)?;
            seen(&mission.rules.items, &mission.agents.gear[id], place)
        })
    }),
    ("agent_get_item_slot_modifier", |m, v| {
        known(m, v, |mission, id, v| {
            let place = place_of(v.get(2))?;
            Some(mission.agents.gear[id].items[place].map_or(0, |item| item.modifier.into()))
        })
    }),
    // It is new again after that, with all of its shots and points.
    ("agent_set_item_slot_modifier", |m, v| {
        let modifier = m.get(v, 2);
        if !(0..=MOST_MODIFIER).contains(&modifier) {
            m.wrong(say!("there is no modifier {modifier}", "没有 {modifier} 号修饰"));
            return true;
        }
        change(m, v, |mission, id, v| {
            let (rules, value) = (mission.rules.clone(), v.get(2) as i32);
            if let Some(item) = slot_mut(mission, id, v.get(1)) {
                item.modifier = value;
                item.refill(&rules.items);
            }
        })
    }),
    ("agent_get_item_slot_flags", |m, v| {
        known(m, v, |mission, id, v| {
            let item = mission.agents.gear[id].items[place_of(v.get(2))?];
            Some(item.map_or(0, |item| state(mission, &item)))
        })
    }),
    ("agent_get_ammo", |m, v| number(m, v, shots)),
    ("agent_get_ammo_for_slot", |m, v| known(m, v, shots_at)),
    ("agent_get_item_cur_ammo", |m, v| known(m, v, shots_at)),
    ("agent_set_item_slot_ammo", |m, v| {
        change(m, v, |mission, id, v| {
            let most = slot(mission, id, v.get(1)).map(|item| item.most_ammo(&mission.rules.items));
            if let (Some(most), Some(item)) = (most, slot_mut(mission, id, v.get(1))) {
                item.ammo = v.get(2).min(most.into()).max(0) as i32;
            }
        })
    }),
    ("agent_get_item_slot_hit_points", |m, v| {
        known(m, v, |mission, id, v| {
            let item = mission.agents.gear[id].items[place_of(v.get(2))?];
            Some(item.map_or(0, |item| state(mission, &item) & 0xffff))
        })
    }),
    ("agent_set_item_slot_hit_points", |m, v| {
        change(m, v, |mission, id, v| {
            let rules = mission.rules.clone();
            let Some(item) = slot_mut(mission, id, v.get(1)) else { return };
            // What has shots keeps those there that are gone.
            let shots = item.most_ammo(&rules.items);
            let most = if shots > 0 { shots } else { item.most_hit_points(&rules.items) };
            let value = v.get(2).clamp(0, most.into()) as i32;
            match shots > 0 {
                true => item.ammo = most - value,
                false => item.hit_points = value,
            }
        })
    }),
    ("agent_set_ammo", |m, v| change(m, v, set_shots)),
    ("agent_refill_ammo", |m, v| {
        change(m, v, |mission, id, _| {
            let kinds = &mission.rules.items;
            for item in mission.agents.gear[id].items.iter_mut().flatten() {
                if item.of(kinds).is_some_and(|kind| !kind.has(itp::REMOVE_ON_USE)) {
                    item.ammo = item.most_ammo(kinds);
                }
            }
        })
    }),
    ("agent_refill_wielded_shield_hit_points", |m, v| {
        change(m, v, |mission, id, _| {
            let kinds = &mission.rules.items;
            let gear = &mut mission.agents.gear[id];
            let place = gear.held[1].map(usize::from);
            if let Some(shield) = place.and_then(|place| gear.items[place].as_mut()) {
                shield.hit_points = shield.most_hit_points(kinds);
            }
        })
    }),
    ("agent_set_invulnerable_shield", |m, v| {
        change(m, v, |mission, id, v| {
            // Older scripts leave the value out.
            mission.agents.gear[id].shield_holds = v.given(1).unwrap_or(1) != 0;
        })
    }),
    ("agent_set_wielded_item", |m, v| change(m, v, wield)),
    ("agent_equip_item", |m, v| {
        let (id, values) = (m.whom(v, 0), m.values(v));
        if let (Some(mission), Some(id)) = (&mut m.mission, id)
            && let Some(place) = equip(mission, id, &values)
        {
            m.tell_item(id, place);
        }
        true
    }),
    ("agent_unequip_item", |m, v| change(m, v, unequip)),
    // What he does.
    ("agent_get_animation", |m, v| {
        which(m, v, |mission, id, v| {
            let channel = mission.agents.doing[id].channels.get(usize::try_from(v.get(2)).ok()?)?;
            channel.action().map(i64::from)
        })
    }),
    ("agent_get_animation_progress", |m, v| {
        known(m, v, |mission, id, v| {
            let channels = &mission.agents.doing[id].channels;
            let channel = channels.get(usize::try_from(v.get(2)).ok()?)?;
            Some((channel.progress * 100.0) as i64)
        })
    }),
    ("agent_set_animation", |m, v| {
        change(m, v, |mission, id, v| {
            let (action, channel) = (u16::try_from(v.get(1)), usize::try_from(v.get(2)));
            let choice = mission.agents.origins[id].dna;
            let start = Start { choice, forced: true, ..Start::default() };
            let channels = &mut mission.agents.doing[id].channels;
            if let (Ok(action), Some(channel)) =
                (action, channel.ok().and_then(|n| channels.get_mut(n)))
            {
                channel.start(&mission.rules.actions, action, &start);
            }
        })
    }),
    ("agent_set_animation_progress", |m, v| {
        change(m, v, |mission, id, v| {
            let channels = &mut mission.agents.doing[id].channels;
            if let Some(channel) = usize::try_from(v.get(2)).ok().and_then(|n| channels.get_mut(n))
            {
                channel.jump(v.real(1).fract());
            }
        })
    }),
    ("agent_cancel_current_animation", |m, v| {
        change(m, v, |mission, id, v| {
            let channels = &mut mission.agents.doing[id].channels;
            if let Some(channel) = usize::try_from(v.get(1)).ok().and_then(|n| channels.get_mut(n))
            {
                channel.stop();
            }
        })
    }),
    ("agent_set_stand_animation", |m, v| {
        let action = m.action(v, 1);
        with(m, v, |mission, id| {
            action.into_iter().for_each(|action| mission.agents.doing[id].stands = action);
        })
    }),
    ("agent_set_walk_forward_animation", |m, v| {
        let action = m.action(v, 1);
        with(m, v, |mission, id| {
            action.into_iter().for_each(|action| mission.agents.doing[id].walks = action);
        })
    }),
    ("agent_get_attack_action", |m, v| {
        number(m, v, |mission, id, _| mission.agents.doing[id].attack as i64)
    }),
    ("agent_get_defend_action", |m, v| {
        // 2, from the moment at which he begins to hold something up.
        number(m, v, |mission, id, _| match mission.agents.doing[id].defence {
            Defence::None => 0,
            _ => 2,
        })
    }),
    ("agent_get_action_dir", |m, v| {
        which(m, v, |mission, id, _| Some(mission.agents.doing[id].direction.into()))
    }),
    ("agent_get_crouch_mode", |m, v| {
        number(m, v, |mission, id, _| mission.agents.doing[id].crouches.into())
    }),
    ("agent_set_crouch_mode", |m, v| {
        change(m, v, |mission, id, v| mission.agents.doing[id].crouches = v.is_on(1))
    }),
    // What he wants.
    ("agent_set_is_alarmed", |m, v| {
        change(m, v, |mission, id, v| {
            let mind = &mut mission.agents.minds[id];
            (mind.alarmed, mind.rethinks) = (v.is_on(1), true);
        })
    }),
    ("agent_set_scripted_destination", |m, v| {
        m.lower(v, 1, 2) && change_at(m, v, |mission, id, at, v| send(mission, id, at, v, true))
    }),
    ("agent_set_scripted_destination_no_attack", |m, v| {
        m.lower(v, 1, 2) && change_at(m, v, |mission, id, at, v| send(mission, id, at, v, false))
    }),
    ("agent_get_scripted_destination", |m, v| {
        place(m, v, |mission, id| mission.agents.minds[id].goes)
    }),
    ("agent_clear_scripted_mode", |m, v| {
        change(m, v, |mission, id, _| {
            let mind = &mut mission.agents.minds[id];
            (mind.goes, mind.fights, mind.rethinks) = (None, true, true);
        })
    }),
    ("agent_force_rethink", |m, v| {
        change(m, v, |mission, id, _| mission.agents.minds[id].rethinks = true)
    }),
    ("agent_start_running_away", |m, v| {
        let to = (v.count > 1 && m.get(v, 1) > 0).then(|| Vec3::from(m.position(v, 1).place));
        let id = m.whom(v, 0);
        if let (Some(mission), Some(id)) = (&mut m.mission, id) {
            let mind = &mut mission.agents.minds[id];
            (mind.flees, mind.flees_to, mind.rethinks) = (true, to, true);
        }
        true
    }),
    ("agent_stop_running_away", |m, v| {
        change(m, v, |mission, id, _| {
            let mind = &mut mission.agents.minds[id];
            (mind.flees, mind.flees_to, mind.rethinks) = (false, None, true);
        })
    }),
    ("agent_ai_set_always_attack_in_melee", |m, v| {
        change(m, v, |mission, id, v| mission.agents.minds[id].always_attacks = v.is_on(1))
    }),
    ("agent_ai_set_aggressiveness", |m, v| {
        change(m, v, |mission, id, v| mission.agents.minds[id].aggressiveness = v.get(1) as i32)
    }),
    ("agent_ai_set_can_crouch", |m, v| {
        change(m, v, |mission, id, v| mission.agents.minds[id].can_crouch = v.is_on(1))
    }),
    ("agent_ai_set_interact_with_player", |m, v| {
        change(m, v, |mission, id, v| mission.agents.minds[id].with_player = v.is_on(1))
    }),
    ("agent_set_kick_allowed", |m, v| {
        change(m, v, |mission, id, v| mission.agents.minds[id].can_kick = v.is_on(1))
    }),
    ("agent_get_simple_behavior", |m, v| {
        number(m, v, |mission, id, _| mission.agents.minds[id].behavior.into())
    }),
    ("agent_get_combat_state", |m, v| {
        number(m, v, |mission, id, _| match mission.player == Some(id) {
            true => 0,
            false if !mission.agents.is_alive(id) => 0,
            false => mission.agents.minds[id].combat_state.into(),
        })
    }),
    ("agent_ai_get_behavior_target", |m, v| {
        which(m, v, |mission, id, _| agent(mission.agents.minds[id].behavior_target))
    }),
    ("agent_ai_get_move_target", |m, v| {
        which(m, v, |mission, id, _| agent(mission.agents.minds[id].move_target))
    }),
    ("agent_ai_get_look_target", |m, v| {
        which(m, v, |mission, id, _| agent(mission.agents.minds[id].look_target))
    }),
    ("agent_get_number_of_enemies_following", |m, v| {
        look_at_all(m);
        number(m, v, |mission, id, _| {
            let agents = &mission.agents;
            let follows = |other: &AgentId| {
                agents.is_alive(*other) && agents.minds[*other].behavior_target == Some(id)
            };
            agents.iter().filter(follows).count() as i64
        })
    }),
    ("agent_set_look_target_agent", |m, v| {
        change(m, v, |mission, id, v| {
            let to = mission.agents.find(v.get(1));
            let mind = &mut mission.agents.minds[id];
            (mind.looks_at, mind.looks_to) = (to, None);
        })
    }),
    ("agent_set_look_target_position", |m, v| {
        change_at(m, v, |mission, id, at, _| {
            let mind = &mut mission.agents.minds[id];
            (mind.looks_at, mind.looks_to) = (None, Some(at.at));
        })
    }),
    // To whom he belongs.
    ("agent_get_team", |m, v| {
        which(m, v, |mission, id, _| Some(mission.agents.sides[id].team.into()))
    }),
    ("agent_set_team", |m, v| change(m, v, |mission, id, v| mission.set_team(id, v.get(1) as i32))),
    ("agent_get_group", |m, v| {
        which(m, v, |mission, id, _| Some(mission.agents.sides[id].group.into()))
    }),
    ("agent_set_group", |m, v| {
        change(m, v, |mission, id, v| mission.agents.sides[id].group = v.get(1) as i32)
    }),
    ("agent_get_class", |m, v| {
        which(m, v, |mission, id, _| Some(mission.agents.sides[id].class.into()))
    }),
    ("agent_get_division", |m, v| {
        which(m, v, |mission, id, _| Some(mission.agents.sides[id].division.into()))
    }),
    ("agent_set_division", |m, v| {
        change(m, v, |mission, id, v| mission.agents.sides[id].division = v.get(1) as i32)
    }),
    ("agent_add_relation_with_agent", |m, v| {
        let (Some(one), Some(other)) = (m.whom(v, 0), m.whom(v, 1)) else { return true };
        let value = m.get(v, 2).signum() as i32;
        match m.mission.as_mut().map(|mission| mission.relate(one, other, value)) {
            Some(Err(why)) => m.stop_for(why),
            _ => true,
        }
    }),
    ("agent_clear_relations_with_agents", |m, v| {
        let id = m.whom(v, 0);
        let gone = m.mission.as_mut().zip(id).map_or(0, |(mission, id)| mission.unrelate(id));
        m.look(gone);
        true
    }),
    // What he carries of the scene.
    ("agent_get_attached_scene_prop", |m, v| {
        known(m, v, |mission, id, v| {
            let carried = mission.agents.carries(id);
            let carried = carried.get(usize::try_from(v.get(2)).ok()?)?;
            Some(carried.map_or(-1, |carried| carried.prop))
        })
    }),
    ("agent_set_attached_scene_prop", |m, v| {
        let prop = m.get(v, 1);
        if prop >= 0 && m.prop(v, 1).is_none() {
            return true;
        }
        change(m, v, |mission, id, v| {
            let bones = mission.rules.body(mission.agents.kinds[id]);
            let bones = bones.map_or(0, |figure| figure.skeleton.bones());
            let place = usize::try_from(v.get(2)).ok();
            let all = mission.agents.carried.entry(id).or_default();
            let Some(place) = place.and_then(|at| all.get_mut(at)) else {
                return;
            };
            let bone = usize::try_from(v.get(3)).ok().filter(|bone| *bone < bones).unwrap_or(0);
            let (prop, turns) = (v.get(1), v.is_on(4));
            *place = (prop >= 0).then_some(Carried { prop, offset: Vec3::ZERO, bone, turns });
        })
    }),
    ("agent_set_attached_scene_prop_x", |m, v| carry(m, v, 0)),
    ("agent_set_attached_scene_prop_y", |m, v| carry(m, v, 1)),
    ("agent_set_attached_scene_prop_z", |m, v| carry(m, v, 2)),
];

fn slot(mission: &Mission, id: AgentId, place: i64) -> Option<Item> {
    let items = &mission.agents.gear[id].items;
    usize::try_from(place).ok().and_then(|place| *items.get(place)?)
}

fn slot_mut(mission: &mut Mission, id: AgentId, place: i64) -> Option<&mut Item> {
    let items = &mut mission.agents.gear[id].items;
    usize::try_from(place).ok().and_then(|place| items.get_mut(place)?.as_mut())
}

/// Moves what he carries, in centimetres.
fn carry(m: &mut Machine, v: Given, axis: usize) -> bool {
    let values = m.values(v);
    with(m, v, |mission, id| {
        let place = usize::try_from(values.get(2)).ok();
        let all = mission.agents.carried.get_mut(&id);
        let carried = all.zip(place).and_then(|(all, at)| all.get_mut(at)?.as_mut());
        carried.into_iter().for_each(|own| own.offset[axis] = values.get(1) as f32 / 100.0);
    })
}

/// `imod_large_bag` in `header_items.py`, the last one of them.
const MOST_MODIFIER: i64 = 42;

/// What the original keeps about a piece in one number: what a shield can still take, or how many shots are gone, and
/// its modifier in the upper byte.
fn state(mission: &Mission, item: &Item) -> i64 {
    let shots = item.most_ammo(&mission.rules.items);
    let low = match shots > 0 {
        true => i64::from((shots - item.ammo).clamp(0, 0xff)),
        false => i64::from(item.hit_points.clamp(0, 0xffff)),
    };
    low | i64::from(item.modifier & 0xff) << 24
}

/// Shots that the piece in a place has left.
fn shots_at(mission: &Mission, id: AgentId, values: &Values) -> Option<i64> {
    let item = mission.agents.gear[id].items[place_of(values.get(2))?];
    Some(item.map_or(0, |item| item.ammo.into()))
}

impl Machine {
    /// The animation that a value names, or none at all for one below 0. The answer is nothing for one that is not
    /// there, which is written down.
    pub(crate) fn action(&mut self, given: Given, at: usize) -> Option<Option<u16>> {
        let number = self.get(given, at);
        if number < 0 {
            return Some(None);
        }
        let action = u16::try_from(number).ok();
        let actions = self.mission.as_ref().map(|mission| &mission.rules.actions);
        let action = action.filter(|n| actions.is_none_or(|own| own.get(*n).is_some()));
        if action.is_none() {
            self.wrong(say!("there is no animation {number}", "没有 {number} 号动作"));
        }
        action.map(Some)
    }

    /// Brings the place in a register to the ground below it, if the value behind `wants` says so.
    fn lower(&mut self, given: Given, at: usize, wants: usize) -> bool {
        if self.get(given, wants) != 0 {
            self.lower_to_ground(given, at);
        }
        true
    }
}
