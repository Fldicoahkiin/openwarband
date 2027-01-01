//! Jumps and kicks. The movements and how long they take come from `actions.txt`.

use crate::{
    Actions, Attack, Blow, Defence, Hurts, Mission, Start, Way,
    agents::{AgentId, Kind},
    shape,
    shoot::GRAVITY,
    soaked,
    step::{Ground, Squares},
};
use glam::{Quat, Vec3, Vec3Swizzles};

/// Metres a second from which on somebody lands hard.
const HARD: f32 = 7.0;
/// The part of a kick in which the foot meets somebody, from its beginning to its end.
const MEETS: [f32; 2] = [0.05, 0.6];
/// Metres from the middle of somebody to the end of his leg, and a little more.
const LEG: f32 = 1.6;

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

    fn has(&self, action: Option<u16>) -> bool {
        let [soft, hard] = self.lands;
        action.is_some()
            && [self.jump, self.floats, soft, hard, self.prepares, self.kick].contains(&action)
    }

    fn kicks(&self, action: Option<u16>) -> bool {
        action.is_some() && [self.prepares, self.kick].contains(&action)
    }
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

    /// Lets somebody who is in the air fly on, as fast as he was over the ground, until he lands.
    pub(crate) fn float(&mut self, id: AgentId, ground: &dyn Ground, seconds: f32) {
        let Some(lifts) = self.agents.bodies[id].lifts else { return };
        let look = self.agents.controls[id].look;
        let (radius, alive) = (self.walking.radius, self.agents.is_alive(id));
        let body = &mut self.agents.bodies[id];
        body.look = if alive { look } else { body.look };
        let over = Quat::from_rotation_z(body.yaw) * body.speed.with_z(0.0) * seconds;
        let beside = ground.walk(body.at, radius, over).xy();
        let falls = lifts - GRAVITY * seconds;
        let to = beside.extend(body.at.z + (lifts + falls) / 2.0 * seconds);
        // From his knees, so that he lands on what he has jumped upon.
        let floor = (lifts <= 0.0)
            .then(|| ground.touches(to + Vec3::Z * 0.4, to - Vec3::Z * 0.02))
            .flatten()
            .filter(|floor| floor.normal.z > 0.3);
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
        let start = Start { forced: true, ..self.leap_start(id) };
        if let Some(lands) = lands.filter(|_| alive) {
            self.agents.doing[id].channels[0].start(&self.rules.actions, lands, &start);
        }
    }

    /// Goes on from getting ready to the kick, and finds whom the foot meets. He stumbles, whatever it costs him.
    pub(crate) fn find_kicks(&mut self) {
        let rules = self.rules.clone();
        let (Some(figure), Some(kick)) = (&rules.figure, rules.leaps.kick) else { return };
        let Some(foot) = figure.foot else { return };
        let kicks: Vec<AgentId> = self.agents.iter().filter(|id| self.is_kicking(*id)).collect();
        if kicks.is_empty() {
            return;
        }
        let alive = self.agents.iter().filter(|id| self.agents.is_alive(*id));
        let squares = Squares::new(alive.map(|id| (id, self.agents.frame(id).at)), LEG);
        for by in kicks {
            let legs = &self.agents.doing[by].channels[0];
            let is_there = legs.action() == Some(kick)
                && (MEETS[0]..=MEETS[1]).contains(&legs.progress)
                && !self.agents.doing[by].has_kicked;
            if !is_there {
                continue;
            }
            let frame = self.agents.frame(by);
            let bones = self.bones(figure, by);
            let Some(end) = bones.get(foot).map(|foot| Vec3::from(foot.translation)) else {
                continue;
            };
            let hip = frame.at + Vec3::Z * end.z.max(0.5);
            let good = |to: &AgentId| {
                *to != by
                    && self.relation(by, *to) < 0
                    && self.seen(by, *to).at.distance(frame.at) < LEG
            };
            let touched = squares.near(frame.at).filter(good).find_map(|to| {
                let own = rules.body(self.agents.kinds[to])?;
                let bones = self.bones_seen(own, by, to);
                let thick = self.fighting.kick_range;
                let (capsule, at) = shape::touches([hip, end], thick, &own.capsules, &bones)?;
                Some((to, own.capsules[capsule].bone, at))
            });
            let Some((to, bone, at)) = touched else { continue };
            self.agents.doing[by].has_kicked = true;
            let from = (frame.at - self.agents.frame(to).at).with_z(0.0).normalize_or(Vec3::Y);
            let (raw, hurts) = (self.fighting.kick, Hurts::Blunt);
            let damage = soaked(&self.fighting, raw, hurts, self.armor(to, bone));
            let blow = Blow {
                by,
                to,
                weapon: None,
                missile: None,
                horse: None,
                way: Way::Thrust,
                hurts,
                raw,
                damage,
                at,
                from,
                bone,
                blocked: false,
                beyond: damage,
                met: Defence::None,
                pierces: false,
            };
            self.stagger(&blow);
            self.blows.push(blow);
        }
    }
}
