//! What a copy of the game does that plays on a server somewhere else. It is told who comes, who is struck and who
//! goes. That goes into its state, and its triggers hear of it as if it had happened here.

use crate::{
    battle::{ON_AGENT_KILLED_OR_WOUNDED, ON_AGENT_SPAWN},
    machine::Machine,
    online::{MISSION_ENDS, Newcomer, Player, Role, Seat},
    state::Kind as Kinds,
    triggers::Place,
};
use openwarband_mission::{
    Able, AgentId, Arrival, Blow, Frame, Gear, Kind, Life, Origin, Side, Status,
};
use openwarband_words::Words;

/// Somebody who is in the mission of the server.
#[derive(Clone, Debug, PartialEq)]
pub struct Received {
    /// His number, which is the same everywhere.
    pub id: AgentId,
    pub who: Arrival,
    pub life: Life,
    /// The horse that he rides, and the player who leads him.
    pub horse: Option<AgentId>,
    pub player: Option<i64>,
}

/// A blow that has had its effect.
#[derive(Clone, Debug, PartialEq)]
pub struct Struck {
    pub blow: Blow,
    pub damage: f32,
    /// What it has left him, and whether he fell.
    pub health: f32,
    pub falls: bool,
}

/// Blows that wait until somebody passes them on. If nobody does, later ones are not kept.
const MOST_STRUCK: usize = 4096;

impl Machine {
    /// Plays on a server from now on, as this player.
    pub fn visit(&mut self, me: i64) {
        self.online = self.online.lasting();
        (self.online.role, self.online.me) = (Role::Guest, Some(me));
    }

    /// Says who has this number on the server, or that nobody does.
    pub fn set_player(&mut self, number: i64, who: Option<Newcomer>) {
        let Some(count) = self.online.put(number, who.map(|who| Player::new(who, 0))) else {
            return;
        };
        self.state.slots_mut(Kinds::Player).begin(number as usize, count);
    }

    /// Goes on to the mission that the server plays now. Whoever shows scenes finds it with
    /// [`Self::take_mission`].
    pub fn go_to_mission(&mut self, mission: i64, scene: i64) {
        if let Some(mission) = &self.mission {
            let place = Place::Mission(mission.template);
            self.event(place, MISSION_ENDS, &[]);
        }
        self.mission = None;
        self.online.players().for_each(|player| player.agent = None);
        let campaign = &mut self.state.campaign;
        (campaign.next.mission, campaign.next.scene) = (mission, scene);
        campaign.shown.ask_mission();
    }

    /// Lets those come whom the server has let come, in the order of their numbers.
    pub fn receive_agents(&mut self, all: Vec<Received>) -> Result<(), Words> {
        let Some(mission) = &mut self.mission else { return Ok(()) };
        let mut new = vec![];
        for one in all {
            // Those between have gone before this copy came.
            while mission.agents.len() < one.id {
                let gone = mission.arrive(nobody())?;
                mission.agents.there[gone] = false;
            }
            if mission.agents.len() > one.id {
                continue;
            }
            let id = mission.arrive(one.who)?;
            mission.agents.lives[id] = one.life;
            // What he wants is told, and not thought of here.
            mission.agents.minds[id].steered = true;
            new.push((id, one.horse, one.player));
        }
        let is_horse = |mission: &openwarband_mission::Mission, id: AgentId| {
            mission.agents.find(id as i64).is_some() && mission.agents.kinds[id] == Kind::Horse
        };
        for (id, horse, _) in &new {
            if let Some(horse) = horse.filter(|horse| is_horse(mission, *horse)) {
                mission.agents.mount(*id, Some(horse));
            }
        }
        let (place, count) = (Place::Mission(mission.template), mission.agents.len());
        for (id, _, player) in &new {
            self.state.slots_mut(Kinds::Agent).begin(*id, count);
            if let Some(player) = player {
                self.lead(*player, *id as i64);
            }
        }
        for (id, ..) in new {
            let agents = self.mission.as_ref().map(|mission| &mission.agents);
            let Some(agents) = agents.filter(|agents| agents.is_alive(id)) else { continue };
            for item in 0..agents.gear[id].items.len() {
                self.tell_item(id, item);
            }
            self.event(place, ON_AGENT_SPAWN, &[id as i64]);
        }
        Ok(())
    }

    /// Lets a blow have the effect that it has had on the server.
    pub fn receive_blow(&mut self, struck: &Struck) {
        let Struck { blow, damage, health, falls } = struck;
        let Some(mission) = &mut self.mission else { return };
        let there = |id: AgentId| mission.agents.there.get(id) == Some(&true);
        if !there(blow.to) || !there(blow.by) {
            return;
        }
        let place = Place::Mission(mission.template);
        let life = &mut mission.agents.lives[blow.to];
        if life.status == Status::Alive {
            // Whatever he has here, it is enough or not enough as it was there.
            life.health = if *falls { damage.min(1.0) } else { health + damage };
            life.cannot_die &= !falls;
        }
        self.strike(place, blow, *damage);
        if let Some(mission) = &mut self.mission
            && !falls
            && let Some(life) = mission.agents.lives.get_mut(blow.to)
        {
            life.health = *health;
        }
    }

    /// Somebody has fallen or fled without a blow.
    pub fn receive_end(&mut self, id: AgentId, status: Status) {
        let Some(mission) = &mut self.mission else { return };
        let is_there = mission.agents.there.get(id) == Some(&true);
        if !is_there || !mission.agents.is_alive(id) || status == Status::Alive {
            return;
        }
        let place = Place::Mission(mission.template);
        let time = mission.time;
        let life = &mut mission.agents.lives[id];
        (life.status, life.until) = (status, Some(time));
        mission.agents.mount(id, None);
        if let Some(rider) = mission.agents.riding[id].rider {
            mission.agents.mount(rider, None);
        }
        if status != Status::Routed {
            let wounded = i64::from(status == Status::Wounded);
            self.event(place, ON_AGENT_KILLED_OR_WOUNDED, &[id as i64, -1, wounded]);
        }
    }

    /// Somebody is not in the mission any more.
    pub fn take_away(&mut self, id: AgentId) {
        let Some(mission) = &mut self.mission else { return };
        if mission.agents.there.get(id) != Some(&true) {
            return;
        }
        mission.agents.mount(id, None);
        if let Some(rider) = mission.agents.riding[id].rider {
            mission.agents.mount(rider, None);
        }
        mission.agents.there[id] = false;
        if mission.player == Some(id) {
            mission.player = None;
        }
        self.online.players().filter(|p| p.agent == Some(id as i64)).for_each(|p| p.agent = None);
    }

    /// The blows that have had their effect since the last time, on a server.
    pub fn take_struck(&mut self) -> Vec<Struck> {
        std::mem::take(&mut self.struck)
    }

    /// Notes a blow for the guests.
    pub(crate) fn note_struck(&mut self, blow: &Blow, damage: f32, falls: bool) {
        if !self.online.is_server() || self.struck.len() >= MOST_STRUCK {
            return;
        }
        let life = self.mission.as_ref().and_then(|mission| mission.agents.lives.get(blow.to));
        let health = life.map_or(0.0, |life| life.health);
        self.struck.push(Struck { blow: *blow, damage, health, falls });
    }

    /// Gives somebody a seat. His machine still loads the scene, and the module hears of him with
    /// [`Self::tell_joined`].
    pub fn seat(&mut self, who: Newcomer) -> Option<Seat> {
        let (seat, count) = self.online.seat(who, self.state.milliseconds)?;
        self.state.slots_mut(Kinds::Player).begin(seat.number as usize, count);
        Some(seat)
    }
}

/// Somebody who was there and has gone.
fn nobody() -> Arrival {
    Arrival {
        kind: Kind::Human,
        origin: Origin { troop: -1, party: -1, entry: -1, dna: 0 },
        able: Able::default(),
        at: Frame::default(),
        health: 0.0,
        side: Side { team: -1, group: -1, ..Side::default() },
        gear: Gear::default(),
        scale: 1.0,
    }
}
