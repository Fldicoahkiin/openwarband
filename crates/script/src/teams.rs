//! Operations on teams and on the mission itself: orders, clocks, places to come in, and who comes.

use crate::{
    Position,
    agents::whole,
    machine::{Does, Given, Machine, Next},
    triggers::Place,
};
use glam::Vec3;
use openwarband_mission::{
    AgentId, Arrival, Entry, Frame, Gear, Item, Kind, Mission, Orders, Origin, Side, Status, TEAMS,
};
use openwarband_words::say;

/// `ti_on_agent_spawn` in `header_triggers.py`.
const ON_AGENT_SPAWN: i64 = -25;

impl Machine {
    /// Lets something be done with the mission. Without one, that is written down.
    fn with_mission(&mut self, does: impl FnOnce(&mut Mission)) -> bool {
        match &mut self.mission {
            Some(mission) => does(mission),
            None => self.wrong(say!("there is no mission going on", "现在没有任务在进行")),
        }
        true
    }

    /// Writes a number of the mission, or 0 without one.
    fn of_mission(&mut self, given: Given, get: impl FnOnce(&Mission) -> i64) -> bool {
        let found = self.mission.as_deref().map(get);
        if found.is_none() {
            self.wrong(say!("there is no mission going on", "现在没有任务在进行"));
        }
        self.put(given, 0, found.unwrap_or(0));
        true
    }

    /// Lets somebody of a troop come where the last `set_spawn_position` was, and tells the triggers. The
    /// number of the agent goes into the first register.
    fn let_come(&mut self, who: Arrival, horse: Option<Item>) -> bool {
        let Some(mission) = &mut self.mission else { return true };
        let template = mission.template;
        let at = who.at;
        let arrived = mission.arrive(who).and_then(|id| {
            let Some(item) = horse else { return Ok((id, None)) };
            let ridden = mission.arrive(on_four_legs(mission, item, at))?;
            mission.agents.mount(id, Some(ridden));
            Ok((id, Some(ridden)))
        });
        let (id, horse) = match arrived {
            Ok(arrived) => arrived,
            Err(why) => return self.stop_for(why),
        };
        for id in [Some(id), horse].into_iter().flatten() {
            self.event(Place::Mission(template), ON_AGENT_SPAWN, &[id as i64]);
        }
        // Triggers use the register, too.
        if let Some(register) = self.state.registers.first_mut() {
            *register = id as i64;
        }
        true
    }

    fn spawn_troop(&mut self, number: i64) -> bool {
        let troops = &self.state.campaign.troops;
        let troop = usize::try_from(number).ok().and_then(|number| troops.get(number)).cloned();
        let Some(troop) = troop else {
            self.wrong(say!("there is no troop {number}", "没有编号是 {number} 的兵种"));
            return true;
        };
        let Some(rules) = self.mission.as_ref().map(|mission| mission.rules.clone()) else {
            return self.with_mission(|_| ());
        };
        let thing = |thing: &Option<crate::Thing>| {
            thing.and_then(|t| Some((u32::try_from(t.item).ok()?, t.modifier as i32)))
        };
        let things: Vec<_> = troop.things.iter().map(thing).collect();
        let state = &mut self.state;
        let mut gear = match troop.is_hero() {
            true => Gear::worn(&rules.items, &things),
            false => {
                let random = &mut |low, high| state.random_between(low, high);
                Gear::picked(&rules.items, &things, troop.flags, random)
            }
        };
        let dna = self.state.random_between(0, 1 << 31) as u32;
        let class = gear.class(&rules.items);
        let health = troop.most_health(&self.rules) as f32;
        let horse = gear.items[8].take();
        let at = self.mission.as_ref().map(|mission| mission.spawns_at).unwrap_or_default();
        let division = troop.class as i32;
        let team = if number == 0 { 0 } else { -1 };
        self.let_come(
            Arrival {
                kind: Kind::Human,
                origin: Origin { troop: number, party: -1, entry: -1, dna },
                able: troop.able(),
                at,
                health: health * 100i64.saturating_sub(troop.hurt).clamp(1, 100) as f32 / 100.0,
                side: Side { team, group: team, class, division, own_division: division },
                gear,
                scale: 1.0,
            },
            horse,
        )
    }
}

fn on_four_legs(mission: &Mission, item: Item, at: Frame) -> Arrival {
    let mut gear = Gear::default();
    gear.items[8] = Some(item);
    Arrival {
        kind: Kind::Horse,
        origin: Origin { troop: -1, party: -1, entry: -1, dna: 0 },
        able: Default::default(),
        at,
        health: item.most_hit_points(&mission.rules.items) as f32,
        side: Side { team: -1, group: -1, ..Side::default() },
        gear,
        scale: 1.0,
    }
}

/// Writes a number of the orders that a division of a team has.
fn order(m: &mut Machine, v: Given, get: fn(&Orders) -> i32) -> bool {
    let (team, division) = (m.get(v, 1), m.get(v, 2));
    m.of_mission(v, |mission| {
        let divisions = mission.team(team).map(|team| &team.divisions);
        let division = usize::try_from(division).ok();
        let orders = divisions.zip(division).and_then(|(all, division)| all.get(division));
        orders.map_or(0, |orders| get(orders).into())
    })
}

fn count(m: &mut Machine, v: Given, counts: fn(&Mission, AgentId) -> bool) -> bool {
    look_at_all(m);
    m.of_mission(v, |mission| {
        let agents = &mission.agents;
        let there = |id: &AgentId| {
            agents.is_alive(*id) && agents.kinds[*id] == Kind::Human && counts(mission, *id)
        };
        agents.iter().filter(there).count() as i64
    })
}

fn clock(m: &mut Machine, v: Given, which: usize, unit: f64) -> bool {
    m.of_mission(v, |mission| (mission.clock(which) * unit) as i64)
}

fn begin_clock(m: &mut Machine, which: usize) -> bool {
    m.with_mission(|mission| mission.clocks[which] = mission.time)
}

/// Counts everybody of the mission as looked at.
pub(crate) fn look_at_all(m: &mut Machine) {
    let all = m.mission.as_ref().map_or(0, |mission| mission.agents.len());
    m.look(all);
}

/// Everybody who is there, one after the other, and those near a place if there is one.
pub(crate) const EACH_AGENT: Next = |m, v, last| {
    let near = (v.count > 2).then(|| {
        let values = m.values(v);
        (Vec3::from(m.position(v, 1).place), values.real(2))
    });
    let agents = &m.mission.as_ref()?.agents;
    let from = last.and_then(|last| usize::try_from(last).ok());
    let is_near =
        |id: &AgentId| near.is_none_or(|(at, radius)| agents.frame(*id).at.distance(at) <= radius);
    let next =
        std::iter::successors(agents.after(from), |id| agents.after(Some(*id))).find(is_near);
    // All between them were looked at, whether they are near or not.
    let first = from.map_or(0, |from| from + 1);
    m.look(next.unwrap_or(agents.len()).saturating_sub(first));
    next.map(|id| id as i64)
};

pub(crate) const OPERATIONS: &[(&str, Does)] = &[
    ("teams_are_enemies", |m, v| {
        let (one, other) = (m.get(v, 0), usize::try_from(m.get(v, 1)));
        let relations = m.mission.as_ref().and_then(|mission| Some(mission.team(one)?.relations));
        let relation = relations.zip(other.ok()).and_then(|(all, other)| all.get(other).copied());
        relation.is_some_and(|relation| relation < 0)
    }),
    ("class_is_listening_order", |m, v| {
        let (team, division) = (m.get(v, 0), usize::try_from(m.get(v, 1)));
        let team = m.mission.as_ref().and_then(|mission| mission.team(team));
        let orders = team.zip(division.ok()).and_then(|(team, n)| team.divisions.get(n));
        orders.is_some_and(|orders| orders.listens)
    }),
    ("team_set_relation", |m, v| {
        let [one, other, value] = [0, 1, 2].map(|at| m.get(v, at));
        m.with_mission(|mission| mission.set_relation(one, other, value.signum() as i32))
    }),
    ("team_get_leader", |m, v| {
        let team = m.get(v, 1);
        let mission = m.mission.as_ref();
        let leader = mission.and_then(|mission| mission.team(team)?.leader);
        m.put(v, 0, leader.map_or(-1, |id| id as i64));
        true
    }),
    ("team_set_leader", |m, v| {
        let (team, leader) = (m.get(v, 0), m.get(v, 1));
        m.with_mission(|mission| {
            let leader = mission.agents.find(leader);
            if let Some(team) = mission.team_mut(team) {
                team.leader = leader;
            }
        })
    }),
    ("team_give_order", |m, v| {
        let [team, division, order] = [0, 1, 2].map(|at| m.get(v, at));
        look_at_all(m);
        m.with_mission(|mission| mission.order(team, division, order))
    }),
    ("team_get_movement_order", |m, v| order(m, v, |orders| orders.movement)),
    ("team_get_riding_order", |m, v| order(m, v, |orders| orders.riding)),
    ("team_get_weapon_usage_order", |m, v| order(m, v, |orders| orders.weapons)),
    ("team_get_hold_fire_order", |m, v| order(m, v, |orders| orders.hold_fire)),
    ("team_set_order_position", |m, v| {
        let (team, division, at) = (m.get(v, 0), m.get(v, 1), m.position(v, 2).into());
        m.with_mission(|mission| {
            mission.orders_mut(team, division).into_iter().flatten().for_each(|o| o.at = at);
        })
    }),
    ("team_get_order_position", |m, v| {
        let (team, division) = (m.get(v, 1), usize::try_from(m.get(v, 2)));
        let team = m.mission.as_ref().and_then(|mission| mission.team(team));
        let orders = team.zip(division.ok()).and_then(|(team, n)| team.divisions.get(n));
        match orders.map(|orders| orders.at) {
            Some(at) => m.put_position(v, 0, at.into()),
            None => true,
        }
    }),
    ("team_set_order_listener", |m, v| {
        let [team, division, more] =
            [0, 1, 2].map(|at| if at < v.count { m.get(v, at) } else { 0 });
        m.with_mission(|mission| {
            if more <= 0 || division < 0 {
                let all = mission.team_mut(team).into_iter().flat_map(|team| &mut team.divisions);
                all.for_each(|orders| orders.listens = false);
            }
            let wanted = mission.orders_mut(team, division);
            wanted.into_iter().flatten().for_each(|orders| orders.listens = true);
        })
    }),
    // Who is left.
    ("store_remaining_team_no", |m, v| {
        look_at_all(m);
        let left = m.mission.as_ref().map(|mission| {
            let agents = &mission.agents;
            let mut stands = [false; TEAMS];
            for id in agents.iter().filter(|id| agents.is_alive(*id)) {
                let team = usize::try_from(agents.sides[id].team).ok();
                if let Some(stands) = team.and_then(|team| stands.get_mut(team)) {
                    *stands = true;
                }
            }
            let mut teams = (0..TEAMS as i64).filter(|team| stands[*team as usize]);
            teams.next().filter(|_| teams.next().is_none()).unwrap_or(-1)
        });
        m.put(v, 0, left.unwrap_or(-1));
        true
    }),
    ("store_enemy_count", |m, v| count(m, v, |mission, id| !mission.is_ally(id))),
    ("store_friend_count", |m, v| {
        count(m, v, |mission, id| {
            let team = |id: AgentId| mission.agents.sides[id].team;
            mission.player.is_some_and(|player| team(player) == team(id))
        })
    }),
    ("store_ally_count", |m, v| count(m, v, |mission, id| mission.is_ally(id))),
    ("store_defender_count", |m, v| count(m, v, |mission, id| mission.defends(id))),
    ("store_attacker_count", |m, v| count(m, v, |mission, id| !mission.defends(id))),
    // The mission.
    ("store_mission_timer_a", |m, v| clock(m, v, 0, 1.0)),
    ("store_mission_timer_b", |m, v| clock(m, v, 1, 1.0)),
    ("store_mission_timer_c", |m, v| clock(m, v, 2, 1.0)),
    ("store_mission_timer_a_msec", |m, v| clock(m, v, 0, 1000.0)),
    ("store_mission_timer_b_msec", |m, v| clock(m, v, 1, 1000.0)),
    ("store_mission_timer_c_msec", |m, v| clock(m, v, 2, 1000.0)),
    ("reset_mission_timer_a", |m, _| begin_clock(m, 0)),
    ("reset_mission_timer_b", |m, _| begin_clock(m, 1)),
    ("reset_mission_timer_c", |m, _| begin_clock(m, 2)),
    ("finish_mission", |m, v| {
        let delay = if v.count > 0 { m.get(v, 0).max(0) } else { 0 };
        m.with_mission(|mission| mission.ends = Some(mission.time + delay as f64))
    }),
    ("get_battle_advantage", |m, v| m.of_mission(v, |mission| mission.advantage)),
    ("set_battle_advantage", |m, v| {
        let advantage = m.get(v, 0);
        m.with_mission(|mission| mission.advantage = advantage)
    }),
    ("get_scene_boundaries", |m, v| {
        let Some(bounds) = m.mission.as_ref().map(|mission| mission.bounds) else {
            return m.with_mission(|_| ());
        };
        for (at, corner) in bounds.into_iter().enumerate() {
            let place = Position { place: [corner.x, corner.y, 0.0], ..Position::default() };
            m.put_position(v, at, place);
        }
        true
    }),
    ("mission_enable_talk", |m, _| m.with_mission(|mission| mission.can_talk = true)),
    ("mission_disable_talk", |m, _| m.with_mission(|mission| mission.can_talk = false)),
    ("set_cheer_at_no_enemy", |m, v| {
        let cheers = m.get(v, 0) != 0;
        m.with_mission(|mission| mission.cheers = cheers)
    }),
    ("mission_set_duel_mode", |m, v| {
        let duels = m.get(v, 0) != 0;
        m.with_mission(|mission| mission.duels = duels)
    }),
    ("mission_get_time_speed", |m, v| {
        let unit = m.values(v).unit;
        m.of_mission(v, |mission| whole(mission.time_speed * unit))
    }),
    ("mission_set_time_speed", |m, v| {
        let speed = m.values(v).real(0);
        m.with_mission(|mission| {
            if speed > 0.0 {
                mission.time_speed = speed;
            }
        })
    }),
    // Where people come in.
    ("entry_point_get_position", |m, v| {
        let number = m.get(v, 1);
        let entry = m.mission.as_ref().and_then(|mission| mission.entry(number));
        match entry {
            Some(entry) => m.put_position(v, 0, entry.frame.into()),
            None => true,
        }
    }),
    ("entry_point_set_position", |m, v| {
        let (number, frame) = (m.get(v, 0), m.position(v, 1).into());
        let entry = Entry { frame, generated: false };
        if m.mission.as_mut().is_some_and(|mission| !mission.set_entry(number, entry)) {
            m.wrong(say!(
                "there can be no entry point {number}",
                "entry point 的编号不能是 {number}"
            ));
        }
        true
    }),
    ("entry_point_is_auto_generated", |m, v| {
        let number = m.get(v, 0);
        let entry = m.mission.as_ref().and_then(|mission| mission.entry(number));
        entry.is_none_or(|entry| entry.generated)
    }),
    ("set_spawn_position", |m, v| {
        let frame = m.position(v, 0).into();
        m.with_mission(|mission| mission.spawns_at = frame)
    }),
    ("spawn_agent", |m, v| {
        let troop = m.get(v, 0);
        m.spawn_troop(troop)
    }),
    ("spawn_horse", |m, v| {
        let modifier = if v.count > 1 { m.get(v, 1) as i32 } else { 0 };
        let Ok(kind) = u32::try_from(m.get(v, 0)) else { return true };
        let Some(mission) = &m.mission else { return m.with_mission(|_| ()) };
        let item = Item::new(&mission.rules.items, kind, modifier);
        let arrival = on_four_legs(mission, item, mission.spawns_at);
        m.let_come(arrival, None)
    }),
    ("main_hero_fallen", |m, _| {
        m.mission.as_ref().is_some_and(|mission| {
            let life = mission.player.map(|player| mission.agents.lives[player].status);
            life.is_some_and(|status| matches!(status, Status::Wounded | Status::Dead))
        })
    }),
    ("store_current_scene", |m, v| {
        let scene = m.mission.as_ref().map_or(-1, |mission| mission.scene);
        m.put(v, 0, scene);
        true
    }),
];
