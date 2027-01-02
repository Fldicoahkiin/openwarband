//! Jumps and kicks. The movements and how long they take come from `actions.txt`.

use crate::{
    Actions, Attack, Blow, Defence, Hurts, Mission, Start, Way,
    agents::{AgentId, Kind},
    damage,
    fight::How,
    melee,
    shoot::GRAVITY,
    step::{Ground, Squares, Touch, Walk, those},
};
use glam::{Quat, Vec3};

/// Metres a second from which on somebody lands hard.
const HARD: f32 = 7.0;
/// The bone that a kick meets.
const CHEST: usize = 8;
/// The part of a kick in which the foot meets somebody, from its beginning to its end.
const MEETS: [f32; 2] = [0.5, 0.7];
/// Metres around whoever kicks in which it is looked for somebody.
const NEAR: f32 = 1.6;

/// What the legs do for it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Leaps {
    jump: Option<u16>,
    floats: Option<u16>,
    lands: [Option<u16>; 2],
    prepares: Option<u16>,
    kick: Option<u16>,
}

impl Leaps {
    pub fn new(actions: &Actions) -> Self {
        Self {
            jump: actions.find("jump"),
            floats: actions.find("jump_loop"),
            lands: ["jump_end", "jump_end_hard"].map(|name| actions.find(name)),
            prepares: actions.find("prepare_kick_0"),
            kick: actions.find("kick_right_leg"),
        }
    }

    /// Whether this is the movement of the foot that kicks.
    pub(crate) fn is_kick(&self, action: Option<u16>) -> bool {
        action.is_some() && action == self.kick
    }

    fn has(&self, action: Option<u16>) -> bool {
        let [soft, hard] = self.lands;
        action.is_some()
            && [self.jump, self.floats, soft, hard, self.prepares, self.kick].contains(&action)
    }

    fn kicks(&self, action: Option<u16>) -> bool {
        action.is_some() && [self.prepares, self.kick].contains(&action)
    }
}

/// How somebody goes on who is in the air.
pub(crate) struct Falls {
    /// Metres a second upwards, before and after.
    lifts: f32,
    falls: f32,
    to: Vec3,
    /// What he lands on.
    floor: Option<Touch>,
}

impl Mission {
    /// Whether somebody stands still because he kicks.
    pub(crate) fn is_kicking(&self, id: AgentId) -> bool {
        self.rules.leaps.kicks(self.agents.doing[id].channels[0].action())
    }

    /// Lets somebody jump or kick who wants to and stands on his feet.
    pub(crate) fn leap(&mut self, id: AgentId) {
        let control = self.agents.controls[id];
        let doing = &self.agents.doing[id];
        let is_free = self.agents.kinds[id] == Kind::Human
            && self.agents.riding[id].horse.is_none()
            && self.agents.bodies[id].lifts.is_none()
            && !self.rules.leaps.has(doing.channels[0].action());
        // It is done once. Whoever still wants it says so again.
        self.agents.controls[id].kicks = false;
        if !is_free || !(control.jumps || control.kicks) || self.time < doing.leaps_again {
            return;
        }
        let leaps = self.rules.leaps;
        let start = self.leap_start(id);
        let actions = &self.rules.actions;
        let doing = &mut self.agents.doing[id];
        let legs = &mut doing.channels[0];
        if control.jumps {
            if leaps.jump.is_some_and(|jump| legs.start(actions, jump, &start)) {
                self.agents.bodies[id].lifts = Some(self.walking.jumps);
                doing.leaps_again = self.time + f64::from(self.walking.jumps_again);
            }
        } else if doing.attack == Attack::None {
            let begins = leaps.prepares.or(leaps.kick);
            if begins.is_some_and(|kick| legs.start(actions, kick, &start)) {
                doing.has_kicked = false;
                doing.leaps_again = self.time + f64::from(self.fighting.kick_again);
            }
        }
    }

    fn leap_start(&self, id: AgentId) -> Start {
        Start { choice: self.agents.origins[id].dna, blend: self.walking.blend, ..Start::default() }
    }

    /// Where these get in this time, all of whom are in the air.
    pub(crate) fn falls(&self, who: &[AgentId], ground: &dyn Ground, seconds: f32) -> Vec<Falls> {
        let radius = self.walking.radius;
        let walk = |id: &AgentId| {
            let body = &self.agents.bodies[*id];
            let over = Quat::from_rotation_z(body.yaw) * body.speed.with_z(0.0);
            Walk { foot: body.at, radius, way: over * (seconds * self.agents.pace(*id)) }
        };
        let beside = ground.walk_all(&who.iter().map(walk).collect::<Vec<_>>());
        let falls = who.iter().zip(beside).map(|(id, beside)| {
            let (at, lifts) = (self.agents.bodies[*id].at, self.agents.bodies[*id].lifts);
            let (lifts, seconds) = (lifts.unwrap_or(0.0), seconds * self.agents.pace(*id));
            let falls = lifts - GRAVITY * seconds;
            let to = beside.with_z(at.z + (lifts + falls) / 2.0 * seconds);
            Falls { lifts, falls, to, floor: None }
        });
        let mut falls: Vec<Falls> = falls.collect();
        // From his knees, so that he lands on what he has jumped upon.
        let line = |own: &Falls| [own.to + Vec3::Z * 0.4, own.to - Vec3::Z * 0.02];
        let lines: Vec<[Vec3; 2]> = falls.iter().filter(|own| own.lifts <= 0.0).map(line).collect();
        let floors = ground.touch_all(&lines);
        for (own, floor) in falls.iter_mut().filter(|own| own.lifts <= 0.0).zip(floors) {
            own.floor = floor.filter(|floor| floor.normal.z > 0.3);
        }
        falls
    }

    /// Lets somebody who is in the air fly on, as fast as he was over the ground, until he lands.
    pub(crate) fn float(&mut self, id: AgentId, own: Falls) {
        let Falls { lifts, falls, to, floor } = own;
        let look = self.agents.controls[id].look;
        let alive = self.agents.is_alive(id);
        let body = &mut self.agents.bodies[id];
        body.look = if alive { look } else { body.look };
        body.speed.z = lifts;
        let Some(floor) = floor else {
            (body.at, body.lifts) = (to, Some(falls));
            // Whoever falls out of the world does not fall for ever.
            if to.z < -1000.0 {
                body.lifts = None;
            }
            let start = self.leap_start(id);
            let legs = &mut self.agents.doing[id].channels[0];
            if let Some(floats) =
                self.rules.leaps.floats.filter(|_| alive && legs.action().is_none())
            {
                legs.start(&self.rules.actions, floats, &start);
            }
            return;
        };
        (body.at, body.lifts, body.speed.z) = (to.with_z(floor.at.z), None, 0.0);
        let lands = self.rules.leaps.lands[usize::from(-lifts > HARD)];
        let start = self.leap_start(id);
        if let Some(lands) = lands.filter(|_| alive) {
            self.agents.doing[id].channels[0].start(&self.rules.actions, lands, &start);
        }
    }

    /// Finds whom the feet of those meet who kick. Each kick meets one person.
    pub(crate) fn find_kicks(&mut self, ground: &dyn Ground) {
        let Some(kick) = self.rules.leaps.kick else { return };
        let is_there = |by: AgentId| {
            let doing = &self.agents.doing[by];
            self.agents.there[by]
                && doing.channels[0].action() == Some(kick)
                && (MEETS[0]..=MEETS[1]).contains(&doing.channels[0].progress)
                && !doing.has_kicked
        };
        let mut kicks = self.who_does(|does| does.kicks);
        kicks.retain(|by| is_there(*by));
        if kicks.is_empty() {
            return;
        }
        let stands = |id: AgentId| {
            self.agents.kinds[id] == Kind::Human
                && self.agents.riding[id].horse.is_none()
                && self.agents.bodies[id].lifts.is_none()
        };
        let people = those(&self.lists.alive, stands);
        let squares = Squares::new(&people, NEAR, |id| self.agents.at(id));
        for by in kicks {
            let frame = self.agents.frame(by);
            let below = ground.touches(frame.at + Vec3::Z * 0.5, frame.at - Vec3::Z * 0.5);
            let steep = below.map_or(1.0, |floor| floor.normal.z);
            let hidden = std::cell::OnceCell::new();
            let is_hidden = || {
                let [from, to] = melee::BEFORE_KICK.map(|place| frame.at + frame.axes * place);
                *hidden.get_or_init(|| ground.touches(from, to).is_some())
            };
            let meets = |to: &AgentId| {
                let at = self.seen(by, *to).at;
                let feet = frame.axes.transpose() * (at - frame.at);
                let range = self.fighting.kick_range;
                *to != by
                    && self.relation(by, *to) < 0
                    && melee::kick_meets(feet, steep, false, range)
                    && (!is_hidden() || melee::kick_meets(feet, steep, true, range))
            };
            let Some(to) = squares.near(frame.at).filter(meets).min() else { continue };
            self.agents.doing[by].has_kicked = true;
            let (strength, factor) =
                (self.agents.able[by].strength, self.agents.factors[by].damage);
            let (raw, hurts) = (damage::kick(&self.fighting, strength, factor), Hurts::Blunt);
            // It counts against the armor of the body.
            let damage = self.hurts(to, CHEST, (raw, hurts), None);
            self.blows.push(Blow {
                by,
                to,
                weapon: None,
                missile: None,
                horse: None,
                way: Way::Thrust,
                hurts,
                raw,
                damage,
                at: self.seen(by, to).at + Vec3::Z,
                from: self.from(by, to),
                along: -self.from(by, to),
                bone: CHEST,
                blocked: false,
                beyond: damage,
                met: Defence::None,
                pierces: false,
                how: How { kick: true, ..How::default() },
            });
        }
    }
}
