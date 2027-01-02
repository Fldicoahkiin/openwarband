//! Jumps and kicks. The movements and how long they take come from `actions.txt`.

use crate::{
    Actions, Attack, Blow, Defence, Hurts, Mission, Start, Way,
    agents::{AgentId, Kind},
    damage,
    fight::How,
    horses, itp, melee,
    step::{Ground, Squares, those},
    walking,
};
use glam::{Vec3, Vec3Swizzles};

/// Nobody kicks who does something that is as important as this or more.
const KICKS_BELOW: u32 = 30;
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
    pub(crate) floats: Option<u16>,
    pub(crate) lands: [Option<u16>; 2],
    /// With a weapon raised, and then from the fastest to the slowest.
    prepares: [Option<u16>; 4],
    kick: Option<u16>,
    horse_jumps: Option<u16>,
    pub(crate) horse_lands: Option<u16>,
}

impl Leaps {
    pub fn new(actions: &Actions) -> Self {
        Self {
            jump: actions.find("jump"),
            floats: actions.find("jump_loop"),
            lands: ["jump_end", "jump_end_hard"].map(|name| actions.find(name)),
            prepares: ["prepare_kick_0", "prepare_kick_1", "prepare_kick_2", "prepare_kick_3"]
                .map(|name| actions.find(name)),
            kick: actions.find("kick_right_leg"),
            horse_jumps: actions.find("horse_jump"),
            horse_lands: actions.find("horse_jump_end"),
        }
    }

    /// Whether this is the movement of the foot that kicks.
    pub(crate) fn is_kick(&self, action: Option<u16>) -> bool {
        action.is_some() && action == self.kick
    }

    pub(crate) fn has(&self, action: Option<u16>) -> bool {
        let [soft, hard] = self.lands;
        let leaps = [self.jump, self.floats, soft, hard];
        action.is_some() && (leaps.contains(&action) || self.kicks(action))
    }

    fn kicks(&self, action: Option<u16>) -> bool {
        action.is_some() && (action == self.kick || self.prepares.contains(&action))
    }
}

impl Mission {
    /// Whether somebody stands still because he kicks.
    pub(crate) fn is_kicking(&self, id: AgentId) -> bool {
        self.rules.leaps.kicks(self.agents.doing[id].channels[0].action())
    }

    /// Lets somebody jump or kick who wants to and stands on his feet, and a rider let his horse jump.
    pub(crate) fn leap(&mut self, id: AgentId) {
        let control = self.agents.controls[id];
        // It is done once. Whoever still wants it says so again.
        self.agents.controls[id].kicks = false;
        if let Some(horse) = self.agents.riding[id].horse {
            if control.jumps {
                self.leap_with(horse);
            }
            return;
        }
        let doing = &self.agents.doing[id];
        let is_free = self.goes_by_himself(id)
            && self.agents.kinds[id] == Kind::Human
            && self.agents.bodies[id].lifts.is_none()
            && self.time >= doing.balance
            && !self.rules.leaps.has(doing.channels[0].action());
        if !is_free || !(control.jumps || control.kicks) || self.time < doing.leaps_again {
            return;
        }
        let (leaps, rules) = (self.rules.leaps, self.rules.clone());
        let start = self.leap_start(id);
        if control.jumps {
            let legs = &mut self.agents.doing[id].channels[0];
            if leaps.jump.is_some_and(|jump| legs.start(&rules.actions, jump, &start)) {
                let body = &mut self.agents.bodies[id];
                body.lifts = Some(self.walking.jumps);
                body.speed = walking::leaps_ahead(body.speed.xy()).extend(0.0);
                let doing = &mut self.agents.doing[id];
                doing.leaps_again = self.time + f64::from(self.walking.jumps_again);
            }
        } else if self.agents.minds[id].can_kick && self.can_kick(id) {
            let begins = self.prepares(id).or(leaps.kick);
            let doing = &mut self.agents.doing[id];
            if begins.is_some_and(|kick| doing.channels[0].start(&rules.actions, kick, &start)) {
                doing.has_kicked = false;
                doing.leaps_again = self.time + f64::from(self.fighting.kick_again);
            }
        }
    }

    /// Whether somebody on foot has nothing in his hands that keeps him from kicking: a shield before him, or something that he
    /// aims or throws.
    fn can_kick(&self, id: AgentId) -> bool {
        let doing = &self.agents.doing[id];
        let is_free = doing.channels.iter().all(|channel| {
            let action = channel.action().and_then(|action| self.rules.actions.get(action));
            action.is_none_or(|action| action.master.priority() < KICKS_BELOW)
        });
        let strikes = doing.attack == Attack::None || doing.strikes.is_some();
        is_free && strikes && doing.defence != Defence::Blocking
    }

    /// The movement with which a kick begins: another one the faster he goes, and one of its own while he strikes or parries.
    fn prepares(&self, id: AgentId) -> Option<u16> {
        let (doing, speed) = (&self.agents.doing[id], self.agents.bodies[id].speed.xy());
        let [strikes, fast, usual, slow] = self.rules.leaps.prepares;
        if doing.attack != Attack::None || doing.defence != Defence::None {
            return strikes;
        }
        let more = if speed.y > 0.3 { speed.y * 0.5 } else { 0.0 };
        match speed.length() + more {
            speed if speed > 3.5 => fast,
            speed if speed > 2.3 => usual,
            speed if speed > 1.1 => slow,
            _ => None,
        }
    }

    /// Lets a horse jump that is fast enough for it.
    fn leap_with(&mut self, horse: AgentId) {
        let [least, lifts] = horses::JUMPS;
        let kind = self.agents.gear[horse].items[8].and_then(|item| item.of(&self.rules.items));
        let is_free = self.goes_by_himself(horse)
            && self.agents.bodies[horse].lifts.is_none()
            && self.agents.bodies[horse].speed.y > least
            && self.time >= self.agents.doing[horse].leaps_again
            && !self.is_rearing(horse)
            && !kind.is_some_and(|kind| kind.has(itp::IS_CARRIAGE));
        if !is_free {
            return;
        }
        let start = self.leap_start(horse);
        self.agents.bodies[horse].lifts = Some(lifts);
        let doing = &mut self.agents.doing[horse];
        doing.leaps_again = self.time + f64::from(self.horses.jumps_again);
        if let Some(jump) = self.rules.leaps.horse_jumps {
            doing.channels[0].start(&self.rules.actions, jump, &start);
        }
    }

    pub(crate) fn leap_start(&self, id: AgentId) -> Start {
        Start { choice: self.agents.origins[id].dna, blend: self.walking.blend, ..Start::default() }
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
